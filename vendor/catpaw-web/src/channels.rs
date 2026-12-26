//! `MessageChannel`, `MessagePort` and `BroadcastChannel` within one
//! realm. A local transfer moves the queue and entanglement. Sending
//! the port itself across an engine boundary is not supported yet.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use catpaw_js::{EventTargetRef, Fallible, ObjectId, Value};

use crate::frames::{self, MessageData};
use crate::generated::{self as web};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, platform_object};

/// A port of a channel. Messages posted to it queue until the port is
/// started (`start()`, or a `message` handler being set), then dispatch
/// on the entangled port.
pub struct MessagePortObject {
    /// The other end, until either side closes.
    other: Cell<Option<ObjectId>>,
    remote: Cell<Option<(Option<crate::workers::WorkerId>, u32)>>,
    started: Cell<bool>,
    closed: Cell<bool>,
    /// Messages for this port, waiting for it to start.
    detached: Cell<bool>,
    pending: RefCell<VecDeque<MessageData>>,
}
platform_object!(MessagePortObject, MessagePort);

pub struct MessageChannelObject {
    port1: ObjectId,
    port2: ObjectId,
}
platform_object!(MessageChannelObject, MessageChannel);

/// A `BroadcastChannel`: every open channel of the same name in this
/// realm receives what one of them posts.
pub struct BroadcastChannelObject {
    name: String,
    closed: Cell<bool>,
}
platform_object!(BroadcastChannelObject, BroadcastChannel);

/// The open broadcast channels of the page.
#[derive(Default)]
pub struct Channels {
    broadcast: RefCell<Vec<ObjectId>>,
}

fn blank_port(cx: &mut Cx<'_>) -> ObjectId {
    let id = cx.page.alloc(MessagePortObject {
        other: Cell::new(None),
        remote: Cell::new(None),
        started: Cell::new(false),
        closed: Cell::new(false),
        detached: Cell::new(false),
        pending: RefCell::new(VecDeque::new()),
    });
    id
}

fn new_port(cx: &mut Cx<'_>) -> ObjectId {
    let id = blank_port(cx);
    // A port stays reachable while its channel may deliver to it: the
    // other end holds it. Both are pinned until closed.
    cx.pin(id);
    id
}

fn with_port<R>(
    cx: &Cx<'_>,
    port: ObjectId,
    f: impl FnOnce(&MessagePortObject) -> R,
) -> Fallible<R> {
    cx.page.with::<MessagePortObject, _>(port, |p| f(p))
}

pub fn transferable(page: &PageState, id: ObjectId) -> bool {
    page.try_with::<MessagePortObject, _>(id, |p| !p.detached.get() && p.remote.get().is_none())
        .unwrap_or(false)
}

/// Prepare an unentangled destination. It is not pinned until the
/// serializer has validated the complete transfer list and graph.
pub fn prepare_transfer(cx: &mut Cx<'_>) -> ObjectId {
    blank_port(cx)
}

pub fn commit_transfer(cx: &mut Cx<'_>, from: ObjectId, to: ObjectId) -> Fallible<()> {
    if !transferable(cx.page, from) || from == to {
        return Err(catpaw_js::Exception::data_clone(
            "Port is no longer transferable",
        ));
    }
    let (other, pending, closed) = with_port(cx, from, |p| {
        p.detached.set(true);
        (
            p.other.take(),
            std::mem::take(&mut *p.pending.borrow_mut()),
            p.closed.replace(true),
        )
    })?;
    with_port(cx, to, |p| {
        p.other.set(other);
        p.closed.set(closed);
        *p.pending.borrow_mut() = pending;
    })?;
    if let Some(other) = other {
        with_port(cx, other, |peer| peer.other.set(Some(to)))?;
    }
    if !closed {
        cx.pin(to);
        cx.unpin(from);
    }
    Ok(())
}

pub(crate) fn new_remote_port(
    cx: &mut Cx<'_>,
    worker: Option<crate::workers::WorkerId>,
    channel: u32,
) -> ObjectId {
    let port = new_port(cx);
    let _ = with_port(cx, port, |p| p.remote.set(Some((worker, channel))));
    port
}

pub(crate) fn deliver(page: &PageState, port: ObjectId, data: Value) {
    queue_message(page, port, MessageData::Value(data));
}

fn queue_message(page: &PageState, port: ObjectId, data: MessageData) {
    let started = page.try_with::<MessagePortObject, _>(port, |p| {
        if p.closed.get() {
            return false;
        }
        p.pending.borrow_mut().push_back(data);
        p.started.get()
    });
    if started == Some(true) {
        schedule(page, port);
    }
}

// Keep a queued message with its port until its dispatch turn. A transfer
// before that turn must move even messages for which a task was scheduled.
fn schedule(page: &PageState, port: ObjectId) {
    event_loop::queue_task(page, "port message", move |cx| {
        let next = cx
            .page
            .try_with::<MessagePortObject, _>(port, |p| {
                if p.closed.get() || !p.started.get() {
                    return None;
                }
                p.pending.borrow_mut().pop_front()
            })
            .flatten();
        if let Some(data) = next {
            frames::dispatch_message(cx, EventTargetRef::Object(port), data, String::new(), None);
        }
    });
}

pub(crate) fn start_port(page: &PageState, port: ObjectId) {
    let count = page
        .try_with::<MessagePortObject, _>(port, |p| {
            if p.started.replace(true) || p.closed.get() {
                0
            } else {
                p.pending.borrow().len()
            }
        })
        .unwrap_or(0);
    for _ in 0..count {
        schedule(page, port);
    }
}

