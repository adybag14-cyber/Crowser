// Resolve missing clusters after the document and bundled fonts.
// The catalogue contains only paths and coverage, never document fonts.
// No directory or font file is opened for a fully covered page.
use fontique::{
    Attributes, Blob, Collection, CollectionOptions, FamilyId, QueryFamily, QueryFont, QueryStatus,
    SourceCache,
};
use icu_properties::{CodePointMapData, props::GeneralCategory};
use skrifa::raw::{FontData, FontRead, tables::cmap::Cmap};
use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    string::String,
    sync::{Arc, Mutex, OnceLock},
    vec,
    vec::Vec,
};

const MAX_FACES: usize = 256;
const MAX_CMAP: usize = 4 * 1024 * 1024;
const INDEX_BYTES: usize = 24 * 1024 * 1024;
const MAX_FILE: usize = 256 * 1024 * 1024;
const CACHE_BYTES: usize = 96 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Locale {
    Default,
    Mainland,
    Traditional,
    Japanese,
    Korean,
}

fn roots() -> Vec<PathBuf> {
    // A host can supply an explicit set for portable installations or
    // reproducible rendering. Never accept paths from document content.
    if let Some(paths) = std::env::var_os("CROWSER_FONT_DIR") {
        return std::env::split_paths(&paths)
            .filter(|p| p.is_absolute())
            .take(16)
            .collect();
    }
    #[cfg(target_os = "macos")]
    return vec!["/System/Library/Fonts".into(), "/Library/Fonts".into()];
    #[cfg(target_os = "windows")]
    return vec![
        PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join("Fonts"),
    ];
    #[cfg(target_os = "android")]
    return vec![
        "/system/fonts".into(),
        "/product/fonts".into(),
        "/system_ext/fonts".into(),
    ];
    #[cfg(target_os = "ios")]
    return vec!["/System/Library/Fonts".into()];
    #[cfg(not(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "android",
        target_os = "ios"
    )))]
    vec![
        "/usr/share/fonts".into(),
        "/usr/local/share/fonts".into(),
        "/usr/local/lib/X11/fonts".into(),
    ]
}

