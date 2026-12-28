//! The accounts card: which identities this browser holds, and which one is on screen.
//!
//! Switching is a pointer move in the SDK registry, not a sign-in: the inactive account
//! keeps its tokens, its SDK and its timelines, so returning to it costs nothing. The
//! card therefore has no "loading" state of its own — the only thing that can fail is a
//! switch to an account whose SDK was never built in this page load, which is a message,
//! not a spinner.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::pages::settings::account::{AccountItem, AccountsCard as SharedAccountsCard};

use crate::state::bridge;
use crate::state::oauth;

#[component]
pub fn AccountsCard() -> impl IntoView {
    let (tick, set_tick) = signal(0u32);
    let (busy, set_busy) = signal(false);
    let (error, set_error) = signal(None::<String>);

    let accounts = Signal::derive(move || {
        tick.get();
        let current = bridge::active_key();
        bridge::account_list()
            .into_iter()
            .map(|account| {
                let key = account.key();
                let is_current = current.as_deref() == Some(key.as_str());
                let thumbnail_url = account
                    .avatar
                    .clone()
                    .or_else(|| is_current.then(bridge::current_avatar).flatten());
                AccountItem {
                    current: is_current,
                    thumbnail_url,
                    key,
                    label: nodus_ui::display_handle(&account.acct),
                    host: account.host.clone(),
                }
            })
            .collect()
    });

    let choose = move |key: String| {
        set_busy.set(true);
        set_error.set(None);
        match bridge::switch(&key) {
            Ok(()) => set_tick.update(|generation| *generation += 1),
            Err(message) => set_error.set(Some(message)),
        }
        set_busy.set(false);
    };

    let sign_out = move |()| {
        set_busy.set(true);
        spawn_local(async move {
            bridge::session::sign_out();
            set_tick.update(|generation| *generation += 1);
            set_busy.set(false);
        });
    };

    // Adding an account is a full sign-in round trip on the instance the caller named, or on
    // the one on screen when they asked for an alt. The browser leaves this page either way,
    // so the busy flag is never lowered on success -- there is nothing to lower it on.
    let add = move |host: String| {
        set_busy.set(true);
        set_error.set(None);
        spawn_local(async move {
            let host = host.trim().to_owned();
            let target = if host.is_empty() {
                bridge::session_host().unwrap_or_default()
            } else {
                host
            };
            if target.trim().is_empty() {
                set_error.set(Some("Sign in first.".to_owned()));
                set_busy.set(false);
                return;
            }
            let same_host = bridge::session_host()
                .is_some_and(|current| current.eq_ignore_ascii_case(&target));
            let result = if same_host {
                oauth::begin_add_account(&target).await
            } else {
                oauth::begin(&target).await
            };
            if let Err(message) = result {
                set_error.set(Some(message));
                set_busy.set(false);
            }
        });
    };

    view! {
        <SharedAccountsCard
            accounts=accounts
            busy=Signal::derive(move || busy.get())
            error=Signal::derive(move || error.get())
            on_switch=Some(Callback::new(choose))
            on_sign_out=Some(Callback::new(sign_out))
            on_add=Some(Callback::new(add))
        />
    }
}
