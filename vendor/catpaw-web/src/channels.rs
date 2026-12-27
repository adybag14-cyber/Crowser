//! Message ports move between frames and workers on the same browser thread.
//! Each transferable endpoint carries its message queue. Neither its peer
//! nor the page owning its current wrapper is kept alive by that route.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use catpaw_js::{EventTargetRef, Exception, Fallible, ObjectId, Value};

use crate::frames::{self, MessageData};
use crate::generated::{self as web};
use crate::page::{Cx, PageState};
use crate::{Web, event_loop, platform_object};

#[derive(Default)]
struct Endpoint {
    other: RefCell<Weak<Endpoint>>,
    owner: RefCell<Option<(Weak<PageState>, ObjectId)>>,
    started: Cell<bool>,
    closed: Cell<bool>,
    pending: RefCell<VecDeque<MessageData>>,
}

/// In transit the port has no wrapper and no active task destination.
#[derive(Clone)]
pub struct TransferredPort(Rc<Endpoint>);

impl std::fmt::Debug for TransferredPort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransferredPort")
    }
}

pub struct MessagePortObject {
    endpoint: RefCell<Option<Rc<Endpoint>>>,
    remote: Cell<Option<(Option<crate::workers::WorkerId>, u32)>>,
}
platform_object!(MessagePortObject, MessagePort);

pub struct MessageChannelObject {
    port1: ObjectId,
    port2: ObjectId,
}
platform_object!(MessageChannelObject, MessageChannel);

/// Broadcast to open peers with the same name and storage partition.
pub struct BroadcastChannelObject {
    name: String,
    closed: Cell<bool>,
}
platform_object!(BroadcastChannelObject, BroadcastChannel);

/// One route per origin and top-level storage partition. Weak entries
/// neither retain departed documents nor cross browser sessions.
#[derive(Default, Debug)]
pub(crate) struct BroadcastGroup(RefCell<Vec<Weak<PageState>>>);

/// The open broadcast channels of the page.
#[derive(Default)]
pub struct Channels {
    pub(crate) group: Rc<BroadcastGroup>,
    pub(crate) origin: Option<String>,
    broadcast: RefCell<Vec<ObjectId>>,
    owner: RefCell<Weak<PageState>>,
}

pub fn attach(page: &Rc<PageState>) {
    *page.channels.owner.borrow_mut() = Rc::downgrade(page);
    let mut pages = page.channels.group.0.borrow_mut();
    pages.retain(|p| p.strong_count() > 0);
    pages.push(Rc::downgrade(page));
}

pub fn inherit_worker(worker: &mut PageState, owner: &PageState) {
    let origin = owner.channels.origin.as_ref();
    let url = worker.url.borrow();
    if url.scheme() == "blob" || origin.is_some_and(|v| *v == frames::origin_of(&url)) {
        worker.channels.group = owner.channels.group.clone();
        worker.channels.origin = origin.cloned();
    }
}

fn blank_port(cx: &mut Cx<'_>) -> ObjectId {
    cx.page.alloc(MessagePortObject {
        endpoint: RefCell::new(None),
        remote: Cell::new(None),
    })
}

fn adopt(cx: &mut Cx<'_>, id: ObjectId, endpoint: Rc<Endpoint>) {
    *endpoint.owner.borrow_mut() = Some((cx.page.channels.owner.borrow().clone(), id));
    if !endpoint.closed.get() {
        cx.pin(id);
    }
    let _ = with_port(cx, id, |p| *p.endpoint.borrow_mut() = Some(endpoint));
}

fn new_port(cx: &mut Cx<'_>) -> ObjectId {
    let id = blank_port(cx);
    adopt(cx, id, Rc::default());
    id
}

fn endpoint(page: &PageState, id: ObjectId) -> Option<Rc<Endpoint>> {
    page.try_with::<MessagePortObject, _>(id, |p| p.endpoint.borrow().clone())
        .flatten()
}

fn with_port<R>(
    cx: &Cx<'_>,
    port: ObjectId,
    f: impl FnOnce(&MessagePortObject) -> R,
) -> Fallible<R> {
    cx.page.with::<MessagePortObject, _>(port, |p| f(p))
}

pub fn transferable(page: &PageState, id: ObjectId) -> bool {
    page.try_with::<MessagePortObject, _>(id, |p| {
        p.endpoint.borrow().is_some() && p.remote.get().is_none()
    })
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
    let port = release(cx, from)?;
    adopt(cx, to, port.0);
    Ok(())
}

pub(crate) fn release(cx: &mut Cx<'_>, from: ObjectId) -> Fallible<TransferredPort> {
    let port = with_port(cx, from, |p| p.endpoint.borrow_mut().take())?
        .ok_or_else(|| Exception::data_clone("Port was already transferred"))?;
    port.owner.borrow_mut().take();
    port.started.set(false);
    if !port.closed.get() {
        cx.unpin(from);
    }
    Ok(TransferredPort(port))
}

