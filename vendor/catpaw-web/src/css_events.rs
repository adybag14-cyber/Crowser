//! Dispatch CSS animation and transition events from the document timeline.
//! Only request extra wakeups once a relevant listener exists.
use crate::{
    event_loop::{self, TimerAction},
    events::{self, Event, EventData},
    page::{Cx, PageState},
    stylesheets,
};
use catpaw_dom::NodeId;
use catpaw_js::EventTargetRef;
use catpaw_style::AnimationInfo;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Hash, Eq, PartialEq, Clone)]
struct Key {
    node: NodeId,
    slot: usize,
    transition: bool,
    name: String,
    pseudo: String,
}

struct Previous {
    effect: AnimationInfo,
    elapsed: f64,
    ended: bool,
}

#[derive(Default)]
pub(crate) struct Timeline {
    active: Cell<bool>,
    svg: Cell<bool>,
    iterations: Cell<bool>,
    timer: Cell<Option<i32>>,
    effects: RefCell<HashMap<Key, Previous>>,
}

pub(crate) fn observe(page: &PageState, name: &str) {
    match name {
        "beginEvent" => {
            page.motion.svg.set(true);
            return;
        }
        "contentvisibilityautostatechange" => {
            crate::layout::watch_visibility(page);
            return;
        }
        "animationiteration" | "webkitAnimationIteration" => page.motion.iterations.set(true),
        "webkitAnimationStart" | "webkitAnimationEnd" | "webkitTransitionEnd" => {}
        "animationstart" | "animationend" | "animationcancel" | "transitionrun"
        | "transitionstart" | "transitionend" | "transitioncancel" => {}
        _ => return,
    }
    if !page.motion.active.replace(true) {
        stylesheets::with_engine(page, |engine, _| engine.observe_transition_events());
    }
}

struct Change {
    key: Key,
    kind: &'static str,
    elapsed: f64,
}
impl Change {
    fn dispatch(self, cx: &mut Cx<'_>) {
        let key = self.key;
        if !cx.dom().contains(key.node) {
            return;
        }
        let mut event = Event::new(self.kind, true, false, cx.page.clock.peek());
        event.trusted = true;
        event.data = EventData::Motion {
            transition: key.transition,
            name: key.name,
            pseudo: key.pseudo,
            elapsed: self.elapsed.max(0.) / 1000.,
        };
        let event = cx.page.alloc(event);
        events::dispatch(cx, EventTargetRef::Node(key.node), event);
    }
}

fn elapsed(effect: &AnimationInfo, now: f64) -> f64 {
    effect.paused_at.unwrap_or(now - effect.start_ms) - effect.delay_ms
}

fn total(effect: &AnimationInfo) -> f64 {
    if effect.duration_ms == 0. {
        0.
    } else {
        effect.duration_ms * effect.iterations
    }
}

fn removed(key: Key, prior: Previous, now: f64, changes: &mut Vec<Change>) {
    if prior.ended {
        return;
    }
    let active = elapsed(&prior.effect, now);
    let limit = total(&prior.effect);
    let kind = match (key.transition, active + 0.001 >= limit) {
        (true, true) => "transitionend",
        (true, false) => "transitioncancel",
        (false, true) => "animationend",
        (false, false) => "animationcancel",
    };
    changes.push(Change {
        key,
        kind,
        elapsed: active.min(limit),
    });
}

pub(crate) fn update(cx: &mut Cx<'_>) -> bool {
    let page = cx.page;
    let timeline = &page.motion;
    if timeline.svg.get() && crate::svg_motion::dispatch_begins(cx) {
        return true;
    }
    if !timeline.active.get() || crate::view_transitions::holding(page) {
        return false;
    }
    let now = page.clock.peek();
    let samples = stylesheets::with_styles(page, |engine, _| engine.event_timings());
    let mut previous = timeline.effects.take();
    let mut next = HashMap::new();
    let mut changes = Vec::new();
    let mut wait = f64::INFINITY;
    for effect in samples {
        let key = Key {
            node: effect.node,
            slot: effect.slot,
            transition: effect.transition,
            name: effect.name.clone(),
            pseudo: effect.pseudo.clone(),
        };
        let mut prior = previous.remove(&key);
        if prior.as_ref().is_some_and(|p| {
            p.effect.paused_at.is_none()
                && effect.paused_at.is_none()
                && (p.effect.start_ms - effect.start_ms).abs() > 0.01
        }) {
            removed(key.clone(), prior.take().unwrap(), now, &mut changes);
        }
        let time = elapsed(&effect, now);
        let limit = total(&effect);
        let starting = (-effect.delay_ms).max(0.).min(limit);
        let previous_time = prior.as_ref().map_or(f64::NEG_INFINITY, |p| p.elapsed);
        if effect.transition && prior.is_none() {
            changes.push(Change {
                key: key.clone(),
                kind: "transitionrun",
                elapsed: starting,
            });
        }
        if time >= 0. && previous_time < 0. {
            let kind = if effect.transition {
                "transitionstart"
            } else {
                "animationstart"
            };
            changes.push(Change {
                key: key.clone(),
                kind,
                elapsed: starting,
            });
        }
        let ended = time >= limit;
        if ended && prior.as_ref().is_none_or(|p| !p.ended) {
            let kind = if effect.transition {
                "transitionend"
            } else {
                "animationend"
            };
            changes.push(Change {
                key: key.clone(),
                kind,
                elapsed: limit,
            });
        } else if !effect.transition
            && !ended
            && time >= 0.
            && previous_time >= 0.
            && effect.duration_ms > 0.
        {
            let iteration = (time / effect.duration_ms).floor();
            if iteration > (previous_time / effect.duration_ms).floor() {
                changes.push(Change {
                    key: key.clone(),
                    kind: "animationiteration",
                    elapsed: iteration * effect.duration_ms,
                });
            }
        }
        if effect.paused_at.is_none() && !ended {
            if time < 0. {
                wait = wait.min(-time);
            } else {
                wait = wait.min(limit - time);
                if !effect.transition && timeline.iterations.get() && effect.duration_ms > 0. {
                    wait = wait.min(effect.duration_ms - time.rem_euclid(effect.duration_ms));
                }
            }
        }
        next.insert(
            key,
            Previous {
                effect,
                elapsed: time,
                ended,
            },
        );
    }
    for (key, prior) in previous {
        removed(key, prior, now, &mut changes);
    }
    timeline.effects.replace(next);
    if let Some(timer) = timeline.timer.take() {
        event_loop::clear_timer(page, timer);
    }
    if wait.is_finite() {
        let delay = wait.ceil().clamp(1., i32::MAX as f64) as i32;
        let timer = event_loop::set_timer(
            page,
            TimerAction::Native(Rc::new(|cx| cx.page.motion.timer.set(None))),
            delay,
            false,
        );
        timeline.timer.set(Some(timer));
    }
    if changes.is_empty() {
        return false;
    }
    for event in changes {
        event.dispatch(cx);
    }
    cx.checkpoint();
    true
}
