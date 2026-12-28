//! What the author of a status can do to it: edit it, or delete it.
//!
//! The two controls are drawn here because the server paints the card too, and a control that
//! moved between the paints would move the action row under the reader. Who may press them is
//! not this crate's question: the caller only mounts the menu for the author's own statuses,
//! and passes the verbs; without them the controls keep their boxes and lose only their press.

use leptos::prelude::*;

use crate::icons::Icon;

/// Edit and delete, for the author.
///
/// `id` is the status id, which is also the edit address. With no `on_edit` the anchor is the
/// edit page itself; with no `on_delete` the button is disabled rather than absent, so the row
/// keeps its shape on both paints.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn StatusMenu(
    /// The status this menu belongs to.
    id: String,
    /// Whether the status is already pinned to the author's profile.
    #[prop(default = false)]
    pinned: bool,
    /// Opens the editor inside the app. Absent where the anchor is the whole answer.
    #[prop(optional)]
    on_edit: Option<Callback<()>>,
    /// Deletes the status after the caller has confirmed. Absent where nothing can be deleted.
    #[prop(optional)]
    on_delete: Option<Callback<()>>,
    /// Pins or unpins the status. `pinned` is the current state.
    #[prop(optional)]
    on_pin: Option<Callback<bool>>,
) -> impl IntoView {
    let disabled = on_delete.is_none();
    let details_ref = NodeRef::<leptos::html::Details>::new();
    let summary_ref = NodeRef::<leptos::html::Summary>::new();

    view! {
        <details
            class="dropdown"
            node_ref=details_ref
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                #[cfg(not(target_arch = "wasm32"))]
                let _ = &event;
                #[cfg(target_arch = "wasm32")]
                if event.key() == "Escape"
                    && let Some(details) = details_ref.get()
                    && details.open()
                {
                    event.prevent_default();
                    details.set_open(false);
                    if let Some(summary) = summary_ref.get() {
                        let _ = summary.focus();
                    }
                }
            }
        >
            <summary
                node_ref=summary_ref
                class="btn btn-ghost btn-sm btn-square h-11 min-h-11 w-11 sm:h-8 sm:min-h-8 sm:w-8"
                title="More actions"
                aria-label="More actions"
            >
                <Icon icon=Icon::More/>
            </summary>
            <ul class="menu dropdown-content z-20 mt-1 w-36 rounded-box border border-base-300 bg-base-100 p-1 shadow-lg">
                <li>
                    <a
                        href=format!("/compose/{id}")
                        aria-label="Edit post"
                        on:click=move |event| follow_edit(&event, on_edit)
                    >
                        "Edit"
                    </a>
                </li>
                <li>
                    <button
                        type="button"
                        aria-label=if pinned { "Unpin post" } else { "Pin post" }
                        disabled=on_pin.is_none()
                        on:click=move |_| {
                            if let Some(on_pin) = on_pin {
                                on_pin.run(!pinned);
                            }
                        }
                    >
                        {if pinned { "Unpin from profile" } else { "Pin to profile" }}
                    </button>
                </li>
                <li>
                    <button
                        type="button"
                        class="text-error"
                        aria-label="Delete post"
                        disabled=disabled
                        on:click=move |_| {
                            if let Some(on_delete) = on_delete {
                                on_delete.run(());
                            }
                        }
                    >
                        "Delete"
                    </button>
                </li>
            </ul>
        </details>
    }
}

/// Follows the edit anchor when there is a callback for it.
///
/// Without one the press is left alone: the `href` is the whole answer, which is what the
/// server's paint relies on. The non-wasm build keeps a use of `event` so the listener
/// argument is not reported as unused on the target that has no `prevent_default`.
fn follow_edit(event: &leptos::ev::MouseEvent, on_edit: Option<Callback<()>>) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    if let Some(on_edit) = on_edit {
        #[cfg(target_arch = "wasm32")]
        event.prevent_default();
        on_edit.run(());
    }
}
