//! Media elements, headless playback and timed text.
use catpaw_dom::NodeId;
use catpaw_js::{Exception, Fallible, ObjectId, PromiseRef, Value};

use crate::generated::{self as web, CanPlayTypeResult, TextTrackKind, TextTrackMode};
use crate::page::Cx;
use crate::{Web, node, platform_object};

/// What scripts set on a media element.
pub(crate) struct MediaState {
    current_time: f64,
    playback: Playback,
    volume: f64,
    muted: bool,
    playback_rate: f64,
    default_playback_rate: f64,
    /// The element's `TextTrackList`, pinned, once asked for.
    text_tracks: Option<ObjectId>,
    element_track: Option<ObjectId>,
    pending_tracks: std::collections::HashSet<NodeId>,
}

pub struct TimeRangesObject(f64);
platform_object!(TimeRangesObject, TimeRanges);

pub struct TextTrackListObject {
    owner: NodeId,
    tracks: Vec<ObjectId>,
}
platform_object!(
    TextTrackListObject,
    TextTrackList,
    pinned = |l| l.tracks.clone()
);

pub struct TextTrackObject {
    source: Option<NodeId>,
    media: Option<NodeId>,
    kind: TextTrackKind,
    label: String,
    language: String,
    mode: TextTrackMode,
}
platform_object!(TextTrackObject, TextTrack);

/// The element's state, made from its content attributes the first time.
fn with_state<R>(cx: &mut Cx<'_>, this: NodeId, f: impl FnOnce(&mut MediaState) -> R) -> R {
    let muted = cx.dom().attr(this, "muted").is_some();
    let mut media = cx.page.media.borrow_mut();
    let state = media.entry(this).or_insert_with(|| MediaState {
        current_time: 0.0,
        playback: Playback::default(),
        volume: 1.0,
        muted,
        playback_rate: 1.0,
        default_playback_rate: 1.0,
        text_tracks: None,
        element_track: None,
        pending_tracks: Default::default(),
    });
    f(state)
}

fn finite(value: f64) -> Fallible<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Exception::type_error("The value is not a finite number"))
    }
}

use crate::event_loop::{self, TimerAction};
use crate::media_decode::Clip;
use catpaw_js::EventTargetRef;
use std::rc::Rc;

/// State is reset per selected resource, distinct from element settings.
struct Playback {
    generation: u64,
    url: String,
    network: u16,
    ready: u16,
    clip: Option<Clip>,
    paused: bool,
    ended: bool,
    seeking: bool,
    last_tick: f64,
    played_until: f64,
    seek_serial: u64,
    ticker: Option<i32>,
    promises: Vec<PromiseRef>,
    error: Option<ObjectId>,
    autoplay: bool,
    deferred: bool,
    waiting_for_tracks: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            generation: 0,
            url: String::new(),
            network: 0,
            ready: 0,
            clip: None,
            paused: true,
            ended: false,
            seeking: false,
            last_tick: 0.,
            played_until: 0.,
            seek_serial: 0,
            ticker: None,
            promises: vec![],
            error: None,
            autoplay: true,
            deferred: false,
            waiting_for_tracks: false,
        }
    }
}

pub struct MediaFailure(u16);
platform_object!(MediaFailure, MediaError);
pub fn error_code(cx: &Cx<'_>, this: ObjectId) -> Fallible<u16> {
    cx.page.with::<MediaFailure, _>(this, |e| e.0)
}

fn fire(cx: &mut Cx<'_>, id: NodeId, name: &str) {
    if cx.dom().contains(id) {
        crate::events::fire(cx, EventTargetRef::Node(id), name, false, false);
    }
}
fn queue(cx: &Cx<'_>, id: NodeId, name: &'static str) {
    let generation = cx
        .page
        .media
        .borrow()
        .get(&id)
        .map_or(0, |s| s.playback.generation);
    event_loop::queue_task(cx.page, "media event", move |cx| {
        if current(cx, id, generation) {
            fire(cx, id, name);
        }
    });
}
fn current(cx: &Cx<'_>, id: NodeId, generation: u64) -> bool {
    cx.page
        .media
        .borrow()
        .get(&id)
        .is_some_and(|s| s.playback.generation == generation)
        && cx.dom().contains(id)
}

