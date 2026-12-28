//! Named view-transition participants retain their old pixels while the
//! new side paints from the current document. A group moves both sides
//! together and the image pair blends independently of its backdrop.
use super::{NodeId, PageState, Pixmap, Rect, layout, stylesheets};
use crate::stylesheets::view_styles::{Kind, Rules, Target};
use catpaw_paint::tiny_skia::{BlendMode, Color, PixmapPaint, Transform};
use catpaw_style::ComputedStyle;
use std::collections::HashSet;

#[derive(Clone)]
struct Participant {
    name: String,
    classes: Vec<String>,
    owner: Option<NodeId>,
    rect: Rect,
}

fn participants(page: &PageState, root: NodeId, cross_document: bool) -> Vec<Participant> {
    let mut list = stylesheets::with_engine(page, |engine, dom| {
        let mut nodes = Vec::new();
        for node in std::iter::once(root).chain(dom.descendants(root)) {
            if !dom.is_element(node) {
                continue;
            }
            let Some(style) = engine.computed_style(dom, node, None) else {
                continue;
            };
            let name = style.get("view-transition-name");
            if matches!(name.as_str(), "" | "none")
                || matches!(style.get("display").as_str(), "none" | "contents")
            {
                continue;
            }
            if cross_document && name == "match-element" {
                continue;
            }
            let name = if name == "match-element" {
                format!("auto-{node:?}")
            } else {
                let ident = cssparser::Parser::new(&name).expect_ident_cloned();
                ident.map(|v| v.to_string()).unwrap_or(name)
            };
            let classes = style
                .get("view-transition-class")
                .split_ascii_whitespace()
                .filter(|s| *s != "none")
                .map(str::to_owned)
                .collect();
            nodes.push(Participant {
                name,
                classes,
                owner: (node != root).then_some(node),
                rect: Rect::default(),
            });
            if nodes.len() > 32 {
                break;
            }
        }
        nodes
    });
    let viewport = layout::viewport(page);
    list.retain_mut(|p| {
        p.rect = p.owner.map_or_else(
            || Rect::new(0., 0., viewport.width, viewport.height),
            |n| layout::bounding_client_rect(page, n),
        );
        // An empty block still participates in animation timing even
        // though it contributes no pixels.
        p.owner.is_none_or(|n| {
            layout::with_layout(page, |tree, _| {
                tree.box_of(n).is_some() || tree.inline_container(n).is_some()
            })
        })
    });
    list
}

fn milliseconds(value: &str) -> f64 {
    let item = value.split(',').next().unwrap_or_default().trim();
    if let Some(v) = item.strip_suffix("ms") {
        v.parse().unwrap_or(0.)
    } else {
        item.strip_suffix('s')
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.)
            * 1000.
    }
}

struct Paint {
    alpha: f32,
    z: i32,
    duration: f64,
    delay: f64,
    paused: bool,
    automatic: bool,
    background: Color,
    style: Option<ComputedStyle>,
    pointer: bool,
}

impl Paint {
    fn new(style: Option<&ComputedStyle>) -> Self {
        let get = |key| style.map(|s| s.get(key)).unwrap_or_default();
        let name = get("animation-name");
        let hidden = get("display") == "none" || get("visibility") == "hidden";
        let alpha = if hidden {
            0.
        } else {
            get("opacity").parse::<f32>().unwrap_or(1.).clamp(0., 1.)
        };
        let active =
            get("display") != "none" && name.split(',').any(|n| !matches!(n.trim(), "" | "none"));
        Self {
            alpha,
            z: get("z-index").parse().unwrap_or(0),
            duration: if active {
                milliseconds(&get("animation-duration"))
            } else {
                0.
            },
            delay: if active {
                milliseconds(&get("animation-delay"))
            } else {
                0.
            },
            paused: active
                && get("animation-play-state")
                    .split(',')
                    .any(|s| s.trim() == "paused"),
            automatic: active && name.starts_with("-ua-view-transition"),
            pointer: !hidden && get("pointer-events") != "none",
            style: style.cloned(),
            background: catpaw_paint::canvas::parse_color(&get("background-color"))
                .unwrap_or(Color::TRANSPARENT),
        }
    }

