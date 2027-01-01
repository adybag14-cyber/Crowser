//! Classic element operations use the selected frame's DOM and native input pipeline.
use super::*;
use catpaw_dom::Dom;

// Capitalization uses word boundaries, not whitespace splitting. In
// particular punctuation can start another word, while connector
// punctuation within a word preserves the following letter's case.
fn capitalize(text: &str) -> String {
    let words = icu_segmenter::WordSegmenter::new_dictionary(Default::default());
    let mut output = String::with_capacity(text.len());
    let mut start = 0;
    for end in words.segment_str(text).skip(1) {
        let word = &text[start..end];
        if let Some((i, c)) = word.char_indices().find(|(_, c)| c.is_alphanumeric()) {
            output.push_str(&word[..i]);
            output.extend(c.to_uppercase());
            output.push_str(&word[i + c.len_utf8()..]);
        } else {
            output.push_str(word);
        }
        start = end;
    }
    output
}

pub(super) fn text(b: &mut Browser, node: NodeId, job: &Job, nested: bool) -> Result<V> {
    let (shadow, leaf) = b.tab()?.with_frame_dom(|d| {
        (
            d.containing_shadow_root(node).is_some(),
            d.child_elements(node).next().is_none()
                && d.element(node).and_then(|e| e.shadow_root).is_none(),
        )
    });
    let rendered = if nested || shadow {
        remote::read_element(b, node, "el.innerText ?? el.textContent")?
    } else {
        b.tab()?.read("text", job)?
    };
    // Only apply a uniform transformation to a single text run. Mixed
    // descendants may each have a different computed text-transform.
    if leaf && let Some(text) = rendered.as_str().filter(|s| !s.is_empty()) {
        let transform = remote::read_element(
            b,
            node,
            "getComputedStyle(el).getPropertyValue('text-transform')",
        )?;
        match transform.as_str() {
            Some("capitalize") => return Ok(capitalize(text).into()),
            Some("uppercase") => return Ok(text.to_uppercase().into()),
            Some("lowercase") => return Ok(text.to_lowercase().into()),
            _ => {}
        }
    }
    Ok(rendered)
}

pub(super) fn enabled(d: &Dom, node: NodeId) -> bool {
    if d.document_data().is_xml && !d.element(node).is_some_and(|el| el.is_html()) {
        return false;
    }
    let disabled = |n| d.attr(n, "disabled").is_some() || d.disabled_by_fieldset(n);
    match tag(d, node) {
        "option" | "optgroup" => !std::iter::once(node)
            .chain(d.ancestors(node))
            .any(|n| matches!(tag(d, n), "option" | "optgroup" | "select") && disabled(n)),
        "input" | "textarea" | "button" | "select" | "fieldset" => !disabled(node),
        _ => true,
    }
}

pub(super) fn attribute(d: &Dom, node: NodeId, name: &str) -> V {
    let html = !d.document_data().is_xml && d.element(node).is_some_and(|e| e.is_html());
    let key = if html {
        name.to_ascii_lowercase()
    } else {
        name.to_owned()
    };
    let Some(value) = d.attr(node, &key) else {
        return V::Null;
    };
    if html
        && matches!(
            key.as_str(),
            "allowfullscreen"
                | "allowpaymentrequest"
                | "async"
                | "autofocus"
                | "autoplay"
                | "checked"
                | "controls"
                | "default"
                | "defer"
                | "disabled"
                | "disablepictureinpicture"
                | "disableremoteplayback"
                | "formnovalidate"
                | "hidden"
                | "inert"
                | "ismap"
                | "itemscope"
                | "loop"
                | "multiple"
                | "muted"
                | "nomodule"
                | "novalidate"
                | "open"
                | "playsinline"
                | "readonly"
                | "required"
                | "reversed"
                | "selected"
                | "shadowrootclonable"
                | "shadowrootdelegatesfocus"
                | "shadowrootserializable"
                | "truespeed"
                | "typemustmatch"
        )
    {
        "true".into()
    } else {
        value.into()
    }
}

pub(super) fn scroll(b: &mut Browser, node: NodeId) -> Result<()> {
    let page = b.tab_mut()?.live()?;
    page.input_in(page.current_frame(), |cx| {
        agent::scroll_into_view(cx, node);
        Ok(())
    })?;
    Ok(())
}

