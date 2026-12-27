//! `<video>` and `<audio>`: elements that play nothing.
//!
//! There is no decoder, so a media element never has data: it stays paused
//! at its start, `canPlayType` answers "" for every type, and `play()`
//! rejects with `NotSupportedError`, as a browser does for a source it
//! cannot play. What scripts set (the time, volume, rate, muting, the text
//! tracks they add) is kept and read back.

use catpaw_dom::NodeId;
use catpaw_js::{Exception, Fallible, ObjectId, PromiseRef, Value};

use crate::generated::{self as web, CanPlayTypeResult, TextTrackKind, TextTrackMode};
use crate::page::Cx;
use crate::{Web, node, platform_object};

/// What scripts set on a media element.
pub(crate) struct MediaState {
    current_time: f64,
    volume: f64,
    muted: bool,
    playback_rate: f64,
    default_playback_rate: f64,
    /// The element's `TextTrackList`, pinned, once asked for.
    text_tracks: Option<ObjectId>,
    element_track: Option<ObjectId>,
}

pub struct TimeRangesObject;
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
        volume: 1.0,
        muted,
        playback_rate: 1.0,
        default_playback_rate: 1.0,
        text_tracks: None,
        element_track: None,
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

impl web::HTMLMediaElementImpl for Web {
    fn error(cx: &mut Cx<'_>, this: NodeId) -> Fallible<Option<ObjectId>> {
        node::check(cx, this)?;
        Ok(None)
    }

    fn current_src(cx: &mut Cx<'_>, this: NodeId) -> Fallible<String> {
        node::check(cx, this)?;
        Ok(String::new())
    }

    fn network_state(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u16> {
        node::check(cx, this)?;
        Ok(0)
    }

    fn buffered(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(cx.page.alloc(TimeRangesObject))
    }

    fn load(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        node::check(cx, this)?;
        with_state(cx, this, |s| s.current_time = 0.0);
        Ok(())
    }

    fn can_play_type(cx: &mut Cx<'_>, this: NodeId, _type: String) -> Fallible<CanPlayTypeResult> {
        node::check(cx, this)?;
        Ok(CanPlayTypeResult::Empty)
    }

    fn ready_state(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u16> {
        node::check(cx, this)?;
        Ok(0)
    }

    fn seeking(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(false)
    }

    fn current_time(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.current_time))
    }

    fn set_current_time(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        let interested = with_state(cx, this, |s| {
            s.current_time = value;
            s.text_tracks.is_some()
        });
        if interested {
            cx.script
                .track_update("seek", &[Value::Node(this), Value::Number(value)])?;
        }
        Ok(())
    }

    fn duration(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(f64::NAN)
    }

    fn paused(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(true)
    }

    fn default_playback_rate(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.default_playback_rate))
    }

    fn set_default_playback_rate(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        with_state(cx, this, |s| s.default_playback_rate = value);
        Ok(())
    }

    fn playback_rate(cx: &mut Cx<'_>, this: NodeId) -> Fallible<f64> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.playback_rate))
    }

    fn set_playback_rate(cx: &mut Cx<'_>, this: NodeId, value: f64) -> Fallible<()> {
        node::check(cx, this)?;
        let value = finite(value)?;
        with_state(cx, this, |s| s.playback_rate = value);
        Ok(())
    }

    fn played(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(cx.page.alloc(TimeRangesObject))
    }

    fn seekable(cx: &mut Cx<'_>, this: NodeId) -> Fallible<ObjectId> {
        node::check(cx, this)?;
        Ok(cx.page.alloc(TimeRangesObject))
    }

    fn ended(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(false)
    }

    fn play(cx: &mut Cx<'_>, this: NodeId) -> Fallible<PromiseRef> {
        node::check(cx, this)?;
        let promise = cx.script.new_promise();
        cx.script.reject_promise(
            &promise,
            Exception::dom("NotSupportedError", "The element has no supported sources."),
        );
        Ok(promise)
    }

    fn pause(cx: &mut Cx<'_>, this: NodeId) -> Fallible<()> {
        node::check(cx, this)?;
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
        with_state(cx, this, |s| s.volume = value);
        Ok(())
    }

    fn muted(cx: &mut Cx<'_>, this: NodeId) -> Fallible<bool> {
        node::check(cx, this)?;
        Ok(with_state(cx, this, |s| s.muted))
    }

    fn set_muted(cx: &mut Cx<'_>, this: NodeId, value: bool) -> Fallible<()> {
        node::check(cx, this)?;
        with_state(cx, this, |s| s.muted = value);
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
        Ok(0)
    }

    fn video_height(cx: &mut Cx<'_>, this: NodeId) -> Fallible<u32> {
        node::check(cx, this)?;
        Ok(0)
    }
}

impl web::TimeRangesImpl for Web {
    fn length(_cx: &mut Cx<'_>, _this: ObjectId) -> Fallible<u32> {
        Ok(0)
    }

    fn start(_cx: &mut Cx<'_>, _this: ObjectId, index: u32) -> Fallible<f64> {
        Err(out_of_range(index))
    }

    fn end(_cx: &mut Cx<'_>, _this: ObjectId, index: u32) -> Fallible<f64> {
        Err(out_of_range(index))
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