    /// Apply the pseudo-element's author sizing and displacement. The
    /// generated group transform includes the new element's coordinates,
    /// which are already present in the sampled geometry.
    fn place(&self, rect: Rect, group: Option<Rect>) -> Rect {
        let Some(style) = &self.style else {
            return rect;
        };
        let length = |key: &str, basis: f32, default: f32| {
            let v = style.get(key);
            if let Some(amount) = v.strip_suffix('%') {
                amount.parse::<f32>().map_or(default, |p| p * basis / 100.)
            } else {
                v.strip_suffix("px")
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(default)
            }
        };
        let mut output = Rect::new(
            rect.x + length("left", rect.width, 0.) + length("margin-left", rect.width, 0.),
            rect.y + length("top", rect.height, 0.) + length("margin-top", rect.width, 0.),
            length("width", rect.width, rect.width),
            length("height", rect.height, rect.height),
        );
        if let Some(base) = group {
            output.x -= base.x;
            output.y -= base.y;
        }
        let reference = Rect::new(0., 0., output.width, output.height);
        if let Some(m) =
            catpaw_layout::LayoutTree::transform_about(style.values(), reference, |_| None)
        {
            output.x += m.m41;
            output.y += m.m42;
            if m.m12 == 0. && m.m21 == 0. {
                output.width *= m.m11;
                output.height *= m.m22;
            }
        }
        output
    }
    /// Paint pseudo-element backgrounds and borders and return the content
    /// box in which the image or child pseudo-elements are positioned.
    fn fill(&self, canvas: &mut Pixmap, rect: Rect, scale: f32) -> Rect {
        let mut draw = |color: Color, area: Rect| {
            if color.alpha() == 0. {
                return;
            }
            let Some(r) = catpaw_paint::tiny_skia::Rect::from_xywh(
                area.x * scale,
                area.y * scale,
                area.width * scale,
                area.height * scale,
            ) else {
                return;
            };
            let mut paint = catpaw_paint::tiny_skia::Paint::default();
            paint.set_color(color);
            canvas.fill_rect(r, &paint, Transform::identity(), None);
        };
        let Some(style) = self.style.as_ref() else {
            return rect;
        };
        let len = |key: &str| {
            style
                .get(key)
                .strip_suffix("px")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.)
        };
        let edges = ["left", "top", "right", "bottom"];
        let [l, t, r, b] = edges.map(|n| len(&format!("border-{n}-width")));
        let [pl, pt, pr, pb] = edges.map(|n| len(&format!("padding-{n}")));
        let outer = if style.get("box-sizing") == "border-box" {
            rect
        } else {
            Rect::new(
                rect.x,
                rect.y,
                rect.width + l + r + pl + pr,
                rect.height + t + b + pt + pb,
            )
        };
        draw(self.background, outer);
        if l + t + r + b > 0. {
            let bars = [
                Rect::new(outer.x, outer.y, l, outer.height),
                Rect::new(outer.x, outer.y, outer.width, t),
                Rect::new(outer.right() - r, outer.y, r, outer.height),
                Rect::new(outer.x, outer.bottom() - b, outer.width, b),
            ];
            for (name, bar) in edges.into_iter().zip(bars) {
                if let Some(color) =
                    catpaw_paint::canvas::parse_color(&style.get(&format!("border-{name}-color")))
                {
                    draw(color, bar);
                }
            }
        }
        Rect::new(
            outer.x + l + pl,
            outer.y + t + pt,
            (outer.width - l - r - pl - pr).max(0.),
            (outer.height - t - b - pt - pb).max(0.),
        )
    }

    fn fitted(&self, rect: Rect, intrinsic: Rect) -> Rect {
        let Some(style) = self.style.as_ref() else {
            return rect;
        };
        let sx = rect.width / intrinsic.width;
        let sy = rect.height / intrinsic.height;
        let scale = match style.get("object-fit").as_str() {
            "none" => 1.,
            "contain" => sx.min(sy),
            "cover" => sx.max(sy),
            "scale-down" => sx.min(sy).min(1.),
            _ => return rect,
        };
        let (w, h) = (intrinsic.width * scale, intrinsic.height * scale);
        let position = style.get("object-position");
        let mut values = position.split_whitespace();
        let mut coord = |space: f32| {
            let v = values.next().unwrap_or("50%");
            if let Some(value) = v.strip_suffix("px") {
                value.parse::<f32>().unwrap_or(0.)
            } else {
                v.strip_suffix('%')
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(50.)
                    * 0.01
                    * space
            }
        };
        Rect::new(
            rect.x + coord(rect.width - w),
            rect.y + coord(rect.height - h),
            w,
            h,
        )
    }

    fn fraction(&self, elapsed: f64) -> f32 {
        if self.duration <= 0. {
            return 1.;
        }
        let t = if self.paused { 0. } else { elapsed };
        ((t - self.delay) / self.duration).clamp(0., 1.) as f32
    }
}