/// Setting a `message` handler on a port starts it (HTML: the port
/// message queue is enabled by `onmessage`).
pub(crate) fn handler_set(page: &PageState, target: EventTargetRef, name: &str) {
    if name == "message"
        && let EventTargetRef::Object(id) = target
        && page.try_with::<MessagePortObject, _>(id, |_| ()).is_some()
    {
        start_port(page, id);
    }
}

pub(crate) fn close_port(cx: &mut Cx<'_>, port: ObjectId) {
    if with_port(cx, port, |p| p.closed.get()).unwrap_or(true) {
        return;
    }
    if let Ok(Some((worker, channel))) = with_port(cx, port, |p| p.remote.take()) {
        crate::workers::send_port(cx.page, worker, channel, None);
    }
    let other = with_port(cx, port, |p| {
        p.closed.set(true);
        p.other.take()
    })
    .unwrap_or(None);
    cx.unpin(port);
    if let Some(other) = other {
        let _ = with_port(cx, other, |p| {
            p.other.set(None);
        });
    }
}

impl web::MessageChannelImpl for Web {
    fn constructor(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        let port1 = new_port(cx);
        let port2 = new_port(cx);
        with_port(cx, port1, |p| p.other.set(Some(port2)))?;
        with_port(cx, port2, |p| p.other.set(Some(port1)))?;
        Ok(cx.page.alloc(MessageChannelObject { port1, port2 }))
    }

    fn port1(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        cx.page.with::<MessageChannelObject, _>(this, |c| c.port1)
    }

    fn port2(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<ObjectId> {
        cx.page.with::<MessageChannelObject, _>(this, |c| c.port2)
    }
}

impl web::MessagePortImpl for Web {
    fn post_message(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        transfer: Vec<Value>,
    ) -> Fallible<()> {
        if let Some((worker, channel)) = with_port(cx, this, |p| p.remote.get())? {
            let data = frames::portable(cx, &message, transfer)?;
            crate::workers::send_port(cx.page, worker, channel, Some(data));
            return Ok(());
        }
        let other = with_port(cx, this, |p| {
            (!p.closed.get()).then(|| p.other.get()).flatten()
        })?;
        if transfer
            .iter()
            .any(|v| matches!(v,Value::Object(port) if *port==this))
        {
            return Err(catpaw_js::Exception::data_clone(
                "Cannot transfer the sending port",
            ));
        }
        let doomed = other.is_some_and(|target| {
            transfer
                .iter()
                .any(|v| matches!(v,Value::Object(port) if *port==target))
        });
        let (value, ports) = cx.script.clone_with_transfer(&message, transfer)?;
        if doomed || other.is_none() {
            for port in ports {
                close_port(cx, port);
            }
        } else if let Some(target) = other {
            queue_message(cx.page, target, MessageData::Local(value, ports));
        }
        Ok(())
    }

    fn post_message_overload2(
        cx: &mut Cx<'_>,
        this: ObjectId,
        message: Value,
        options: web::StructuredSerializeOptions,
    ) -> Fallible<()> {
        Self::post_message(cx, this, message, options.transfer)
    }

    fn start(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_port(cx, this, |_| ())?;
        start_port(cx.page, this);
        Ok(())
    }

    fn close(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        with_port(cx, this, |_| ())?;
        close_port(cx, this);
        Ok(())
    }
}

impl web::BroadcastChannelImpl for Web {
    fn constructor(cx: &mut Cx<'_>, name: String) -> Fallible<ObjectId> {
        let id = cx.page.alloc(BroadcastChannelObject {
            name,
            closed: Cell::new(false),
        });
        cx.pin(id);
        cx.page.channels.broadcast.borrow_mut().push(id);
        Ok(id)
    }

    fn name(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<String> {
        cx.page
            .with::<BroadcastChannelObject, _>(this, |c| c.name.clone())
    }

    fn post_message(cx: &mut Cx<'_>, this: ObjectId, message: Value) -> Fallible<()> {
        let (name, closed) = cx
            .page
            .with::<BroadcastChannelObject, _>(this, |c| (c.name.clone(), c.closed.get()))?;
        if closed {
            return Err(catpaw_js::Exception::dom(
                "InvalidStateError",
                "the BroadcastChannel is closed",
            ));
        }
        let data = cx.script.structured_clone(&message)?;
        let targets: Vec<ObjectId> = cx
            .page
            .channels
            .broadcast
            .borrow()
            .iter()
            .copied()
            .filter(|&c| {
                c != this
                    && cx
                        .page
                        .try_with::<BroadcastChannelObject, _>(c, |o| {
                            o.name == name && !o.closed.get()
                        })
                        .unwrap_or(false)
            })
            .collect();
        for target in targets {
            let data = data.clone();
            event_loop::queue_task(cx.page, "broadcast message", move |cx| {
                // Not inside the call: listeners may change the URL
                // (pushState), which must not find it borrowed.
                let origin = frames::origin_of(&cx.page.url.borrow());
                frames::dispatch_message(
                    cx,
                    EventTargetRef::Object(target),
                    MessageData::Value(data),
                    origin,
                    None,
                );
            });
        }
        Ok(())
    }

    fn close(cx: &mut Cx<'_>, this: ObjectId) -> Fallible<()> {
        let was_open = cx
            .page
            .with::<BroadcastChannelObject, _>(this, |c| !c.closed.replace(true))?;
        if was_open {
            cx.page
                .channels
                .broadcast
                .borrow_mut()
                .retain(|&c| c != this);
            cx.unpin(this);
        }
        Ok(())
    }
}
