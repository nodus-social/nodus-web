//! The browser half of the modal contract: initial focus, Tab trapping, Escape closing
//! and returning focus to the opener.
//!
//! [`crate::Dialog`] and [`crate::Lightbox`] both owe the same four rules, so the DOM code
//! lives in one place and the server build carries none of it.

use leptos::prelude::*;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast as _;

/// Everything a browser will put in the tab order, minus disabled controls and the
/// panel's own `tabindex="-1"`.
#[cfg(target_arch = "wasm32")]
const FOCUSABLE: &str = "a[href], button:not([disabled]), input:not([disabled]), \
    select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

#[cfg(target_arch = "wasm32")]
fn document() -> Option<web_sys::Document> {
    web_sys::window().and_then(|window| window.document())
}

/// Watches `open`: captures the opener on the way in, restores it on the way out.
#[cfg(target_arch = "wasm32")]
pub fn install(
    open: Signal<bool>,
    initial_focus: Signal<Option<String>>,
    panel: NodeRef<leptos::html::Div>,
) {
    let opener = StoredValue::new(None::<web_sys::HtmlElement>);

    Effect::new(move |was_open: Option<bool>| {
        let now = open.get();
        if now && was_open != Some(true) {
            let active = document()
                .and_then(|document| document.active_element())
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
            opener.set_value(active);
            focus_initial(initial_focus.get_untracked(), panel.get());
        } else if !now && was_open == Some(true) {
            if let Some(opener) = opener.get_value() {
                let _ = opener.focus();
            }
            opener.set_value(None);
        }
        now
    });
}

#[cfg(target_arch = "wasm32")]
fn focus_initial(id: Option<String>, panel: Option<web_sys::HtmlDivElement>) {
    if let Some(id) = id
        && let Some(element) = document()
            .and_then(|document| document.get_element_by_id(&id))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = element.focus();
        return;
    }
    if let Some(panel) = panel {
        let _ = panel.focus();
    }
}

/// Escape closes; Tab and Shift+Tab stay inside the panel.
#[cfg(target_arch = "wasm32")]
pub fn keydown(
    event: &web_sys::KeyboardEvent,
    panel: &web_sys::HtmlDivElement,
    on_close: Callback<()>,
) {
    match event.key().as_str() {
        "Escape" => {
            event.prevent_default();
            event.stop_propagation();
            on_close.run(());
        }
        "Tab" => trap(event, panel),
        _ => {}
    }
}

#[cfg(target_arch = "wasm32")]
fn trap(event: &web_sys::KeyboardEvent, panel: &web_sys::HtmlDivElement) {
    let Ok(nodes) = panel.query_selector_all(FOCUSABLE) else {
        return;
    };
    let mut items = Vec::new();
    for index in 0..nodes.length() {
        let Some(element) = nodes
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            continue;
        };
        // `display: none` controls are in the DOM but not in the tab order.
        if element.offset_parent().is_some() {
            items.push(element);
        }
    }
    let (Some(first), Some(last)) = (items.first(), items.last()) else {
        return;
    };

    let active = document().and_then(|document| document.active_element());
    let same = |element: &web_sys::HtmlElement| {
        active
            .as_ref()
            .is_some_and(|active| js_sys::Object::is(element.as_ref(), active.as_ref()))
    };
    let on_panel = active
        .as_ref()
        .is_some_and(|active| js_sys::Object::is(panel.as_ref(), active.as_ref()));
    let inside = active.as_ref().is_some_and(|active| {
        active
            .clone()
            .dyn_into::<web_sys::Node>()
            .is_ok_and(|node| panel.contains(Some(&node)))
    });

    if event.shift_key() {
        if same(first) || on_panel || !inside {
            event.prevent_default();
            let _ = last.focus();
        }
    } else if same(last) || on_panel || !inside {
        event.prevent_default();
        let _ = first.focus();
    }
}

/// The server has no focus to manage; the view still calls one name in both builds.
#[cfg(not(target_arch = "wasm32"))]
pub fn install(
    _open: Signal<bool>,
    _initial_focus: Signal<Option<String>>,
    _panel: NodeRef<leptos::html::Div>,
) {
}

/// Whether a rich editor that just mounted should take the caret.
///
/// The composer focuses its wrapper while the editor bundle loads, so the wrapper (or any
/// other element inside the reply target) is the reader's focus waiting for the editor. A
/// focus anywhere else is the reader's own choice and is left alone.
#[must_use]
pub fn editor_takes_focus(on_wrapper: bool, inside_reply: bool) -> bool {
    on_wrapper || inside_reply
}

/// Whether the address bar currently names the reply composer fragment.
#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn reply_requested() -> bool {
    web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .is_some_and(|hash| hash.trim_start_matches('#') == crate::links::REPLY_HASH)
}

/// Brings the fallback reply composer into view and focuses its textarea.
///
/// The browser's own composer focuses the rich editor instead; this is for the plain reply
/// card the thread paints when no browser editor was supplied.
#[cfg(target_arch = "wasm32")]
pub fn reveal_reply() {
    let Some(panel) =
        document().and_then(|document| document.get_element_by_id(crate::links::REPLY_HASH))
    else {
        return;
    };
    panel.scroll_into_view();
    if let Some(field) = panel
        .query_selector("textarea")
        .ok()
        .flatten()
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = field.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::editor_takes_focus;

    #[test]
    fn a_mounted_editor_takes_focus_only_from_its_wrapper_or_the_reply_target() {
        assert!(editor_takes_focus(true, false));
        assert!(editor_takes_focus(false, true));
        assert!(!editor_takes_focus(false, false));
    }
}