struct Group {
    old: Option<usize>,
    new: Option<Participant>,
    container: Paint,
    pair: Paint,
    outgoing: Paint,
    incoming: Paint,
}

pub(super) struct Scene {
    cross_document: bool,
    old: Vec<(Participant, Pixmap)>,
    named: HashSet<NodeId>,
    groups: Vec<Group>,
    root_style: Option<Paint>,
}

impl Scene {
    pub fn bytes(&self) -> usize {
        self.old.iter().map(|(_, map)| map.data().len()).sum()
    }

    pub fn capture(page: &PageState, root: NodeId, remaining: usize, cost: usize) -> Option<Self> {
        Self::snapshot(page, root, remaining, cost, false)
    }

    pub fn snapshot(
        page: &PageState,
        root: NodeId,
        remaining: usize,
        cost: usize,
        cross_document: bool,
    ) -> Option<Self> {
        let list = participants(page, root, cross_document);
        if list.len() > 32 || cost.checked_mul(list.len() + 2)? > remaining {
            return None;
        }
        let named = list.iter().filter_map(|p| p.owner).collect();
        let old = list
            .into_iter()
            .map(|mut p| {
                let pixels = layout::render_part(page, p.owner, &named);
                // A document cannot retain or look up the previous
                // document's node identities.
                if cross_document {
                    p.owner = None;
                }
                (p, pixels)
            })
            .collect();
        Some(Self {
            cross_document,
            old,
            named: HashSet::new(),
            groups: vec![],
            root_style: None,
        })
    }