fn supported(mime: &str) -> CanPlayTypeResult {
    use CanPlayTypeResult::*;
    let Some(kind) = crate::mime::parse(mime) else {
        return Empty;
    };
    let ess = kind.essence();
    let video = ess == "video/mp4";
    match ess.as_str() {
        "audio/mpeg" | "audio/mp3" | "audio/flac" | "audio/wav" | "audio/x-wav" | "audio/mp4"
        | "audio/aac" | "video/mp4" => {}
        _ => return Empty,
    }
    if let Some(codecs) = kind.parameter("codecs") {
        for token in codecs.split(',').map(str::trim) {
            if !match ess.as_str() {
                "audio/mpeg" | "audio/mp3" => matches!(token, "mp3" | "mp4a.6B"),
                "audio/flac" => token == "flac",
                "audio/wav" | "audio/x-wav" => token == "1",
                _ => {
                    token == "mp4a.40.2"
                        || (video
                            && token.strip_prefix("avc1.").is_some_and(|v| {
                                v.len() == 6 && v.bytes().all(|c| c.is_ascii_hexdigit())
                            }))
                }
            } {
                return Empty;
            }
        }
        Probably
    } else if matches!(ess.as_str(), "audio/mpeg" | "audio/mp3" | "audio/flac") {
        Probably
    } else {
        Maybe
    }
}

fn notify_time(cx: &mut Cx<'_>, id: NodeId, moving: bool) {
    let time = with_state(cx, id, |s| s.text_tracks.map(|_| s.current_time));
    if let Some(time) = time {
        let _ = cx.script.track_update(
            if moving { "advance" } else { "seek" },
            &[Value::Node(id), Value::Number(time)],
        );
    }
    fire(cx, id, "timeupdate");
}

fn tick(cx: &mut Cx<'_>, id: NodeId, generation: u64) {
    if !current(cx, id, generation) {
        return;
    }
    let now = cx.page.clock.peek();
    let looping = cx.dom().attr(id, "loop").is_some();
    let mut restart = false;
    let ended = with_state(cx, id, |s| {
        let p = &mut s.playback;
        p.ticker = None;
        if p.paused || p.seeking {
            return None;
        }
        let duration = p.clip.as_ref()?.duration;
        s.current_time =
            (s.current_time + (now - p.last_tick).max(0.) * s.playback_rate / 1000.).min(duration);
        p.last_tick = now;
        p.played_until = p.played_until.max(s.current_time);
        p.ended = s.current_time >= duration && !looping;
        if s.current_time >= duration && looping {
            restart = true;
            s.current_time = 0.;
        }
        Some(p.ended)
    });
    let Some(ended) = ended else {
        return;
    };
    if restart {
        let _ = <Web as web::HTMLMediaElementImpl>::set_current_time(cx, id, 0.);
        return;
    }
    notify_time(cx, id, true);
    if !current(cx, id, generation) {
        return;
    }
    if ended && with_state(cx, id, |s| s.playback.ended) {
        let paused = with_state(cx, id, |s| std::mem::replace(&mut s.playback.paused, true));
        if !paused {
            fire(cx, id, "pause");
        }
        if current(cx, id, generation) {
            fire(cx, id, "ended");
        }
    } else {
        schedule_tick(cx, id);
    }
}

fn schedule_tick(cx: &mut Cx<'_>, id: NodeId) {
    let info = with_state(cx, id, |s| {
        let p = &s.playback;
        if p.paused || p.seeking || p.ticker.is_some() || s.playback_rate <= 0. {
            return None;
        }
        let left = (p.clip.as_ref()?.duration - s.current_time) * 1000. / s.playback_rate;
        Some((p.generation, left.ceil().clamp(1., 200.) as i32))
    });
    if let Some((generation, delay)) = info {
        let timer = event_loop::set_timer(
            cx.page,
            TimerAction::Native(Rc::new(move |cx| tick(cx, id, generation))),
            delay,
            false,
        );
        with_state(cx, id, |s| s.playback.ticker = Some(timer));
    }
}

fn playing(cx: &mut Cx<'_>, id: NodeId) {
    let now = cx.page.clock.peek();
    let (announce, promises) = with_state(cx, id, |s| {
        let p = &mut s.playback;
        let announce = p.ticker.is_none();
        if announce {
            p.last_tick = now;
        }
        (announce, std::mem::take(&mut p.promises))
    });
    schedule_tick(cx, id);
    if announce {
        fire(cx, id, "playing");
    }
    for promise in promises {
        cx.script.resolve_promise(&promise, Value::Undefined);
    }
}

fn fail_media(cx: &mut Cx<'_>, id: NodeId, source: Option<NodeId>) {
    let error = cx.page.alloc(MediaFailure(4));
    cx.pin(error);
    let promises = with_state(cx, id, |s| {
        let p = &mut s.playback;
        p.network = 3;
        p.paused = true;
        p.error = Some(error);
        std::mem::take(&mut p.promises)
    });
    if let Some(src) = source {
        fire(cx, src, "error");
    } else {
        queue(cx, id, "error");
    }
    for promise in promises {
        cx.script.reject_promise(
            &promise,
            Exception::dom("NotSupportedError", "No supported media resource"),
        );
    }
}

