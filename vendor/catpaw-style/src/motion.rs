//! Sample CSS keyframes and transitions against the document clock. A capture
//! builds its own style tree, so copy timing and transition values, never
//! element style slots or locks, from the interactive document.
use crate::StyleEngine;
use catpaw_dom::{Dom, NodeId};
use slotmap::KeyData;
use style::animation::{AnimationSetKey, AnimationState, KeyframesIterationState, Transition};
use style_traits::ToCss;

pub struct AnimationInfo {
    pub pseudo: String,
    pub node: NodeId,
    pub slot: usize,
    pub keyframes: Vec<(f64, String, String)>,
    pub script_id: Option<u32>,
    pub name: String,
    pub direction: String,
    pub fill: String,
    pub easing: String,
    pub transition: bool,
    pub start_ms: f64,
    pub duration_ms: f64,
    pub delay_ms: f64,
    pub iterations: f64,
    pub paused_at: Option<f64>,
}

pub struct AnimationControl {
    pub elapsed: Option<f64>,
    pub paused: bool,
    pub override_play_state: bool,
}

struct ClockState {
    override_play_state: bool,
    scripted: Option<style::animation::Animation>,
    start: f64,
    state: AnimationState,
    iteration: KeyframesIterationState,
}
pub struct AnimationSnapshot {
    time: f64,
    values: Vec<(AnimationSetKey, Vec<ClockState>, Vec<Transition>)>,
}

fn node(key: &AnimationSetKey) -> NodeId {
    KeyData::from_ffi(key.node.0 as u64).into()
}

fn serialize_frames(
    steps: Vec<(
        f64,
        style::values::computed::TimingFunction,
        style::properties::PropertyDeclarationBlock,
    )>,
) -> Vec<(f64, String, String)> {
    steps
        .into_iter()
        .map(|(offset, timing, block)| {
            let mut css = style_traits::CssStringWriter::new();
            let _ = block.to_css(&mut css);
            (offset, timing.to_css_string(), css.to_string())
        })
        .collect()
}

impl StyleEngine {
    /// A negative answer lets disconnected fragment transfers avoid a
    /// removal check on every child when no animation sets exist.
    pub fn has_effect_sets(&self) -> bool {
        !self.animations.sets.read().is_empty()
    }

    /// Ordinary removal interrupts CSS effects even if script inserts
    /// the same subtree again before the next style flush. Atomic moves
    /// deliberately bypass the DOM removal steps.
    pub fn detach_css_effects(&mut self, dom: &Dom, root: NodeId) {
        if !self.has_effect_sets() {
            return;
        }
        let mut sets = self.animations.sets.write();
        sets.retain(|key, set| {
            let id = node(key);
            if !dom.contains(id) {
                return false;
            }
            if dom.shadow_including_root(id) == root {
                set.transitions.clear();
                set.animations.retain(|effect| effect.script_id.is_some());
                return !set.animations.is_empty();
            }
            true
        });
    }

    pub fn sample_time(&mut self, dom: &Dom, time: f64) -> bool {
        if self.animation_time == time {
            return false;
        }
        self.animation_time = time;
        let mut targets = Vec::new();
        {
            let mut sets = self.animations.sets.write();
            sets.retain(|key, set| {
                let el = node(key);
                if !dom.contains(el) || !dom.is_connected(el) {
                    return false;
                }
                if !set.needs_animation_ticks() {
                    return true;
                }
                for anim in &mut set.animations {
                    if anim.state == AnimationState::Pending && time >= anim.started_at {
                        anim.state = AnimationState::Running;
                    }
                    if anim.state == AnimationState::Running && anim.duration > 0. {
                        let count = ((time - anim.started_at) / anim.duration).floor();
                        if count >= 1. && count.is_finite() {
                            anim.iterate_by(count);
                        }
                    }
                }
                for (slot, tr) in set.transitions.iter_mut().enumerate() {
                    if tr.state == AnimationState::Pending && time >= tr.start_time {
                        tr.state = AnimationState::Running;
                    }
                    if tr.state == AnimationState::Running && tr.has_ended(time) {
                        // Stylo prunes finished transitions during restyle.
                        // A seek can cross both boundaries between event
                        // loop turns, before the dispatcher saw any effect.
                        if let Some(queue) = self.finished_transitions.get_mut() {
                            queue.push(transition_info(
                                el,
                                key.pseudo_element
                                    .as_ref()
                                    .map(cssparser::ToCss::to_css_string)
                                    .unwrap_or_default(),
                                slot,
                                tr,
                            ));
                        }
                        tr.state = AnimationState::Finished;
                    }
                }
                targets.push(el);
                true
            });
        }
        for &target in &targets {
            self.restyle_subtree(dom, target);
        }
        !targets.is_empty()
    }

