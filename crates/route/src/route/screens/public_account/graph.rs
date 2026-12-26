//! Loading a visitor profile's follower and following lists when their tab opens.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use super::Tab;
use crate::route::Runtime;

#[expect(
    clippy::too_many_arguments,
    reason = "the graph tabs read the screen's signals and runtime without copying its state"
)]
pub(super) fn on_tab(
    runtime: StoredValue<Arc<dyn Runtime>>,
    tab: RwSignal<Tab>,
    resolved: RwSignal<String>,
    host: String,
    followers: RwSignal<Option<Vec<Account>>>,
    following: RwSignal<Option<Vec<Account>>>,
    error: RwSignal<Option<String>>,
    alive: crate::Alive,
) {
    let followers_done = Callback::new(move |result: Result<Vec<Account>, String>| {
        alive.if_alive(|| match result {
            Ok(found) => followers.set(Some(found)),
            Err(message) => error.set(Some(message)),
        });
    });
    let following_done = Callback::new(move |result: Result<Vec<Account>, String>| {
        alive.if_alive(|| match result {
            Ok(found) => following.set(Some(found)),
            Err(message) => error.set(Some(message)),
        });
    });
    Effect::new(move |_| match tab.get() {
        Tab::Posts => {}
        Tab::Followers => {
            if followers.get_untracked().is_some() {
                return;
            }
            runtime.get_value().load_public_account_followers(
                host.clone(),
                resolved.get_untracked(),
                followers_done,
            );
        }
        Tab::Following => {
            if following.get_untracked().is_some() {
                return;
            }
            runtime.get_value().load_public_account_following(
                host.clone(),
                resolved.get_untracked(),
                following_done,
            );
        }
    });
}
