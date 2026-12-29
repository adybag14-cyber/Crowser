//! Context-local IndexedDB catalog. Committed images contain serialized
//! structured clones only. Readers and writers start from a snapshot and
//! a single transaction owns each database until commit or abort.
//! No JavaScript value or caller-supplied URL selects the storage partition.

use crate::{event_loop, page::PageState};
use catpaw_js::{Callback, Exception, Fallible, MessagePacket, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

const QUOTA: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct Catalog(RefCell<State>);

#[derive(Debug, Default)]
struct State {
    databases: BTreeMap<String, Database>,
    opening: BTreeMap<String, VecDeque<(u64, Weak<PageState>)>>,
    next: u64,
}

#[derive(Debug, Default)]
struct Database {
    version: u64,
    data: Option<Rc<MessagePacket>>,
    connections: Vec<Client>,
    current: Option<Lease>,
}

#[derive(Debug)]
struct Client {
    id: u64,
    document: Weak<PageState>,
    change: Callback,
}

#[derive(Debug)]
struct Lease {
    owner: Weak<PageState>,
    ticket: u64,
    version: u64,
    operation: Operation,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Operation {
    Open,
    Delete,
    Read,
    Write,
}

/// An image stays immutable until a transaction publishes its replacement.
pub enum Acquired {
    Busy,
    Blocked(u64),
    Ready {
        ticket: u64,
        version: u64,
        old_version: u64,
        data: Option<Rc<MessagePacket>>,
    },
}

pub fn check(page: &PageState) -> Fallible<()> {
    if page.storage_denied
        || page.config.sandbox_origin
        || (page.storage_origin.is_none() && page.workers.role().is_some())
    {
        return Err(Exception::dom(
            "SecurityError",
            "IndexedDB is unavailable in this document",
        ));
    }
    Ok(())
}

fn active(owner: &Weak<PageState>) -> Option<Rc<PageState>> {
    let page = owner.upgrade()?;
    if let Some(frame) = page.frames.id() {
        let current = page.frames.tree().borrow().active_document(frame)?;
        if !Rc::ptr_eq(&current, &page) {
            return None;
        }
    }
    Some(page)
}

pub fn names(page: &PageState) -> Fallible<Vec<(String, u64)>> {
    check(page)?;
    let catalog = page.indexed.0.borrow();
    Ok(catalog
        .databases
        .iter()
        .filter(|(_, db)| db.version != 0)
        .map(|(k, v)| (k.clone(), v.version))
        .collect())
}

fn bytes(data: &MessagePacket) -> usize {
    data.attachments.iter().fold(data.text.len(), |size, blob| {
        size.saturating_add(blob.len())
    })
}

impl State {
    fn ticket(&mut self) -> Fallible<u64> {
        self.next = self
            .next
            .checked_add(1)
            .filter(|v| *v < 1 << 53)
            .ok_or_else(|| Exception::dom("UnknownError", "Transaction ID exhausted"))?;
        Ok(self.next)
    }
    fn used(&self, except: Option<&str>) -> usize {
        self.databases
            .iter()
            .filter(|(name, _)| Some(name.as_str()) != except)
            .map(|(name, db)| name.len() + db.data.as_ref().map_or(0, |d| bytes(d)))
            .sum()
    }
}

impl Catalog {
    pub(crate) fn usage(&self) -> (usize, usize) {
        (self.0.borrow().used(None), QUOTA)
    }
}

/// Connection requests retain their position across asynchronous version
/// notifications, including an upgrade that is later rolled back. Queues are
/// separate from committed data so deleting a database cannot lose a waiter.
pub fn enqueue_open(page: &Rc<PageState>, name: &str) -> Fallible<u64> {
    check(page)?;
    let mut state = page.indexed.0.borrow_mut();
    let id = state.ticket()?;
    state
        .opening
        .entry(name.to_owned())
        .or_default()
        .push_back((id, Rc::downgrade(page)));
    Ok(id)
}

pub fn retire_open(page: &Rc<PageState>, name: &str, id: u64) {
    let mut state = page.indexed.0.borrow_mut();
    if let Some(queue) = state.opening.get_mut(name) {
        if queue
            .front()
            .is_some_and(|(ticket, owner)| *ticket == id && owner.ptr_eq(&Rc::downgrade(page)))
        {
            queue.pop_front();
        }
        if queue.is_empty() {
            state.opening.remove(name);
        }
    }
}

/// Acquire the serial transaction lock. New versions and deletion first
/// notify each open connection in its own realm, outside any catalog borrow.
pub fn acquire(
    page: &Rc<PageState>,
    name: &str,
    op: Operation,
    version: u64,
    connection: u64,
    notify: bool,
) -> Fallible<Acquired> {
    check(page)?;
    let mut state = page.indexed.0.borrow_mut();
    if matches!(op, Operation::Open | Operation::Delete) {
        let queue = state
            .opening
            .get_mut(name)
            .ok_or_else(|| Exception::dom("InvalidStateError", "Missing request"))?;
        while queue
            .front()
            .is_some_and(|(_, owner)| active(owner).is_none())
        {
            queue.pop_front();
        }
        if !queue.front().is_some_and(|(ticket, owner)| {
            *ticket == connection && owner.ptr_eq(&Rc::downgrade(page))
        }) {
            return Ok(Acquired::Busy);
        }
    }
    let ticket = state.ticket()?;
    let db = state.databases.entry(name.to_owned()).or_default();
    if db
        .current
        .as_ref()
        .is_some_and(|lease| active(&lease.owner).is_some())
    {
        return Ok(Acquired::Busy);
    }
    db.current = None;
    db.connections.retain(|c| active(&c.document).is_some());
    let old = db.version;
    let next = match op {
        Operation::Delete => 0,
        Operation::Open if version == 0 => old.max(1),
        Operation::Open if version < old => {
            return Err(Exception::dom(
                "VersionError",
                "Requested version is older than the database",
            ));
        }
        Operation::Open => version,
        Operation::Read | Operation::Write => {
            if old == 0
                || !db
                    .connections
                    .iter()
                    .any(|c| c.id == connection && c.document.ptr_eq(&Rc::downgrade(page)))
            {
                return Err(Exception::dom(
                    "InvalidStateError",
                    "The connection is closed",
                ));
            }
            old
        }
    };
    if old != next && !db.connections.is_empty() {
        let pending = if notify {
            db.connections
                .iter()
                .map(|c| (c.document.clone(), c.id, c.change.clone()))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        drop(state);
        for (owner, id, callback) in pending {
            let Some(target) = active(&owner) else {
                continue;
            };
            let database = name.to_owned();
            event_loop::queue_task(&target, "database version change", move |cx| {
                let still_open = cx
                    .page
                    .indexed
                    .0
                    .borrow()
                    .databases
                    .get(&database)
                    .is_some_and(|db| db.connections.iter().any(|client| client.id == id));
                if still_open && active(&owner).is_some() {
                    let value = if next == 0 {
                        Value::Null
                    } else {
                        Value::Number(next as f64)
                    };
                    if let Err(e) = cx.script.call(
                        &callback,
                        &Value::Undefined,
                        &[Value::Number(old as f64), value],
                    ) {
                        cx.report_exception(&e);
                    }
                }
            });
        }
        return Ok(Acquired::Blocked(old));
    }
    db.current = Some(Lease {
        owner: Rc::downgrade(page),
        ticket,
        version: next,
        operation: op,
    });
    Ok(Acquired::Ready {
        ticket,
        version: next,
        old_version: old,
        data: db.data.clone(),
    })
}

/// Publish all store changes and schema/version changes together. Validation
/// and quota checks precede replacement so an aborted write cannot leak.
pub fn finish(
    page: &Rc<PageState>,
    name: &str,
    ticket: u64,
    commit: bool,
    image: Option<MessagePacket>,
    client: Option<Callback>,
) -> Fallible<()> {
    check(page)?;
    let mut state = page.indexed.0.borrow_mut();
    let invalid = || {
        Exception::dom(
            "InvalidStateError",
            "The transaction does not own this database",
        )
    };
    let db = state.databases.get_mut(name).ok_or_else(invalid)?;
    if !db
        .current
        .as_ref()
        .is_some_and(|lease| lease.ticket == ticket && lease.owner.ptr_eq(&Rc::downgrade(page)))
    {
        return Err(invalid());
    }
    let lease = db.current.take().expect("checked owner");
    if !commit {
        if db.version == 0 {
            state.databases.remove(name);
        }
        return Ok(());
    }
    if lease.operation == Operation::Delete {
        state.databases.remove(name);
        return Ok(());
    }
    let opening = lease.operation == Operation::Open;
    let writes = lease.operation == Operation::Write || (opening && lease.version != db.version);
    if opening != client.is_some() || writes != image.is_some() {
        return Err(invalid());
    }
    if let Some(image) = image {
        if state
            .used(Some(name))
            .saturating_add(name.len())
            .saturating_add(bytes(&image))
            > QUOTA
        {
            if state.databases[name].version == 0 {
                state.databases.remove(name);
            }
            return Err(Exception::dom(
                "QuotaExceededError",
                "IndexedDB storage quota exceeded",
            ));
        }
        let db = state.databases.get_mut(name).expect("active database");
        db.data = Some(Rc::new(image));
        db.version = lease.version;
    }
    if let Some(change) = client {
        let db = state.databases.get_mut(name).expect("active database");
        db.connections.push(Client {
            id: ticket,
            document: Rc::downgrade(page),
            change,
        });
    }
    Ok(())
}

pub fn close(page: &Rc<PageState>, name: &str, id: u64) {
    if let Some(db) = page.indexed.0.borrow_mut().databases.get_mut(name) {
        db.connections
            .retain(|entry| entry.id != id || !entry.document.ptr_eq(&Rc::downgrade(page)));
    }
}
