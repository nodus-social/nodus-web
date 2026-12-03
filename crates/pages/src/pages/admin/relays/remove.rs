//! The confirmation a removal passes through.
//!
//! Removing a relay deletes the subscription from this instance — and, where the instance
//! recorded one, undoes the follow — so delivery stops and the relay has to be subscribed
//! again. The shared
//! [`nodus_ui::Dialog`] traps focus, closes on Escape and restores the opener, so this file
//! only decides what the dialog says and which press it starts on.

use leptos::prelude::*;
use nodus_ui::Dialog;

use super::RelayRow;

/// Confirms removing one relay, naming it and saying what removal does.
#[component]
pub fn RemoveDialog(
    /// The relay being removed, or `None` when the dialog is shut.
    #[prop(into)]
    confirming: Signal<Option<RelayRow>>,
    /// Closes the dialog without removing.
    #[prop(optional_no_strip)]
    on_cancel: Option<Callback<()>>,
    /// Removes the relay the dialog names.
    #[prop(optional_no_strip)]
    on_remove: Option<Callback<String>>,
    /// Whether a removal is already on its way.
    #[prop(into)]
    busy: Signal<bool>,
) -> impl IntoView {
    let close = Callback::new(move |()| {
        if let Some(on_cancel) = on_cancel {
            on_cancel.run(());
        }
    });
    // Cancel, not Remove: a destructive press should not be one Enter away from a dialog
    // that opened by accident.
    let initial_focus = Signal::derive(|| Some("relay-remove-cancel".to_owned()));
    let name = move || {
        confirming.get().map_or_else(
            || "Remove relay".to_owned(),
            |relay| format!("Remove relay {}", relay.inbox_url),
        )
    };
    let remove = move |_| {
        if let Some(on_remove) = on_remove {
            if let Some(relay) = confirming.get_untracked() {
                on_remove.run(relay.id);
            }
        }
    };

    view! {
        <Dialog
            open=move || confirming.get().is_some()
            label=name
            initial_focus=initial_focus
            on_close=close
            panel_class="modal-box max-w-lg"
            panel_testid="relay-remove"
        >
            <h3 class="text-lg font-semibold">"Remove this relay?"</h3>
            <p class="py-2 text-sm">
                "This instance stops sending its public posts to "
                <span class="break-all font-mono">
                    {move || confirming.get().map(|relay| relay.inbox_url).unwrap_or_default()}
                </span>
                ". The subscription is deleted from this instance and the relay stops receiving these posts."
            </p>
            <div class="modal-action">
                <button
                    id="relay-remove-cancel"
                    class="btn btn-ghost btn-sm"
                    on:click=move |_| close.run(())
                >
                    "Cancel"
                </button>
                <button
                    id="relay-remove-confirm"
                    class="btn btn-error btn-sm"
                    disabled=move || busy.get() || on_remove.is_none()
                    on:click=remove
                >
                    "Remove relay"
                </button>
            </div>
        </Dialog>
    }
}
