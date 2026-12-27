//! HTML shared declarative refresh steps, for both HTTP and meta directives.
use crate::event_loop::{self, TimerAction};
use crate::page::{NavigationRequest, PageState};
use catpaw_dom::NodeId;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use url::Url;

#[derive(Default)]
pub(crate) struct Refresh {
    accepted: Cell<bool>,
    pending: RefCell<Option<(i32, Url)>>,
}

fn space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c')
}

fn parse(input: &str) -> Option<(i32, &str)> {
    let input = input.trim_start_matches(space);
    let digits = input.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 && !input.starts_with('.') {
        return None;
    }
    let seconds = input[..digits].bytes().fold(0i32, |n, b| {
        n.saturating_mul(10).saturating_add((b - b'0') as i32)
    });
    let mut rest = input[digits..].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    if let Some(first) = rest.chars().next()
        && !space(first)
        && !matches!(first, ',' | ';')
    {
        return None;
    }
    rest = rest.trim_start_matches(space);
    if let Some(value) = rest.strip_prefix([',', ';']) {
        rest = value.trim_start_matches(space);
    }
    if rest.get(..3).is_some_and(|s| s.eq_ignore_ascii_case("url"))
        && let Some(value) = rest[3..].trim_start_matches(space).strip_prefix('=')
    {
        rest = value.trim_start_matches(space);
    }
    if let Some(quote @ ('\'' | '"')) = rest.chars().next() {
        rest = rest[1..].split(quote).next().unwrap_or_default();
    }
    Some((seconds.saturating_mul(1000), rest))
}

pub(crate) fn process(page: &PageState, input: &str) {
    let request = &page.scripts.refresh;
    if page.config.sandbox_scripts || request.accepted.get() {
        return;
    }
    let Some((delay, value)) = parse(input) else {
        return;
    };
    let url = if value.is_empty() {
        page.url.borrow().clone()
    } else if let Ok(url) = page.base_url().join(value) {
        url
    } else {
        return;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return;
    }
    request.accepted.set(true);
    request.pending.replace(Some((delay, url)));
    if page.frames.completely_loaded() {
        start(page);
    }
}

pub(crate) fn start(page: &PageState) {
    let Some((delay, url)) = page.scripts.refresh.pending.take() else {
        return;
    };
    // Let the embedding document receive the initial load before a zero timer.
    page.frames.ask_embedder();
    event_loop::set_timer(
        page,
        TimerAction::Native(Rc::new(move |cx| {
            cx.page
                .navigation
                .borrow_mut()
                .get_or_insert_with(|| NavigationRequest::get(url.clone(), true));
        })),
        delay,
        false,
    );
}

pub(crate) fn meta(page: &PageState, node: NodeId) {
    let dom = page.dom.borrow();
    if !dom.is_html_element(node, "meta")
        || !dom
            .attr(node, "http-equiv")
            .is_some_and(|v| v.eq_ignore_ascii_case("refresh"))
    {
        return;
    }
    let Some(input) = dom.attr(node, "content") else {
        return;
    };
    let doc = dom.root_of(node);
    if doc == dom.document() {
        process(page, input);
    } else if doc == dom.owner_document(node)
        && let Some(active) = crate::frames::peer_page(page, doc)
    {
        process(&active, input);
    }
}
