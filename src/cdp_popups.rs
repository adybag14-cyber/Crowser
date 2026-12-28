//! CDP targets for live auxiliary browsing contexts. A popup retains its
//! own document and directly uses the opener's native browsing-context tree.
use super::*;
use crate::browser::Auxiliary;
use catpaw_engine::FrameId;

impl Connection {
    pub(super) fn target_url(&self) -> Result<url::Url> {
        let tab = self.b.tab()?;
        if let Some(window) = self.b.popups.get(&self.b.current)
            && let crate::page::Content::Live(page) = &tab.content
        {
            return page.url_of(window.frame).context("Popup closed");
        }
        Ok(tab.url.clone())
    }
    pub(super) fn popup_info(&self, id: &str) -> Option<V> {
        let w = self.b.popups.get(id)?;
        let tab = self.b.tabs.get(&w.tab)?;
        let crate::page::Content::Live(page) = &tab.content else {
            return None;
        };
        let state = page.frame_state(w.frame)?;
        let title = crate::read::title(&state.dom.borrow());
        let url = state.url.borrow().to_string();
        let mut info = json!({"type":"page","targetId":id,"url":url,"title":title,
          "browserContextId":self.b.groups.get(id).cloned().unwrap_or_default(),
          "canAccessOpener":state.frames.opener().is_some(),
          "attached":self.attached.values().any(|target|target==id)});
        if let Some(opener) = &w.opener {
            info["openerId"] = json!(opener);
            info["openerFrameId"] = json!(w.parent);
        }
        Some(info)
    }

    pub(super) fn all_targets(&self) -> Vec<String> {
        self.b
            .tabs
            .keys()
            .chain(self.b.popups.keys())
            .cloned()
            .collect()
    }

    pub(super) fn sync_popups(&mut self) -> Result<()> {
        let tab = self.b.owner_id().to_owned();
        let frame_list = self.b.tab_mut()?.live()?.frames();
        let known = self
            .b
            .popups
            .iter()
            .filter_map(|(id, w)| (w.tab == tab).then_some((id.clone(), w.frame)))
            .collect::<Vec<_>>();
        for (target, fid) in &known {
            if !frame_list.iter().any(|f| f.id == *fid && f.popup) {
                self.close(target)?;
            }
        }
        for frame in frame_list.iter().filter(|f| f.popup) {
            if known.iter().any(|(_, id)| *id == frame.id) {
                continue;
            }
            let parent = frame.parent.unwrap_or(FrameId(0));
            let opener_id = known
                .iter()
                .find(|(_, fid)| *fid == parent)
                .map(|(key, _)| key.clone())
                .unwrap_or_else(|| tab.clone());
            let parent_id = if parent.0 == 0 || opener_id != tab {
                opener_id.clone()
            } else {
                format!("{tab}:child:{}", parent.0)
            };
            let (opener, window_name, settings) = {
                let page = self
                    .b
                    .tabs
                    .get_mut(&tab)
                    .context("No opener target")?
                    .live()?;
                let state = page.frame_state(frame.id).context("Popup closed")?;
                let opener = state.frames.opener().is_some().then_some(opener_id.clone());
                let name = state.frames.window_name().unwrap_or_default();
                (opener, name, state.frames.popup_features())
            };
            let mut features = Vec::new();
            if let Some(window) = settings {
                if window.explicit_size {
                    features.push(format!("width={}", window.size.0));
                    features.push(format!("height={}", window.size.1));
                }
                if window.popup {
                    features.push("popup".into());
                }
                if window.noopener {
                    features.push("noopener".into());
                }
                if window.noreferrer {
                    features.push("noreferrer".into());
                }
            }
            self.event("Page.windowOpen",json!({"url":frame.url.as_str(),"windowName":window_name,"windowFeatures":features,"userGesture":settings.is_some_and(|s|s.user_gesture)}));
            let target = self.b.id("popup-");
            let group = self.b.groups.get(&tab).cloned().unwrap_or_default();
            self.b.groups.insert(target.clone(), group);
            self.b.popups.insert(
                target.clone(),
                Auxiliary {
                    tab: tab.clone(),
                    frame: frame.id,
                    opener,
                    parent: parent_id,
                },
            );
            if self.discover {
                self.root(
                    "Target.targetCreated",
                    json!({"targetInfo":self.info(&target)}),
                );
            }
            if self.auto {
                self.attach(&target, true);
            }
        }
        Ok(())
    }
}