fn loaded(cx: &mut Cx<'_>, id: NodeId, generation: u64, clip: Clip) {
    let video = clip.size.0 != 0;
    with_state(cx, id, |s| {
        s.current_time = s.current_time.clamp(0., clip.duration);
        let p = &mut s.playback;
        p.network = 1;
        p.ready = 1;
        p.clip = Some(clip);
    });
    crate::layout::invalidate_resources(cx.page);
    for name in [
        "progress",
        "suspend",
        "durationchange",
        "resize",
        "loadedmetadata",
    ] {
        if name == "resize" && !video {
            continue;
        }
        if !current(cx, id, generation) {
            return;
        }
        fire(cx, id, name);
    }
    if !current(cx, id, generation) {
        return;
    }
    let initial = with_state(cx, id, |s| {
        s.playback.ready = 2;
        (s.current_time > 0. && !s.playback.seeking).then_some(s.current_time)
    });
    if let Some(start) = initial {
        let _ = <Web as web::HTMLMediaElementImpl>::set_current_time(cx, id, start);
    }
    fire(cx, id, "loadeddata");
    finish_loading(cx, id, generation);
}

/// Caption resources selected before playback become ready contribute
/// to the readiness threshold. Merely reading a text track is insufficient.
pub fn track_loading(cx: &mut Cx<'_>, id: NodeId, track: NodeId, pending: bool) {
    if !cx.dom().contains(id) {
        return;
    }
    let resume = with_state(cx, id, |s| {
        if pending {
            s.pending_tracks.insert(track);
            return None;
        }
        s.pending_tracks.remove(&track);
        (s.pending_tracks.is_empty() && std::mem::take(&mut s.playback.waiting_for_tracks))
            .then_some(s.playback.generation)
    });
    if let Some(generation) = resume {
        event_loop::queue_task(cx.page, "media tracks ready", move |cx| {
            finish_loading(cx, id, generation)
        });
    }
}

fn finish_loading(cx: &mut Cx<'_>, id: NodeId, generation: u64) {
    if !current(cx, id, generation)
        || with_state(cx, id, |s| {
            s.playback.waiting_for_tracks = !s.pending_tracks.is_empty();
            s.playback.waiting_for_tracks || s.playback.ready == 4
        })
    {
        return;
    }
    with_state(cx, id, |s| s.playback.ready = 4);
    if let Some(time) = with_state(cx, id, |s| s.text_tracks.map(|_| s.current_time)) {
        let _ = cx
            .script
            .track_update("seek", &[Value::Node(id), Value::Number(time)]);
    }
    if !current(cx, id, generation) {
        return;
    }
    fire(cx, id, "canplay");
    if !current(cx, id, generation) {
        return;
    }
    if cx.dom().attr(id, "autoplay").is_some()
        && with_state(cx, id, |s| s.playback.autoplay && s.playback.paused)
    {
        with_state(cx, id, |s| s.playback.paused = false);
        fire(cx, id, "play");
    }
    if current(cx, id, generation) && with_state(cx, id, |s| !s.playback.paused) {
        playing(cx, id);
    }
    if current(cx, id, generation) {
        fire(cx, id, "canplaythrough");
    }
}

pub(crate) fn select_resource(cx: &mut Cx<'_>, id: NodeId, reload: bool) {
    select_now(cx, id, reload, false)
}

/// Lazy media waits for a connected, rendered box. Re-evaluate after
/// tasks so scrolling, visibility and source changes take effect together.
pub(crate) fn resume_lazy(cx: &mut Cx<'_>) {
    let page = cx.page;
    if page.media.borrow().is_empty() {
        return;
    }
    let pending: Vec<_> = page
        .media
        .borrow()
        .iter()
        .filter_map(|(&id, s)| s.playback.deferred.then_some(id))
        .collect();
    let mut changed = false;
    for id in pending {
        let lazy = {
            let dom = page.dom.borrow();
            if !dom.contains(id) {
                continue;
            }
            let lazy = dom
                .attr(id, "loading")
                .is_some_and(|v| v.eq_ignore_ascii_case("lazy"));
            if lazy
                && (!dom.is_connected(id)
                    || dom.is_html_element(id, "audio") && dom.attr(id, "controls").is_none()
                    || page.document_state.borrow().ready_state
                        != web::DocumentReadyState::Complete)
            {
                continue;
            }
            lazy
        };
        if lazy && !crate::intersection_observer::near_viewport(page, id) {
            continue;
        }
        with_state(cx, id, |s| {
            s.playback.deferred = false;
            s.playback.network = 0;
        });
        select_now(cx, id, true, true);
        changed = true;
    }
    if changed {
        cx.checkpoint();
    }
}

