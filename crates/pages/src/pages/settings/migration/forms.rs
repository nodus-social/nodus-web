//! The alias and move drafts, and the confirmation the move passes through.
//!
//! The card owns both drafts as page state, not preferences worth lifting. A successful
//! alias add reaches the field as a bumped count so the typed handle clears only once the
//! instance accepted it; a refusal leaves the draft in place for the reader to correct.
//! Moving is a one-way redirect, so the move button only opens [`MoveDialog`] and the
//! shared [`Dialog`] keeps focus on Cancel until the reader confirms.

use leptos::prelude::*;
use nodus_ui::Dialog;

/// The alias draft. A half-typed handle is page state, not a preference worth lifting.
#[component]
pub(super) fn AddAliasForm(
    #[prop(into)] busy: Signal<bool>,
    #[prop(optional_no_strip)] on_add: Option<Callback<String>>,
    /// Counts the alias additions the caller saw succeed.
    #[prop(into)]
    alias_added: Signal<u32>,
) -> impl IntoView {
    let (handle, set_handle) = signal(String::new());
    let (submitted, set_submitted) = signal(None::<String>);
    Effect::new(move |was: Option<u32>| {
        let now = alias_added.get();
        if was.is_some_and(|before| before != now) {
            // A draft edited while the write was in flight is a new handle the instance
            // has not seen yet, so only the handle that was accepted is cleared.
            if let Some(sent) = submitted.get_untracked()
                && handle.get_untracked() == sent
            {
                set_handle.set(String::new());
            }
            set_submitted.set(None);
        }
        now
    });
    view! {
        <div class="flex flex-wrap items-end gap-2">
            <label class="form-control w-full max-w-xs">
                <span class="label-text mb-1 text-xs">"Account allowed to move here"</span>
                <input
                    class="input input-bordered input-sm w-full"
                    type="text"
                    placeholder="old@example.social"
                    autocomplete="off"
                    spellcheck="false"
                    prop:value=move || handle.get()
                    on:input=move |event| set_handle.set(event_target_value(&event))
                    data-migration-alias-input=""
                />
            </label>
            <button
                class="btn btn-outline btn-sm"
                type="button"
                disabled=move || {
                    busy.get() || on_add.is_none() || handle.get().trim().is_empty()
                }
                on:click=move |_| {
                    if let Some(on_add) = on_add {
                        let typed = handle.get();
                        set_submitted.set(Some(typed.clone()));
                        on_add.run(typed);
                    }
                }
                data-migration-add-alias=""
            >
                "Add alias"
            </button>
        </div>
    }
}

/// The move draft, under the alias list because consent has to exist before the move works.
#[component]
pub(super) fn MoveForm(
    #[prop(into)] busy: Signal<bool>,
    #[prop(optional_no_strip)] on_move: Option<Callback<String>>,
) -> impl IntoView {
    let (handle, set_handle) = signal(String::new());
    let (confirming, set_confirming) = signal(None::<String>);
    let ask = move |_| {
        let target = handle.get_untracked().trim().to_owned();
        if target.is_empty() {
            return;
        }
        set_confirming.set(Some(target));
    };
    let cancel = Callback::new(move |()| set_confirming.set(None));
    let confirm = Callback::new(move |target: String| {
        set_confirming.set(None);
        if let Some(on_move) = on_move {
            on_move.run(target);
        }
    });
    view! {
        <div class="flex flex-col gap-2 border-t border-base-300 pt-2">
            <div class="flex flex-wrap items-end gap-2">
                <label class="form-control w-full max-w-xs">
                    <span class="label-text mb-1 text-xs">"Move this account to"</span>
                    <input
                        class="input input-bordered input-sm w-full"
                        type="text"
                        placeholder="new@example.social"
                        autocomplete="off"
                        spellcheck="false"
                        prop:value=move || handle.get()
                        on:input=move |event| set_handle.set(event_target_value(&event))
                        data-migration-move-input=""
                    />
                </label>
                <button
                    class="btn btn-warning btn-sm"
                    type="button"
                    disabled=move || {
                        busy.get() || on_move.is_none() || handle.get().trim().is_empty()
                    }
                    on:click=ask
                    data-migration-move=""
                >
                    "Move account"
                </button>
            </div>
            <p class="text-xs opacity-60">
                "The target must list this account as an alias first. A move cannot be undone from here."
            </p>
            <MoveDialog
                confirming=confirming
                busy=busy
                on_cancel=Some(cancel)
                on_move=Some(confirm)
            />
        </div>
    }
}

/// Confirms the one-way redirect, naming the account the profile would move to.
#[component]
pub(super) fn MoveDialog(
    /// The handle the reader asked to move to, or `None` when the dialog is shut.
    #[prop(into)]
    confirming: Signal<Option<String>>,
    /// Whether the move is already on its way.
    #[prop(into)]
    busy: Signal<bool>,
    /// Closes the dialog without moving.
    #[prop(optional_no_strip)]
    on_cancel: Option<Callback<()>>,
    /// Moves the account to the confirmed handle.
    #[prop(optional_no_strip)]
    on_move: Option<Callback<String>>,
) -> impl IntoView {
    let close = Callback::new(move |()| {
        if let Some(on_cancel) = on_cancel {
            on_cancel.run(());
        }
    });
    // Cancel, not Move: a redirect that cannot be undone from here should not be one Enter
    // away from a dialog that opened by accident.
    let initial_focus = Signal::derive(|| Some("migration-move-cancel".to_owned()));
    let name = move || {
        confirming.get().map_or_else(
            || "Move account".to_owned(),
            |target| format!("Move account to {target}"),
        )
    };
    let move_account = move |_| {
        if let Some(target) = confirming.get_untracked()
            && let Some(on_move) = on_move
        {
            on_move.run(target);
        }
    };

    view! {
        <Dialog
            open=move || confirming.get().is_some()
            label=name
            initial_focus=initial_focus
            on_close=close
            panel_class="modal-box max-w-lg"
            panel_testid="migration-move"
        >
            <h3 class="text-lg font-semibold">"Move this account?"</h3>
            <p class="py-2 text-sm">
                "This profile will be redirected to "
                <span class="break-all font-mono">
                    {move || confirming.get().unwrap_or_default()}
                </span>
                ". The target must list this account as an alias first, and a move cannot be undone from here."
            </p>
            <div class="modal-action">
                <button
                    id="migration-move-cancel"
                    class="btn btn-ghost btn-sm"
                    on:click=move |_| close.run(())
                >
                    "Cancel"
                </button>
                <button
                    id="migration-move-confirm"
                    class="btn btn-warning btn-sm"
                    disabled=move || busy.get() || on_move.is_none()
                    on:click=move_account
                >
                    "Move account"
                </button>
            </div>
        </Dialog>
    }
}
