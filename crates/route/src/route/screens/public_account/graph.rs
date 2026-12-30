//! On-demand loading of a visitor profile's follower and following lists.
//!
//! No background auto-fill loops: the first 10 accounts load when the tab opens (or when
//! search/filter/sort changes), and further pages load strictly on scroll or "Load more".

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, FollowListQuery};

use super::super::profile_tabs::Tab;
use crate::route::Runtime;

pub(super) fn merge_unique(target: &mut Vec<Account>, incoming: Vec<Account>) {
    for acct in incoming {
        if !target.iter().any(|existing| existing.id == acct.id) {
            target.push(acct);
        }
    }
}

/// Callback pair `(reload_for_query, load_more)` for both graph tabs.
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
    followers_query: RwSignal<FollowListQuery>,
    following_query: RwSignal<FollowListQuery>,
    error: RwSignal<Option<String>>,
    alive: crate::Alive,
) -> (
    Callback<()>,
    Callback<()>,
    Callback<FollowListQuery>,
    Callback<FollowListQuery>,
) {
    let f_seq = RwSignal::new(0_u64);
    let g_seq = RwSignal::new(0_u64);

    let f_host = host.clone();
    let load_followers_page = Callback::new(move |(after, reset): (Option<String>, bool)| {
        if !reset && followers_loading.get_untracked() {
            return;
        }
        let seq = f_seq.get_untracked().wrapping_add(1);
        f_seq.set(seq);
        followers_loading.set(true);
        error.set(None);
        let query = followers_query.get_untracked();
        let done = Callback::new(
            move |result: Result<(Vec<Account>, Option<String>), String>| {
                alive.if_alive(|| {
                    if f_seq.get_untracked() != seq {
                        return;
                    }
                    followers_loading.set(false);
                    match result {
                        Ok((found, next)) => {
                            let added_any = !found.is_empty();
                            followers.update(|slot| {
                                if reset {
                                    *slot = Some(found);
                                } else {
                                    let list = slot.get_or_insert_with(Vec::new);
                                    merge_unique(list, found);
                                }
                            });
                            followers_cursor.set(if added_any { next } else { None });
                        }
                        Err(message) => {
                            if reset {
                                followers.set(Some(Vec::new()));
                            }
                            followers_cursor.set(None);
                            error.set(Some(message));
                        }
                    }
                });
            },
        );
        runtime.get_value().load_public_account_follow_query(
            f_host.clone(),
            resolved.get_untracked(),
            true,
            query,
            after,
            done,
        );
    });

    let g_host = host;
    let load_following_page = Callback::new(move |(after, reset): (Option<String>, bool)| {
        if !reset && following_loading.get_untracked() {
            return;
        }
        let seq = g_seq.get_untracked().wrapping_add(1);
        g_seq.set(seq);
        following_loading.set(true);
        error.set(None);
        let query = following_query.get_untracked();
        let done = Callback::new(
            move |result: Result<(Vec<Account>, Option<String>), String>| {
                alive.if_alive(|| {
                    if g_seq.get_untracked() != seq {
                        return;
                    }
                    following_loading.set(false);
                    match result {
                        Ok((found, next)) => {
                            let added_any = !found.is_empty();
                            following.update(|slot| {
                                if reset {
                                    *slot = Some(found);
                                } else {
                                    let list = slot.get_or_insert_with(Vec::new);
                                    merge_unique(list, found);
                                }
                            });
                            following_cursor.set(if added_any { next } else { None });
                        }
                        Err(message) => {
                            if reset {
                                following.set(Some(Vec::new()));
                            }
                            following_cursor.set(None);
                            error.set(Some(message));
                        }
                    }
                });
            },
        );
        runtime.get_value().load_public_account_follow_query(
            g_host.clone(),
            resolved.get_untracked(),
            false,
            query,
            after,
            done,
        );
    });

    // Initial load of the first 10 rows when a tab opens.
    Effect::new(move |_| match tab.get() {
        Tab::Posts | Tab::Media => {}
        Tab::Followers => {
            if followers.get_untracked().is_none() {
                load_followers_page.run((None, true));
            }
        }
        Tab::Following => {
            if following.get_untracked().is_none() {
                load_following_page.run((None, true));
            }
        }
    });

    let more_followers = Callback::new(move |()| {
        if let Some(after) = followers_cursor.get_untracked() {
            load_followers_page.run((Some(after), false));
        }
    });
    let more_following = Callback::new(move |()| {
        if let Some(after) = following_cursor.get_untracked() {
            load_following_page.run((Some(after), false));
        }
    });
    let query_followers = Callback::new(move |next_query: FollowListQuery| {
        followers_query.set(next_query);
        followers_cursor.set(None);
        load_followers_page.run((None, true));
    });
    let query_following = Callback::new(move |next_query: FollowListQuery| {
        following_query.set(next_query);
        following_cursor.set(None);
        load_following_page.run((None, true));
    });
    (
        more_followers,
        more_following,
        query_followers,
        query_following,
    )
}