fn select_now(cx: &mut Cx<'_>, id: NodeId, reload: bool, resuming: bool) {
    if !cx.page.config.load_media || !cx.dom().contains(id) || !is_media(&cx.dom(), id) {
        return;
    }
    let (src, source, cross, policy, preload) = {
        let dom = cx.dom();
        let source = if dom.attr(id, "src").is_some() {
            None
        } else {
            dom.child_elements(id).find(|&child| {
                dom.is_html_element(child, "source")
                    && dom.attr(child, "src").is_some()
                    && dom.attr(child, "type").is_none_or(|v| {
                        v.is_empty() || !matches!(supported(v), CanPlayTypeResult::Empty)
                    })
            })
        };
        (
            dom.attr(source.unwrap_or(id), "src").map(str::to_owned),
            source,
            dom.attr(id, "crossorigin")
                .map(|v| v.eq_ignore_ascii_case("use-credentials")),
            dom.attr(id, "referrerpolicy")
                .and_then(crate::referrer::from_header)
                .unwrap_or(web::ReferrerPolicy::Empty),
            dom.attr(id, "preload")
                .is_some_and(|v| v.eq_ignore_ascii_case("none"))
                && dom.attr(id, "autoplay").is_none(),
        )
    };
    let url = src
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .and_then(|s| cx.page.resolve_document_url(s));
    let selected = url.as_ref().map(url::Url::to_string).unwrap_or_default();
    if !reload
        && (src.is_none()
            || with_state(cx, id, |s| {
                s.playback.network != 0
                    && (s.playback.url == selected || source.is_some() && s.playback.network != 3)
            }))
    {
        return;
    }
    let reset_time = with_state(cx, id, |s| s.current_time != 0.);
    let (generation, previous) = with_state(cx, id, |s| {
        let mut old = std::mem::take(&mut s.playback);
        let p = &mut s.playback;
        p.generation = old.generation.wrapping_add(1);
        p.network = if src.is_some() { 3 } else { 0 };
        p.url = selected;
        if old.network == 0 {
            p.paused = old.paused;
            p.promises = std::mem::take(&mut old.promises);
        } else {
            s.current_time = 0.;
        }
        (p.generation, old)
    });
    if let Some(error) = previous.error {
        cx.unpin(error);
    }
    if let Some(timer) = previous.ticker {
        event_loop::clear_timer(cx.page, timer);
    }
    for promise in previous.promises {
        cx.script
            .reject_promise(&promise, Exception::dom("AbortError", "Media replaced"));
    }
    if matches!(previous.network, 1 | 2) {
        queue(cx, id, "abort");
    }
    if previous.network != 0 {
        if with_state(cx, id, |s| s.text_tracks.is_some()) {
            let _ = cx.script.track_update("empty", &[Value::Node(id)]);
        }
        queue(cx, id, "emptied");
        if reset_time {
            queue(cx, id, "timeupdate");
        }
    }
    if src.is_none() {
        return;
    }
    if !resuming
        && !cx.page.config.sandbox_scripts
        && cx
            .dom()
            .attr(id, "loading")
            .is_some_and(|v| v.eq_ignore_ascii_case("lazy"))
    {
        with_state(cx, id, |s| {
            s.playback.network = 1;
            s.playback.deferred = true;
        });
        return;
    }
    if preload && !reload {
        with_state(cx, id, |s| s.playback.network = 1);
        queue(cx, id, "suspend");
        return;
    }
    crate::scripting::block_load(cx.page);
    // Select at the next stable state. Freeze local resource bytes before
    // returning to author microtasks, then report events on the task queue.
    cx.page.queue_microtask(move |cx| {
        if !current(cx, id, generation) {
            crate::scripting::unblock_load(cx.page);
            return;
        }
        with_state(cx, id, |s| s.playback.network = 2);
        queue(cx, id, "loadstart");
        let Some(url) = url else {
            fail_media(cx, id, source);
            crate::scripting::unblock_load(cx.page);
            return;
        };
        let attempt = Attempt {
            element: id,
            generation,
            cross,
            policy,
        };
        fetch_selected(cx, attempt, url, source);
    });
}

#[derive(Clone, Copy)]
struct Attempt {
    element: NodeId,
    generation: u64,
    cross: Option<bool>,
    policy: web::ReferrerPolicy,
}

