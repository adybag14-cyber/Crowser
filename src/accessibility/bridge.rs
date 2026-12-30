//! Linux AT-SPI service on the accessibility bus of the current session.
//! A new document gets fresh object paths, so an old accessible can
//! never silently become a node in its replacement.
use super::tree::{Node, Tree, role};
use futures_util::StreamExt;
use std::{
    collections::BTreeMap,
    sync::{Arc, mpsc},
    time::Duration,
};
use tokio::sync::watch;
use zbus::{
    Connection, Message, MessageStream,
    message::Type,
    zvariant::{OwnedObjectPath, Value},
};

const ROOT: &str = "/org/a11y/atspi/accessible/root";
const CACHE: &str = "/org/a11y/atspi/cache";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const A11Y: &str = "org.a11y.atspi.Accessible";
const APP: &str = "org.a11y.atspi.Application";
const DOC: &str = "org.a11y.atspi.Document";
const IMAGE: &str = "org.a11y.atspi.Image";
use super::actions;
const EDIT: &str = "org.a11y.atspi.EditableText";
const SELECT: &str = "org.a11y.atspi.Selection";
const TEXT: &str = "org.a11y.atspi.Text";
const VALUE: &str = "org.a11y.atspi.Value";
const LINK: &str = "org.a11y.atspi.Hyperlink";
const TABLE: &str = "org.a11y.atspi.Table";
const CELL: &str = "org.a11y.atspi.TableCell";
const STATE_NAMES: &[&str] = &[
    "invalid",
    "active",
    "armed",
    "busy",
    "checked",
    "collapsed",
    "defunct",
    "editable",
    "enabled",
    "expandable",
    "expanded",
    "focusable",
    "focused",
    "has-tooltip",
    "horizontal",
    "iconified",
    "modal",
    "multi-line",
    "multiselectable",
    "opaque",
    "pressed",
    "resizable",
    "selectable",
    "selected",
    "sensitive",
    "showing",
    "single-line",
    "stale",
    "transient",
    "vertical",
    "visible",
    "manages-descendants",
    "indeterminate",
    "required",
    "truncated",
    "animated",
    "invalid-entry",
    "supports-autocompletion",
    "selectable-text",
    "is-default",
    "visited",
    "checkable",
    "has-popup",
    "read-only",
    "last-defined",
];
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const CHILDREN: &str = "org.a11y.atspi.Event.Object";
type Object = (String, OwnedObjectPath);
type Item<'a> = (
    Object,
    Object,
    Object,
    i32,
    i32,
    Vec<&'static str>,
    &'a str,
    u32,
    &'a str,
    Vec<u32>,
);
// Role names indexed by the numeric values in AtspiRole.
const ROLE_NAMES: &[&str] = &[
    "invalid",
    "accelerator-label",
    "alert",
    "animation",
    "arrow",
    "calendar",
    "canvas",
    "check-box",
    "check-menu-item",
    "color-chooser",
    "column-header",
    "combo-box",
    "date-editor",
    "desktop-icon",
    "desktop-frame",
    "dial",
    "dialog",
    "directory-pane",
    "drawing-area",
    "file-chooser",
    "filler",
    "focus-traversable",
    "font-chooser",
    "frame",
    "glass-pane",
    "html-container",
    "icon",
    "image",
    "internal-frame",
    "label",
    "layered-pane",
    "list",
    "list-item",
    "menu",
    "menu-bar",
    "menu-item",
    "option-pane",
    "page-tab",
    "page-tab-list",
    "panel",
    "password-text",
    "popup-menu",
    "progress-bar",
    "push-button",
    "radio-button",
    "radio-menu-item",
    "root-pane",
    "row-header",
    "scroll-bar",
    "scroll-pane",
    "separator",
    "slider",
    "spin-button",
    "split-pane",
    "status-bar",
    "table",
    "table-cell",
    "table-column-header",
    "table-row-header",
    "tearoff-menu-item",
    "terminal",
    "text",
    "toggle-button",
    "tool-bar",
    "tool-tip",
    "tree",
    "tree-table",
    "unknown",
    "viewport",
    "window",
    "extended",
    "header",
    "footer",
    "paragraph",
    "ruler",
    "application",
    "autocomplete",
    "editbar",
    "embedded",
    "entry",
    "chart",
    "caption",
    "document-frame",
    "heading",
    "page",
    "section",
    "redundant-object",
    "form",
    "link",
    "input-method-window",
    "table-row",
    "tree-item",
    "document-spreadsheet",
    "document-presentation",
    "document-text",
    "document-web",
    "document-email",
    "comment",
    "list-box",
    "grouping",
    "image-map",
    "notification",
    "info-bar",
    "level-bar",
    "title-bar",
    "block-quote",
    "audio",
    "video",
    "definition",
    "article",
    "landmark",
    "log",
    "marquee",
    "math",
    "rating",
    "timer",
    "static",
    "math-fraction",
    "math-root",
    "subscript",
    "superscript",
    "description-list",
    "description-term",
    "description-value",
    "footnote",
    "content-deletion",
    "content-insertion",
    "mark",
    "suggestion",
    "last-defined",
];

