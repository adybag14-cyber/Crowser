//! CatPaw fetch layer. The full Fetch specification (CORS, referrer policy,
//! CSP, caching, request/response streams) lands with scripting in M1; M0
//! provides document retrieval plus the HTML encoding sniffing algorithm.

pub mod encoding;

pub use encoding::{DecodedDocument, EncodingSource, decode_document};

use catpaw_net::{NetClient, NetError, Response, Url};

/// Build the parser input for a decoded text navigation. This applies
/// equally to top-level requests and embedded HTTP responses. Preserve
/// the original decoded bytes for inspection and downloads.
pub fn document_markup<'a>(text: &'a str, mime: &str) -> std::borrow::Cow<'a, str> {
    if !matches!(
        mime,
        "text/plain" | "text/markdown" | "text/csv" | "application/json"
    ) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut html = String::with_capacity(text.len().saturating_add(24));
    html.push_str("<pre wrap>\n");
    // The parser consumes the first newline after a pre start tag.
    // Copy the document's own first line break as normal text.
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        let entity = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            _ => continue,
        };
        html.push_str(&text[start..i]);
        html.push_str(entity);
        start = i + 1;
    }
    html.push_str(&text[start..]);
    html.push_str("</pre>");
    std::borrow::Cow::Owned(html)
}

/// A fetched, decoded HTML document.
#[derive(Debug)]
pub struct FetchedDocument {
    pub response: Response,
    pub decoded: DecodedDocument,
}

impl FetchedDocument {
    /// The final URL after redirects.
    pub fn url(&self) -> &Url {
        &self.response.url
    }

    pub fn document_markup(&self) -> std::borrow::Cow<'_, str> {
        document_markup(
            self.html(),
            self.response.mime_essence().as_deref().unwrap_or_default(),
        )
    }

    pub fn html(&self) -> &str {
        &self.decoded.text
    }
}

/// Fetches `url` as a navigation request and decodes the body as HTML.
pub async fn fetch_document(client: &NetClient, url: &Url) -> Result<FetchedDocument, NetError> {
    fetch_document_with(client, "GET", url, None, None).await
}

/// A document request with a method and body (a form submission), the
/// referrer it comes from, and redirects followed.
pub async fn fetch_document_with(
    client: &NetClient,
    method: &str,
    url: &Url,
    body: Option<(String, Vec<u8>)>,
    referrer: Option<&Url>,
) -> Result<FetchedDocument, NetError> {
    fetch_document_opts(
        client,
        method,
        url,
        body,
        referrer,
        true,
        None,
        HopOptions::default(),
        "document",
    )
    .await
}

/// One hop of a document request: like [`fetch_document_with`], but a
/// redirect comes back as it is (its status and `Location` header), for
/// the caller to check and follow.
pub async fn fetch_document_hop(
    client: &NetClient,
    method: &str,
    url: &Url,
    body: Option<(String, Vec<u8>)>,
    referrer: Option<&Url>,
) -> Result<FetchedDocument, NetError> {
    fetch_document_opts(
        client,
        method,
        url,
        body,
        referrer,
        false,
        None,
        HopOptions::default(),
        "document",
    )
    .await
}

/// How [`fetch_document_hop_with`] sends a hop.
#[derive(Debug, Default)]
pub struct HopOptions {
    /// Where the hop's entry goes in a recording (see
    /// [`catpaw_net::RequestOptions::place`]).
    pub place: Option<catpaw_net::har::Place>,
    /// While replaying, stop with [`NetError::Unrecorded`] at a hop the
    /// recording has no answer for rather than send it to the network
    /// (see [`catpaw_net::RequestOptions::replay_only`]).
    pub replay_only: bool,
}

/// [`fetch_document_hop`], sent as `options` say.
pub async fn fetch_document_hop_with(
    client: &NetClient,
    method: &str,
    url: &Url,
    body: Option<(String, Vec<u8>)>,
    referrer: Option<&Url>,
    options: HopOptions,
) -> Result<FetchedDocument, NetError> {
    // The engine's asynchronous frame loader reserves the recording
    // position before dispatching each embedded-document request.
    fetch_document_opts(
        client, method, url, body, referrer, false, None, options, "iframe",
    )
    .await
}

/// [`fetch_document_hop`] for a navigation: a file it is answered with is
/// saved in the client's download directory as it arrives (see
/// [`catpaw_net::RequestOptions::download`]).
pub async fn fetch_navigation_hop(
    client: &NetClient,
    method: &str,
    url: &Url,
    body: Option<(String, Vec<u8>)>,
    referrer: Option<&Url>,
    download: catpaw_net::DownloadRequest,
) -> Result<FetchedDocument, NetError> {
    fetch_document_opts(
        client,
        method,
        url,
        body,
        referrer,
        false,
        Some(download),
        HopOptions::default(),
        "document",
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn fetch_document_opts(
    client: &NetClient,
    method: &str,
    url: &Url,
    body: Option<(String, Vec<u8>)>,
    referrer: Option<&Url>,
    follow_redirects: bool,
    download: Option<catpaw_net::DownloadRequest>,
    hop: HopOptions,
    destination: &'static str,
) -> Result<FetchedDocument, NetError> {
    use catpaw_net::{HeaderValue, Method};
    let method = Method::from_bytes(method.as_bytes()).unwrap_or(Method::GET);
    let mut options = catpaw_net::RequestOptions::default();
    // Fetch Metadata is sent only to potentially trustworthy endpoints.
    // A missing Referer can reflect a policy decision, not a user action.
    // Do not synthesize Sec-Fetch-User or a "none" initiator from it.
    let trustworthy = url.scheme() == "https"
        || url.scheme() == "http"
            && match url.host() {
                Some(url::Host::Domain(h)) => h == "localhost" || h.ends_with(".localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            };
    if trustworthy {
        options
            .headers
            .insert("sec-fetch-mode", HeaderValue::from_static("navigate"));
        options
            .headers
            .insert("sec-fetch-dest", HeaderValue::from_static(destination));
        if let Some(source) = referrer {
            let site = if source.origin() == url.origin() {
                "same-origin"
            } else if source.scheme() == url.scheme() && source.host() == url.host() {
                "same-site"
            } else {
                "cross-site"
            };
            options
                .headers
                .insert("sec-fetch-site", HeaderValue::from_static(site));
        }
    }
    if let Some((content_type, bytes)) = body {
        if let Ok(value) = HeaderValue::from_str(&content_type) {
            options.headers.insert("content-type", value);
        }
        options.body = Some(bytes.into());
    }
    if let Some(referrer) = referrer
        && let Ok(value) = HeaderValue::from_str(referrer.as_str())
    {
        options.headers.insert("referer", value);
    }
    options.follow_redirects = follow_redirects;
    options.download = download;
    options.place = hop.place;
    options.replay_only = hop.replay_only;
    let response = client.request(method, url, options).await?;
    let charset = response.charset();
    let decoded = decode_document(&response.body, charset.as_deref());
    Ok(FetchedDocument { response, decoded })
}
