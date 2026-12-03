//! The one modal surface: Escape closes, the keyboard stays inside, focus comes back.
//!
//! HIG `patterns/feedback/dialogs.html` asks for four things a dialog must do, and all
//! four are the same on every screen: focus moves into the panel when it opens, Tab and
//! Shift+Tab cycle within it, Escape closes it, and closing returns focus to whatever
//! opened it. Keeping those in one component is what makes the fourth dialog cheap and
//! the first three consistent.
//!
//! The initial focus is the caller's decision, because it depends on what the dialog is
//! asking: a confirmation of a reversible action focuses its affirmative button, a
//! destructive one focuses Cancel, and a picker focuses the field the reader came to fill.
//! Pass the id of that element; when it is missing the panel itself takes focus so the
//! keyboard is never left outside a modal.

use leptos::prelude::*;

/// A modal panel built from `children`, with the keyboard contract applied.
#[component]
pub fn Dialog(
    /// Whether the dialog is on screen.
    #[prop(into)]
    open: Signal<bool>,
    /// The dialog's accessible name.
    #[prop(into)]
    label: Signal<String>,
    /// The id of the control that should take focus on open. `None` focuses the panel.
    #[prop(into, optional)]
    initial_focus: Signal<Option<String>>,
    /// What Escape and a click on the backdrop do.
    on_close: Callback<()>,
    /// The classes of the panel itself, so each surface keeps its own shape.
    panel_class: &'static str,
    /// A test id on the panel, for the behavioural specs that open each dialog.
    #[prop(default = "")]
    panel_testid: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let panel_element = NodeRef::<leptos::html::Div>::new();
    let panel_for_focus = panel_element;
    let children = StoredValue::new(children);

    focus::install(open, initial_focus, panel_for_focus);

    view! {
        <Show when=move || open.get()>
            <div
                class="fixed inset-0 z-50 flex items-center justify-center bg-base-300/60 p-4"
                role="presentation"
                on:click=move |_| on_close.run(())
            >
                <div
                    node_ref=panel_element
                    class=panel_class
                    role="dialog"
                    aria-modal="true"
                    aria-label=move || label.get()
                    tabindex="-1"
                    data-dialog=""
                    data-testid=panel_testid
                    on:click=|event| event.stop_propagation()
                    on:keydown=move |event| {
                        #[cfg(target_arch = "wasm32")]
                        if let Some(panel) = panel_for_focus.get() {
                            focus::keydown(&event, &panel, on_close);
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = event;
                    }
                >
                    {children.with_value(|children| children())}
                </div>
            </div>
        </Show>
    }
}

/// The browser half of the contract. Kept in one place so the view stays declarative and
/// the SSR build carries no DOM code.
#[cfg(target_arch = "wasm32")]
mod focus {
    use leptos::prelude::*;
    use wasm_bindgen::JsCast as _;

    /// Everything a browser will put in the tab order, minus disabled controls and the
    /// panel's own `tabindex="-1"`.
    const FOCUSABLE: &str = "a[href], button:not([disabled]), input:not([disabled]), \
        select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])";

    fn document() -> Option<web_sys::Document> {
        web_sys::window().and_then(|window| window.document())
    }

    /// Watches `open`: captures the opener on the way in, restores it on the way out.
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

    fn focus_initial(id: Option<String>, panel: Option<web_sys::HtmlDivElement>) {
        if let Some(id) = id {
            if let Some(element) = document()
                .and_then(|document| document.get_element_by_id(&id))
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = element.focus();
                return;
            }
        }
        if let Some(panel) = panel {
            let _ = panel.focus();
        }
    }

    /// Escape closes; Tab and Shift+Tab stay inside the panel.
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

    fn trap(event: &web_sys::KeyboardEvent, panel: &web_sys::HtmlDivElement) {
        let Ok(list) = panel.query_selector_all(FOCUSABLE) else {
            return;
        };
        let mut items = Vec::new();
        for index in 0..list.length() {
            let Some(element) = list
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
}

/// The server has no focus to manage; the view still calls one name in both builds.
#[cfg(not(target_arch = "wasm32"))]
mod focus {
    use leptos::prelude::*;

    pub fn install(
        _open: Signal<bool>,
        _initial_focus: Signal<Option<String>>,
        _panel: NodeRef<leptos::html::Div>,
    ) {
    }
}