fn scan(dir: &Path, depth: u8, files: &mut Vec<PathBuf>) {
    if depth == 0 || files.len() >= 8192 {
        return;
    }
    let Ok(items) = fs::read_dir(dir) else { return };
    for item in items.flatten() {
        if files.len() >= 8192 {
            break;
        }
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_dir() {
            scan(&item.path(), depth - 1, files);
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let path = item.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.starts_with('.') || lower.contains("lastresort") || lower.contains("last resort") {
            continue;
        }
        if [".ttf", ".ttc", ".otf", ".otc"]
            .iter()
            .any(|ext| lower.ends_with(ext))
        {
            files.push(path);
        }
    }
}

// Extract only the cmap tables for candidate discovery. Collection
// offsets and each table's offset are relative to the start of the file.
// The actual face is still parsed and checked by the shaper.
fn table(file: &mut File, at: u64, len: usize, total: u64) -> Option<Vec<u8>> {
    if at.checked_add(len as u64)? > total {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut data = vec![0; len];
    file.read_exact(&mut data).ok()?;
    Some(data)
}

fn u32_at(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}
fn cmaps(path: &Path) -> Option<Vec<Vec<u8>>> {
    let mut file = File::open(path).ok()?;
    let total = file.metadata().ok()?.len();
    if total > MAX_FILE as u64 {
        return None;
    }
    let header = table(&mut file, 0, 12, total)?;
    let offsets: Vec<u32> = if &header[..4] == b"ttcf" {
        let count = u32_at(&header[8..]) as usize;
        if count == 0 || count > MAX_FACES {
            return None;
        }
        table(&mut file, 12, count * 4, total)?
            .chunks_exact(4)
            .map(u32_at)
            .collect()
    } else {
        vec![0]
    };
    let mut locations = HashSet::new();
    let mut used = 0;
    let mut data = Vec::new();
    for offset in offsets {
        let offset = u64::from(offset);
        let Some(head) = table(&mut file, offset, 12, total) else {
            continue;
        };
        let count = usize::from(u16::from_be_bytes([head[4], head[5]]));
        if count == 0 || count > 512 {
            continue;
        }
        let Some(directory) = table(&mut file, offset + 12, count * 16, total) else {
            continue;
        };
        let Some(record) = directory.chunks_exact(16).find(|t| &t[..4] == b"cmap") else {
            continue;
        };
        let at = u64::from(u32_at(&record[8..]));
        let length = u32_at(&record[12..]) as usize;
        if length < 4 || length > MAX_CMAP - used || !locations.insert(at) {
            continue;
        }
        if let Some(bytes) = table(&mut file, at, length, total) {
            used += length;
            data.push(bytes);
        }
    }
    Some(data)
}

fn maps(bytes: &[u8], ch: char) -> bool {
    let Ok(cmap) = Cmap::read(FontData::new(bytes)) else {
        return false;
    };
    cmap.map_codepoint(u32::from(ch))
        .is_some_and(|id| id.to_u32() != 0)
}

pub(super) fn region(script: fontique::Script, language: Option<fontique::Language>) -> Locale {
    if let Some(lang) = language {
        match lang.language() {
            "ja" => return Locale::Japanese,
            "ko" => return Locale::Korean,
            "zh" => {
                return if lang.script() == Some("Hant") {
                    Locale::Traditional
                } else {
                    Locale::Mainland
                };
            }
            _ => {}
        }
    }
    if script == fontique::Script::from_bytes(*b"Hani") {
        Locale::Mainland
    } else if script == fontique::Script::from_bytes(*b"Hira")
        || script == fontique::Script::from_bytes(*b"Kana")
    {
        Locale::Japanese
    } else if script == fontique::Script::from_bytes(*b"Hang") {
        Locale::Korean
    } else {
        Locale::Default
    }
}

/// Preference changes the order, never the coverage check. The remaining
/// catalogue is searched for every script, including scripts with no
/// platform-specific recommendation here.
fn priority(name: &str, locale: Locale) -> u16 {
    let region: &[&str] = match locale {
        Locale::Mainland => &[
            "hiragino sans gb",
            "stheiti light",
            "pingfang sc",
            "msyh",
            "microsoft yahei",
            "cjk sc",
            "cjksc",
            "-sc.",
            "simhei",
            "simsun",
        ],
        Locale::Traditional => &[
            "pingfang tc",
            "pingfang hk",
            "msjh",
            "microsoft jhenghei",
            "cjk tc",
            "cjktc",
            "-tc.",
            "mingliu",
        ],
        Locale::Japanese => &[
            "hiragino sans",
            "ヒラギノ角ゴシック",
            "meiryo",
            "yugoth",
            "yu gothic",
            "msgothic",
            "cjk jp",
            "cjkjp",
            "-jp.",
        ],
        Locale::Korean => &[
            "apple sd gothic neo",
            "applesdgothicneo",
            "malgun",
            "cjk kr",
            "cjkkr",
            "-kr.",
            "gulim",
        ],
        Locale::Default => &[],
    };
    let mut score = region.iter().position(|p| name.contains(p)).map_or_else(
        || {
            if locale != Locale::Default
                && [
                    "cjk",
                    "pingfang",
                    "sourcehan",
                    "droidsansfallback",
                    "wqy-",
                    "hiragino",
                    "stheiti",
                ]
                .iter()
                .any(|p| name.contains(p))
            {
                14
            } else if name.contains("notosans") || name.contains("noto sans") {
                21
            } else if name.contains("regular")
                || name.contains("arialuni")
                || name.contains("segoeui")
                || name.contains("nirmala")
            {
                25
            } else {
                30
            }
        },
        |i| i as u16,
    );
    if [
        "bold",
        "italic",
        "black",
        "condensed",
        "thin",
        "oblique",
        "symbola",
    ]
    .iter()
    .any(|p| name.contains(p))
    {
        score += 40;
    }
    score
}

struct Source {
    path: PathBuf,
    name: String,
    tables: Option<Vec<Vec<u8>>>,
}
struct Loaded {
    index: usize,
    size: usize,
    raw: Arc<Vec<u8>>,
    collection: Collection,
    cache: SourceCache,
    families: Vec<(FamilyId, String)>,
}
impl Loaded {
    fn new(index: usize, path: &Path) -> Option<Self> {
        let mut bytes = Vec::new();
        File::open(path)
            .ok()?
            .take(MAX_FILE as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        let size = bytes.len();
        if size > MAX_FILE || size == 0 {
            return None;
        }
        let raw = Arc::new(bytes);
        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        let mut families = Vec::new();
        for (id, _) in collection.register_fonts(Blob::new(raw.clone()), None) {
            let name = collection
                .family_name(id)
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !name.contains("lastresort") && !name.contains("last resort") {
                families.push((id, name));
            }
        }
        if families.is_empty() {
            return None;
        }
        Some(Self {
            index,
            size,
            raw,
            collection,
            cache: SourceCache::default(),
            families,
        })
    }

    fn lookup(
        &mut self,
        locale: Locale,
        attrs: Attributes,
        accept: &mut impl FnMut(&QueryFont) -> bool,
    ) -> Option<QueryFont> {
        if self.families.len() > 1 {
            self.families.sort_by(|a, b| {
                priority(&a.1, locale)
                    .cmp(&priority(&b.1, locale))
                    .then_with(|| a.1.cmp(&b.1))
            });
        }
        let mut query = self.collection.query(&mut self.cache);
        query.set_families(self.families.iter().map(|(id, _)| QueryFamily::Id(*id)));
        query.set_attributes(attrs);
        let mut found = None;
        query.matches_with(|font| {
            if accept(font) {
                found = Some(font.clone());
                QueryStatus::Stop
            } else {
                QueryStatus::Continue
            }
        });
        found
    }
}

#[derive(Default)]
struct Bank {
    files: Vec<Source>,
    order: [Vec<usize>; 5],
    loaded: VecDeque<Loaded>,
    bytes: usize,
    tables: usize,
    absent: HashSet<char>,
}
impl Bank {
    fn new() -> Self {
        let mut paths = Vec::new();
        for root in roots() {
            scan(&root, 8, &mut paths);
        }
        paths.sort();
        paths.dedup();
        let files = paths
            .into_iter()
            .map(|path| Source {
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase(),
                path,
                tables: None,
            })
            .collect();
        Self {
            files,
            ..Self::default()
        }
    }

    fn supports(&mut self, index: usize, ch: char) -> bool {
        let f = &mut self.files[index];
        if let Some(data) = &f.tables {
            return data.iter().any(|t| maps(t, ch));
        }
        let data = cmaps(&f.path).unwrap_or_default();
        let length: usize = data.iter().map(Vec::len).sum();
        let covered = data.iter().any(|t| maps(t, ch));
        if length <= INDEX_BYTES - self.tables {
            f.tables = Some(data);
            self.tables += length;
        }
        covered
    }

    fn font(&mut self, index: usize) -> Option<&mut Loaded> {
        if let Some(pos) = self.loaded.iter().position(|f| f.index == index) {
            if pos != 0 {
                let font = self.loaded.remove(pos)?;
                self.loaded.push_front(font);
            }
        } else {
            let font = Loaded::new(index, &self.files[index].path)?;
            while !self.loaded.is_empty()
                && (self.loaded.len() >= 16 || self.bytes + font.size > CACHE_BYTES)
            {
                self.bytes -= self.loaded.pop_back()?.size;
            }
            self.bytes += font.size;
            self.loaded.push_front(font);
        }
        self.loaded.front_mut()
    }
    fn lookup(
        &mut self,
        ch: char,
        locale: Locale,
        attrs: Attributes,
        mut accept: impl FnMut(&QueryFont) -> bool,
    ) -> Option<QueryFont> {
        if self.absent.contains(&ch) {
            return None;
        }
        let order = locale as usize;
        if self.order[order].is_empty() {
            let mut indices = (0..self.files.len()).collect::<Vec<_>>();
            indices.sort_by_cached_key(|&i| priority(&self.files[i].name, locale));
            self.order[order] = indices;
        }
        let mut any = false;
        for i in 0..self.order[order].len() {
            let file = self.order[order][i];
            if !self.supports(file, ch) {
                continue;
            }
            any = true;
            if let Some(font) = self
                .font(file)
                .and_then(|entry| entry.lookup(locale, attrs, &mut accept))
            {
                return Some(font);
            }
        }
        if !any && self.absent.len() < 4096 {
            self.absent.insert(ch);
        }
        None
    }
}

fn bank() -> &'static Mutex<Bank> {
    static BANK: OnceLock<Mutex<Bank>> = OnceLock::new();
    BANK.get_or_init(|| Mutex::new(Bank::new()))
}

pub(super) fn lookup(
    ch: char,
    locale: Locale,
    attrs: Attributes,
    accept: impl FnMut(&QueryFont) -> bool,
) -> Option<QueryFont> {
    if matches!(
        CodePointMapData::<GeneralCategory>::new().get(ch),
        GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::Unassigned
            | GeneralCategory::PrivateUse
            | GeneralCategory::SpaceSeparator
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
    ) {
        return None;
    }
    bank().lock().ok()?.lookup(ch, locale, attrs, accept)
}

/// Resolve installed font file bytes covering `chars` via the shared lazy
/// catalogue. Used by non-Parley renderers (such as SVG) when bundled fonts
/// lack glyphs. Bounded to at most four distinct font files per call.
pub fn fallback_blobs(chars: impl IntoIterator<Item = char>) -> Vec<Arc<Vec<u8>>> {
    let Ok(mut b) = bank().lock() else {
        return Vec::new();
    };
    let mut picked: Vec<usize> = Vec::new();
    let mut blobs: Vec<Arc<Vec<u8>>> = Vec::new();
    let mut seen: HashSet<char> = HashSet::new();
    let script_map = CodePointMapData::<icu_properties::props::Script>::new();
    for ch in chars {
        if picked.len() >= 4 || seen.len() >= 64 || !seen.insert(ch) {
            continue;
        }
        if matches!(
            CodePointMapData::<GeneralCategory>::new().get(ch),
            GeneralCategory::Control
                | GeneralCategory::Format
                | GeneralCategory::Unassigned
                | GeneralCategory::PrivateUse
                | GeneralCategory::SpaceSeparator
                | GeneralCategory::LineSeparator
                | GeneralCategory::ParagraphSeparator
        ) {
            continue;
        }
        if picked.iter().any(|&idx| b.supports(idx, ch)) || b.absent.contains(&ch) {
            continue;
        }
        let locale = match script_map.get(ch) {
            icu_properties::props::Script::Han => Locale::Mainland,
            icu_properties::props::Script::Hiragana | icu_properties::props::Script::Katakana => {
                Locale::Japanese
            }
            icu_properties::props::Script::Hangul => Locale::Korean,
            _ => Locale::Default,
        };
        let order = locale as usize;
        if b.order[order].is_empty() {
            let mut indices = (0..b.files.len()).collect::<Vec<_>>();
            indices.sort_by_cached_key(|&i| priority(&b.files[i].name, locale));
            b.order[order] = indices;
        }
        let mut found = false;
        for i in 0..b.order[order].len() {
            let file = b.order[order][i];
            if !b.supports(file, ch) {
                continue;
            }
            if let Some(loaded) = b.font(file) {
                picked.push(file);
                blobs.push(loaded.raw.clone());
                found = true;
                break;
            }
        }
        if !found && b.absent.len() < 4096 {
            b.absent.insert(ch);
        }
    }
    blobs
}
