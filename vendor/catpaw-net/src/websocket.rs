//! WebSocket connections: the opening handshake over the client's own
//! transport (proxy, TLS, address policy and cookies included), then the
//! framed stream.

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use http::header::{
    CONNECTION, COOKIE, HOST, ORIGIN, SEC_WEBSOCKET_EXTENSIONS, SEC_WEBSOCKET_KEY,
    SEC_WEBSOCKET_PROTOCOL, SEC_WEBSOCKET_VERSION, UPGRADE, USER_AGENT,
};
use http::{HeaderValue, Request, Uri};
use http_body_util::Empty;
use hyper_rustls::MaybeHttpsStream;
use hyper_util::client::legacy::connect::Connection;
use hyper_util::rt::TokioExecutor;
use hyper_util::rt::TokioIo;
use std::future::{Future, poll_fn};
use std::task::Poll;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message};
use tower_service::Service;
use url::Url;

use crate::client::{NetClient, NetError};
use crate::policy;

type Transport = MaybeHttpsStream<TokioIo<TcpStream>>;

/// Both the HTTP/1.1 socket and an HTTP/2 CONNECT stream carry the same
/// WebSocket messages. The latter keeps HTTP/2 flow control in hyper.
pub trait FrameIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> FrameIo for T {}
/// The framed connection.
pub type WsStream = WebSocketStream<Box<dyn FrameIo>>;

/// An open WebSocket.
pub struct WsConnection {
    pub stream: WsStream,
    /// The subprotocol the server chose, if any.
    pub protocol: String,
    pub extensions: String,
    /// Response cookies are applied on the page's network turn.
    pub response_cookies: Option<(Url, http::HeaderMap)>,
    pub handshake: Option<(u16, http::HeaderMap)>,
}

/// A message either way.
#[derive(Clone, Debug)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
    /// The connection closed; `code` is 1005 when the peer sent none.
    Close {
        code: u16,
        reason: String,
    },
}

impl NetClient {
    /// Opens a WebSocket to `url` (`ws:` or `wss:`), offering
    /// `protocols`, with `origin` as the page's origin.
    pub async fn websocket(
        &self,
        url: &Url,
        protocols: &[String],
        origin: Option<&str>,
    ) -> Result<WsConnection, NetError> {
        if self
            .config()
            .inspection
            .as_ref()
            .is_some_and(|control| control.offline())
        {
            return Err(NetError::Offline);
        }
        if self.is_replaying() {
            return Err(NetError::Replay("WebSockets are not recorded".to_string()));
        }
        let (scheme, default_port) = match url.scheme() {
            "ws" => ("http", 80),
            "wss" => ("https", 443),
            other => return Err(NetError::UnsupportedScheme(other.to_string())),
        };
        policy::check_host(url, self.config().allow_private_network)
            .map_err(NetError::PrivateAddress)?;
        let host = url
            .host_str()
            .ok_or_else(|| NetError::InvalidUrl(format!("{url} has no host")))?;
        let port = url.port().unwrap_or(default_port);
        let authority: Uri = format!("{scheme}://{host}:{port}")
            .parse()
            .map_err(|e| NetError::InvalidUrl(format!("{url}: {e}")))?;

        let deadline = self.config().timeout;
        let establish = async {
            let lock = self.socket_handshake(host, port);
            let _opening = lock.lock().await;
            let mut stream = self
                .connector()?
                .call(authority.clone())
                .await
                .map_err(|e| NetError::Proxy(format!("connecting to {host}:{port}: {e}")))?;
            if stream.connected().is_negotiated_h2() {
                // Never send a textual Upgrade request on a connection
                // where ALPN selected HTTP/2. Retry with HTTP/1.1 only
                // before transmitting any WebSocket handshake.
                if let Some(open) = self
                    .extended_connect(stream, url, protocols, origin)
                    .await?
                {
                    return Ok(open);
                }
                stream =
                    self.websocket_http1()?.call(authority).await.map_err(|e| {
                        NetError::Proxy(format!("connecting to {host}:{port}: {e}"))
                    })?;
            }
            let stream: Box<dyn FrameIo> = Box::new(TokioIo::new(stream));

            let host_header = if url.port().is_some() {
                format!("{host}:{port}")
            } else {
                host.to_string()
            };
            let path = match url.query() {
                Some(q) => format!("{}?{q}", url.path()),
                None => url.path().to_string(),
            };
            let mut cookie_url = url.clone();
            let _ = cookie_url.set_scheme(scheme);
            let request = self
                .ws_headers(&cookie_url, protocols, origin)
                .method("GET")
                .uri(format!("{}://{host_header}{path}", url.scheme()))
                .header(HOST, host_header)
                .header(UPGRADE, "websocket")
                .header(CONNECTION, "Upgrade")
                .header(SEC_WEBSOCKET_KEY, generate_key());
            let request = request.body(()).map_err(NetError::Http)?;

            let (stream, response) = tokio_tungstenite::client_async(request, stream)
                .await
                .map_err(|e| {
                    NetError::Proxy(format!(
                        "WebSocket handshake with {host}:{port} failed: {e}"
                    ))
                })?;
            self.finish_websocket(
                stream,
                &cookie_url,
                response.status().as_u16(),
                response.headers(),
                protocols,
            )
        };
        tokio::time::timeout(deadline, establish)
            .await
            .map_err(|_| NetError::Timeout(deadline))?
    }

