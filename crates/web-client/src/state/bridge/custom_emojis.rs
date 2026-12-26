//! The instance's custom-emoji catalogue, read once per account for every picker.
//!
//! The composer's picker and each reaction picker offer the same list: the instance's own
//! `/api/v1/custom_emojis` rows with shortcodes qualified by the server that hosts them.
//! Reading it once into an app-lifetime signal keeps a feed of cards from asking the
//! instance once per card.

use std::cell::RefCell;

use leptos::prelude::*;
use nodus_client_core::model::CustomEmoji;
use nodus_web::shared::account_state::AccountKey;

use super::{actions, active_cache_key, session_host};

thread_local! {
    /// The catalogue signal, created by [`install`] before the first mount.
    static CATALOGUE: RefCell<Option<RwSignal<Vec<CustomEmoji>>>> = const { RefCell::new(None) };

    /// The account whose catalogue is being read, so a switch asks the new instance.
    static ASKED: RefCell<Option<AccountKey>> = const { RefCell::new(None) };
}

/// Creates the catalogue signal before any card or composer can ask for it.
pub(super) fn install() {
    CATALOGUE.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(RwSignal::new(Vec::new()));
        }
    });
}

fn held() -> RwSignal<Vec<CustomEmoji>> {
    CATALOGUE
        .with_borrow(|slot| *slot)
        .expect("install_reactive_root() must run before the custom-emoji catalogue")
}

/// Forgets the catalogue when the account on screen changes.
pub(super) fn forget() {
    held().set(Vec::new());
    ASKED.with_borrow_mut(|slot| *slot = None);
}

/// The instance catalogue, with host-qualified custom-emoji shortcodes.
///
/// The first caller for an account starts the read; every later card and picker reads the
/// same signal rather than issuing a second request for the instance's largest metadata
/// list.
#[must_use]
pub fn catalogue() -> ReadSignal<Vec<CustomEmoji>> {
    let signal = held();
    let key = active_cache_key();
    if let Some(key) = key {
        let fresh = ASKED.with_borrow_mut(|asked| {
            if asked.as_ref() == Some(&key) {
                false
            } else {
                *asked = Some(key.clone());
                true
            }
        });
        if fresh {
            leptos::task::spawn_local(async move {
                let all = actions::custom_emojis().await;
                if active_cache_key().as_ref() == Some(&key) {
                    let host = session_host().unwrap_or_default();
                    signal.set(nodus_ui::emoji::qualified_catalogue(&all, &host));
                }
            });
        }
    }
    signal.read_only()
}
