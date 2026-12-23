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

    crate::focus::install(open, initial_focus, panel_for_focus);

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
                            crate::focus::keydown(&event, &panel, on_close);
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
