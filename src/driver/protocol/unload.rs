//! Confirm unloading all affected documents before replacing any of them.
//! A manual prompt keeps the original command pending while the WebSocket
//! continues processing commands, including handleUserPrompt.
use super::*;

#[derive(Clone)]
pub(super) struct Pending {
    id: String,
    context: String,
    epoch: u64,
    target: Option<String>,
    reload: bool,
    wait: bool,
}

impl Pending {
    pub(super) fn close(id: String, v: &View) -> Self {
        Self {
            id,
            context: v.id.clone(),
            epoch: v.epoch,
            target: None,
            reload: false,
            wait: false,
        }
    }
    pub(super) fn navigation(
        id: String,
        v: &View,
        target: String,
        reload: bool,
        wait: bool,
    ) -> Self {
        Self {
            target: Some(target),
            reload,
            wait,
            ..Self::close(id, v)
        }
    }
}

fn top_level<'a>(mut item: &'a View, views: &'a [View]) -> Result<&'a View> {
    while let Some(parent) = &item.parent {
        item = view(views, parent)?;
    }
    Ok(item)
}

fn subtree<'a>(item: &View, views: &'a [View]) -> Vec<&'a View> {
    let mut result = Vec::new();
    for child in views.iter().filter(|v| v.tab == item.tab) {
        let mut node = child;
        loop {
            if node.id == item.id {
                result.push(child);
                break;
            }
            let Some(parent) = node
                .parent
                .as_ref()
                .and_then(|id| views.iter().find(|v| v.id == *id))
            else {
                break;
            };
            node = parent;
        }
    }
    result
}

impl Connection {
    pub(super) fn confirm_unload(
        &mut self,
        t: &mut Tools,
        item: &View,
        views: &[View],
        action: Pending,
    ) -> Result<bool> {
        let top = top_level(item, views)?;
        if self.unloads.contains_key(&top.id) {
            return Err(fault(
                "unexpected alert open",
                "Beforeunload prompt already open",
            ));
        }
        let page = t.browser.tab_mut()?.live()?;
        let mut requested = false;
        for child in subtree(item, views) {
            if page.frame_state(child.frame).is_some() {
                requested |=
                    page.input_in(child.frame, |cx| Ok(catpaw_web::frames::request_unload(cx)))?;
            }
        }
        if !requested {
            return Ok(false);
        }
        let policy = self
            .preferences
            .get(&item.user)
            .and_then(|p| p.get("unhandledPromptBehavior"))
            .unwrap_or(&t.webdriver.prompt_behavior);
        // Legacy string policies do not override the beforeunload default.
        let handler = policy
            .get("beforeUnload")
            .or_else(|| policy.get("default"))
            .and_then(V::as_str)
            .unwrap_or("accept")
            .trim_end_matches(" and notify");
        let manual = handler == "ignore";
        let accept = handler == "accept";
        self.emit("browsingContext.userPromptOpened",top,json!({"context":top.id,"userContext":top.user,"type":"beforeunload","message":"","handler":handler}));
        if manual {
            self.deferred_navigation = Some(action.id.clone());
            self.unloads.insert(top.id.clone(), action);
            return Ok(true);
        }
        self.emit_unload_close(top, accept);
        if !accept {
            self.cancel_unload(&mut t.browser, item, views, &action)?;
            return Err(fault(
                "unknown error",
                "Navigation canceled by beforeunload",
            ));
        }
        Ok(false)
    }

    fn emit_unload_close(&mut self, top: &View, accept: bool) {
        self.emit("browsingContext.userPromptClosed",top,json!({"context":top.id,"userContext":top.user,"type":"beforeunload","accepted":accept}));
    }

    fn cancel_unload(
        &mut self,
        b: &mut Browser,
        item: &View,
        views: &[View],
        action: &Pending,
    ) -> Result<()> {
        let page = b.tab_mut()?.live()?;
        for v in subtree(item, views) {
            if let Some(state) = page.frame_state(v.frame) {
                catpaw_web::frames::cancel_unload(state);
            }
        }
        if let Some(url) = &action.target {
            self.emit("browsingContext.navigationFailed",item,json!({"context":item.id,"navigation":action.id,"userContext":item.user,"url":url,"timestamp":events::now()}));
        }
        Ok(())
    }