    fn ws_headers(
        &self,
        url: &Url,
        protocols: &[String],
        origin: Option<&str>,
    ) -> http::request::Builder {
        let mut request = Request::builder()
            .header(SEC_WEBSOCKET_VERSION, "13")
            .header(USER_AGENT, self.config().user_agent.as_str());
        if let Some(origin) = origin {
            request = request.header(ORIGIN, origin);
        }
        if !protocols.is_empty() {
            request = request.header(SEC_WEBSOCKET_PROTOCOL, protocols.join(", "));
        }
        // Only explicit credentials for this TLS destination are used.
        // Never include userinfo in :authority or the request target.
        if url.scheme() == "https" && (!url.username().is_empty() || url.password().is_some()) {
            use base64::Engine as _;
            let mut bytes =
                percent_encoding::percent_decode_str(url.username()).collect::<Vec<_>>();
            if !bytes.contains(&b':') {
                bytes.push(b':');
                bytes.extend(percent_encoding::percent_decode_str(
                    url.password().unwrap_or_default(),
                ));
                if !bytes.iter().any(u8::is_ascii_control) {
                    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
                    if let Ok(mut field) = HeaderValue::from_str(&format!("Basic {encoded}")) {
                        field.set_sensitive(true);
                        request = request.header(http::header::AUTHORIZATION, field);
                    }
                }
            }
        }
        if let Some(cookie) = self.cookies().request_header(url) {
            request = request.header(COOKIE, cookie);
        }
        request
    }

    /// RFC 8441. A peer must advertise extended CONNECT before a client
    /// may send :protocol. Drive the handshake until its SETTINGS arrive.
    async fn extended_connect(
        &self,
        io: Transport,
        url: &Url,
        protocols: &[String],
        origin: Option<&str>,
    ) -> Result<Option<WsConnection>, NetError> {
        let error =
            |e: hyper::Error| NetError::Proxy(format!("WebSocket HTTP/2 handshake failed: {e}"));
        let (mut sender, connection) =
            hyper::client::conn::http2::handshake::<_, _, Empty<Bytes>>(TokioExecutor::new(), io)
                .await
                .map_err(error)?;
        let mut connection = Box::pin(connection);
        let negotiated = poll_fn(|cx| {
            if let Poll::Ready(result) = connection.as_mut().poll(cx) {
                return Poll::Ready(result.map(|_| false));
            }
            if connection.is_extended_connect_protocol_enabled() {
                Poll::Ready(Ok(true))
            } else {
                Poll::Pending
            }
        });
        if !tokio::time::timeout(Duration::from_millis(500), negotiated)
            .await
            .unwrap_or(Ok(false))
            .map_err(error)?
        {
            return Ok(None);
        }
        let mut address = url.clone();
        let _ = address.set_scheme("https");
        address.set_fragment(None);
        let headers = self.ws_headers(&address, protocols, origin);
        let _ = address.set_password(None);
        let _ = address.set_username("");
        let request = headers
            .method(http::Method::CONNECT)
            .version(http::Version::HTTP_2)
            .uri(address.as_str())
            .extension(hyper::ext::Protocol::from_static("websocket"))
            .body(Empty::<Bytes>::new())
            .map_err(NetError::Http)?;
        // The connection future is needed for the lifetime of the upgraded
        // stream. Dropping all senders and streams closes the driver.
        tokio::spawn(async move {
            let _ = connection.await;
        });
        let mut response = sender.send_request(request).await.map_err(error)?;
        if response.status() != http::StatusCode::OK {
            return Err(NetError::Proxy(format!(
                "WebSocket CONNECT was rejected with {}",
                response.status()
            )));
        }
        let channel = hyper::upgrade::on(&mut response).await.map_err(error)?;
        let io: Box<dyn FrameIo> = Box::new(TokioIo::new(channel));
        let stream = WebSocketStream::from_raw_socket(io, Role::Client, None).await;
        self.finish_websocket(
            stream,
            &address,
            response.status().as_u16(),
            response.headers(),
            protocols,
        )
        .map(Some)
    }

