//! Local and session storage shared by documents in a single frame tree.
//! Documents share native data only. Each owns its own JS wrappers,
//! dispatch queue and lifetime.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use catpaw_js::{EventTargetRef, Exception, Fallible};
use indexmap::IndexMap;

use crate::events::{self, Event, EventData};
use crate::frames::{FrameId, FrameTree, origin_of};
use crate::generated::{InterfaceId, WindowLocalStorageImpl, WindowSessionStorageImpl};
use crate::page::PageState;
use crate::{Web, event_loop};

const BUDGET: usize = 5 * 1024 * 1024;
impl PageState {
    /// Secure documents and their inherited blank, srcdoc and worker realms.
    pub fn storage_api_available(&self) -> bool {
        let url = self.url.borrow();
        let trustworthy = crate::window::is_secure(&url)
            || (matches!(url.scheme(), "blob" | "about")
                && self
                    .channels
                    .origin
                    .as_ref()
                    .and_then(|s| url::Url::parse(s).ok())
                    .is_some_and(|u| crate::window::is_secure(&u)));
        let Some(parent) = self.frames.parent() else {
            return trustworthy;
        };
        let parent = self.frames.tree().borrow().active_document(parent);
        parent.is_some_and(|doc| {
            doc.storage_api_available()
                && (trustworthy
                    || (url.scheme() == "about" && matches!(url.path(), "blank" | "srcdoc")))
        })
    }

    /// Estimate the storage shelf for the currently exposed local store.
    /// Session storage has a separate per-window budget.
    pub fn storage_estimate(&self) -> Option<(usize, usize)> {
        if self.storage_denied || self.storage_origin.is_none() {
            return None;
        }
        let (usage, quota) = self.indexed.usage();
        let budget = if usage == 0 { BUDGET } else { BUDGET + quota };
        Some((self.storage[0].bytes.get() + usage, budget))
    }

    pub fn inherit_worker_storage(&mut self, owner: &Self) {
        if self.channels.origin.is_some() && self.channels.origin == owner.storage_origin {
            self.storage_origin = owner.storage_origin.clone();
            self.storage_denied = owner.storage_denied;
            self.storage[0] = owner.storage[0].clone();
            self.indexed = owner.indexed.clone();
        }
    }
}

