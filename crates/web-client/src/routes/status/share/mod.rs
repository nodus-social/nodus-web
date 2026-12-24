//! The one action every reader has on a post: a link to it.
//!
//! Split from the footer so the footer stays about the reader's own state (`favourite`,
//! `bookmark`) and this stays about the post's address.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::Status;

use crate::routes::feed::share;
use crate::state::alive::Alive;

/// Copies the post's shareable link.
///
/// The address is the post's in-app handle path on this origin, built from the author's
/// `acct` and the status id so a remote post keeps its server (`/@name@server/{id}`) and
/// a local one stays on this instance (`/@name/{id}`).
///
/// The label changes to "Copied" because a clipboard write is otherwise invisible: the
/// only feedback a silent success gives is that nothing happened.
#[component]
pub(super) fn ShareButton(
    shown: ReadSignal<Status>,
    set_error: WriteSignal<Option<String>>,
) -> impl IntoView {
    let alive = Alive::new();
    let (copied, set_copied) = signal(false);
    let links = nodus_ui::links::hosts();

    let copy = move || {
        let status = shown.get_untracked();
        let acct = status.account.acct;
        let id = status.id;
        let url = status.url;
        let links = links.clone();
        spawn_local(async move {
            match share::copy_post_link(&links, &acct, &id, url.as_deref()).await {
                Ok(()) => {
                    set_error.set(None);
                    alive.if_alive(|| set_copied.set(true));
                }
                Err(message) => alive.if_alive(|| set_error.set(Some(message))),
            }
        });
    };

    view! {
        <nodus_ui::status_share::ShareButton
            copied=Signal::derive(move || copied.get())
            on_copy=Callback::new(move |()| copy())
        />
    }
}