    /// A negative duration indicates a paused effect. It stays active until
    /// resumed, replaced or skipped instead of expiring on the normal timer.
    pub fn play(&mut self, page: &PageState, root: NodeId) -> Option<f64> {
        let current = participants(page, root, self.cross_document);
        if current.len() > 32 {
            return None;
        }
        let rules = Rules::new(page);
        if self.old.len() <= 1
            && current.len() <= 1
            && !rules.has_pseudos()
            && !self.old.iter().any(|(m, _)| m.owner.is_some())
            && !current.iter().any(|m| m.owner.is_some())
        {
            return None;
        }
        self.named = current.iter().filter_map(|p| p.owner).collect();
        self.root_style = Some(Paint::new(
            rules
                .style(page, root, &Target::new(Kind::Root, ""), None)
                .as_ref(),
        ));
        let mut names = self
            .old
            .iter()
            .map(|(p, _)| p.name.clone())
            .collect::<Vec<_>>();
        for item in &current {
            if !names.contains(&item.name) {
                names.push(item.name.clone())
            }
        }
        let mut duration = 0f64;
        let mut paused = false;
        for name in names {
            let old = self.old.iter().position(|(p, _)| p.name == name);
            let new = current.iter().find(|p| p.name == name).cloned();
            let meta = new.as_ref().or_else(|| old.map(|i| &self.old[i].0))?;
            let mut selector = Target::new(Kind::Group, &name);
            selector.classes = meta.classes.clone();
            selector.rect = Some(meta.rect);
            let container = rules.style(
                page,
                root,
                &selector,
                self.root_style.as_ref().and_then(|s| s.style.as_ref()),
            );
            selector.kind = Kind::Pair;
            let pair = rules.style(page, root, &selector, container.as_ref());
            selector.only = old.is_none() || new.is_none();
            selector.kind = Kind::Old;
            let outgoing = old.and_then(|_| rules.style(page, root, &selector, pair.as_ref()));
            selector.kind = Kind::New;
            let incoming = new
                .as_ref()
                .and_then(|_| rules.style(page, root, &selector, pair.as_ref()));
            let group = Group {
                old,
                new,
                container: Paint::new(container.as_ref()),
                pair: Paint::new(pair.as_ref()),
                outgoing: Paint::new(outgoing.as_ref()),
                incoming: Paint::new(incoming.as_ref()),
            };
            for paint in [
                &group.container,
                &group.pair,
                &group.outgoing,
                &group.incoming,
            ] {
                duration = duration.max(paint.duration + paint.delay);
                paused |= paint.paused && paint.duration > 0.;
            }
            self.groups.push(group);
        }
        self.groups.sort_by_key(|g| g.container.z);
        Some(if paused { -1. } else { duration })
    }

    pub fn bounds(&self, name: &str) -> Option<Rect> {
        self.groups.iter().find_map(|g| {
            let entry = g.new.as_ref().or_else(|| g.old.map(|i| &self.old[i].0))?;
            (entry.name == name).then_some(entry.rect)
        })
    }

    fn sample_rect(&self, group: &Group, elapsed: f64) -> Option<Rect> {
        let old = group.old.map(|index| &self.old[index]);
        let new = group.new.as_ref();
        let base = new.or_else(|| old.map(|p| &p.0))?;
        let from = old.map_or(base.rect, |p| p.0.rect);
        let to = new.map_or(from, |p| p.rect);
        let progress = if group.container.automatic {
            group.container.fraction(elapsed)
        } else {
            1.
        };
        let mix = |a: f32, b: f32| a + (b - a) * progress;
        let rect = Rect::new(
            mix(from.x, to.x),
            mix(from.y, to.y),
            mix(from.width, to.width),
            mix(from.height, to.height),
        );
        Some(group.container.place(rect, Some(base.rect)))
    }

    pub fn retarget_hits(
        &self,
        dom: &catpaw_dom::Dom,
        root: NodeId,
        elapsed: f64,
        x: f32,
        y: f32,
        hits: &mut Vec<NodeId>,
    ) {
        let Some(overlay) = &self.root_style else {
            return;
        };
        let root_named = self
            .groups
            .iter()
            .any(|g| g.new.as_ref().is_some_and(|p| p.owner.is_none()));
        hits.retain(|n| {
            *n == root
                || (!root_named
                    && !std::iter::once(*n)
                        .chain(dom.ancestors(*n))
                        .any(|e| self.named.contains(&e)))
        });
        if overlay.pointer
            || self.groups.iter().rev().any(|group| {
                let Some(rect) = self.sample_rect(group, elapsed) else {
                    return false;
                };
                let pair = group.pair.place(rect, None);
                group.container.pointer && rect.contains(x, y)
                    || group.pair.pointer && pair.contains(x, y)
                    || group.old.is_some()
                        && group.outgoing.pointer
                        && group.outgoing.place(pair, None).contains(x, y)
                    || group.new.is_some()
                        && group.incoming.pointer
                        && group.incoming.place(pair, None).contains(x, y)
            })
        {
            hits.retain(|n| *n != root);
            hits.insert(0, root);
        }
    }