fn fetch_selected(cx: &mut Cx<'_>, attempt: Attempt, url: url::Url, source: Option<NodeId>) {
    let Attempt {
        element: id,
        generation,
        cross,
        policy,
    } = attempt;
    let following: Vec<_> = source
        .map(|src| {
            let dom = cx.dom();
            dom.child_elements(id)
                .skip_while(|&n| n != src)
                .skip(1)
                .filter(|&n| dom.is_html_element(n, "source"))
                .collect()
        })
        .unwrap_or_default();
    let finish = move |cx: &mut Cx<'_>, result: Result<(Vec<u8>, bool), String>| {
        event_loop::queue_task(cx.page, "media data", move |cx| {
            if current(cx, id, generation) {
                if let Some(clip) = result
                    .ok()
                    .and_then(|(bytes, clean)| Clip::open(bytes, clean))
                {
                    loaded(cx, id, generation, clip);
                } else if let Some(src) = source {
                    if cx.dom().contains(src) && cx.dom().parent(src) == Some(id) {
                        fire(cx, src, "error");
                    }
                    if current(cx, id, generation) {
                        let next = {
                            let dom = cx.dom();
                            following
                                .into_iter()
                                .filter(|&n| dom.contains(n) && dom.parent(n) == Some(id))
                                .find_map(|n| {
                                    let name = dom.attr(n, "src")?.trim();
                                    if name.is_empty() {
                                        return None;
                                    }
                                    Some((n, cx.page.resolve_document_url(name)?))
                                })
                        };
                        if let Some((node, next)) = next {
                            with_state(cx, id, |s| s.playback.url = next.to_string());
                            fetch_selected(cx, attempt, next, Some(node));
                            return;
                        }
                        with_state(cx, id, |s| s.playback.network = 3);
                    }
                } else {
                    fail_media(cx, id, None);
                }
            }
            crate::scripting::unblock_load(cx.page);
        });
    };
    if let Some(response) = crate::net::local_response(cx.page, &url) {
        finish(cx, response.map(|r| (r.body, true)));
    } else {
        let destination = if cx.dom().is_html_element(id, "audio") {
            "audio"
        } else {
            "video"
        };
        crate::cors::fetch_resource(cx.page, url, cross, destination, policy, finish);
    }
}

pub(crate) fn muted_attribute(cx: &mut Cx<'_>, id: NodeId, value: bool) {
    if let Some(s) = cx.page.media.borrow_mut().get_mut(&id) {
        s.muted = value;
    }
}

pub fn video_size(page: &crate::PageState, id: NodeId) -> Option<(u32, u32)> {
    let media = page.media.borrow();
    let size = media.get(&id)?.playback.clip.as_ref()?.size;
    (size.0 > 0 && size.1 > 0).then_some(size)
}

pub fn video_frame(page: &crate::PageState, id: NodeId) -> Option<(catpaw_paint::Pixmap, bool)> {
    let mut media = page.media.borrow_mut();
    let s = media.get_mut(&id)?;
    let clip = s.playback.clip.as_mut()?;
    Some((clip.frame(s.current_time)?, clip.clean))
}

