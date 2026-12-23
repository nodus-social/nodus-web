//! What the background-sync confirmation says, and the dialog that asks it.
//!
//! The confirmation is the shared [`nodus_ui::Dialog`], so Escape, the focus trap and the
//! return of focus to the button that opened it are the same here as on every other
//! surface.

use leptos::prelude::*;
use nodus_ui::Dialog;

/// What the operator is about to do, and what it costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncIntent {
    /// Store the token and start syncing.
    Enable,
    /// Delete the stored token and stop.
    Disable,
}

impl SyncIntent {
    /// The heading of the confirmation.
    fn title(self) -> &'static str {
        match self {
            Self::Enable => "Start background sync?",
            Self::Disable => "Turn off background sync?",
        }
    }

    /// Exactly what the server will do, in the order it does it.
    fn consequences(self) -> &'static [&'static str] {
        match self {
            Self::Enable => &[
                "The server stores an encrypted copy of your access token.",
                "It reads your follows, favourites and boosts in the background, whether or not this app is open.",
                "It uses them to rank people for you; it never posts, follows or unfollows on your behalf.",
                "Interaction telemetry stays off — it is a separate consent.",
                "You can turn this off at any time, which deletes the stored token.",
            ],
            Self::Disable => &[
                "The server deletes its copy of your access token.",
                "Background syncing stops immediately; recommendations keep the last ranking they built.",
                "Your follows are then only read while this app is open.",
                "You can turn it back on later, which stores the token again.",
            ],
        }
    }

    /// The label of the button that confirms it.
    fn confirm_label(self) -> &'static str {
        match self {
            Self::Enable => "Start syncing",
            Self::Disable => "Delete my token",
        }
    }

    /// The button style: destroying data is not a primary action.
    ///
    /// Each intent is a different confirmation of the same consent, and only one
    /// intent paints at a time (the row, or the dialog it opens), so a view never
    /// shows both a suggested and a destructive button.
    fn confirm_class(self) -> &'static str {
        match self {
            Self::Enable => "btn btn-primary btn-sm",
            Self::Disable => "btn btn-error btn-sm",
        }
    }

    /// Whether this intent turns sync on.
    pub fn enables(self) -> bool {
        self == Self::Enable
    }
}

/// The confirmation for either direction.
///
/// Focus lands on the button the reader most likely wants: the affirmative one when
/// turning sync on, Cancel when turning it off, because "Delete my token" should not be
/// one Enter away from a dialog that opened by accident.
#[component]
pub fn ConfirmDialog(
    /// What is being confirmed, or `None` when nothing is.
    #[prop(into)]
    confirming: Signal<Option<SyncIntent>>,
    /// Closes the dialog without acting.
    #[prop(optional_no_strip)]
    on_cancel: Option<Callback<()>>,
    /// Runs the confirmed intent.
    #[prop(optional_no_strip)]
    on_confirm: Option<Callback<SyncIntent>>,
) -> impl IntoView {
    let close = Callback::new(move |()| {
        if let Some(on_cancel) = on_cancel {
            on_cancel.run(());
        }
    });
    let initial_focus = Signal::derive(move || {
        confirming.get().map(|intent| {
            if intent.enables() {
                "sync-dialog-confirm"
            } else {
                "sync-dialog-cancel"
            }
        })
    });

    view! {
        <Dialog
            open=move || confirming.get().is_some()
            label=move || confirming.get().map_or("", SyncIntent::title).to_owned()
            initial_focus=initial_focus
            on_close=close
            panel_class="modal-box max-w-lg"
        >
            <h3 class="text-lg font-semibold">
                {move || confirming.get().map_or("", SyncIntent::title)}
            </h3>
            <ul class="mt-3 flex list-disc flex-col gap-1 pl-5 text-sm opacity-80">
                <For
                    each=move || {
                        confirming
                            .get()
                            .map_or(&[][..], SyncIntent::consequences)
                            .to_vec()
                    }
                    key=|line| *line
                    let:line
                >
                    <li>{line}</li>
                </For>
            </ul>
            <div class="modal-action">
                <button
                    id="sync-dialog-cancel"
                    class="btn btn-ghost btn-sm"
                    on:click=move |_| close.run(())
                >
                    "Cancel"
                </button>
                <button
                    id="sync-dialog-confirm"
                    class=move || {
                        confirming.get().map_or("btn btn-primary btn-sm", SyncIntent::confirm_class)
                    }
                    on:click=move |_| {
                        if let (Some(intent), Some(on_confirm)) =
                            (confirming.get_untracked(), on_confirm)
                        {
                            on_confirm.run(intent);
                        }
                    }
                >
                    {move || confirming.get().map_or("", SyncIntent::confirm_label)}
                </button>
            </div>
        </Dialog>
    }
}