    pub fn animation_info(&self) -> Vec<AnimationInfo> {
        self.timings(false)
    }

    /// Keep final samples between dispatcher turns, even when several
    /// style flushes advance the clock before a callback can run.
    pub fn observe_transition_events(&self) {
        self.finished_transitions
            .borrow_mut()
            .get_or_insert_with(Vec::new);
    }

    /// Include final samples and pseudo-elements for event delivery.
    /// Event timing never needs serialized keyframe declaration blocks.
    pub fn event_timings(&self) -> Vec<AnimationInfo> {
        let mut result = self.timings(true);
        let finished = self
            .finished_transitions
            .replace(Some(Vec::new()))
            .unwrap_or_default();
        if !finished.is_empty() {
            let mut seen: std::collections::HashSet<_> = result
                .iter()
                .filter(|a| a.transition)
                .map(|a| (a.node, a.pseudo.clone(), a.name.clone()))
                .collect();
            result.extend(
                finished
                    .into_iter()
                    .filter(|a| seen.insert((a.node, a.pseudo.clone(), a.name.clone()))),
            );
        }
        result
    }

    fn timings(&self, events: bool) -> Vec<AnimationInfo> {
        let mut result = Vec::new();
        let sets = self.animations.sets.read();
        for (key, set) in sets.iter() {
            if !events && key.pseudo_element.is_some() {
                continue;
            }
            let node = node(key);
            let pseudo = key
                .pseudo_element
                .as_ref()
                .map(cssparser::ToCss::to_css_string)
                .unwrap_or_default();
            for (slot, a) in set.animations.iter().enumerate() {
                if a.state == AnimationState::Canceled
                    || (events && a.script_id.is_some())
                    || !events
                        && (a.state == AnimationState::Finished
                            || (a.script_id.is_none()
                                && a.has_ended(self.animation_time)
                                && !matches!(
                                    a.fill_mode.to_css_string().as_str(),
                                    "both" | "forwards"
                                )))
                {
                    continue;
                }
                let (iter, total) = match a.iteration_state {
                    KeyframesIterationState::Finite(n, max) => (n, max),
                    KeyframesIterationState::Infinite(n) => (n, f64::INFINITY),
                };
                result.push(AnimationInfo {
                    pseudo: pseudo.clone(),
                    node,
                    slot,
                    script_id: a.script_id,
                    keyframes: if !events && a.script_id.is_none() {
                        serialize_frames(a.resolved_steps())
                    } else {
                        vec![]
                    },
                    name: a.name.to_string(),
                    direction: a.direction.to_css_string(),
                    fill: a.fill_mode.to_css_string(),
                    // Keyframe animation easing belongs to the individual
                    // keyframe segments rather than the overall effect.
                    easing: "linear".into(),
                    transition: false,
                    start_ms: (a.started_at - a.delay - iter * a.duration) * 1000.,
                    duration_ms: a.duration * 1000.,
                    delay_ms: a.delay * 1000.,
                    iterations: total,
                    paused_at: match a.state {
                        AnimationState::Paused(p) => {
                            Some(((p + iter) * a.duration + a.delay) * 1000.)
                        }
                        _ => None,
                    },
                });
            }
            for (slot, t) in set.transitions.iter().enumerate() {
                if t.state == AnimationState::Canceled
                    || !events && t.state == AnimationState::Finished
                {
                    continue;
                }
                let mut info = transition_info(node, pseudo.clone(), slot, t);
                if !events {
                    info.keyframes = serialize_frames(t.resolved_steps());
                    info.easing = self
                        .primary_style(node)
                        .map(|s| {
                            s.get_ui()
                                .transition_timing_function_mod(slot)
                                .to_css_string()
                        })
                        .unwrap_or_else(|| "linear".into());
                }
                result.push(info);
            }
        }
        result
    }