impl web::HTMLMediaElementImpl for Web {
    fn error(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<ObjectId>> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.error))
    }

    fn current_src(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.url.clone()))
    }

    fn network_state(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u16> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.network))
    }

    fn buffered(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        let end = with_state(cx, this, |s| {
            s.playback.clip.as_ref().map_or(0., |v| v.duration)
        });
        Ok(cx.page.alloc(TimeRangesObject(end)))
    }

    fn load(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        node::check(cx, this)?;
        select_resource(cx, this, true);
        Ok(())
    }

    fn can_play_type(cx: &mut Cx<'_>, this: NodeId, _type: String) -> Fallible<CanPlayTypeResult> {
        node::check(cx, this)?;
        Ok(supported(&_type))
    }

    fn ready_state(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u16> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.ready))
    }

    fn seeking(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.seeking))
    }

    fn current_time(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.current_time))
    }

    fn set_current_time(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        let info = with_state(cx, this, |s| {
            let p = &mut s.playback;
            s.current_time = p
                .clip
                .as_ref()
                .map_or(value, |c| value.clamp(0., c.duration));
            p.clip.as_ref()?;
            p.seeking = true;
            p.ended = false;
            p.seek_serial = p.seek_serial.wrapping_add(1);
            Some((p.generation, p.seek_serial, p.ticker.take()))
        });
        if let Some((generation, serial, timer)) = info {
            if let Some(timer) = timer {
                event_loop::clear_timer(cx.page, timer);
            }
            queue(cx, this, "seeking");
            event_loop::queue_task(cx.page, "seek media", move |cx| {
                if !current(cx, this, generation)
                    || with_state(cx, this, |s| s.playback.seek_serial != serial)
                {
                    return;
                }
                let now = cx.page.clock.peek();
                with_state(cx, this, |s| {
                    s.playback.seeking = false;
                    s.playback.last_tick = now;
                });
                notify_time(cx, this, false);
                fire(cx, this, "seeked");
                schedule_tick(cx, this);
            });
        } else if with_state(cx, this, |s| s.text_tracks.is_some()) {
            cx.script
                .track_update("seek", &[Value::Node(this), Value::Number(value)])?;
        }
        Ok(())
    }

    fn duration(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| {
            s.playback.clip.as_ref().map_or(f64::NAN, |v| v.duration)
        }))
    }

    fn paused(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.paused))
    }

    fn default_playback_rate(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.default_playback_rate))
    }

    fn set_default_playback_rate(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        if with_state(cx, this, |s| {
            std::mem::replace(&mut s.default_playback_rate, value) != value
        }) {
            queue(cx, this, "ratechange");
        }
        Ok(())
    }

    fn playback_rate(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback_rate))
    }

    fn set_playback_rate(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        if value != 0. && !(0.0625..=16.).contains(&value) {
            return Err(Exception::dom(
                "NotSupportedError",
                "Playback rate is outside the supported range",
            ));
        }
        if with_state(cx, this, |s| {
            std::mem::replace(&mut s.playback_rate, value) != value
        }) {
            let now = cx.page.clock.peek();
            let timer = with_state(cx, this, |s| {
                s.playback.last_tick = now;
                s.playback.ticker.take()
            });
            if let Some(timer) = timer {
                event_loop::clear_timer(cx.page, timer);
            }
            schedule_tick(cx, this);
            queue(cx, this, "ratechange");
        }
        Ok(())
    }

    fn played(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        let end = with_state(cx, this, |s| s.playback.played_until);
        Ok(cx.page.alloc(TimeRangesObject(end)))
    }

    fn seekable(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        let end = with_state(cx, this, |s| {
            s.playback.clip.as_ref().map_or(0., |v| v.duration)
        });
        Ok(cx.page.alloc(TimeRangesObject(end)))
    }

    fn ended(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback.ended))
    }

    fn play(cx: &mut Cx<'_>, this: NodeId) -> Fallible<PromiseRef> {
        node::check(cx, this)?;
        let promise = cx.script.new_promise();
        let (network, empty, failed) = with_state(cx, this, |s| {
            (
                s.playback.network,
                s.playback.clip.is_none(),
                s.playback.error.is_some(),
            )
        });
        if failed || !cx.page.config.load_media {
            cx.script.reject_promise(
                &promise,
                Exception::dom("NotSupportedError", "No supported media resource"),
            );
            return Ok(promise);
        }
        if network == 0 || (network == 1 && empty) {
            if with_state(cx, this, |s| s.playback.deferred) {
                with_state(cx, this, |s| s.playback.network = 0);
            }
            select_now(cx, this, true, true);
        }
        let (was_paused, generation, ready) = with_state(cx, this, |s| {
            let p = &mut s.playback;
            if p.ended {
                p.ended = false;
                s.current_time = 0.;
            }
            p.autoplay = false;
            p.promises.push(promise.clone());
            (
                std::mem::replace(&mut p.paused, false),
                p.generation,
                p.ready,
            )
        });
        if was_paused {
            queue(cx, this, "play");
            if ready < 3 {
                queue(cx, this, "waiting");
            }
        }
        if ready >= 3 {
            event_loop::queue_task(cx.page, "notify playing", move |cx| {
                if current(cx, this, generation) && with_state(cx, this, |s| !s.playback.paused) {
                    playing(cx, this);
                }
            });
        }
        Ok(promise)
    }

    fn pause(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        node::check(cx, this)?;
        let (was_paused, timer, promises) = with_state(cx, this, |s| {
            let p = &mut s.playback;
            p.autoplay = false;
            (
                std::mem::replace(&mut p.paused, true),
                p.ticker.take(),
                std::mem::take(&mut p.promises),
            )
        });
        if let Some(timer) = timer {
            event_loop::clear_timer(cx.page, timer);
        }
        if !was_paused {
            queue(cx, this, "timeupdate");
            event_loop::queue_task(cx.page, "pause", move |cx| {
                fire(cx, this, "pause");
                for p in promises {
                    cx.script
                        .reject_promise(&p, Exception::dom("AbortError", "Playback paused"));
                }
            });
        }
        Ok(())
    }

    fn volume(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.volume))
    }

    fn set_volume(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        if !(0.0..=1.0).contains(&value) {
            return Err(Exception::dom(
                "IndexSizeError",
                format!("The volume provided ({value}) is outside the range [0, 1]."),
            ));
        }
        if with_state(cx, this, |s| {
            std::mem::replace(&mut s.volume, value) != value
        }) {
            queue(cx, this, "volumechange");
        }
        Ok(())
    }

    fn muted(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.muted))
    }

    fn set_muted(cx: &mut Cx<'_>, this: NodeId, value: bool) -> Fallible<()> {
        node::check(cx, this)?;
        if with_state(cx, this, |s| {
            std::mem::replace(&mut s.muted, value) != value
        }) {
            queue(cx, this, "volumechange");
        }
        Ok(())
    }

    fn text_tracks(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(text_track_list(cx, this))
    }

    fn add_text_track(
        cx: &mut Cx<'_>,
        this: NodeId,
        kind: TextTrackKind,
        label: String,
        language: String,
    ) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        let list = text_track_list(cx, this);
        let track = cx.page.alloc(TextTrackObject {
            source: None,
            media: Some(this),
            kind,
            label,
            language,
            mode: TextTrackMode::Hidden,
        });
        cx.pin(track);
        cx.page
            .with::<TextTrackListObject, _>(list, |l| l.tracks.push(track))?;
        notify(cx, "addtrack", track, Some(this), None, Some(list));
        Ok(track)
    }
}

