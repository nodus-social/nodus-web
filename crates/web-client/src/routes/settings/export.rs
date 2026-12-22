//! The account's data export.
//!
//! Nodus answers the export as one JSON document. Mastodon's export is an archive that
//! is assembled in the background, so there is no progress to watch here and no reason
//! to draw one: the action is a button, and the server's answer is the file.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::components::panel::Panel;

use crate::state::alive::Alive;
use crate::state::bridge::{export, revision, with_sdk};

/// A download button for the signed-in account's export.
#[component]
pub fn ExportCard() -> impl IntoView {
    let revision = revision();
    let signed_in = Signal::derive(move || {
        revision.get();
        with_sdk(|sdk| sdk.state().session.get().is_some())
    });
    let alive = Alive::new();
    let (busy, set_busy) = signal(false);
    let (error, set_error) = signal(None::<String>);

    let download = Callback::new(move |()| {
        if busy.get_untracked() {
            return;
        }
        set_busy.set(true);
        set_error.set(None);
        spawn_local(async move {
            let outcome = export::download().await;
            alive.if_alive(|| {
                set_busy.set(false);
                if let Err(message) = outcome {
                    set_error.set(Some(message));
                }
            });
        });
    });

    view! {
        <Panel>
            <p class="text-sm opacity-70">
                "Your posts, media descriptions, follows and account activities as this instance holds them, in one JSON document."
            </p>

            <Show
                when=move || signed_in.get()
                fallback=|| view! { <p class="text-sm opacity-60">"Sign in to download your data."</p> }
            >
                <div class="flex flex-col items-start gap-2">
                    <button
                        type="button"
                        class="btn btn-primary btn-sm w-fit"
                        disabled=move || busy.get()
                        on:click=move |_| download.run(())
                    >
                        "Download your data"
                    </button>
                    <Show when=move || busy.get()>
                        <p class="text-sm opacity-60" role="status">
                            "Preparing your export…"
                        </p>
                    </Show>
                    <Show when=move || error.get().is_some()>
                        <p class="text-sm text-error" role="alert">
                            {move || error.get().unwrap_or_default()}
                        </p>
                    </Show>
                </div>
            </Show>
        </Panel>
    }
}