fn interactable(b: &mut Browser, node: NodeId) -> Result<()> {
    scroll(b, node)?;
    let visible = remote::read_element(
        b,
        node,
        "((r)=>r.width>0&&r.height>0&&r.right>0&&r.bottom>0&&r.x<innerWidth&&r.y<innerHeight&&getComputedStyle(el).visibility!=='hidden')(el.getBoundingClientRect())",
    )?;
    ensure!(
        visible == true,
        "element not interactable: outside viewport"
    );
    Ok(())
}

pub(super) fn clear(b: &mut Browser, node: NodeId) -> Result<()> {
    let (control, mutable) = b.tab()?.with_frame_dom(|d| {
        let control = matches!(tag(d, node), "input" | "textarea");
        let kind = d.attr(node, "type").unwrap_or("").to_ascii_lowercase();
        let mutable = enabled(d, node)
            && d.attr(node, "readonly").is_none()
            && (tag(d, node) == "textarea"
                || !matches!(
                    kind.as_str(),
                    "button" | "checkbox" | "hidden" | "image" | "radio" | "reset" | "submit"
                ));
        (control, mutable)
    });
    let editable = if control {
        mutable
    } else {
        remote::read_element(
            b,
            node,
            "el.isContentEditable || (el===document.body&&document.designMode==='on')",
        )? == true
    };
    if !editable {
        return Err(protocol::fault(
            "invalid element state",
            "Element cannot be cleared",
        ));
    }
    interactable(b, node)?;
    let action = if control {
        r#"(()=>{
            if(el.value==='' && !el.files?.length && el.validity?.valid!==false) return;
            el.focus();
            el.value='';
            if(el.type==='color' && !el.value) el.value='#000000';
            if(el.type==='range' && !el.value) {
                const lo=el.min===''?0:Number(el.min), hi=el.max===''?100:Number(el.max);
                el.value=String(Math.max(lo,(lo+hi)/2));
            }
            for(const type of ['input','change']) el.dispatchEvent(new Event(type,{bubbles:true}));
            el.blur();
        })()"#
    } else {
        "(()=>{if(el.innerHTML!==''){el.focus();el.innerHTML='';el.blur()}})()"
    };
    remote::read_element(b, node, action)?;
    Ok(())
}

fn is_file(d: &Dom, node: NodeId) -> bool {
    d.is_html_element(node, "input")
        && d.attr(node, "type")
            .is_some_and(|t| t.eq_ignore_ascii_case("file"))
}

pub(super) fn click(b: &mut Browser, node: NodeId) -> Result<()> {
    let (file, option) = b
        .tab()?
        .with_frame_dom(|d| (is_file(d, node), d.is_html_element(node, "option")));
    if file {
        return Err(protocol::invalid("file input click"));
    }
    if option {
        let disabled = !b.tab()?.with_frame_dom(|d| enabled(d, node));
        remote::read_element(
            b,
            node,
            &format!(
                r#"(()=>{{
            const select=el.closest('select');
            if(!select) return;
            select.scrollIntoView({{block:'nearest'}});
            const fire=type=>select.dispatchEvent(new Event(type,{{bubbles:true}}));
            for(const type of ['mouseover','mousemove','mousedown']) fire(type);
            select.focus();
            if(!{disabled}) {{
                const before=el.selected;
                el.selected=select.multiple ? !before : true;
                fire('input');
                if(before!==el.selected) fire('change');
            }}
            fire('mouseup');fire('click');
        }})()"#
            ),
        )?;
    } else {
        let page = b.tab_mut()?.live()?;
        page.input_in(page.current_frame(), |cx| {
            // WebDriver clicks the center of the in-view portion. Scrolling
            // an already visible control can move it under a sticky header.
            let (width, height) = agent::viewport(cx.page);
            if let Some((x, y, w, h)) = agent::element_rect(cx.page, node) {
                let left = x.max(0.);
                let top = y.max(0.);
                let right = (x + w).min(width as f32);
                let bottom = (y + h).min(height as f32);
                if left < right && top < bottom {
                    let x = ((left + right) / 2.).floor();
                    let y = ((top + bottom) / 2.).floor();
                    if let Some(hit) = agent::element_at(cx.page, x, y)
                        && (hit == node || cx.dom().ancestors(hit).any(|id| id == node))
                    {
                        return Ok(input::click_at(cx, x, y).unwrap_or(node));
                    }
                }
            }
            input::click_element(cx, node)
        })?;
    }
    let tab = b.tab_mut()?;
    tab.url = tab.live()?.url();
    Ok(())
}