/// The element's `TextTrackList`: the same object every time.
fn notify(
    cx: &mut Cx<'_>,
    event: &str,
    track: ObjectId,
    media: Option<NodeId>,
    element: Option<NodeId>,
    list: Option<ObjectId>,
) {
    let data = [
        Value::Object(track),
        media.map_or(Value::Null, Value::Node),
        element.map_or(Value::Null, Value::Node),
        list.map_or(Value::Null, Value::Object),
    ];
    if let Err(e) = cx.script.track_update(event, &data) {
        cx.report_exception(&e);
    }
}

pub fn track_kind(cx: &Cx<'_>, el: NodeId) -> TextTrackKind {
    let dom = cx.dom();
    let Some(value) = dom.attr(el, "kind") else {
        return TextTrackKind::Subtitles;
    };
    TextTrackKind::parse(&value.to_ascii_lowercase()).unwrap_or(TextTrackKind::Metadata)
}

fn track_node(cx: &mut Cx<'_>, el: NodeId) -> ObjectId {
    if let Some(id) = with_state(cx, el, |s| s.element_track) {
        return id;
    }
    let kind = track_kind(cx, el);
    let id = cx.page.alloc(TextTrackObject {
        kind,
        label: String::new(),
        language: String::new(),
        mode: TextTrackMode::Disabled,
        source: Some(el),
        media: None,
    });
    cx.pin(id);
    with_state(cx, el, |s| s.element_track = Some(id));
    id
}

fn is_media(dom: &catpaw_dom::Dom, id: NodeId) -> bool {
    dom.is_html_element(id, "video") || dom.is_html_element(id, "audio")
}

pub fn element_track(cx: &mut Cx<'_>, el: NodeId) -> ObjectId {
    let id = track_node(cx, el);
    let media = {
        let dom = cx.dom();
        dom.parent(el).filter(|&p| is_media(&dom, p))
    };
    if let Some(owner) = media {
        text_track_list(cx, owner);
    }
    id
}

fn text_track_list(cx: &mut Cx<'_>, media: NodeId) -> ObjectId {
    let existing = with_state(cx, media, |s| s.text_tracks);
    let list = existing.unwrap_or_else(|| {
        let id = cx.page.alloc(TextTrackListObject {
            owner: media,
            tracks: Vec::new(),
        });
        cx.pin(id);
        with_state(cx, media, |s| s.text_tracks = Some(id));
        id
    });
    sync_tracks(cx, media, list);
    list
}

fn sync_tracks(cx: &mut Cx<'_>, media: NodeId, list: ObjectId) {
    let elements = {
        let dom = cx.dom();
        if !dom.contains(media) {
            return;
        }
        dom.child_elements(media)
            .filter(|&el| dom.is_html_element(el, "track"))
            .collect::<Vec<_>>()
    };
    let previous = cx
        .page
        .try_with::<TextTrackListObject, _>(list, |l| l.tracks.clone())
        .unwrap_or_default();
    let mut current: Vec<_> = elements.iter().map(|&el| track_node(cx, el)).collect();
    // Markup tracks precede dynamically created tracks in tree order.
    for &track in &previous {
        if cx
            .page
            .try_with::<TextTrackObject, _>(track, |t| t.source.is_none())
            == Some(true)
        {
            current.push(track);
        }
    }
    if previous == current {
        return;
    }
    let _ = cx
        .page
        .with::<TextTrackListObject, _>(list, |l| l.tracks = current.clone());
    for track in previous.iter().filter(|id| !current.contains(id)) {
        let el = cx
            .page
            .try_with::<TextTrackObject, _>(*track, |t| {
                t.media = None;
                t.source
            })
            .flatten();
        notify(cx, "removetrack", *track, Some(media), el, Some(list));
    }
    for (&track, &el) in current.iter().zip(&elements) {
        if previous.contains(&track) {
            continue;
        }
        let default = cx.dom().attr(el, "default").is_some();
        let _ = cx.page.with::<TextTrackObject, _>(track, |t| {
            t.media = Some(media);
            if default && t.mode == TextTrackMode::Disabled {
                t.mode = if t.kind == TextTrackKind::Metadata {
                    TextTrackMode::Hidden
                } else {
                    TextTrackMode::Showing
                };
            }
        });
        notify(cx, "addtrack", track, Some(media), Some(el), Some(list));
    }
}

pub(crate) fn tracks_changed(cx: &mut Cx<'_>, parent: NodeId) {
    if is_media(&cx.dom(), parent) {
        text_track_list(cx, parent);
    }
}

