//! The account migration card: the aliases this profile accepts and the move redirect.
//!
//! The card is shared markup; this module owns the one read that fills it and the three
//! writes behind its buttons. The SDK already turns an explained refusal into a sentence, so
//! this layer does not inspect status codes: whatever `bridge::migration` answers is what the
//! reader sees.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::AccountAlias;
use nodus_pages::pages::settings::migration::{
    AliasItem, MigrationCard as SharedMigrationCard, MovedTarget,
};

use crate::state::alive::Alive;
use crate::state::bridge::{migration, revision, session_identity, with_sdk};

/// One alias as the card paints it: a resolved account says `@user` locally and
/// `@user@host` remotely; an unresolved row says the actor URI this instance stored,
/// because there is no profile to name.
fn item(alias: AccountAlias) -> AliasItem {
    match alias.accounts.first() {
        Some(account) => AliasItem {
            id: alias.id,
            label: nodus_ui::display_handle(&account.acct),
            unresolved: false,
        },
        None => AliasItem {
            label: alias.id.clone(),
            id: alias.id,
            unresolved: true,
        },
    }
}

/// The signed-in profile's migration controls.
#[component]
pub fn MigrationCard() -> impl IntoView {
    let revision = revision();
    let alive = Alive::new();
    let signed_in = Signal::derive(move || {
        revision.get();
        with_sdk(|sdk| sdk.state().session.get().is_some())
    });
    // The redirect is read from the account the client already holds; a move made elsewhere
    // reaches this card through the credential read that opened the session.
    let moved_to = Signal::derive(move || {
        revision.get();
        with_sdk(|sdk| {
            sdk.state()
                .session
                .get()
                .and_then(|session| sdk.read_account(&session.account_id))
        })
        .and_then(|account| account.moved_to)
        .map(|moved| MovedTarget::of(&moved))
    });

    let (aliases, set_aliases) = signal(Vec::<AliasItem>::new());
    let (busy, set_busy) = signal(false);
    let (loaded, set_loaded) = signal(false);
    let (error, set_error) = signal(None::<String>);
    // Bumped after an alias add succeeds, so the shared form clears its draft only once the
    // instance accepted it and keeps the handle for a refusal to be corrected.
    let (alias_added, set_alias_added) = signal(0_u32);
    // Which account the list belongs to. The card is not remounted by a switch — the screen
    // it sits on stays — so the aliases read for the account that left would be the ones its
    // buttons act on: a `DELETE` for one account's alias sent to the other account's
    // instance.
    let (asked, set_asked) = signal(None::<(String, String)>);
    let identity = Signal::derive(move || {
        revision.get();
        session_identity()
    });

    // One read per account. A card that remounts is a new card, not a new list, so the
    // effect only runs while the answer for the account on show is still missing; a switch
    // drops the previous account's list and asks the new one's instance.
    Effect::new(move |_| {
        let current = identity.get();
        if asked.get_untracked() == current {
            return;
        }
        set_asked.set(current.clone());
        set_busy.set(false);
        set_loaded.set(false);
        set_error.set(None);
        set_aliases.set(Vec::new());
        let Some(wanted) = current else {
            return;
        };
        set_busy.set(true);
        let alive = alive;
        spawn_local(async move {
            let outcome = migration::aliases().await;
            alive.if_alive(|| {
                // An answer for an account that is no longer on show describes nobody.
                if asked.get_untracked().as_ref() != Some(&wanted) {
                    return;
                }
                set_busy.set(false);
                set_loaded.set(true);
                match outcome {
                    Ok(list) => {
                        set_aliases.set(list.into_iter().map(item).collect());
                        set_error.set(None);
                    }
                    Err(message) => set_error.set(Some(message)),
                }
            });
        });
    });

    let on_add_alias = Callback::new(move |acct: String| {
        if busy.get_untracked() {
            return;
        }
        let started = session_identity();
        set_busy.set(true);
        set_error.set(None);
        let alive = alive;
        spawn_local(async move {
            let outcome = migration::add_alias(acct.trim()).await;
            alive.if_alive(|| {
                // The switch changed the account while this write was in flight: the
                // answer describes the account that left, not the one now on screen.
                if session_identity() != started {
                    return;
                }
                set_busy.set(false);
                match outcome {
                    Ok(alias) => {
                        let alias = item(alias);
                        set_aliases.update(|list| {
                            if !list.iter().any(|held| held.id == alias.id) {
                                list.push(alias);
                            }
                        });
                        set_loaded.set(true);
                        set_alias_added.update(|count| *count = count.wrapping_add(1));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
            });
        });
    });

    let on_remove_alias = Callback::new(move |id: String| {
        if busy.get_untracked() {
            return;
        }
        let started = session_identity();
        set_busy.set(true);
        set_error.set(None);
        let alive = alive;
        spawn_local(async move {
            let outcome = migration::remove_alias(&id).await;
            alive.if_alive(|| {
                if session_identity() != started {
                    return;
                }
                set_busy.set(false);
                match outcome {
                    Ok(()) => {
                        set_aliases.update(|list| list.retain(|alias| alias.id != id));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
            });
        });
    });

    let on_move = Callback::new(move |acct: String| {
        if busy.get_untracked() {
            return;
        }
        let started = session_identity();
        set_busy.set(true);
        set_error.set(None);
        let alive = alive;
        spawn_local(async move {
            let outcome = migration::move_account(acct.trim()).await;
            alive.if_alive(|| {
                if session_identity() != started {
                    return;
                }
                set_busy.set(false);
                match outcome {
                    Ok(account) => {
                        // The answer is the account as the instance now holds it, redirect
                        // included. Feeding it to the shared cache repaints the moved notice
                        // without a second read.
                        crate::state::bridge::dispatch(
                            nodus_client_sdk::Command::AccountsUpserted {
                                accounts: vec![account],
                            },
                        );
                    }
                    Err(message) => set_error.set(Some(message)),
                }
            });
        });
    });

    view! {
        <SharedMigrationCard
            signed_in=signed_in
            aliases=aliases
            moved_to=moved_to
            busy=busy
            loaded=loaded
            error=error
            on_add_alias=Some(on_add_alias)
            on_remove_alias=Some(on_remove_alias)
            on_move=Some(on_move)
            alias_added=alias_added
        />
    }
}
