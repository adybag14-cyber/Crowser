//! Match view-transition pseudo-elements in a separate author cascade.
//! Reuse Stylo's generated-content slot to preserve ordinary selector
//! matching, specificity, variables, media queries and cascade layers.
use super::{collect_sheets, media};
use crate::PageState;
use catpaw_dom::NodeId;
use catpaw_style::{ComputedStyle, Pseudo, StyleEngine};
use cssparser::{Parser, Token};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(crate) enum Kind {
    Root,
    Group,
    Pair,
    Old,
    New,
}

#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub kind: Kind,
    pub name: String,
    pub classes: Vec<String>,
    pub only: bool,
    pub rect: Option<catpaw_layout::Rect>,
    universal: bool,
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
    for _ in 0..2 {
        if !matches!(
            input.next_including_whitespace_and_comments(),
            Ok(Token::Colon)
        ) {
            return Err(());
        }
    }
    let kind = match input.next().map_err(|_| ())? {
        Token::Ident(v) if v.eq_ignore_ascii_case("before") => return Ok(None),
        Token::Ident(v) if v.eq_ignore_ascii_case("view-transition") => {
            return Ok(Some(Target::new(Kind::Root, "")));
        }
        Token::Function(v) if v.eq_ignore_ascii_case("view-transition-group") => Kind::Group,
        Token::Function(v) if v.eq_ignore_ascii_case("view-transition-image-pair") => Kind::Pair,
        Token::Function(v) if v.eq_ignore_ascii_case("view-transition-old") => Kind::Old,
        Token::Function(v) if v.eq_ignore_ascii_case("view-transition-new") => Kind::New,
        _ => return Err(()),
    };
    let mut target = input
        .parse_nested_block::<_, _, ()>(|p| {
            let mut item = Target::new(kind, "*");
            item.universal = true;
            let named = if p.try_parse(|p| p.expect_delim('*')).is_ok() {
                true
            } else if let Ok(name) = p.try_parse(|p| p.expect_ident_cloned()) {
                item.name = name.to_string();
                item.universal = false;
                true
            } else {
                false
            };
            while !p.is_exhausted() {
                p.expect_delim('.')?;
                item.classes.push(p.expect_ident_cloned()?.to_string());
            }
            if !named && item.classes.is_empty() {
                return Err(cssparser::ParseError::custom(()));
            }
            Ok(item)
        })
        .map_err(|_| ())?;
    target.only = input
        .try_parse(|p| {
            p.expect_colon()?;
            p.expect_ident_matching("only-child")
        })
        .is_ok();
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
                // The argument may contribute a type and classes to
                // specificity. :is() retains these weights while its
                // universal branch matches any originating element.
                if !rule.universal && rule.kind != Kind::Root {
                    css.push_str(":is(*,i)");
                }
                for _ in 0..rule.classes.len() + usize::from(rule.only) {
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
            Kind::Pair=>defaults.push_str("inset:0;isolation:isolate;"),
            Kind::Old|Kind::New=>{
                defaults.push_str("inset-block-start:0;inline-size:100%;block-size:auto;");
                defaults.push_str(if target.kind==Kind::Old{"animation-name:-ua-view-transition-fade-out;"}else{"animation-name:-ua-view-transition-fade-in;"});
            }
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
            ] {
                if target.kind == Kind::Group && key != "pointer-events" {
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
        t.kind = Kind::Pair;
        let pair = self.style(page, owner, &t, group.as_ref());
        if target.kind == Kind::Pair {
            return pair;
        }
        self.style(page, owner, target, pair.as_ref())
    }
}