pub(crate) fn source_changed(cx: &mut Cx<'_>, el: NodeId) {
    let id = element_track(cx, el);
    let owner = cx
        .page
        .try_with::<TextTrackObject, _>(id, |t| t.media)
        .flatten();
    notify(cx, "src", id, owner, Some(el), None);
}

pub(crate) fn finish_tracks(cx: &mut Cx<'_>) {
    let selected = {
        let dom = cx.dom();
        dom.descendants(dom.document())
            .filter(|&id| is_media(&dom, id))
            .collect::<Vec<_>>()
    };
    for id in selected {
        select_resource(cx, id, false);
    }
    let media = {
        let dom = cx.dom();
        dom.descendants(dom.document())
            .filter(|&n| dom.is_html_element(n, "track"))
            .filter_map(|n| dom.parent(n))
            .filter(|&p| is_media(&dom, p))
            .collect::<std::collections::HashSet<_>>()
    };
    for id in media {
        text_track_list(cx, id);
    }
}

impl web::HTMLVideoElementImpl for Web {
    fn video_width(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| {
            s.playback.clip.as_ref().map_or(0, |v| v.size.0)
        }))
    }

    fn video_height(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| {
            s.playback.clip.as_ref().map_or(0, |v| v.size.1)
        }))
    }
}

impl web::TimeRangesImpl for Web {
    fn length(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u32> {
        _cx.page
            .with::<TimeRangesObject, _>(_this, |r| u32::from(r.0 > 0.))
    }

    fn start(_cx: &mut Cx<'_>, _this: ObjectId, index: u32) -> Fallible<f64> {
        _cx.page.with::<TimeRangesObject, _>(_this, |r| {
            if r.0 > 0. && index == 0 {
                Ok(0.)
            } else {
                Err(out_of_range(index))
            }
        })?
    }

    fn end(_cx: &mut Cx<'_>, _this: ObjectId, index: u32) -> Fallible<f64> {
        _cx.page.with::<TimeRangesObject, _>(_this, |r| {
            if r.0 > 0. && index == 0 {
                Ok(r.0)
            } else {
                Err(out_of_range(index))
            }
        })?
    }
}

fn out_of_range(index: u32) -> Exception {
    Exception::dom(
        "IndexSizeError",
        format!("The index provided ({index}) is greater than the maximum bound (0)."),
    )
}

impl web::TextTrackListImpl for Web {
    fn length(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<u32> {
        let owner = cx.page.with::<TextTrackListObject, _>(this, |l| l.owner)?;
        sync_tracks(cx, owner, this);
        cx.page
            .with::<TextTrackListObject, _>(this, |l| l.tracks.len() as u32)
    }

    fn get_track_by_id(cx: &mut Cx<'_>, this: ObjectId, id: String) -> Fallible<Option<ObjectId>> {
        let tracks = cx
            .page
            .with::<TextTrackListObject, _>(this, |list| list.tracks.clone())?;
        for track in tracks {
            if <Web as web::TextTrackImpl>::id(cx, track)? == id {
                return Ok(Some(track));
            }
        }
        Ok(None)
    }

    fn indexed_get(cx: &mut Cx<'_>, this: ObjectId, index: u32) -> Fallible<Option<ObjectId>> {
        cx.page
            .with::<TextTrackListObject, _>(this, |l| l.tracks.get(index as usize).copied())
    }
}

impl web::TextTrackImpl for Web {
    fn kind(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<TextTrackKind> {
        cx.page
            .with::<TextTrackObject, _>(this, |t| t.source.map_or(t.kind, |el| track_kind(cx, el)))
    }

    fn label(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        cx.page.with::<TextTrackObject, _>(this, |t| {
            t.source
                .map(|el| cx.dom().attr(el, "label").unwrap_or("").to_owned())
                .unwrap_or_else(|| t.label.clone())
        })
    }

    fn language(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        cx.page.with::<TextTrackObject, _>(this, |t| {
            t.source
                .map(|el| cx.dom().attr(el, "srclang").unwrap_or("").to_owned())
                .unwrap_or_else(|| t.language.clone())
        })
    }

    fn id(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        cx.page.with::<TextTrackObject, _>(this, |t| {
            t.source
                .map(|el| cx.dom().attr(el, "id").unwrap_or("").to_owned())
                .unwrap_or_default()
        })
    }

    fn mode(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<TextTrackMode> {
        cx.page.with::<TextTrackObject, _>(this, |t| t.mode)
    }

    fn set_mode(cx: &mut Cx<'_>, this: ObjectId, value: TextTrackMode) -> Fallible<()> {
        let (changed, owner, el) = cx.page.with::<TextTrackObject, _>(this, |t| {
            let old = t.mode;
            t.mode = value;
            (old != value, t.media, t.source)
        })?;
        if changed {
            let list = owner.and_then(|p| with_state(cx, p, |s| s.text_tracks));
            notify(cx, "change", this, owner, el, list);
        }
        Ok(())
    }
}