pub(crate) fn receive(cx: &mut Cx<'_>, port: TransferredPort) -> ObjectId {
    let id = blank_port(cx);
    adopt(cx, id, port.0);
    id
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

pub(crate) fn deliver(page: &PageState, port: ObjectId, data: MessageData) {
    if let Some(destination) = endpoint(page, port) {
        enqueue(&destination, data);
    }
}

// If the destination is part of its own delivery, the only way to start
// that queue would be to read from it first. Drop the unreachable message
// instead of retaining a cycle, including through nested port transfers.
fn contains_port(data: &MessageData, target: &Rc<Endpoint>) -> bool {
    let mut visit = Vec::new();
    let children = |data: &MessageData, visit: &mut Vec<Rc<Endpoint>>| {
        if let MessageData::Packet(_, ports, _) = data {
            visit.extend(ports.iter().map(|port| port.0.clone()));
        }
    };
    children(data, &mut visit);
    while let Some(port) = visit.pop() {
        if Rc::ptr_eq(&port, target) {
            return true;
        }
        for queued in port.pending.borrow().iter() {
            children(queued, &mut visit);
        }
    }
    false
}

fn enqueue(target: &Rc<Endpoint>, data: MessageData) {
    if target.closed.get() || contains_port(&data, target) {
        return;
    }
    target.pending.borrow_mut().push_back(data);
    if target.started.get()
        && let Some((page, id)) = &*target.owner.borrow()
        && let Some(page) = page.upgrade()
    {
        schedule(&page, *id);
    }
}

// The task holds only the destination wrapper's ID. A transfer cancels the
// old task without removing its message from the moving endpoint's queue.
fn schedule(page: &PageState, port: ObjectId) {
    event_loop::queue_task(page, "port message", move |cx| {
        let Some(port_state) = endpoint(cx.page, port) else {
            return;
        };
        if port_state.closed.get() || !port_state.started.get() {
            return;
        }
        let next = port_state.pending.borrow_mut().pop_front();
        if let Some(data) = next {
            frames::dispatch_message(cx, EventTargetRef::Object(port), data, String::new(), None);
        }
    });
}

pub(crate) fn start_port(page: &PageState, port: ObjectId) {
    let Some(state) = endpoint(page, port) else {
        return;
    };
    if !state.closed.get() && !state.started.replace(true) {
        for _ in 0..state.pending.borrow().len() {
            schedule(page, port);
        }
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
    let Some(state) = endpoint(cx.page, port) else {
        return;
    };
    if state.closed.replace(true) {
        return;
    }
    if let Ok(Some((worker, channel))) = with_port(cx, port, |p| p.remote.take()) {
        crate::workers::send_port(cx.page, worker, channel, None);
    }
    state.pending.borrow_mut().clear();
    state.owner.borrow_mut().take();
    if let Some(other) = state.other.take().upgrade() {
        other.other.take();
    }
    cx.unpin(port);
}

impl web::MessageChannelImpl for Web {
    fn constructor(cx: &mut Cx<'_>) -> Fallible<ObjectId> {
        let port1 = new_port(cx);
        let port2 = new_port(cx);
        let first = endpoint(cx.page, port1).expect("new port");
        let second = endpoint(cx.page, port2).expect("new port");
        *first.other.borrow_mut() = Rc::downgrade(&second);
        *second.other.borrow_mut() = Rc::downgrade(&first);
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
        if transfer
            .iter()
            .any(|v| matches!(v,Value::Object(port) if *port==this))
        {
            return Err(catpaw_js::Exception::data_clone(
                "Cannot transfer the sending port",
            ));
        }
        let data = frames::portable(cx, &message, transfer)?;
        if let Some((worker, channel)) = with_port(cx, this, |p| p.remote.get())? {
            crate::workers::send_port(cx.page, worker, channel, Some(data));
        } else if let Some(sender) = endpoint(cx.page, this)
            && let Some(target) = sender.other.borrow().upgrade()
        {
            enqueue(&target, data);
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
        let data = frames::portable(cx, &message, Vec::new())?;
        let origin = cx
            .page
            .channels
            .origin
            .clone()
            .unwrap_or_else(|| frames::origin_of(&cx.page.url.borrow()));
        let pages: Vec<_> = cx
            .page
            .channels
            .group
            .0
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for page in pages {
            if page.workers.is_closed() {
                continue;
            }
            for &target in page.channels.broadcast.borrow().iter() {
                if target == this && std::ptr::eq(cx.page, page.as_ref()) {
                    continue;
                }
                if !page
                    .try_with::<BroadcastChannelObject, _>(target, |o| {
                        o.name == name && !o.closed.get()
                    })
                    .unwrap_or(false)
                {
                    continue;
                }
                let data = data.clone();
                let origin = origin.clone();
                event_loop::queue_task(&page, "broadcast message", move |cx| {
                    if cx
                        .page
                        .try_with::<BroadcastChannelObject, _>(target, |o| !o.closed.get())
                        .unwrap_or(false)
                    {
                        frames::dispatch_message(
                            cx,
                            EventTargetRef::Object(target),
                            data,
                            origin,
                            None,
                        );
                    }
                });
            }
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
