//! Relays: the servers this instance forwards its public posts to.
//!
//! A relay is subscribed with a `Follow` to its inbox and removed with an `Undo`. The
//! instance decides when the relay accepted — the row's state is read back, never set from
//! here — so this page draws the word the instance reports and never guesses a colour where
//! a word will do.
//!
//! The typed inbox belongs to the caller; this file paints the list, the form and the
//! confirmation. The confirmation lives in [`remove`] because the screen's only suggested
//! button is the one that adds, and a file that also painted a destructive filled button
//! would shout two suggestions at once.

use leptos::prelude::*;

use crate::components::panel::Panel;

use self::remove::RemoveDialog;

pub mod remove;

/// One relay as the console draws it.
///
/// The wire shape carries more — the follow's activity id and both timestamps — but the
/// page names only what it shows, so a field the backend adds is not silently dropped into
/// a screen nobody checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayRow {
    /// The row's id, which is what a removal names.
    pub id: String,
    /// The inbox the follow was addressed to.
    pub inbox_url: String,
    /// `pending`, `accepted` or `rejected`, as the instance wrote it.
    pub state: String,
}

impl RelayRow {
    /// The state as a word: a hue alone is not a state a reader can read.
    #[must_use]
    pub fn state_word(&self) -> String {
        match self.state.as_str() {
            "pending" => "Pending".to_owned(),
            "accepted" => "Accepted".to_owned(),
            "rejected" => "Rejected".to_owned(),
            other => other.to_owned(),
        }
    }

    /// The badge that carries [`Self::state_word`].
    ///
    /// The colour repeats the word rather than replacing it, so the row still reads in a
    /// screenshot without colour.
    #[must_use]
    pub fn state_badge(&self) -> &'static str {
        match self.state.as_str() {
            "accepted" => "badge badge-sm badge-success",
            "rejected" => "badge badge-sm badge-error",
            _ => "badge badge-sm badge-ghost",
        }
    }
}

