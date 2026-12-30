//! Window idle tasks sit behind active work and run one callback per checkpoint.
//! A new request cannot rejoin the idle period currently being dispatched.
use crate::{
    page::{Cx, PageState},
    settle::{self, Initiator},
};
use catpaw_js::{Callback, Value};
use indexmap::IndexMap;

#[derive(Default)]
pub(crate) struct Queue {
    next: u32,
    callbacks: IndexMap<u32, Entry>,
    until: f64,
    generation: u64,
    active: bool,
}

struct Entry {
    cb: Callback,
    expires: f64,
    generation: u64,
}

pub fn request(page: &PageState, cb: Callback, timeout: u32) -> u32 {
    let mut q = page.idle.borrow_mut();
    loop {
        q.next = q.next.wrapping_add(1).max(1);
        if !q.callbacks.contains_key(&q.next) {
            break;
        }
    }
    let id = q.next;
    let expires = if timeout == 0 {
        f64::INFINITY
    } else {
        page.clock.peek() + f64::from(timeout)
    };
    let generation = q.generation + u64::from(q.active);
    q.callbacks.insert(
        id,
        Entry {
            cb,
            expires,
            generation,
        },
    );
    id
}

pub fn cancel(page: &PageState, id: u32) {
    page.idle.borrow_mut().callbacks.shift_remove(&id);
}

fn boundary(page: &PageState, now: f64) -> f64 {
    let mut end = now + 50.0;
    if let Some(t) = page.raf.borrow().next_deadline() {
        end = end.min(t)
    }
    if let Some(t) = page.timers.borrow().next_deadline() {
        end = end.min(t)
    }
    if !page.tasks.borrow().is_empty() {
        end = now
    }
    end
}

pub fn remaining(page: &PageState, end: f64) -> f64 {
    let now = page.clock.now();
    (end.min(boundary(page, now)) - now).clamp(0.0, 50.0)
}

pub(crate) fn wakeup(page: &PageState) -> Option<f64> {
    let q = page.idle.borrow();
    if q.callbacks.is_empty() || page.frames.unloading() {
        return None;
    }
    Some(q.callbacks.values().fold(q.until, |a, t| a.min(t.expires)))
}

pub(crate) fn run(cx: &mut Cx<'_>, idle: bool) -> bool {
    let page = cx.page;
    let (cb, end) = {
        let mut q = page.idle.borrow_mut();
        if q.callbacks.is_empty() || page.frames.unloading() {
            return false;
        }
        let now = page.clock.peek();
        let expired = q
            .callbacks
            .iter()
            .filter(|(_, x)| x.expires <= now)
            .min_by(|(_, a), (_, b)| a.expires.total_cmp(&b.expires))
            .map(|(&id, _)| id);
        if let Some(id) = expired {
            (q.callbacks.shift_remove(&id).unwrap().cb, 0.0)
        } else {
            if !idle {
                return false;
            }
            if q.until <= now {
                q.generation += 1;
                q.until = boundary(page, now);
            } else {
                q.until = q.until.min(boundary(page, now));
            }
            if q.until <= now || q.callbacks.first().unwrap().1.generation > q.generation {
                return false;
            }
            (q.callbacks.shift_remove_index(0).unwrap().1.cb, q.until)
        }
    };
    page.idle.borrow_mut().active = true;
    settle::with_initiator(page, Initiator::Task("idle callback"), || {
        if let Err(e) = cx
            .script
            .call(&cb, &Value::Undefined, &[Value::Number(end)])
        {
            cx.report_exception(&e)
        }
        cx.checkpoint();
    });
    let mut q = page.idle.borrow_mut();
    q.active = false;
    if q.callbacks.is_empty() {
        q.until = 0.0
    }
    true
}