pub(super) struct Bridge(watch::Sender<Arc<Tree>>);

impl Bridge {
    pub(super) fn start(dispatcher: actions::Handler) -> Option<Self> {
        if std::env::var_os("NO_AT_BRIDGE").is_some_and(|v| v == "1") {
            return None;
        }
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
            && std::env::var_os("AT_SPI_BUS_ADDRESS").is_none()
        {
            return None;
        }
        let (tx, rx) = watch::channel(Arc::new(Tree::new()));
        let (ready, wait) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("crowser-atspi".into())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                if let Err(e) = rt.block_on(serve(rx, ready, dispatcher))
                    && std::env::var_os("CROWSER_ATSPI_TRACE").is_some()
                {
                    eprintln!("AT-SPI stopped: {e}");
                }
            })
            .ok()?;
        wait.recv_timeout(Duration::from_secs(2)).ok()?;
        Some(Self(tx))
    }

    pub(super) fn update(&self, tree: Tree) {
        self.0.send_if_modified(|current| {
            if **current == tree {
                return false;
            }
            *current = Arc::new(tree);
            true
        });
    }
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).expect("valid AT-SPI path")
}
fn null() -> Object {
    (String::new(), path("/org/a11y/atspi/null"))
}

struct Service {
    dispatcher: actions::Handler,
    // Local to the document and never populated from a system clipboard.
    clipboard: Option<(u64, String)>,
    bus: Connection,
    name: String,
    desktop: Object,
    id: i32,
    tree: Arc<Tree>,
    generation: u64,
}

