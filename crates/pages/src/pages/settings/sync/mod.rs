//! The background-sync card's body: the consent toggle and its read-failure state.
//!
//! Two rules make the card honest, and both are visible in the markup. The badge never
//! prints "off" for a consent the server has not answered yet — an unknown consent is
//! unknown, and showing a default makes the page load look like a decision the reader just
//! made. And the button only asks; the caller's confirmation runs the write, because this
//! crate has no transport.
//!
//! The confirmation itself lives in the sibling `dialog` module so the rows stay one job.

use leptos::prelude::*;

mod dialog;
pub use dialog::{ConfirmDialog, SyncIntent};

/// The consent's three states, its explanations, and the one button that changes it.
#[component]
pub fn SyncRows(
    /// What the server holds: `None` until it has answered.
    #[prop(into)]
    state: Signal<Option<bool>>,
    /// Whether a request is already on its way.
    #[prop(into)]
    busy: Signal<bool>,
    /// The last answer, when there was one.
    #[prop(into)]
    result: Signal<Option<String>>,
    /// Why the last attempt to read the consent failed, when it did.
    #[prop(optional_no_strip)]
    load_error: Option<Signal<Option<String>>>,
    /// Opens the confirmation for the opposite of what is held. With no callback the
    /// button stays disabled: a button that acts on a guess is worse than no button.
    #[prop(optional_no_strip)]
    on_ask: Option<Callback<()>>,
) -> impl IntoView {
    // A failed read leaves the consent `None`; without this the card would keep saying it
    // is asking. The caller may report the failure on its own signal or as the last result.
    let failure = Signal::derive(move || {
        if state.get().is_some() {
            return None;
        }
        load_error
            .and_then(|error| error.get())
            .or_else(|| result.get())
    });

    view! {
        <p class="text-sm opacity-80">
            "Turning this on lets the recommendation server keep an encrypted copy of your access token, sync your follows in the background, and rank without waiting for you to open the app. Turning it off deletes that copy. Interaction telemetry is a separate consent and stays off."
        </p>
        <p class="flex items-center gap-2 text-sm">
            <span
                class=move || match state.get() {
                    Some(true) => "badge badge-success badge-sm",
                    Some(false) => "badge badge-ghost badge-sm",
                    None if failure.get().is_some() => "badge badge-error badge-sm",
                    None => "badge badge-ghost badge-sm opacity-50",
                }
            >
                // Not "off" until the server says so: an unknown consent is unknown, and
                // showing a default makes the page load look like a decision the reader
                // just made.
                {move || match state.get() {
                    Some(true) => "on",
                    Some(false) => "off",
                    None if failure.get().is_some() => "!",
                    None => "…",
                }}
            </span>
            <span class=move || {
                if state.get().is_none() && failure.get().is_some() {
                    "text-error"
                } else {
                    "opacity-70"
                }
            }>
                {move || match state.get() {
                    Some(true) => String::from("This account is synced by the server."),
                    Some(false) => String::from("Follows are only read while this app is open."),
                    None => failure
                        .get()
                        .unwrap_or_else(|| String::from("Asking the server what it holds…")),
                }}
            </span>
        </p>
        <div class="card-actions justify-end">
            // One action in two states: the label and the intent come from the
            // current consent, and the dialog above is the only other place the
            // same action paints.
            <button
                class=move || if state.get() == Some(true) {
                    "btn btn-ghost btn-sm"
                } else {
                    "btn btn-primary btn-sm"
                }
                disabled=move || state.get().is_none() || busy.get() || on_ask.is_none()
                on:click=move |_| {
                    if let Some(on_ask) = on_ask {
                        on_ask.run(());
                    }
                }
            >
                <Show when=move || busy.get()>
                    <span class="loading loading-spinner loading-xs"></span>
                </Show>
                {move || match state.get() {
                    Some(true) => "Turn off background sync",
                    Some(false) => "Enable background sync",
                    None => "Background sync",
                }}
            </button>
        </div>
        {move || {
            if state.get().is_some() {
                result.get().map(|message| view! {
                    <div class="alert alert-soft alert-info py-2 text-sm" role="status">
                        <span>{message}</span>
                    </div>
                })
            } else {
                None
            }
        }}
    }
}

#[cfg(test)]
mod tests;
