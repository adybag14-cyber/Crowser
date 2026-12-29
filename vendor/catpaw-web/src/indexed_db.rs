//! Context-local IndexedDB catalog. Committed images contain serialized
//! structured clones only. Readers and writers start from a snapshot and
//! writers serialize publication. Readers can run alongside other readers
//! or a writer that is changing a disjoint set of object stores.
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

/// Record values are immutable structured-clone packets. Most transactions
/// touch just a few of them. Publishing a new index only clones Rc handles
/// to unchanged records. Key ordering is maintained by the transaction.
#[derive(Debug)]
pub struct Record {
    pub token: String,
    pub packet: MessagePacket,
}

#[derive(Debug)]
pub struct Image {
    pub schema: MessagePacket,
    pub records: Vec<Rc<Record>>,
}

impl Image {
    fn bytes(&self) -> usize {
        self.records
            .iter()
            .fold(bytes(&self.schema), |size, record| {
                size.saturating_add(record.token.len())
                    .saturating_add(bytes(&record.packet))
            })
    }
}

#[derive(Debug, Default)]
struct Database {
    version: u64,
    data: Option<Rc<Image>>,
    connections: Vec<Client>,
    current: Option<Lease>,
    transactions: VecDeque<Transaction>,
}

#[derive(Debug)]
struct Transaction {
    lease: Lease,
    stores: Vec<String>,
    started: bool,
}

impl Transaction {
    fn blocked_by(&self, other: &Self) -> bool {
        match (self.lease.operation, other.lease.operation) {
            (Operation::Read, Operation::Read) => false,
            // Writers publish a complete, immutable snapshot. Two writers
            // must never race to replace it, even on disjoint scopes.
            (Operation::Write, Operation::Write) => true,
            _ => self.stores.iter().any(|s| other.stores.contains(s)),
        }
    }
}

#[derive(Debug)]
struct Client {
    id: u64,
    document: Weak<PageState>,
    change: Callback,
}

#[derive(Debug)]
struct Lease {
    snapshot: Option<Rc<Image>>,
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
        data: Option<Rc<Image>>,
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
    if page.workers.is_closed() {
        return None;
    }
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
            .map(|(name, db)| name.len() + db.data.as_ref().map_or(0, |image| image.bytes()))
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

/// Record ordering synchronously, before either the transaction's first
/// request or an explicit commit queues an asynchronous execution step.
pub fn reserve(
    page: &Rc<PageState>,
    name: &str,
    connection: u64,
    write: bool,
    scope: Vec<String>,
) -> Fallible<u64> {
    check(page)?;
    let mut state = page.indexed.0.borrow_mut();
    let ticket = state.ticket()?;
    let invalid = || Exception::dom("InvalidStateError", "The connection is closed");
    let db = state.databases.get_mut(name).ok_or_else(invalid)?;
    let owner = Rc::downgrade(page);
    if scope.is_empty()
        || db.version == 0
        || !db
            .connections
            .iter()
            .any(|c| c.id == connection && c.document.ptr_eq(&owner))
    {
        return Err(invalid());
    }
    db.transactions.push_back(Transaction {
        lease: Lease {
            snapshot: None,
            owner,
            ticket,
            version: db.version,
            operation: if write {
                Operation::Write
            } else {
                Operation::Read
            },
        },
        stores: scope,
        started: false,
    });
    Ok(ticket)
}

fn start_transaction(
    db: &mut Database,
    page: &Rc<PageState>,
    ticket: u64,
    op: Operation,
) -> Fallible<Acquired> {
    let invalid = || Exception::dom("InvalidStateError", "The transaction is no longer pending");
    let index = db
        .transactions
        .iter()
        .position(|t| {
            t.lease.ticket == ticket
                && t.lease.owner.ptr_eq(&Rc::downgrade(page))
                && t.lease.operation == op
                && !t.started
        })
        .ok_or_else(invalid)?;
    let txn = &db.transactions[index];
    if db
        .transactions
        .iter()
        .take(index)
        .any(|other| txn.blocked_by(other))
    {
        return Ok(Acquired::Busy);
    }
    db.transactions[index].started = true;
    db.transactions[index].lease.snapshot = db.data.clone();
    Ok(Acquired::Ready {
        ticket,
        version: db.version,
        old_version: db.version,
        data: db.data.clone(),
    })
}

/// Acquire an image. New versions and deletion first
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
    if matches!(op, Operation::Read | Operation::Write) {
        let db = state
            .databases
            .get_mut(name)
            .ok_or_else(|| Exception::dom("InvalidStateError", "Missing database"))?;
        db.transactions
            .retain(|txn| active(&txn.lease.owner).is_some());
        return start_transaction(db, page, connection, op);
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
        Operation::Read | Operation::Write => unreachable!("transaction branch above"),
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
        snapshot: db.data.clone(),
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

/// A record number is meaningful only in the transaction's own snapshot.
/// Never follow it through a more recent write to another object store.
pub fn snapshot(page: &Rc<PageState>, name: &str, ticket: u64) -> Fallible<Option<Rc<Image>>> {
    check(page)?;
    let state = page.indexed.0.borrow();
    let invalid = || {
        Exception::dom(
            "InvalidStateError",
            "The transaction has no active snapshot",
        )
    };
    let db = state.databases.get(name).ok_or_else(invalid)?;
    let lease = db
        .current
        .iter()
        .chain(
            db.transactions
                .iter()
                .filter(|t| t.started)
                .map(|t| &t.lease),
        )
        .find(|entry| entry.ticket == ticket && entry.owner.ptr_eq(&Rc::downgrade(page)))
        .ok_or_else(invalid)?;
    Ok(lease.snapshot.clone())
}

/// Publish all store changes and schema/version changes together. Validation
/// and quota checks precede replacement so an aborted write cannot leak.
pub fn finish(
    page: &Rc<PageState>,
    name: &str,
    ticket: u64,
    commit: bool,
    image: Option<Image>,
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
    let owns = |lease: &Lease| lease.ticket == ticket && lease.owner.ptr_eq(&Rc::downgrade(page));
    let lease = if db.current.as_ref().is_some_and(owns) {
        db.current.take().expect("checked owner")
    } else {
        let index = db
            .transactions
            .iter()
            .position(|t| owns(&t.lease) && (t.started || !commit))
            .ok_or_else(invalid)?;
        db.transactions.remove(index).expect("checked ticket").lease
    };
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
            .saturating_add(image.bytes())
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