/// Relays this instance follows, and the two verbs that change the list.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one relay page: the list, the empty state and the add form are one tree"
)]
pub fn RelaysPage(
    /// The relays this instance holds, as the caller last read them.
    #[prop(into)]
    items: Signal<Vec<RelayRow>>,
    /// The inbox being typed.
    #[prop(into)]
    inbox: Signal<String>,
    /// Whether the list is being read for the first time.
    #[prop(into)]
    loading: Signal<bool>,
    /// Whether an add or a removal is already on its way.
    #[prop(into)]
    busy: Signal<bool>,
    /// Why the last read failed, when it did.
    #[prop(into)]
    read_error: Signal<Option<String>>,
    /// The sentence a refused add or removal returned.
    #[prop(into)]
    write_error: Signal<Option<String>>,
    /// The relay whose removal is being confirmed, if one is.
    #[prop(into)]
    confirming: Signal<Option<RelayRow>>,
    /// Records the typed inbox. Absent where there is nowhere to keep it.
    #[prop(optional_no_strip)]
    on_inbox: Option<Callback<String>>,
    /// Subscribes the typed inbox. Absent where nothing can be sent.
    #[prop(optional_no_strip)]
    on_add: Option<Callback<()>>,
    /// Re-reads the list after a failed read. Absent where nothing can be sent.
    #[prop(optional_no_strip)]
    on_retry: Option<Callback<()>>,
    /// Asks to confirm one removal. Absent where nothing can be sent.
    #[prop(optional_no_strip)]
    on_ask_remove: Option<Callback<RelayRow>>,
    /// Closes the confirmation without removing.
    #[prop(optional_no_strip)]
    on_cancel_remove: Option<Callback<()>>,
    /// Removes the confirmed relay. Absent where nothing can be sent.
    #[prop(optional_no_strip)]
    on_remove: Option<Callback<String>>,
    /// Whether this browser's grant carries `admin:write`. Absent means "assume yes".
    #[prop(optional_no_strip)]
    write: Option<Signal<bool>>,
) -> impl IntoView {
    let write = crate::props::writable(write);
    view! {
        <Show when=move || !write.get()>
            <crate::components::chrome::Note class="mb-2 text-sm text-warning">
                {crate::props::NO_WRITE}
            </crate::components::chrome::Note>
        </Show>

        <Panel
            title="Relays"
            description="A relay forwards this instance's public posts to the servers that follow it; add the inbox it answers on"
        >
            <form
                class="flex flex-col gap-2"
                on:submit=move |event| {
                    stop_submit(&event);
                    if let Some(on_add) = on_add {
                        on_add.run(());
                    }
                }
            >
                <label class="text-sm" for="relay-inbox">"Relay inbox URL"</label>
                <div class="flex flex-wrap items-center gap-2">
                    <input
                        id="relay-inbox"
                        class="input input-bordered input-sm w-full max-w-md"
                        type="text"
                        placeholder="https://relay.example/inbox"
                        prop:value=move || inbox.get()
                        disabled=on_inbox.is_none()
                        on:input=move |event| {
                            if let Some(on_inbox) = on_inbox {
                                on_inbox.run(event_target_value(&event));
                            }
                        }
                    />
                    <button
                        type="submit"
                        class="btn btn-primary btn-sm"
                        disabled=move || busy.get() || on_add.is_none() || !write.get()
                        title=move || if write.get() { Default::default() } else { crate::props::NO_WRITE }
                    >
                        <Show when=move || busy.get()>
                            <span class="loading loading-spinner loading-xs"></span>
                        </Show>
                        "Add relay"
                    </button>
                </div>
            </form>

            <Show when=move || write_error.get().is_some()>
                <p class="text-sm text-error" role="alert">
                    {move || write_error.get().unwrap_or_default()}
                </p>
            </Show>

            <Show when=move || loading.get() && items.get().is_empty() && read_error.get().is_none()>
                <p class="text-sm opacity-60" role="status">
                    "Reading the relays this instance follows…"
                </p>
            </Show>

            <Show when=move || read_error.get().is_some()>
                <div class="alert alert-soft alert-error py-2 text-sm" role="alert">
                    <span>{move || read_error.get().unwrap_or_default()}</span>
                    <button
                        class="btn btn-ghost btn-sm"
                        disabled=move || loading.get() || on_retry.is_none()
                        on:click=move |_| {
                            if let Some(on_retry) = on_retry {
                                on_retry.run(());
                            }
                        }
                    >
                        "Retry"
                    </button>
                </div>
            </Show>

            <Show when=move || !loading.get() && read_error.get().is_none() && items.get().is_empty()>
                <p class="text-sm opacity-60">"This instance relays to no servers"</p>
            </Show>

            <Show when=move || !items.get().is_empty()>
                // The badge is built once per key. A bare id kept a `pending` row showing
                // `Pending` after a re-read said accepted, so the state is part of the key.
                <ul class="flex flex-col gap-2">
                    <For
                        each=move || items.get()
                        key=|relay| (relay.id.clone(), relay.state.clone())
                        let:relay
                    >
                        {
                            let name = format!("Remove relay {}", relay.inbox_url);
                            let url = relay.inbox_url.clone();
                            let badge = relay.state_badge();
                            let word = relay.state_word();
                            let target = StoredValue::new(relay);
                            view! {
                                <li class="flex flex-wrap items-center gap-2 rounded-box bg-base-200 p-2 text-sm">
                                    <span class="min-w-0 flex-1 truncate" title=url.clone()>{url.clone()}</span>
                                    <span class=badge data-testid="relay-state">{word}</span>
                                    <button
                                        class="btn btn-ghost btn-sm"
                                        aria-label=name
                                        disabled=move || on_ask_remove.is_none() || !write.get()
                                        title=move || if write.get() { Default::default() } else { crate::props::NO_WRITE }
                                        on:click=move |_| {
                                            if let Some(on_ask_remove) = on_ask_remove {
                                                on_ask_remove.run(target.get_value());
                                            }
                                        }
                                    >
                                        "Remove"
                                    </button>
                                </li>
                            }
                        }
                    </For>
                </ul>
            </Show>
        </Panel>

        <RemoveDialog
            confirming=confirming
            on_cancel=on_cancel_remove
            on_remove=on_remove
            busy=busy
        />
    }
}

/// Keeps a submit from reloading the page where the form has a browser under it.
fn stop_submit(event: &leptos::ev::SubmitEvent) {
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
}