    fn finish_websocket(
        &self,
        stream: WsStream,
        url: &Url,
        status: u16,
        headers: &http::HeaderMap,
        protocols: &[String],
    ) -> Result<WsConnection, NetError> {
        let mut values = headers.get_all(SEC_WEBSOCKET_PROTOCOL).iter();
        let selected = values.next();
        let protocol = selected
            .map(HeaderValue::to_str)
            .transpose()
            .map_err(|_| NetError::Proxy("Invalid WebSocket protocol".into()))?
            .unwrap_or_default();
        if values.next().is_some()
            || (selected.is_some()
                && (protocol.is_empty() || !protocols.iter().any(|p| p == protocol)))
            || (selected.is_none() && !protocols.is_empty())
        {
            return Err(NetError::Proxy(
                "Invalid WebSocket subprotocol selection".into(),
            ));
        }
        // This transport doesn't offer any extensions.
        if headers.contains_key(SEC_WEBSOCKET_EXTENSIONS) {
            return Err(NetError::Proxy("Unsolicited WebSocket extension".into()));
        }
        let response_cookies = if headers.contains_key(http::header::SET_COOKIE) {
            let mut cookies = http::HeaderMap::new();
            for value in headers.get_all(http::header::SET_COOKIE) {
                cookies.append(http::header::SET_COOKIE, value.clone());
            }
            let mut target = url.clone();
            let _ = target.set_password(None);
            let _ = target.set_username("");
            Some((target, cookies))
        } else {
            None
        };
        let handshake = self.config().inspection.as_ref().map(|_| {
            let mut safe = headers.clone();
            for key in [
                "set-cookie",
                "set-cookie2",
                "authorization",
                "proxy-authorization",
            ] {
                safe.remove(key);
            }
            (status, safe)
        });
        Ok(WsConnection {
            handshake,
            response_cookies,
            stream,
            protocol: protocol.to_owned(),
            extensions: String::new(),
        })
    }
}

impl WsConnection {
    /// The next message from the peer; `None` once the stream ended.
    pub async fn next(&mut self) -> Option<Result<WsMessage, String>> {
        loop {
            let item = self.stream.next().await?;
            match item {
                Ok(Message::Text(text)) => return Some(Ok(WsMessage::Text(text.to_string()))),
                Ok(Message::Binary(bytes)) => return Some(Ok(WsMessage::Binary(bytes.to_vec()))),
                Ok(Message::Close(frame)) => {
                    let (code, reason) = match frame {
                        Some(f) => (u16::from(f.code), f.reason.to_string()),
                        None => (1005, String::new()),
                    };
                    return Some(Ok(WsMessage::Close { code, reason }));
                }
                // Pings are answered by the stream itself; pongs and raw
                // frames carry nothing for the page.
                Ok(_) => continue,
                // The close handshake is complete: the stream is over.
                Err(
                    tokio_tungstenite::tungstenite::Error::ConnectionClosed
                    | tokio_tungstenite::tungstenite::Error::AlreadyClosed,
                ) => return None,
                Err(e) => return Some(Err(e.to_string())),
            }
        }
    }

    pub async fn send(&mut self, message: WsMessage) -> Result<(), String> {
        let message = match message {
            WsMessage::Text(text) => Message::Text(text.into()),
            WsMessage::Binary(bytes) => Message::Binary(bytes.into()),
            // 1005 represents an absent status and must never go on the wire.
            WsMessage::Close { code: 1005, .. } => Message::Close(None),
            WsMessage::Close { code, reason } => Message::Close(Some(CloseFrame {
                code: code.into(),
                reason: reason.into(),
            })),
        };
        self.stream.send(message).await.map_err(|e| e.to_string())
    }
}