fn size(s: &str) -> usize {
    s.encode_utf16().count() * 2
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Area {
    pub(crate) locks: Rc<RefCell<crate::web_locks::Registry>>,
    pub(crate) values: RefCell<IndexMap<String, String>>,
    bytes: Cell<usize>,
}

impl Area {
    pub(crate) fn seed(&self, items: impl IntoIterator<Item = (String, String)>) {
        let mut map = self.values.borrow_mut();
        map.clear();
        map.extend(items);
        self.bytes
            .set(map.iter().map(|(k, v)| size(k) + size(v)).sum());
    }
}

#[derive(Debug, Default)]
pub(crate) struct Namespace {
    local: HashMap<String, Rc<Area>>,
    indexed: HashMap<(String, String), Rc<crate::indexed_db::Catalog>>,
    broadcast: HashMap<(String, String), Rc<crate::channels::BroadcastGroup>>,
    session: HashMap<(FrameId, String), Rc<Area>>,
    documents: HashMap<FrameId, Weak<PageState>>,
}

impl Namespace {
    pub(crate) fn forget(&mut self, frame: FrameId) {
        self.documents.remove(&frame);
        self.session.retain(|(top, _), _| *top != frame);
    }
}

impl FrameTree {
    pub(crate) fn active_document(&self, id: FrameId) -> Option<Rc<PageState>> {
        self.storage.documents.get(&id)?.upgrade()
    }

    /// Return a peer only for two active documents of the same tuple
    /// origin. Opaque and sandboxed frames have no shared principal.
    /// Replacing either document invalidates outstanding method handles.
    pub fn same_origin_realm<T: 'static>(
        &self,
        caller: &PageState,
        peer: FrameId,
    ) -> Option<(u64, Rc<RefCell<T>>)> {
        let id = caller.frames.id()?;
        if !self.contains(id) || !self.contains(peer) || peer == id || !self.same_group(id, peer) {
            return None;
        }
        if !std::ptr::eq(self.storage.documents.get(&id)?.as_ptr(), caller) {
            return None;
        }
        // Detachment is synchronous, but the embedder closes a frame
        // on the next turn. Reject it during that interval too.
        for mut child in [id, peer] {
            while let Some(parent) = self.parent_of(child) {
                let owner = self.storage.documents.get(&parent)?.upgrade()?;
                owner.frames.element_of(child)?;
                child = parent;
            }
        }
        let document = self.storage.documents.get(&peer)?.upgrade()?;
        let same_tuple = !caller.storage_denied
            && !document.storage_denied
            && caller.storage_origin.is_some()
            && document.storage_origin == caller.storage_origin;
        let same_initial =
            caller.inherited_blank.is_some() && document.inherited_blank == caller.inherited_blank;
        if !same_tuple && !same_initial {
            return None;
        }
        document.frames.script_realm()
    }

    fn top_level(&self, mut id: FrameId) -> FrameId {
        while let Some(parent) = self.parent_of(id) {
            id = parent;
        }
        id
    }

    /// Attach before parser scripts run. Blank and srcdoc children can
    /// inherit only the actual parent or opener's active storage origin.
    pub fn attach_storage(
        &mut self,
        mut page: PageState,
        id: FrameId,
        sandboxed: bool,
        seed: &HashMap<String, Vec<(String, String)>>,
    ) -> Rc<PageState> {
        let top = self.top_level(id);
        if top == id && self.storage.documents.contains_key(&id) {
            self.histories.remove(&top);
        }
        let url = page.url.borrow().clone();
        let owner = self.parent_of(id).or_else(|| self.opener_of(id));
        if url.scheme() == "about"
            && matches!(url.path(), "blank" | "srcdoc")
            && let Some(creator) = owner.and_then(|frame| self.active_document(frame))
        {
            page.dom.borrow_mut().document_data_mut().about_base = Some(creator.base_url());
        }
        let origin = if sandboxed {
            None
        } else if url.scheme() == "about"
            && matches!(url.path(), "blank" | "srcdoc")
            && owner.is_some()
        {
            owner
                .and_then(|f| self.storage.documents.get(&f))
                .and_then(Weak::upgrade)
                .and_then(|parent| parent.storage_origin.clone())
        } else {
            let value = origin_of(&url);
            (value != "null").then_some(value)
        };
        if let Some(key) = origin.as_ref() {
            let partition = if top == id {
                Some(key.clone())
            } else {
                self.active_document(top)
                    .and_then(|p| p.storage_origin.clone())
            };
            if let Some(partition) = partition {
                page.indexed = self
                    .storage
                    .indexed
                    .entry((partition.clone(), key.clone()))
                    .or_default()
                    .clone();
                page.channels.group = self
                    .storage
                    .broadcast
                    .entry((partition, key.clone()))
                    .or_default()
                    .clone();
                page.channels.origin = Some(key.clone());
            }
            if let Some(opener) = self.opener_of(id)
                && !self.storage.documents.contains_key(&id)
            {
                let source = self.top_level(opener);
                let copy: Vec<_> = self
                    .storage
                    .session
                    .iter()
                    .filter(|((f, _), _)| *f == source)
                    .map(|((_, k), a)| ((id, k.clone()), Rc::new((**a).clone())))
                    .collect();
                self.storage.session.extend(copy);
            }
            page.storage[0] = self
                .storage
                .local
                .entry(key.clone())
                .or_insert_with(|| {
                    let area = Area::default();
                    if let Some(items) = seed.get(key) {
                        area.seed(items.iter().cloned());
                    }
                    Rc::new(area)
                })
                .clone();
            page.storage[1] = self
                .storage
                .session
                .entry((top, key.clone()))
                .or_default()
                .clone();
        }
        // Standalone local HTML and file inputs have a private ephemeral
        // map. They never read or seed maps of other opaque documents.
        page.storage_denied = origin.is_none()
            && (sandboxed || owner.is_some() || !matches!(url.scheme(), "file" | "about"));
        if origin.is_none()
            && !sandboxed
            && !page.config.sandbox_origin
            && !page.config.sandbox_domain
            && !page.config.sandbox_scripts
            && url.scheme() == "about"
            && matches!(url.path(), "blank" | "srcdoc")
        {
            page.inherited_blank = if id == FrameId(0) && url.path() == "blank" {
                Some(page.epoch)
            } else {
                owner
                    .and_then(|f| self.active_document(f))
                    .and_then(|p| p.inherited_blank)
            };
        }
        page.storage_origin = origin;
        let page = Rc::new(page);
        self.storage.documents.insert(id, Rc::downgrade(&page));
        page
    }
}