    pub(super) fn discard_stale_unloads(&mut self, views: &[View]) {
        self.unloads.retain(|_, action| {
            let live = views
                .iter()
                .any(|v| v.id == action.context && v.epoch == action.epoch);
            if !live && let Some(id) = self.navigation_replies.remove(&action.id) {
                self.events
                    .push(response(&id, Err(no_context(&action.context))));
            }
            live
        });
    }

    pub(super) fn answer_unload(
        &mut self,
        b: &mut Browser,
        top: &View,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let accept = flag(p, "accept", true)?;
        optional(p, "userText")?;
        let action = self
            .unloads
            .remove(&top.id)
            .ok_or_else(|| fault("no such alert", "No open dialog"))?;
        self.emit_unload_close(top, accept);
        let nav = action.id.clone();
        let result = (|| {
            let item = view(views, &action.context)?;
            item.select(b)?;
            if !accept {
                self.cancel_unload(b, item, views, &action)?;
                return Err(fault(
                    "unknown error",
                    "Navigation canceled by beforeunload",
                ));
            }
            self.commit_navigation(b, item, action)
        })();
        if self.deferred_navigation.take().is_none()
            && let Some(id) = self.navigation_replies.remove(&nav)
        {
            self.events.push(response(&id, result));
        }
        Ok(json!({}))
    }

    pub(super) fn commit_navigation(
        &mut self,
        b: &mut Browser,
        item: &View,
        action: Pending,
    ) -> Result<V> {
        let Pending {
            id,
            target,
            reload,
            wait,
            ..
        } = action;
        let Some(target) = target else {
            if item.frame.0 == 0 {
                b.close(&item.tab)?;
            } else {
                b.tab_mut()?.live()?.close_popup(item.frame)?;
            }
            return Ok(json!({}));
        };
        let event = |url: &str| json!({"context":item.id,"navigation":id,"url":url,"userContext":item.user,"timestamp":events::now()});
        if item.frame.0 == 0 && !reload && self.intercept_navigation(b, item, &target, &id)? {
            if self.navigation_pending(&id) && wait {
                self.deferred_navigation = Some(id.clone());
            }
            return Ok(json!({"url":target,"navigation":id}));
        }
        let previous = b.config.clone();
        self.settings.navigation(b, item);
        let result = (|| {
            if item.frame.0 != 0 {
                let page = b.tab_mut()?.live()?;
                page.take_events();
                page.goto_in(item.frame, url::Url::parse(&target)?)?;
                // The embedder preserves a blocked frame's browsing
                // context but commits an opaque error document (status 0).
                let failed = page.take_events().iter().any(|event| {
                    matches!(event,
                        catpaw_engine::PageEvent::Navigated{frame,status:0,..}
                        |catpaw_engine::PageEvent::NavigationFailed{frame,..}
                        |catpaw_engine::PageEvent::NavigationBlocked{frame,..}
                        if *frame==item.frame)
                });
                if failed {
                    Err(fault("unknown error", "Frame navigation failed"))
                } else {
                    Ok(())
                }
            } else if reload {
                b.travel(0)
            } else {
                b.goto(&target, None)
            }
        })();
        b.config = previous;
        if let Err(e) = result {
            self.emit("browsingContext.navigationFailed", item, event(&target));
            return Err(fault("unknown error", e.to_string()));
        }
        let url = b
            .tab_mut()?
            .live()?
            .url_of(item.frame)
            .map_or(target, |u| u.to_string());
        self.document_events(b, item, &id);
        self.data_navigation(b, item, &id, &url);
        self.emit("browsingContext.navigationCommitted", item, event(&url));
        let ready = b
            .tab_mut()?
            .live()?
            .frame_state(item.frame)
            .ok_or_else(|| no_context(&item.id))?
            .document_state
            .borrow()
            .ready_state;
        if matches!(
            ready,
            catpaw_web::generated::DocumentReadyState::Interactive
                | catpaw_web::generated::DocumentReadyState::Complete
        ) {
            self.emit("browsingContext.domContentLoaded", item, event(&url));
        }
        if matches!(ready, catpaw_web::generated::DocumentReadyState::Complete) {
            self.emit("browsingContext.load", item, event(&url));
        }
        Ok(json!({"navigation":id,"url":url}))
    }
}