    pub fn active(&self) -> bool {
        self.root_style.is_some()
    }

    pub fn obscured(&self, page: &PageState) -> bool {
        let dom = page.dom.borrow();
        self.named.iter().any(|&node| {
            !dom.contains(node)
                || !dom.is_connected(node)
                || std::iter::once(node)
                    .chain(dom.ancestors(node))
                    .filter(|&n| dom.is_element(n))
                    .any(|n| {
                        stylesheets::computed_value(page, n, None, "content-visibility") == "hidden"
                            || stylesheets::computed_value(page, n, None, "display") == "none"
                    })
        })
    }

    pub fn composite(&self, page: &PageState, elapsed: f64, surface: &mut Pixmap) -> bool {
        let Some(overlay) = &self.root_style else {
            return false;
        };
        let Some(mut scratch) = Pixmap::new(surface.width(), surface.height()) else {
            return false;
        };
        let scale = page.config.device_pixel_ratio as f32;
        surface.fill(Color::WHITE);
        if !self
            .groups
            .iter()
            .any(|g| g.new.as_ref().is_some_and(|p| p.owner.is_none()))
        {
            let live = layout::render_part(page, None, &self.named);
            surface.draw_pixmap(
                0,
                0,
                live.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
        let overlay_box = overlay.fill(
            surface,
            Rect::new(
                0.,
                0.,
                surface.width() as f32 / scale,
                surface.height() as f32 / scale,
            ),
            scale,
        );
        for group in &self.groups {
            let opacity = group.container.alpha * group.pair.alpha * overlay.alpha;
            if opacity == 0. {
                continue;
            }
            let old = group.old.map(|index| &self.old[index]);
            let new = group.new.as_ref();
            let Some(base) = new.or_else(|| old.map(|p| &p.0)) else {
                continue;
            };
            let rect = self
                .sample_rect(group, elapsed)
                .unwrap_or(base.rect)
                .translate(overlay_box.x, overlay_box.y);
            scratch.fill(Color::TRANSPARENT);
            let rect = group.container.fill(&mut scratch, rect, scale);
            let rect = group.pair.place(rect, None);
            let rect = group.pair.fill(&mut scratch, rect, scale);
            let mut draw = |meta: &Participant, pixels: &Pixmap, paint: &Paint, entering: bool| {
                let mut alpha = paint.alpha;
                if paint.automatic {
                    let phase = paint.fraction(elapsed);
                    alpha *= if entering { phase } else { 1. - phase };
                }
                if alpha <= 0. {
                    return;
                }
                let rect = paint.place(rect, None);
                let rect = paint.fill(&mut scratch, rect, scale);
                if meta.rect.width <= 0. || meta.rect.height <= 0. {
                    return;
                }
                let rect = paint.fitted(rect, meta.rect);
                let sx = rect.width / meta.rect.width;
                let sy = rect.height / meta.rect.height;
                let transform = Transform::from_row(
                    sx,
                    0.,
                    0.,
                    sy,
                    (rect.x - meta.rect.x * sx) * scale,
                    (rect.y - meta.rect.y * sy) * scale,
                );
                let mode = if entering && paint.automatic && group.old.is_some() {
                    BlendMode::Plus
                } else {
                    BlendMode::SourceOver
                };
                scratch.draw_pixmap(
                    0,
                    0,
                    pixels.as_ref(),
                    &PixmapPaint {
                        opacity: alpha,
                        blend_mode: mode,
                        ..Default::default()
                    },
                    transform,
                    None,
                );
            };
            if let Some((meta, image)) = old {
                draw(meta, image, &group.outgoing, false);
            }
            if let Some(meta) = new
                && group.incoming.alpha > 0.
            {
                let pixels = layout::render_part(page, meta.owner, &self.named);
                draw(meta, &pixels, &group.incoming, true);
            }
            surface.draw_pixmap(
                0,
                0,
                scratch.as_ref(),
                &PixmapPaint {
                    opacity,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
        true
    }
}