fn broadcast(
    page: &PageState,
    index: usize,
    key: Option<String>,
    old: Option<String>,
    new: Option<String>,
) {
    if page.storage_origin.is_none() {
        return;
    }
    let frames = page.frames.tree();
    let tree = frames.borrow();
    let url = page.url.borrow().to_string();
    let sender = page.frames.id();
    for (id, peer) in &tree.storage.documents {
        if sender == Some(*id) {
            continue;
        }
        let Some(peer) = peer.upgrade() else { continue };
        if !Rc::ptr_eq(&page.storage[index], &peer.storage[index]) {
            continue;
        }
        let (key, old_value, new_value, url) = (key.clone(), old.clone(), new.clone(), url.clone());
        event_loop::queue_task(&peer, "storage notification", move |cx| {
            let area = match index {
                0 => Web::local_storage(cx),
                _ => Web::session_storage(cx),
            };
            let Ok(storage) = area else { return };
            cx.pin(storage);
            let mut event = Event::new("storage", false, false, cx.page.clock.peek());
            event.iface = InterfaceId::StorageEvent;
            event.trusted = true;
            event.data = EventData::Storage {
                key,
                old_value,
                new_value,
                url,
                storage_area: Some(storage),
            };
            let event = cx.page.alloc(event);
            cx.pin(event);
            events::dispatch(cx, EventTargetRef::Window, event);
            cx.unpin(event);
        });
    }
}

pub(crate) fn set(page: &PageState, index: usize, key: String, value: String) -> Fallible<()> {
    let area = &page.storage[index];
    let mut map = area.values.borrow_mut();
    let old = map.get(&key);
    if old == Some(&value) {
        return Ok(());
    }
    let base = area.bytes.get().saturating_sub(old.map_or(0, |s| size(s)));
    let bytes = base + size(&value) + if old.is_none() { size(&key) } else { 0 };
    if bytes > BUDGET {
        return Err(Exception::dom(
            "QuotaExceededError",
            "Web storage quota exceeded",
        ));
    }
    let old = map.insert(key.clone(), value.clone());
    area.bytes.set(bytes);
    drop(map);
    broadcast(page, index, Some(key), old, Some(value));
    Ok(())
}

pub(crate) fn remove(page: &PageState, index: usize, key: &str) {
    let area = &page.storage[index];
    let old = area.values.borrow_mut().shift_remove(key);
    if let Some(value) = old {
        area.bytes
            .set(area.bytes.get().saturating_sub(size(key) + size(&value)));
        broadcast(page, index, Some(key.to_owned()), Some(value), None);
    }
}

pub(crate) fn clear(page: &PageState, index: usize) {
    let area = &page.storage[index];
    if area.values.borrow().is_empty() {
        return;
    }
    area.values.borrow_mut().clear();
    area.bytes.set(0);
    broadcast(page, index, None, None, None);
}