    /// Seek or pause a style-generated effect. Times exposed to script
    /// are milliseconds relative to the start, including the delay.
    pub fn control_animation(
        &mut self,
        dom: &Dom,
        element: NodeId,
        slot: usize,
        transition: bool,
        control: AnimationControl,
    ) -> bool {
        let AnimationControl {
            elapsed,
            paused,
            override_play_state,
        } = control;
        let now = self.animation_time;
        let mut sets = self.animations.sets.write();
        let Some((_, set)) = sets
            .iter_mut()
            .find(|(key, _)| key.pseudo_element.is_none() && node(key) == element)
        else {
            return false;
        };
        if transition {
            let Some(t) = set.transitions.get_mut(slot) else {
                return false;
            };
            if let Some(ms) = elapsed {
                let pos = ms / 1000. - t.delay;
                t.start_time = now - pos;
                t.state = if paused {
                    AnimationState::Paused(pos / t.property_animation.duration.max(f64::EPSILON))
                } else {
                    AnimationState::Running
                };
            } else {
                t.state = AnimationState::Canceled;
            }
        } else {
            let Some(a) = set.animations.get_mut(slot) else {
                return false;
            };
            if let Some(ms) = elapsed {
                a.override_play_state |= override_play_state;
                a.seek(now, ms / 1000., paused);
            } else {
                a.state = AnimationState::Canceled;
            }
        }
        set.dirty = true;
        drop(sets);
        self.restyle_subtree(dom, element);
        true
    }

    pub fn animation_snapshot(&self) -> Option<AnimationSnapshot> {
        let sets = self.animations.sets.read();
        if sets.is_empty() {
            return None;
        }
        Some(AnimationSnapshot {
            time: self.animation_time,
            values: sets
                .iter()
                .map(|(key, set)| {
                    (
                        key.clone(),
                        set.animations
                            .iter()
                            .map(|a| ClockState {
                                override_play_state: a.override_play_state,
                                start: a.started_at,
                                state: a.state.clone(),
                                iteration: a.iteration_state.clone(),
                                scripted: a.script_id.map(|_| a.clone()),
                            })
                            .collect(),
                        set.transitions.clone(),
                    )
                })
                .collect(),
        })
    }

    pub fn use_snapshot(&mut self, dom: &Dom, snapshot: &AnimationSnapshot) {
        self.animation_time = snapshot.time;
        {
            let mut sets = self.animations.sets.write();
            for (key, states, transitions) in &snapshot.values {
                let set = sets.entry(key.clone()).or_default();
                set.animations.retain(|a| a.script_id.is_none());
                for (a, state) in set
                    .animations
                    .iter_mut()
                    .zip(states.iter().filter(|s| s.scripted.is_none()))
                {
                    a.override_play_state = state.override_play_state;
                    a.started_at = state.start;
                    a.state = state.state.clone();
                    a.iteration_state = state.iteration.clone();
                }
                set.animations
                    .extend(states.iter().filter_map(|s| s.scripted.clone()));
                set.transitions.clone_from(transitions);
                set.dirty = true;
            }
        }
        for (key, _, _) in &snapshot.values {
            if dom.contains(node(key)) {
                self.restyle_subtree(dom, node(key));
            }
        }
        self.restyle(dom);
    }
}

fn transition_info(node: NodeId, pseudo: String, slot: usize, t: &Transition) -> AnimationInfo {
    AnimationInfo {
        node,
        pseudo,
        slot,
        script_id: None,
        keyframes: vec![],
        name: t.property_animation.property_id().to_css_string(),
        transition: true,
        direction: "normal".into(),
        fill: "backwards".into(),
        easing: String::new(),
        start_ms: (t.start_time - t.delay) * 1000.,
        duration_ms: t.property_animation.duration * 1000.,
        delay_ms: t.delay * 1000.,
        iterations: 1.,
        paused_at: match t.state {
            AnimationState::Paused(p) => {
                Some((p * t.property_animation.duration + t.delay) * 1000.)
            }
            _ => None,
        },
    }
}
