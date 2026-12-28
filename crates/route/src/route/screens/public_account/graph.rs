//! Loading and progressively auto-filling a visitor profile's follower and following lists.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use super::Tab;
use crate::route::Runtime;

const AUTO_FILL_CAP: usize = 2000;

pub(super) fn merge_unique(target: &mut Vec<Account>, incoming: Vec<Account>) {
    for acct in incoming {
        if !target.iter().any(|existing| existing.id == acct.id) {
            target.push(acct);
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the graph tabs read the screen's signals and runtime without copying its state"
)]
pub(super) fn on_tab(
    runtime: StoredValue<Arc<dyn Runtime>>,
    tab: RwSignal<Tab>,
    resolved: RwSignal<String>,
    host: String,
    followers: RwSignal<Option<Vec<Account>>>,
    following: RwSignal<Option<Vec<Account>>>,
    followers_cursor: RwSignal<Option<String>>,
    following_cursor: RwSignal<Option<String>>,
    followers_loading: RwSignal<bool>,
    following_loading: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    alive: crate::Alive,
) -> (Callback<()>, Callback<()>) {
    let f_host = host.clone();
    let load_followers_page = Callback::new(move |after: Option<String>| {
        if followers_loading.get_untracked() {
            return;
        }
        followers_loading.set(true);
        let done = Callback::new(
            move |result: Result<(Vec<Account>, Option<String>), String>| {
                alive.if_alive(|| {
                    followers_loading.set(false);
                    match result {
                        Ok((found, next)) => {
                            let added_any = !found.is_empty();
                            followers.update(|slot| {
                                let list = slot.get_or_insert_with(Vec::new);
                                merge_unique(list, found);
                            });
                            followers_cursor.set(if added_any { next } else { None });
                        }
                        Err(message) => {
                            followers_cursor.set(None);
                            error.set(Some(message));
                        }
                    }
                });
            },
        );
        runtime.get_value().load_public_account_followers_page(
            f_host.clone(),
            resolved.get_untracked(),
            after,
            None,
            done,
        );
    });

    let g_host = host;
    let load_following_page = Callback::new(move |after: Option<String>| {
        if following_loading.get_untracked() {
            return;
        }
        following_loading.set(true);
        let done = Callback::new(
            move |result: Result<(Vec<Account>, Option<String>), String>| {
                alive.if_alive(|| {
                    following_loading.set(false);
                    match result {
                        Ok((found, next)) => {
                            let added_any = !found.is_empty();
                            following.update(|slot| {
                                let list = slot.get_or_insert_with(Vec::new);
                                merge_unique(list, found);
                            });
                            following_cursor.set(if added_any { next } else { None });
                        }
                        Err(message) => {
                            following_cursor.set(None);
                            error.set(Some(message));
                        }
                    }
                });
            },
        );
        runtime.get_value().load_public_account_following_page(
            g_host.clone(),
            resolved.get_untracked(),
            after,
            None,
            done,
        );
    });

    // Initial load when a tab opens.
    Effect::new(move |_| match tab.get() {
        Tab::Posts => {}
        Tab::Followers => {
            if followers.get_untracked().is_none() {
                load_followers_page.run(None);
            }
        }
        Tab::Following => {
            if following.get_untracked().is_none() {
                load_following_page.run(None);
            }
        }
    });

    // Progressive auto-fill up to AUTO_FILL_CAP while the tab is open.
    Effect::new(move |_| {
        if tab.get() != Tab::Followers || followers_loading.get() {
            return;
        }
        let Some(cursor) = followers_cursor.get() else {
            return;
        };
        let count = followers.with(|slot| slot.as_ref().map_or(0, Vec::len));
        if count >= AUTO_FILL_CAP {
            return;
        }
        runtime.get_value().after(
            120,
            Callback::new(move |()| {
                alive.if_alive(|| {
                    if tab.get_untracked() == Tab::Followers && !followers_loading.get_untracked() {
                        load_followers_page.run(Some(cursor.clone()));
                    }
                });
            }),
        );
    });

    Effect::new(move |_| {
        if tab.get() != Tab::Following || following_loading.get() {
            return;
        }
        let Some(cursor) = following_cursor.get() else {
            return;
        };
        let count = following.with(|slot| slot.as_ref().map_or(0, Vec::len));
        if count >= AUTO_FILL_CAP {
            return;
        }
        runtime.get_value().after(
            120,
            Callback::new(move |()| {
                alive.if_alive(|| {
                    if tab.get_untracked() == Tab::Following && !following_loading.get_untracked() {
                        load_following_page.run(Some(cursor.clone()));
                    }
                });
            }),
        );
    });

    let more_followers =
        Callback::new(move |()| load_followers_page.run(followers_cursor.get_untracked()));
    let more_following =
        Callback::new(move |()| load_following_page.run(following_cursor.get_untracked()));
    (more_followers, more_following)
}
