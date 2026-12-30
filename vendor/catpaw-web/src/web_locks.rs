//! Shared lock queues belong to the same per-partition storage area as
//! documents and their workers. Native queues never exchange JS values.
use crate::{event_loop, page::PageState};
use catpaw_js::{Callback, Exception, Fallible, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    rc::{Rc, Weak},
};

#[derive(Debug, Default)]
pub(crate) struct Registry {
    next: u64,
    queues: BTreeMap<String, Queue>,
}

#[derive(Debug, Default)]
struct Queue {
    held: Vec<Request>,
    pending: VecDeque<Request>,
}

#[derive(Debug)]
struct Request {
    owner: Weak<PageState>,
    id: u64,
    shared: bool,
    callback: Callback,
}

fn check(page: &PageState) -> Fallible<()> {
    if !page.storage_api_available() || page.storage_denied || page.config.sandbox_origin {
        return Err(Exception::security(
            "Web Locks are unavailable in this document",
        ));
    }
    Ok(())
}

impl Request {
    fn active(&self) -> bool {
        let Some(page) = self.owner.upgrade() else {
            return false;
        };
        if page.workers.is_closed() || page.frames.unloading() {
            return false;
        }
        let Some(id) = page.frames.id() else {
            return true;
        };
        let tree = page.frames.tree();
        let Ok(tree) = tree.try_borrow() else {
            return true;
        };
        tree.active_document(id)
            .is_some_and(|current| Rc::ptr_eq(&page, &current))
    }

    fn notify(&self, name: &str, state: &'static str) {
        let Some(page) = self.owner.upgrade() else {
            return;
        };
        let callback = self.callback.clone();
        let id = self.id;
        let name = name.to_owned();
        event_loop::queue_task(&page, "web lock", move |cx| {
            // Cancellation or a steal can invalidate a grant before its
            // callback has a chance to run.
            if state == "granted"
                && !cx.page.storage[0]
                    .locks
                    .borrow()
                    .queues
                    .get(&name)
                    .is_some_and(|queue| queue.held.iter().any(|request| request.id == id))
            {
                return;
            }
            if let Err(e) =
                cx.script
                    .call(&callback, &Value::Undefined, &[Value::String(state.into())])
            {
                cx.report_exception(&e);
            }
        });
    }
}

impl Queue {
    fn available(&self, shared: bool) -> bool {
        self.held.is_empty() || (shared && self.held.iter().all(|r| r.shared))
    }
    fn drive(&mut self, name: &str) {
        self.held.retain(Request::active);
        self.pending.retain(Request::active);
        while let Some(item) = self.pending.front() {
            // Readers may share the resource, but cannot jump a waiting writer.
            if !self.available(item.shared) {
                break;
            }
            let item = self.pending.pop_front().expect("nonempty queue");
            item.notify(name, "granted");
            self.held.push(item);
        }
    }
}

/// Request a lock for the calling page. Notifications are delivered on the
/// owning document's task queue after all native borrows have ended.
pub fn request(
    page: &Rc<PageState>,
    name: String,
    shared: bool,
    available_only: bool,
    steal: bool,
    callback: Callback,
) -> Fallible<u64> {
    check(page)?;
    let mut locks = page.storage[0].locks.borrow_mut();
    locks.next = locks
        .next
        .checked_add(1)
        .filter(|n| *n < 1 << 53)
        .ok_or_else(|| Exception::type_error("Web Locks request limit exceeded"))?;
    let id = locks.next;
    let item = Request {
        owner: Rc::downgrade(page),
        id,
        shared,
        callback,
    };
    let queue = locks.queues.entry(name.clone()).or_default();
    queue.drive(&name);
    if available_only && (!queue.pending.is_empty() || !queue.available(shared)) {
        item.notify(&name, "unavailable");
        return Ok(id);
    }
    if steal {
        for old in queue.held.drain(..) {
            old.notify(&name, "stolen");
        }
        queue.pending.push_front(item);
    } else {
        queue.pending.push_back(item);
    }
    queue.drive(&name);
    Ok(id)
}

/// Release an owned grant or cancel an owned pending request. Stale tickets
/// cannot release a later grant on the same resource.
pub fn release(page: &Rc<PageState>, name: &str, id: u64) {
    let mut registry = page.storage[0].locks.borrow_mut();
    let Some(queue) = registry.queues.get_mut(name) else {
        return;
    };
    let owner = Rc::downgrade(page);
    let keep = |item: &Request| item.id != id || !Weak::ptr_eq(&item.owner, &owner);
    queue.pending.retain(keep);
    queue.held.retain(keep);
    queue.drive(name);
    if queue.pending.is_empty() && queue.held.is_empty() {
        registry.queues.remove(name);
    }
}

pub fn refresh(page: &PageState, name: &str) {
    let mut registry = page.storage[0].locks.borrow_mut();
    if let Some(queue) = registry.queues.get_mut(name) {
        queue.drive(name)
    }
}

pub struct Info {
    pub name: String,
    pub held: bool,
    pub shared: bool,
    pub client: String,
}

pub fn query(page: &PageState) -> Fallible<Vec<Info>> {
    check(page)?;
    let mut result = Vec::new();
    page.storage[0]
        .locks
        .borrow_mut()
        .queues
        .retain(|name, queue| {
            queue.drive(name);
            for (held, item) in queue
                .held
                .iter()
                .map(|item| (true, item))
                .chain(queue.pending.iter().map(|item| (false, item)))
            {
                if let Some(client) = item.owner.upgrade() {
                    result.push(Info {
                        name: name.clone(),
                        held,
                        shared: item.shared,
                        client: client.epoch.to_string(),
                    });
                }
            }
            !queue.held.is_empty() || !queue.pending.is_empty()
        });
    Ok(result)
}
