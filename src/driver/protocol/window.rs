//! A client window can own multiple tabs on both transports.
use super::*;

impl Window {
    fn rect(&self) -> V {
        json!({"x":self.x, "y":self.y, "width":self.width, "height":self.height})
    }

    fn classic_rect(&mut self, p: &V) -> Result<()> {
        let component = |key: &str, old: i64, low: i32| -> Result<i64> {
            if p[key].is_null() {
                return Ok(old);
            }
            let n = p[key]
                .as_f64()
                .filter(|n| (f64::from(low)..=f64::from(i32::MAX)).contains(n))
                .ok_or_else(|| invalid(key))?;
            Ok(n.trunc() as i64)
        };
        self.x = component("x", self.x, i32::MIN)?;
        self.y = component("y", self.y, i32::MIN)?;
        self.width = component("width", self.width.into(), 0)?.clamp(64, 8000) as u32;
        self.height = component("height", self.height.into(), 0)?.clamp(64, 8000) as u32;
        Ok(())
    }

    fn display(&self, b: &mut Browser, tab: &str) -> Result<()> {
        let (sw, sh) = self.screen;
        let device = b.devices.entry(tab.to_owned()).or_insert_with(|| json!({}));
        device
            .as_object_mut()
            .unwrap()
            .entry("screenWidth")
            .or_insert(sw.into());
        device
            .as_object_mut()
            .unwrap()
            .entry("screenHeight")
            .or_insert(sh.into());
        viewport(b, tab, Some((self.width, self.height)), None)?;
        let hidden = self.state == "minimized";
        let props = json!({"fullScreen":self.state=="fullscreen","screenX":self.x,"screenY":self.y,
            "outerWidth":self.width,"outerHeight":self.height});
        let script = format!(
            r#"(()=>{{
            const set=(object,fields)=>{{for(const [key,value] of Object.entries(fields))
                try{{ Object.defineProperty(object,key,{{configurable:true,value}}) }}catch{{}} }};
            set(window,{props});
            set(screen,{{availWidth:screen.width,availHeight:screen.height}});
            const changed = document.hidden !== {hidden};
            set(document,{{hidden:{hidden},visibilityState:{hidden}?'hidden':'visible'}});
            if(changed) document.dispatchEvent(new Event("visibilitychange"));
        }})()"#
        );
        b.tabs
            .get_mut(tab)
            .ok_or_else(|| no_context(tab))?
            .live()?
            .eval(&script)
            .map_err(crate::page::script_error)?;
        Ok(())
    }
}

impl Connection {
    pub(in crate::driver) fn classic_window(
        &mut self,
        b: &mut Browser,
        method: &str,
        action: &str,
        p: &V,
    ) -> Result<V> {
        let views = self.views(b);
        let id = self
            .tab_window
            .get(&b.current)
            .ok_or_else(|| fault("no such window", "Unknown window"))?
            .clone();
        if method == "GET" {
            return Ok(self.windows[&id].rect());
        }
        let state = match action {
            "maximize" => "maximized",
            "minimize" => "minimized",
            "fullscreen" => "fullscreen",
            _ => "normal",
        };
        self.update_window(b, &views, &id, state, true, p)?;
        Ok(self.windows[&id].rect())
    }

    pub(in crate::driver) fn restore_display(&mut self, b: &mut Browser) -> Result<()> {
        let tab = b.current.clone();
        self.views(b);
        if let Some(win) = self
            .tab_window
            .get(&tab)
            .and_then(|id| self.windows.get(id))
        {
            win.display(b, &tab)?;
        }
        Ok(())
    }

    pub(in crate::driver) fn new_window(&mut self, b: &mut Browser, p: &V) -> Result<V> {
        let prior = b.current.clone();
        let views = self.views(b);
        let kind = if p["type"] == "window" {
            "window"
        } else {
            "tab"
        };
        let info = self.create(
            b,
            &json!({"type":kind,"background":true,"referenceContext":prior}),
            &views,
        )?;
        Ok(json!({"type":kind,"handle":info["context"]}))
    }

    pub(super) fn update_window(
        &mut self,
        b: &mut Browser,
        views: &[View],
        id: &str,
        state: &str,
        classic: bool,
        p: &V,
    ) -> Result<()> {
        let mut win = self
            .windows
            .get(id)
            .ok_or_else(|| fault("no such window", "Unknown client window"))?
            .clone();
        if let Some((x, y, w, h)) = win.restore.take() {
            (win.x, win.y, win.width, win.height) = (x, y, w, h);
        }
        if state == "normal" {
            if classic {
                win.classic_rect(p)?;
            } else {
                if let Some(x) = p.get("x") {
                    win.x = sint(x, "x")?;
                }
                if let Some(y) = p.get("y") {
                    win.y = sint(y, "y")?;
                }
                if let Some(w) = p.get("width") {
                    win.width = uint(w, "width")?.clamp(1, 8000) as u32;
                }
                if let Some(h) = p.get("height") {
                    win.height = uint(h, "height")?.clamp(1, 8000) as u32;
                }
            }
        } else if matches!(state, "maximized" | "fullscreen") {
            win.restore = Some((win.x, win.y, win.width, win.height));
            win.x = 0;
            win.y = 0;
            (win.width, win.height) = win.screen;
        }
        win.state = state.to_owned();
        for v in views.iter().filter(|v| v.window == id && v.frame.0 == 0) {
            win.display(b, &v.tab)?;
        }
        self.windows.insert(id.to_owned(), win);
        Ok(())
    }
}

impl Connection {
    // Addressing a script or reading a background tab does not focus it.
    // Each native window can display one tab, only one has keyboard focus.
    pub(super) fn sync_focus(&mut self, b: &mut Browser, views: &[View]) {
        self.foreground
            .retain(|window, tab| self.tab_window.get(tab) == Some(window));
        self.visibility.retain(|tab, _| b.tabs.contains_key(tab));
        if !b.tabs.contains_key(&self.focused) {
            self.focused = b.current.clone();
        }
        if let Some(window) = self.tab_window.get(&self.focused) {
            self.foreground.insert(window.clone(), self.focused.clone());
        }
        for v in views.iter().filter(|v| v.frame.0 == 0) {
            let front = self
                .foreground
                .entry(v.window.clone())
                .or_insert_with(|| v.id.clone());
            let hidden = front != &v.id || self.windows[&v.window].state == "minimized";
            let focused = !hidden && self.focused == v.id;
            let status = (v.epoch, hidden, focused);
            if self.visibility.insert(v.id.clone(), status) == Some(status) {
                continue;
            }
            let Some(page) = b.tabs.get_mut(&v.tab).and_then(|t| t.live().ok()) else {
                continue;
            };
            let frame = page.current_frame();
            page.select_top_frame();
            let _ = page.eval(&format!(
                r#"(()=>{{
                const changed = document.hidden !== {hidden};
                const active = document.hasFocus() !== {focused};
                Object.defineProperties(document,{{
                    hidden:{{configurable:true,value:{hidden}}},
                    visibilityState:{{configurable:true,value:{hidden}?'hidden':'visible'}},
                    hasFocus:{{configurable:true,value:()=>{focused}}}
                }});
                if(changed) document.dispatchEvent(new Event("visibilitychange"));
                if(active) window.dispatchEvent(new Event({focused}?'focus':'blur'));
            }})()"#
            ));
            let _ = page.select_inspector_frame(frame);
        }
    }
}