async fn address() -> zbus::Result<String> {
    if let Ok(addr) = std::env::var("AT_SPI_BUS_ADDRESS") {
        return Ok(addr);
    }
    let session = Connection::session().await?;
    let reply = session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )
        .await?;
    reply.body().deserialize()
}
async fn serve(
    mut receiver: watch::Receiver<Arc<Tree>>,
    ready: mpsc::SyncSender<()>,
    dispatcher: actions::Handler,
) -> zbus::Result<()> {
    let addr = address().await?;
    if !addr.starts_with("unix:") {
        return Ok(());
    }
    let bus = zbus::connection::Builder::address(addr.as_str())?
        .build()
        .await?;
    let Some(unique) = bus.unique_name() else {
        return Ok(());
    };
    let name = unique.to_string();
    let mut stream = MessageStream::from(&bus);
    let root = (name.clone(), path(ROOT));
    let reply = bus
        .call_method(
            Some(REGISTRY),
            ROOT,
            Some("org.a11y.atspi.Socket"),
            "Embed",
            &(root,),
        )
        .await?;
    let desktop = reply.body().deserialize::<Object>()?;
    let mut service = Service {
        dispatcher,
        clipboard: None,
        bus,
        name,
        desktop,
        id: 0,
        tree: receiver.borrow_and_update().clone(),
        generation: 0,
    };
    if ready.send(()).is_err() {
        return Ok(());
    }
    let trace = std::env::var_os("CROWSER_ATSPI_TRACE").is_some();
    loop {
        tokio::select! {
            change=receiver.changed()=>{
                if change.is_err(){break}
                let tree=receiver.borrow_and_update().clone();
                service.replace(tree).await?;
            }
            message=stream.next()=>{
                let Some(message)=message else{break};
                let message=message?;
                if message.message_type()==Type::MethodCall{
                    if trace{eprintln!("AT-SPI {}",message);}
                    if let Err(e)=service.dispatch(&message).await{
                        if trace{eprintln!("AT-SPI request: {e}");}
                        let _=service.bus.reply_error(&message.header(),"org.freedesktop.DBus.Error.InvalidArgs",&"Invalid request").await;
                    }
                }
            }
        }
    }
    Ok(())
}

impl Service {
    fn object(&self, id: usize) -> Object {
        let p = if id == 0 {
            path(ROOT)
        } else {
            path(&format!(
                "/org/a11y/atspi/accessible/g{}n{id}",
                self.generation
            ))
        };
        (self.name.clone(), p)
    }
    fn lookup(&self, url: &str) -> Option<usize> {
        if url == ROOT {
            return Some(0);
        }
        let (seq, id) = url
            .strip_prefix("/org/a11y/atspi/accessible/g")?
            .split_once('n')?;
        let id = id.parse::<usize>().ok()?;
        (seq.parse::<u64>().ok()? == self.generation && id > 0 && id < self.tree.nodes.len())
            .then_some(id)
    }
    fn parent(&self, n: &Node) -> Object {
        n.parent
            .map(|i| self.object(i))
            .unwrap_or_else(|| self.desktop.clone())
    }

