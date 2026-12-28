//! SVG references in CSS. The element's border box is the user space
//! for local filters, clip paths and masks.
use super::*;
use style::values::computed::Filter;
use style_traits::ToCss;

pub(super) struct SvgEffect {
    name: String,
    defs: Rc<str>,
    empty: bool,
}

impl Painter<'_> {
    pub(super) fn svg_effect(&self, url: &str, tag: &str) -> Option<SvgEffect> {
        self.fragment_effect?;
        let (doc, name) = url.split_once('#')?;
        if name.is_empty()
            || name.len() > 512
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b':'))
        {
            return None;
        }
        if !doc.is_empty()
            && self
                .dom
                .url()
                .is_none_or(|u| u.as_str().split('#').next() != Some(doc))
        {
            let BackgroundImage::Vector {
                fragment: Some((kind, defs, empty)),
                ..
            } = (self.background)(url)?
            else {
                return None;
            };
            return (kind == tag).then(|| SvgEffect {
                name: name.to_owned(),
                defs,
                empty,
            });
        }
        let id = self
            .dom
            .descendants(self.dom.document())
            .find(|&id| self.dom.attr(id, "id") == Some(name))?;
        let el = self.dom.element(id)?;
        if el.name.ns != catpaw_dom::ns!(svg) || &*el.name.local != tag {
            return None;
        }
        let root = self
            .dom
            .ancestors(id)
            .find(|&n| self.dom.local_name(n).is_some_and(|v| &**v == "svg"))?;
        for (count, n) in self.dom.descendants(root).enumerate() {
            if count >= 4096 || self.dom.ancestors(n).take(129).count() > 128 {
                return None;
            }
        }
        let defs = catpaw_dom::to_html(self.dom, root, true);
        if defs.len() > 2 * 1024 * 1024 {
            return None;
        }
        Some(SvgEffect {
            name: name.to_owned(),
            defs: defs.into(),
            empty: self.dom.child_elements(id).next().is_none(),
        })
    }

    /// Render through the page's bounded, non-networked vector renderer.
    /// Definitions remain in the same SVG tree to preserve local references.
    pub(super) fn draw_fragment(
        &self,
        target: &mut Pixmap,
        rect: Rect,
        effect: &SvgEffect,
        kind: &str,
    ) -> bool {
        let Some(render) = self.fragment_effect else {
            return false;
        };
        if rect.width <= 0. || rect.height <= 0. || self.scale <= 0. {
            return false;
        }
        let SvgEffect { name, defs, .. } = effect;
        let width = rect.width / self.scale;
        let height = rect.height / self.scale;
        let markup = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}"><defs>{defs}</defs><rect width="{width}" height="{height}" fill="white" {kind}="url(#{name})"/></svg>"##
        );
        let transform = Transform::from_translate(rect.x, rect.y).pre_scale(self.scale, self.scale);
        render(
            markup.as_bytes(),
            target,
            transform,
            (kind == "filter").then_some(name.as_str()),
        )
    }

    pub(super) fn clip_fragment(&self, surface: &mut Pixmap, rect: Rect, effect: &SvgEffect) {
        if effect.empty {
            surface.fill(tiny_skia::Color::TRANSPARENT);
            return;
        }
        let Some(mut coverage) = Pixmap::new(surface.width(), surface.height()) else {
            return;
        };
        if self.draw_fragment(&mut coverage, rect, effect, "clip-path") {
            surface.apply_mask(&Mask::from_pixmap(
                coverage.as_ref(),
                tiny_skia::MaskType::Alpha,
            ));
        }
    }

    pub(super) fn filter_pixels(
        &self,
        bitmap: &mut Pixmap,
        list: &[Filter],
        rect: Rect,
        backdrop: bool,
    ) {
        for effect in list {
            if let Filter::Url(url) = effect {
                if let Some(reference) = url
                    .resource_reference()
                    .and_then(|u| self.svg_effect(u, "filter"))
                {
                    self.draw_fragment(bitmap, rect, &reference, "filter");
                }
            } else {
                effects::apply_list(bitmap, &effect.to_css_string(), self.scale, backdrop);
            }
        }
    }
}
