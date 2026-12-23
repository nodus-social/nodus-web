//! Starting the push-scope upgrade and routing a refusal back to the card.
//!
//! The current session is never cleared here: the OAuth request only adds a new token
//! after the instance's own consent page approves it, so a refusal or an unreachable
//! instance leaves the reader signed in.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::pages::settings::push::UPGRADE_ACTION;

use crate::router::Route;
use crate::state::alive::Alive;
use crate::state::bridge;
use crate::state::oauth;

/// Starts the upgrade that adds `push` to this browser's existing session.
pub(super) fn start_upgrade(
    alive: Alive,
    working: ReadSignal<bool>,
    set_working: WriteSignal<bool>,
    set_needed: WriteSignal<bool>,
    set_error: WriteSignal<Option<String>>,
) {
    if working.get_untracked() {
        return;
    }
    set_working.set(true);
    set_error.set(None);
    bridge::push::mark_upgrade_attempt();
    spawn_local(async move {
        let outcome = request_upgrade().await;
        alive.if_alive(move || match outcome {
            // `location.assign` has already started leaving the page. Releasing the button
            // costs nothing during the unload, and lets a Back button restore a usable card
            // instead of one stuck on "Opening your instance…".
            Ok(()) => set_working.set(false),
            Err(message) => {
                bridge::push::record_upgrade_failure(&message);
                set_needed.set(true);
                set_error.set(Some(message));
                set_working.set(false);
            }
        });
    });
}

/// Assigns the push error to the card's signal, or starts the upgrade for a missing scope.
pub(super) fn apply_error(
    error: &bridge::push::PushError,
    alive: Alive,
    working: ReadSignal<bool>,
    set_working: WriteSignal<bool>,
    set_needed: WriteSignal<bool>,
    set_error: WriteSignal<Option<String>>,
) {
    let missing = matches!(error, bridge::push::PushError::MissingScope);
    let sentence = (!missing).then(|| error.sentence().to_owned());
    alive.if_alive(move || {
        set_working.set(false);
        set_needed.set(missing);
        set_error.set(sentence);
    });
    if missing {
        alive.if_alive(move || start_upgrade(alive, working, set_working, set_needed, set_error));
    }
}

async fn request_upgrade() -> Result<(), String> {
    let Some(host) = bridge::session_host() else {
        return Err(format!(
            "Push notifications need permission from this instance, but this browser has no \
             active session to ask. Reload the page and choose “{UPGRADE_ACTION}” again."
        ));
    };
    let return_to = Route::Settings("notifications".to_owned()).path();
    oauth::begin_push_upgrade(&host, &return_to)
        .await
        .map_err(|reason| bridge::push::upgrade_failure(&reason))
}