    fn item(&self, id: usize) -> Item<'_> {
        let n = &self.tree.nodes[id];
        (
            self.object(id),
            self.object(0),
            self.parent(n),
            n.position,
            n.children.len() as i32,
            n.interfaces(),
            &n.name,
            n.role,
            &n.description,
            n.states(),
        )
    }
    fn properties(&self, i: usize, iface: &str) -> BTreeMap<&'static str, Value<'_>> {
        let n = &self.tree.nodes[i];
        let mut p = BTreeMap::new();
        match iface {
            A11Y => {
                p.insert("Name", Value::from(n.name.as_str()));
                p.insert("Description", Value::from(n.description.as_str()));
                p.insert("ChildCount", Value::from(n.children.len() as i32));
                p.insert("Parent", Value::new(self.parent(n)));
                p.insert("Locale", Value::from("en-US"));
                p.insert(
                    "AccessibleId",
                    Value::from(n.attrs.get("id").map_or("", String::as_str)),
                );
                p.insert("HelpText", Value::from(""));
            }
            APP if i == 0 => {
                p.insert("ToolkitName", Value::from("Crowser"));
                p.insert("Version", Value::from(env!("CARGO_PKG_VERSION")));
                p.insert("ToolkitVersion", Value::from(env!("CARGO_PKG_VERSION")));
                p.insert("AtspiVersion", Value::from("2.1"));
                p.insert("Id", Value::from(self.id));
            }
            LINK if n.role == role::LINK => {
                p.insert("NAnchors", Value::from(1i32));
                p.insert("StartIndex", Value::from(0i32));
                p.insert("EndIndex", Value::from(n.name.chars().count() as i32));
            }
            IMAGE if let Some(image) = &n.image => {
                let description = if n.description.is_empty() {
                    &n.name
                } else {
                    &n.description
                };
                p.insert("ImageDescription", Value::from(description.as_str()));
                p.insert("ImageLocale", Value::from(image.locale.as_str()));
            }
            SELECT if n.selectable_container() => {
                p.insert(
                    "NSelectedChildren",
                    Value::from(self.tree.selected(i).len() as i32),
                );
            }
            TEXT if let Some(text) = &n.text => {
                p.insert("CharacterCount", Value::from(text.chars().count() as i32));
            }
            VALUE if n.supports_range() => {
                let num = |key: &str| {
                    n.attrs
                        .get(key)
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                };
                let min = num("valuemin").unwrap_or(0.);
                let max = num("valuemax")
                    .unwrap_or(match n.attrs.get("tag").map(String::as_str) {
                        Some("progress" | "meter") => 1.,
                        _ => 100.,
                    })
                    .max(min);
                let default = if n.role == role::SLIDER {
                    min * 0.5 + max * 0.5
                } else {
                    min
                };
                p.insert("MinimumValue", Value::from(min));
                p.insert("MaximumValue", Value::from(max));
                p.insert("MinimumIncrement", Value::from(num("step").unwrap_or(1.)));
                p.insert(
                    "CurrentValue",
                    Value::from(num("valuenow").unwrap_or(default).clamp(min, max)),
                );
                p.insert(
                    "Text",
                    Value::from(n.attrs.get("valuetext").map_or("", String::as_str)),
                );
            }
            TABLE if let Some(table) = n.table.as_deref() => {
                p.insert("NColumns", Value::from(table.columns));
                p.insert("NRows", Value::from(table.rows));
                let caption = n
                    .children
                    .iter()
                    .copied()
                    .find(|&i| self.tree.nodes[i].role == role::CAPTION)
                    .map(|i| self.object(i))
                    .unwrap_or_else(null);
                p.insert("Caption", Value::new(caption));
                p.insert("Summary", Value::new(null()));
            }
            CELL if let Some(cell) = n.cell.as_deref() => {
                p.insert("Position", Value::new((cell.row, cell.column)));
                p.insert("RowSpan", Value::from(cell.rows));
                p.insert("ColumnSpan", Value::from(cell.columns));
                p.insert("Table", Value::new(self.object(cell.table)));
            }
            DOC if n.document.is_some() => {
                p.insert("PageCount", Value::from(1i32));
                p.insert("CurrentPageNumber", Value::from(1i32));
            }
            _ => {}
        }
        p
    }

    async fn dispatch(&mut self, msg: &Message) -> zbus::Result<()> {
        let h = msg.header();
        let path = h.path().map_or("", |v| v.as_str());
        let interface = h.interface().map_or("", |v| v.as_str());
        let method = h.member().map_or("", |v| v.as_str());
        let bus = &self.bus;
        if path == CACHE && interface == "org.a11y.atspi.Cache" && method == "GetItems" {
            let items = (0..self.tree.nodes.len())
                .map(|id| self.item(id))
                .collect::<Vec<_>>();
            return bus.reply(&h, &items).await;
        }
        let Some(id) = self.lookup(path) else {
            return bus
                .reply_error(
                    &h,
                    "org.freedesktop.DBus.Error.UnknownObject",
                    &"No such accessible",
                )
                .await;
        };
        let n = &self.tree.nodes[id];
        let body = msg.body();
        match (interface, method) {
            ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(&h, &()).await,
            (PROPERTIES, "Get") => {
                let (i, p): (&str, &str) = body.deserialize()?;
                if let Some(value) = self.properties(id, i).get(p) {
                    bus.reply(&h, value).await
                } else {
                    bus.reply_error(
                        &h,
                        "org.freedesktop.DBus.Error.UnknownProperty",
                        &"Unknown property",
                    )
                    .await
                }
            }
            (PROPERTIES, "GetAll") => {
                let i: &str = body.deserialize()?;
                bus.reply(&h, &self.properties(id, i)).await
            }
            (PROPERTIES, "Set") if id == 0 => {
                let (i, key, v): (&str, &str, Value<'_>) = body.deserialize()?;
                if let (APP, "Id", Value::I32(number)) = (i, key, v) {
                    self.id = number;
                    bus.reply(&h, &()).await
                } else {
                    bus.reply_error(
                        &h,
                        "org.freedesktop.DBus.Error.PropertyReadOnly",
                        &"Read only",
                    )
                    .await
                }
            }
            (A11Y, "GetRole") => bus.reply(&h, &n.role).await,
            (A11Y, "GetRoleName" | "GetLocalizedRoleName") => {
                let role = ROLE_NAMES
                    .get(n.role as usize)
                    .copied()
                    .unwrap_or("unknown")
                    .replace('-', " ");
                bus.reply(&h, &role).await
            }
            (IMAGE, "GetImageExtents" | "GetImagePosition") if let Some(image) = &n.image => {
                let rect = image.bounds(body.deserialize()?);
                if method == "GetImageExtents" {
                    bus.reply(&h, &(rect,)).await
                } else {
                    bus.reply(&h, &(rect.0, rect.1)).await
                }
            }
            (IMAGE, "GetImageSize") if let Some(image) = &n.image => {
                bus.reply(&h, &(image.rect[2], image.rect[3])).await
            }
            (SELECT, "GetSelectedChild") if n.selectable_container() => {
                let index: i32 = body.deserialize()?;
                let child = usize::try_from(index)
                    .ok()
                    .and_then(|k| self.tree.selected(id).get(k).copied())
                    .map(|i| self.object(i))
                    .unwrap_or_else(null);
                bus.reply(&h, &(child,)).await
            }
            (SELECT, "IsChildSelected") if n.selectable_container() => {
                let index: i32 = body.deserialize()?;
                let selected = usize::try_from(index)
                    .ok()
                    .and_then(|k| n.children.get(k))
                    .is_some_and(|&child| {
                        self.tree.nodes[child].state & super::tree::state::SELECTED != 0
                    });
                bus.reply(&h, &selected).await
            }
            (SELECT, "SelectChild" | "DeselectChild" | "DeselectSelectedChild")
                if n.selectable_container() =>
            {
                let index: i32 = body.deserialize()?;
                let ok = self.tree.select(id, method, index, &self.dispatcher);
                bus.reply(&h, &ok).await
            }
            (SELECT, "SelectAll" | "ClearSelection") if n.selectable_container() => {
                let ok = self.tree.select(id, method, 0, &self.dispatcher);
                bus.reply(&h, &ok).await
            }
            (EDIT, "SetTextContents") if n.editable() => {
                let text: &str = body.deserialize()?;
                let len = n.text.as_deref().unwrap_or_default().len();
                let ok = self.tree.replace_text(id, 0..len, text, &self.dispatcher);
                bus.reply(&h, &ok).await
            }
            (EDIT, "InsertText") if n.editable() => {
                let (at, text, len): (i32, &str, i32) = body.deserialize()?;
                let ok = n
                    .text
                    .as_deref()
                    .and_then(|s| actions::text_span(s, at, at))
                    .zip(actions::input_prefix(text, len))
                    .is_some_and(|(span, insert)| {
                        self.tree.replace_text(id, span, insert, &self.dispatcher)
                    });
                bus.reply(&h, &ok).await
            }
            (EDIT, "CopyText" | "CutText" | "DeleteText") if n.editable() => {
                let (a, b): (i32, i32) = body.deserialize()?;
                let text = n.text.as_deref().unwrap_or_default();
                let mut ok = false;
                if let Some(span) = actions::text_span(text, a, b)
                    && let Some(epoch) = self.tree.epoch_at(id)
                {
                    ok = method == "CopyText"
                        || self
                            .tree
                            .replace_text(id, span.clone(), "", &self.dispatcher);
                    if ok && method != "DeleteText" && span.len() <= 1024 * 1024 {
                        self.clipboard = Some((epoch, text[span].to_string()));
                    }
                }
                if method == "CopyText" {
                    bus.reply(&h, &()).await
                } else {
                    bus.reply(&h, &ok).await
                }
            }
            (EDIT, "PasteText") if n.editable() => {
                let at: i32 = body.deserialize()?;
                let ok = self.clipboard.as_ref().is_some_and(|(epoch, value)| {
                    self.tree.epoch_at(id) == Some(*epoch)
                        && n.text
                            .as_deref()
                            .and_then(|s| actions::text_span(s, at, at))
                            .is_some_and(|span| {
                                self.tree.replace_text(id, span, value, &self.dispatcher)
                            })
                });
                bus.reply(&h, &ok).await
            }
            (TEXT, "GetText") if let Some(text) = &n.text => {
                let (start, end): (i32, i32) = body.deserialize()?;
                let first = start.max(0) as usize;
                let limit = if end < 0 {
                    usize::MAX
                } else {
                    (end as usize).saturating_sub(first)
                };
                let result = text.chars().skip(first).take(limit).collect::<String>();
                bus.reply(&h, &result).await
            }
            (TEXT, "GetCharacterAtOffset") if let Some(text) = &n.text => {
                let offset: i32 = body.deserialize()?;
                let value = text.chars().nth(offset as usize).map_or(0, |c| c as i32);
                bus.reply(&h, &value).await
            }
            (TEXT, "GetAttributeValue") if n.text.is_some() => {
                let (_offset, key): (i32, &str) = body.deserialize()?;
                let v = n.attrs.get(key).map_or("", String::as_str);
                bus.reply(&h, &v).await
            }
            (TEXT, "GetAttributes") if let Some(text) = &n.text => {
                let mut values = BTreeMap::new();
                if let Some(value) = n.attrs.get("invalid") {
                    values.insert("invalid", value);
                }
                bus.reply(&h, &(values, 0i32, text.chars().count() as i32))
                    .await
            }
            (LINK, "GetObject") if n.role == role::LINK => {
                let index: i32 = body.deserialize()?;
                let target = if index == 0 { self.object(id) } else { null() };
                bus.reply(&h, &(target,)).await
            }
            (LINK, "GetURI") if n.role == role::LINK => {
                let index: i32 = body.deserialize()?;
                let target = if index == 0 {
                    n.link.as_deref().unwrap_or("")
                } else {
                    ""
                };
                bus.reply(&h, &target).await
            }
            (LINK, "IsValid") if n.role == role::LINK => bus.reply(&h, &true).await,
            (CELL, "GetRowColumnSpan") if let Some(c) = n.cell.as_deref() => {
                // libatspi and the GNOME ATK adapter exchange four int32
                // values here, including on implementations where the
                // introspection XML also lists a boolean.
                bus.reply(&h, &(c.row, c.column, c.rows, c.columns)).await
            }
            (CELL, "GetColumnHeaderCells" | "GetRowHeaderCells")
                if let Some(c) = n.cell.as_deref() =>
            {
                let mut headers = Vec::new();
                if let Some(table) = self.tree.nodes[c.table].table.as_deref() {
                    for &other in &table.cells {
                        let cell = &self.tree.nodes[other];
                        if let Some(v) = cell.cell.as_deref()
                            && other != id
                            && if method == "GetColumnHeaderCells" {
                                cell.role == role::COLUMN_HEADER
                                    && (v.column..v.column + v.columns).contains(&c.column)
                            } else {
                                cell.role == role::ROW_HEADER
                                    && (v.row..v.row + v.rows).contains(&c.row)
                            }
                        {
                            headers.push(self.object(other))
                        }
                    }
                }
                bus.reply(&h, &headers).await
            }
            (TABLE, "GetAccessibleAt" | "GetColumnExtentAt" | "GetRowExtentAt" | "GetIndexAt")
                if let Some(table) = n.table.as_deref() =>
            {
                let (row, column): (i32, i32) = body.deserialize()?;
                let found = table.cell_at(&self.tree, row, column);
                if method == "GetAccessibleAt" {
                    let target = found.map(|(id, _)| self.object(id)).unwrap_or_else(null);
                    bus.reply(&h, &(target,)).await
                } else {
                    let result = found.map_or(-1, |(_, c)| match method {
                        "GetRowExtentAt" => c.rows,
                        "GetColumnExtentAt" => c.columns,
                        _ => row.saturating_mul(table.columns).saturating_add(column),
                    });
                    bus.reply(&h, &result).await
                }
            }
            (A11Y, "GetApplication") => bus.reply(&h, &(self.object(0),)).await,
            (A11Y, "GetChildAtIndex") => {
                let index: i32 = body.deserialize()?;
                let child = n
                    .children
                    .get(index as usize)
                    .map(|&i| self.object(i))
                    .unwrap_or_else(null);
                bus.reply(&h, &(child,)).await
            }
            (A11Y, "GetChildren") => {
                bus.reply(
                    &h,
                    &n.children
                        .iter()
                        .map(|i| self.object(*i))
                        .collect::<Vec<_>>(),
                )
                .await
            }
            (A11Y, "GetState") => bus.reply(&h, &n.states()).await,
            (A11Y, "GetAttributes") => bus.reply(&h, &n.attrs).await,
            (A11Y, "GetRelationSet") => {
                let rel = n
                    .relations
                    .iter()
                    .map(|(kind, target)| {
                        (
                            *kind,
                            target.iter().map(|&v| self.object(v)).collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>();
                bus.reply(&h, &rel).await
            }
            (A11Y, "GetIndexInParent") => bus.reply(&h, &n.position).await,
            (A11Y, "GetInterfaces") => bus.reply(&h, &n.interfaces()).await,
            (DOC | APP, "GetLocale") => bus.reply(&h, &"en-US").await,
            (DOC, "GetAttributes") if let Some(url) = &n.document => {
                bus.reply(
                    &h,
                    &BTreeMap::from([("DocURL", url.as_str()), ("MimeType", "text/html")]),
                )
                .await
            }
            (DOC, "GetAttributeValue") if let Some(url) = &n.document => {
                let attr: &str = body.deserialize()?;
                let value = match attr {
                    "DocURL" => url.as_str(),
                    "MimeType" => "text/html",
                    _ => "",
                };
                bus.reply(&h, &value).await
            }
            _ => {
                bus.reply_error(
                    &h,
                    "org.freedesktop.DBus.Error.UnknownMethod",
                    &"Unsupported AT-SPI method",
                )
                .await
            }
        }
    }

    async fn changed(&self, index: usize, detail: &str, child: Object) -> zbus::Result<()> {
        self.bus
            .emit_signal(
                None::<&str>,
                ROOT,
                CHILDREN,
                "ChildrenChanged",
                &(
                    detail,
                    index as i32,
                    0i32,
                    Value::new(child),
                    BTreeMap::<String, Value<'_>>::new(),
                ),
            )
            .await
    }
    async fn replace(&mut self, next: Arc<Tree>) -> zbus::Result<()> {
        if self
            .clipboard
            .as_ref()
            .is_some_and(|(epoch, _)| !next.documents.contains(epoch))
        {
            self.clipboard = None;
        }
        // Preserve identities when the backing DOM nodes and topology
        // survive the operation. Announce state changes on the original
        // paths so existing assistive clients continue observing them.
        if self.tree.documents == next.documents
            && self.tree.nodes.len() == next.nodes.len()
            && self.tree.nodes.iter().zip(&next.nodes).all(|(a, b)| {
                a.source == b.source
                    && a.parent == b.parent
                    && a.role == b.role
                    && a.position == b.position
                    && a.document == b.document
            })
        {
            let previous = std::mem::replace(&mut self.tree, next);
            for (id, (a, b)) in previous.nodes.iter().zip(&self.tree.nodes).enumerate() {
                if a == b {
                    continue;
                }
                let path = self.object(id).1;
                let mut changed = a.state ^ b.state;
                while changed != 0 {
                    let bit = changed.trailing_zeros();
                    let active = i32::from(b.state & (1u64 << bit) != 0);
                    changed &= changed - 1;
                    if let Some(&name) = STATE_NAMES.get(bit as usize) {
                        self.bus
                            .emit_signal(
                                None::<&str>,
                                path.as_str(),
                                CHILDREN,
                                "StateChanged",
                                &(
                                    name,
                                    active,
                                    0i32,
                                    Value::from(0i32),
                                    BTreeMap::<String, Value<'_>>::new(),
                                ),
                            )
                            .await?;
                    }
                }
                if let (Some(old), Some(new)) = (&a.text, &b.text)
                    && old != new
                    && b.role != role::PASSWORD_TEXT
                {
                    // Offsets count Unicode characters. Retain the longest
                    // common prefix and suffix, including non-BMP text.
                    let (offset, removed, inserted) = actions::text_change(old, new);
                    for (kind, span) in [("delete", removed), ("insert", inserted)] {
                        if span.is_empty() {
                            continue;
                        }
                        self.bus
                            .emit_signal(
                                None::<&str>,
                                path.as_str(),
                                CHILDREN,
                                "TextChanged",
                                &(
                                    kind,
                                    offset as i32,
                                    span.chars().count() as i32,
                                    Value::from(span),
                                    BTreeMap::<String, Value<'_>>::new(),
                                ),
                            )
                            .await?;
                    }
                }
                if (a.state ^ b.state) & super::tree::state::SELECTED != 0
                    && let Some(parent) = b.parent
                    && self.tree.nodes[parent].selectable_container()
                {
                    self.bus
                        .emit_signal(
                            None::<&str>,
                            self.object(parent).1.as_str(),
                            CHILDREN,
                            "SelectionChanged",
                            &(
                                "",
                                0i32,
                                0i32,
                                Value::from(0i32),
                                BTreeMap::<String, Value<'_>>::new(),
                            ),
                        )
                        .await?;
                }
                for (name, old, new) in [
                    ("accessible-name", &a.name, &b.name),
                    ("accessible-description", &a.description, &b.description),
                ] {
                    if old != new {
                        self.bus
                            .emit_signal(
                                None::<&str>,
                                path.as_str(),
                                CHILDREN,
                                "PropertyChange",
                                &(
                                    name,
                                    0i32,
                                    0i32,
                                    Value::from(new.as_str()),
                                    BTreeMap::<String, Value<'_>>::new(),
                                ),
                            )
                            .await?;
                    }
                }
            }
            return Ok(());
        }
        for (i, &child) in self.tree.nodes[0].children.iter().enumerate().rev() {
            self.changed(i, "remove", self.object(child)).await?;
        }
        for id in (1..self.tree.nodes.len()).rev() {
            self.bus
                .emit_signal(
                    None::<&str>,
                    CACHE,
                    "org.a11y.atspi.Cache",
                    "RemoveAccessible",
                    &(self.object(id),),
                )
                .await?;
        }
        self.tree = next;
        self.generation = self.generation.wrapping_add(1);
        for id in 1..self.tree.nodes.len() {
            self.bus
                .emit_signal(
                    None::<&str>,
                    CACHE,
                    "org.a11y.atspi.Cache",
                    "AddAccessible",
                    &(self.item(id),),
                )
                .await?;
        }
        for (i, &child) in self.tree.nodes[0].children.iter().enumerate() {
            self.changed(i, "add", self.object(child)).await?;
        }
        Ok(())
    }
}