pub(super) fn send_keys(b: &mut Browser, node: NodeId, text: &str, strict: bool) -> Result<()> {
    let (file, active, root, multiple) = b.tab()?.with_frame_dom(|d| {
        (
            is_file(d, node),
            enabled(d, node),
            matches!(tag(d, node), "html" | "body"),
            d.attr(node, "multiple").is_some(),
        )
    });
    if !file || strict {
        ensure!(active, "element not interactable: disabled");
        if !root {
            interactable(b, node)?;
        }
    }
    if file {
        let paths: Vec<_> = text.split('\n').map(V::from).collect();
        if !multiple && paths.len() != 1 {
            return Err(protocol::invalid("multiple files"));
        }
        let files = protocol::read_files(b, &paths).map_err(|_| protocol::invalid("file path"))?;
        // The native file chooser focuses the control unconditionally. Classic
        // only focuses it in strict mode, and appends to a multiple selection.
        use catpaw_web::generated::{
            BufferSourceOrBlobOrString, EndingType, FileImpl, FilePropertyBag, HTMLInputElementImpl,
        };
        use catpaw_web::{Web, cloned_file_list, snapshot_files};
        let page = b.tab_mut()?.live()?;
        page.input_in(page.current_frame(), |cx| {
            if strict {
                input::focus(cx, node)?;
            }
            let detached = |_| input::InputError::Detached;
            let mut selected = Vec::new();
            if multiple && let Some(list) = Web::files(cx, node).map_err(detached)? {
                selected = snapshot_files(cx, list).map_err(detached)?;
            }
            for (name, mime, bytes) in files {
                let options = FilePropertyBag {
                    type_: mime,
                    endings: EndingType::Transparent,
                    last_modified: None,
                };
                let file = Web::constructor(
                    cx,
                    vec![BufferSourceOrBlobOrString::BufferSource(bytes)],
                    name,
                    options,
                )
                .map_err(detached)?;
                selected.push(file);
            }
            let list = cloned_file_list(cx, selected);
            Web::set_files(cx, node, Some(list)).map_err(detached)
        })?;
        remote::read_element(
            b,
            node,
            "(()=>{for(const type of ['input','change']) el.dispatchEvent(new Event(type,{bubbles:true}))})()",
        )?;
        return Ok(());
    }
    let non_typeable = b.tab()?.with_frame_dom(|d| {
        d.is_html_element(node, "input")
            && d.attr(node, "type").is_some_and(|kind| {
                matches!(
                    kind.to_ascii_lowercase().as_str(),
                    "date" | "datetime-local" | "time" | "month" | "week" | "color" | "range"
                )
            })
    });
    if non_typeable {
        remote::read_element(
            b,
            node,
            &format!(
                "(()=>{{el.focus();if(!el.readOnly){{el.value={};el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}))}}}})()",
                quote(text)
            ),
        )?;
        return Ok(());
    }
    // WebDriver also treats the document element and body as keyboard
    // interactable, even when they are outside the normal tab order.
    if root {
        remote::read_element(
            b,
            node,
            r#"(()=>{
            if (document.activeElement === el) return;
            const temporary = !el.hasAttribute('tabindex');
            if (temporary) el.tabIndex = -1;
            try { el.focus() } finally { if (temporary) el.removeAttribute('tabindex') }
        })()"#,
        )?;
    }
    let page = b.tab_mut()?.live()?;
    let frame = page.current_frame();
    if !root {
        page.input_in(frame, |cx| input::focus(cx, node))
            .map_err(|_| protocol::fault("element not interactable", "Not focusable"))?;
    }
    let target = page
        .frames()
        .iter()
        .find(|f| f.parent == Some(frame) && f.element == Some(node))
        .map_or(frame, |f| f.id);
    for c in text.chars() {
        let ch = c.to_string();
        page.input_in(target, |cx| {
            if key(&ch) != ch {
                input::press(cx, key(&ch))
            } else {
                input::type_text(cx, &ch)
            }
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod text_tests {
    #[test]
    fn capitalization_preserves_word_interiors() {
        assert_eq!(
            super::capitalize("café-au-lait one_two l'été"),
            "Café-Au-Lait One_two L'été"
        );
    }
}
