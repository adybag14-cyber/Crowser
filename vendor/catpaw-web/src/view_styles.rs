//! Match view-transition pseudo-elements in a separate author cascade.
//! Reuse Stylo's generated-content slot to preserve ordinary selector
//! matching, specificity, variables, media queries and cascade layers.
use super::{collect_sheets, media};
use crate::PageState;
use catpaw_dom::NodeId;
use catpaw_style::{ComputedStyle, Pseudo, StyleEngine};
use cssparser::{Parser, Token};
use std::{collections::HashMap, rc::Rc};

pub(crate) use catpaw_style::cssom::TransitionKind as Kind;
use catpaw_style::cssom::TransitionSelector;

#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub kind: Kind,
    pub name: String,
    pub classes: Vec<String>,
    pub only: bool,
    pub rect: Option<catpaw_layout::Rect>,
    universal: bool,
    group_style: String,
}
impl Target {
    pub fn new(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            name: name.into(),
            classes: Vec::new(),
            only: false,
            rect: None,
            universal: false,
            group_style: String::new(),
        }
    }
    pub fn set_group_style(&mut self, style: &ComputedStyle) {
        let classes = style.get("view-transition-class");
        if classes != "none" {
            let mut p = Parser::new(&classes);
            while let Ok(class) = p.expect_ident() {
                self.classes.push(class.to_string());
            }
        }
        for key in [
            "writing-mode",
            "direction",
            "text-orientation",
            "mix-blend-mode",
            "backdrop-filter",
            "color-scheme",
        ] {
            let value = style.get(key);
            if !value.is_empty() {
                self.group_style.push_str(key);
                self.group_style.push(':');
                self.group_style.push_str(&value);
                self.group_style.push(';');
            }
        }
    }

    fn accepts(&self, rule: &Self) -> bool {
        self.kind == rule.kind
            && (rule.universal || rule.name == self.name)
            && (!rule.only || self.only)
            && rule.classes.iter().all(|c| self.classes.contains(c))
    }
}

fn selector(input: &mut Parser<'_>) -> Result<Option<Target>, ()> {
    if input.try_parse(|p| {
        if matches!(p.next_including_whitespace(), Ok(Token::Colon))
            && matches!(p.next_including_whitespace(), Ok(Token::Colon))
            && matches!(p.next_including_whitespace(), Ok(Token::Ident(v)) if v.eq_ignore_ascii_case("before")) {
            Ok(())
        } else {
            Err(())
        }
    }).is_ok() {
        return Ok(None);
    }
    let parsed = TransitionSelector::parse(input).ok_or(())?;
    let mut target = Target::new(parsed.kind, parsed.name.as_deref().unwrap_or_default());
    target.universal = parsed.name.is_none() && parsed.kind != Kind::Root;
    target.only = parsed.only;
    target.classes = parsed.classes;
    Ok(Some(target))
}

pub(crate) fn parse(value: &str) -> Option<Target> {
    let mut p = Parser::new(value);
    let found = selector(&mut p).ok()??;
    // CSSOM addresses one pseudo-element. Wildcards and class filters
    // select groups in rules but cannot identify one computed style.
    (p.is_exhausted() && !found.only && !found.universal && found.classes.is_empty())
        .then_some(found)
}

struct Sheet {
    key: u64,
    source: Rc<str>,
    edits: Vec<(usize, usize, Option<Target>)>,
}
impl Sheet {
    fn read(key: u64, source: Rc<str>) -> Self {
        fn visit(
            input: &mut Parser<'_>,
            edits: &mut Vec<(usize, usize, Option<Target>)>,
            depth: u8,
        ) {
            while !input.is_exhausted() {
                let start = input.position().byte_index();
                if let Ok(pseudo) = input.try_parse(selector) {
                    edits.push((start, input.position().byte_index(), pseudo));
                    continue;
                }
                if matches!(
                    input.next_including_whitespace_and_comments(),
                    Ok(Token::CurlyBracketBlock)
                ) && depth < 64
                {
                    let _ = input.parse_nested_block::<_, _, ()>(|nested| {
                        visit(nested, edits, depth + 1);
                        Ok(())
                    });
                }
            }
        }
        let mut edits = Vec::new();
        visit(&mut Parser::new(&source), &mut edits, 0);
        Self { key, source, edits }
    }
    fn resolve(&self, target: &Target) -> String {
        let mut css = String::with_capacity(self.source.len());
        let mut pos = 0;
        for (a, b, rule) in &self.edits {
            css.push_str(&self.source[pos..*a]);
            if let Some(rule) = rule.as_ref().filter(|r| target.accepts(r)) {
                // A name or any number of classes together contribute
                // one type. Only the :only-child pseudo adds class weight.
                // The common ::before slot cancels out across these rules.
                if !rule.universal || !rule.classes.is_empty() {
                    css.push_str(":is(*,i)");
                }
                if rule.only {
                    css.push_str(":is(*,.v)");
                }
            } else {
                css.push_str(":not(*)");
            }
            css.push_str("::before");
            pos = *b;
        }
        css.push_str(&self.source[pos..]);
        css
    }
}

pub(crate) struct Rules {
    owners: HashMap<u64, NodeId>,
    sheets: Vec<Sheet>,
}

impl Rules {
    pub fn new(page: &PageState) -> Self {
        let mut owners = HashMap::new();
        let sheets = collect_sheets(page, &page.dom.borrow(), &mut owners)
            .into_iter()
            .map(|(k, v)| Sheet::read(k, v))
            .collect();
        Self { owners, sheets }
    }
    pub fn has_pseudos(&self) -> bool {
        self.sheets
            .iter()
            .any(|s| s.edits.iter().any(|(_, _, t)| t.is_some()))
    }
    pub fn style(
        &self,
        page: &PageState,
        owner: NodeId,
        target: &Target,
        parent: Option<&ComputedStyle>,
    ) -> Option<ComputedStyle> {
        let dom = page.dom.borrow();
        let mut styles = StyleEngine::new(&media::device(page));
        styles.set_quirks_mode(dom.quirks_mode());
        let mut defaults = String::from(
            ":where(*)::before{content:'';position:absolute;display:block;pointer-events:auto;",
        );
        match target.kind {
            Kind::Root=>defaults.push_str("inset:0;"),
            Kind::Group=>defaults.push_str("top:0;left:0;animation-duration:250ms;animation-fill-mode:both;animation-name:-ua-view-transition-group;"),
            Kind::Children=>defaults.push_str("inset:0;"),
            Kind::Pair=>defaults.push_str("inset:0;isolation:isolate;"),
            Kind::Old|Kind::New=>{
                defaults.push_str("inset-block-start:0;inline-size:100%;block-size:auto;");
                defaults.push_str(if target.kind==Kind::Old{"animation-name:-ua-view-transition-fade-out;"}else{"animation-name:-ua-view-transition-fade-in;"});
            }
        }
        if target.kind == Kind::Group {
            defaults.push_str(&target.group_style);
        }
        if target.kind == Kind::Group
            && let Some(r) = target.rect
        {
            defaults.push_str(&format!("transform:translate({}px,{}px);", r.x, r.y));
        }
        if target.rect.is_none() {
            defaults.push_str("animation-name:none;");
        }
        if let Some(parent) = parent {
            for key in [
                "animation-duration",
                "animation-delay",
                "animation-fill-mode",
                "animation-timing-function",
                "animation-play-state",
                "animation-direction",
                "animation-iteration-count",
                "pointer-events",
                "writing-mode",
                "direction",
                "text-orientation",
                "color-scheme",
            ] {
                if target.kind == Kind::Group
                    && (key.starts_with("animation-")
                        || !target.group_style.is_empty() && key != "pointer-events")
                {
                    continue;
                }
                let value = parent.get(key);
                if !value.is_empty() {
                    defaults.push_str(key);
                    defaults.push(':');
                    defaults.push_str(&value);
                    defaults.push(';');
                }
            }
        }
        defaults.push('}');
        let mut css = vec![(u64::MAX, defaults)];
        css.extend(
            self.sheets
                .iter()
                .map(|sheet| (sheet.key, sheet.resolve(target))),
        );
        let keyed = css
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect::<Vec<_>>();
        styles.set_scoped_stylesheets(&keyed, &self.owners);
        styles.computed_style(&dom, owner, Some(Pseudo::Before))
    }
    pub fn resolved(
        &self,
        page: &PageState,
        owner: NodeId,
        target: &Target,
    ) -> Option<ComputedStyle> {
        let mut t = target.clone();
        if t.kind == Kind::Root || t.kind == Kind::Group {
            return self.style(page, owner, target, None);
        }
        t.kind = Kind::Group;
        t.only = false;
        let group = self.style(page, owner, &t, None);
        if target.kind == Kind::Children {
            return self.style(page, owner, target, group.as_ref());
        }
        t.kind = Kind::Pair;
        t.only = !target.group_style.is_empty();
        let pair = self.style(page, owner, &t, group.as_ref());
        if target.kind == Kind::Pair {
            return pair;
        }
        self.style(page, owner, target, pair.as_ref())
    }
}
