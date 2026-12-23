//! An account a visitor reached from a shared post: its header, posts, and graph.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use crate::components::CardRenderer;
use crate::lists::account_row::AccountRow;
use crate::relative_age;

use super::super::Runtime;
use super::account::profile_rows;
use super::profile_state::{failure as profile_failure, loading as profile_loading};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Posts,
    Followers,
    Following,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Posts => "Posts",
            Self::Followers => "Followers",
            Self::Following => "Following",
        }
    }
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "the header, tabs, posts and two graph lists share one screen"
)]
pub fn PublicAccountScreen(
    runtime: Arc<dyn Runtime>,
    host: String,
    id: String,
    card: CardRenderer,
) -> impl IntoView {
    let runtime = StoredValue::new(runtime);
    let account = RwSignal::new(runtime.get_value().public_account(&host, &id));
    let statuses = RwSignal::new(runtime.get_value().public_account_statuses(&host, &id));
    let account_loaded = RwSignal::new(account.get_untracked().is_some());
    let statuses_loaded = RwSignal::new(
        runtime
            .get_value()
            .public_account_statuses_loaded(&host, &id),
    );
    let account_error = RwSignal::new(None::<String>);
    let statuses_error = RwSignal::new(None::<String>);
    let followers = RwSignal::new(runtime.get_value().public_account_followers(&host, &id));
    let following = RwSignal::new(runtime.get_value().public_account_following(&host, &id));
    // The address may name the account rather than number it. Once the first read comes
    // back the account's own id is known, and every further read uses that: a name is an
    // address, an id is what the graph endpoints take.
    let resolved = RwSignal::new(
        account
            .get_untracked()
            .map_or_else(|| id.clone(), |found| found.id),
    );
    let tab = RwSignal::new(Tab::Posts);
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let load_host = host.clone();
    let load_id = id.clone();
    let account_pending = RwSignal::new(false);
    let load_account = Callback::new(move |()| {
        if account_loaded.get_untracked() || account_pending.get_untracked() {
            return;
        }
        account_pending.set(true);
        let browse_host = load_host.clone();
        let browse_id = load_id.clone();
        let done = Callback::new(move |result: Result<Account, String>| {
            alive.if_alive(|| {
                account_pending.set(false);
                account_loaded.set(true);
                match result {
                    Ok(found) => {
                        runtime.get_value().note_browse(
                            "profile",
                            browse_host.clone(),
                            browse_id.clone(),
                            Some(found.acct.clone()),
                            Some(format!(
                                "https://{}/@{}",
                                browse_host,
                                found.acct.split('@').next().unwrap_or(&found.acct)
                            )),
                        );
                        resolved.set(found.id.clone());
                        account.set(Some(found));
                        account_error.set(None);
                    }
                    Err(message) => account_error.set(Some(message)),
                }
            });
        });
        runtime
            .get_value()
            .load_public_account(load_host.clone(), load_id.clone(), done);
    });

    let statuses_host = host.clone();
    let statuses_pending = RwSignal::new(false);
    let load_statuses = Callback::new(move |()| {
        if statuses_loaded.get_untracked() || statuses_pending.get_untracked() {
            return;
        }
        statuses_pending.set(true);
        let wanted = resolved.get_untracked();
        let done = Callback::new(
            move |result: Result<Vec<nodus_client_core::model::Status>, String>| {
                alive.if_alive(|| {
                    statuses_pending.set(false);
                    statuses_loaded.set(true);
                    match result {
                        Ok(found) => {
                            statuses_error.set(None);
                            statuses.set(found);
                        }
                        Err(message) => statuses_error.set(Some(message)),
                    }
                });
            },
        );
        runtime
            .get_value()
            .load_public_account_statuses(statuses_host.clone(), wanted, done);
    });

    Effect::new(move |_| {
        if !account_loaded.get_untracked() {
            load_account.run(());
        }
        if !statuses_loaded.get_untracked() {
            load_statuses.run(());
        }
    });

    let retry = Callback::new(move |()| {
        if account_error.get_untracked().is_some() {
            account_error.set(None);
            account_loaded.set(false);
            load_account.run(());
        }
        if statuses_error.get_untracked().is_some() {
            statuses_error.set(None);
            statuses_loaded.set(false);
            load_statuses.run(());
        }
    });

    let graph_host = host.clone();
    // The graph callbacks belong to the screen, not to the effect run that starts the
    // read: switching tabs re-runs the effect and disposes that run's owner, which would
    // take an in-flight callback with it and leave the list empty with no error.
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
                graph_host.clone(),
                resolved.get_untracked(),
                followers_done,
            );
        }
        Tab::Following => {
            if following.get_untracked().is_some() {
                return;
            }
            runtime.get_value().load_public_account_following(
                graph_host.clone(),
                resolved.get_untracked(),
                following_done,
            );
        }
    });

    let age_of = Callback::new(move |created: String| {
        relative_age(&created, runtime.get_value().now_millis())
    });
    let statuses_view = Signal::derive(move || statuses.get());
    let fields = Signal::derive(move || {
        account
            .get()
            .map(|profile| profile_rows(&profile.fields))
            .unwrap_or_default()
    });
    let card = StoredValue::new(card);
    let age_of = StoredValue::new(age_of);
    let link_host = host.clone();
    let active = Signal::derive(move || tab.get().label().to_owned());
    let tabs: ChildrenFn = Arc::new(move || {
        view! {
            <crate::chrome::ButtonTabList
                labels=vec!["Posts".to_owned(), "Followers".to_owned(), "Following".to_owned()]
                active=active
                on_select=Callback::new(move |label: String| {
                    tab.set(match label.as_str() {
                        "Followers" => Tab::Followers,
                        "Following" => Tab::Following,
                        _ => Tab::Posts,
                    });
                })
            />
        }
        .into_any()
    });
    let list_host = link_host;
    let list_id = id.clone();
    let rows: ChildrenFn = Arc::new(move || {
        let host = list_host.clone();
        let id = list_id.clone();
        view! {
            <div>
                {move || if tab.get() == Tab::Posts {
                    let host = host.clone();
                    let id = id.clone();
                    let older = move |_| {
                        let Some(last) = statuses.get_untracked().last().map(|s| s.id.clone()) else {
                            return;
                        };
                        let done = Callback::new(move |result: Result<Vec<_>, String>| {
                            alive.if_alive(|| {
                                if let Err(message) = result {
                                    error.set(Some(message));
                                }
                            });
                        });
                        runtime
                            .get_value()
                            .load_public_account_statuses_before(host.clone(), id.clone(), last, done);
                    };
                    view! {
                        <button class="btn btn-ghost btn-sm w-full" on:click=older>"Load older posts"</button>
                    }.into_any()
                } else {
                    let shown = match tab.get() {
                        Tab::Followers => followers.get().unwrap_or_default(),
                        _ => following.get().unwrap_or_default(),
                    };
                    // A row's account from this instance's own API carries a bare local
                    // `acct`; qualify it with the host the page was read from, so the
                    // handle link names that account and not one with the same name here.
                    let row_host = host.clone();
                    view! {
                        <ul class="flex flex-col gap-2">
                            {shown.into_iter().map(move |mut found| {
                                let acct = found.acct.trim_start_matches('@').to_owned();
                                if !acct.contains('@') && !row_host.is_empty() {
                                    found.acct = format!("{acct}@{row_host}");
                                }
                                view! {
                                    <AccountRow
                                        note=found.note.clone()
                                        account=found
                                        on_open=Callback::new(move |path: String| {
                                            runtime.get_value().navigate(path);
                                        })
                                    />
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            </div>
        }
        .into_any()
    });

    let tabs = StoredValue::new(tabs);
    let rows = StoredValue::new(rows);

    view! {
        <Show
            when=move || {
                account_loaded.get()
                    && statuses_loaded.get()
                    && account.get().is_some()
                    && account_error.get().is_none()
                    && statuses_error.get().is_none()
            }
            fallback=move || {
                if let Some(message) = account_error
                    .get()
                    .or_else(|| statuses_error.get())
                    .or_else(|| error.get())
                {
                    return profile_failure(message, Some(retry));
                }
                profile_loading("Looking this account up…")
            }
        >
            {move || account.get().map(|profile| view! {
                <crate::profile::ProfilePage
                    account=profile
                    relationship=None
                    statuses=statuses_view
                    show_statuses=tab.get() == Tab::Posts
                    show_verbs=false
                    tabs=tabs.get_value()
                    after=rows.get_value()
                    card=card.get_value()
                    age_of=age_of.get_value()
                    fields=fields
                    // A visitor's account was read from its own instance, so the id it
                    // carries is that instance's numbering; asking the active instance's
                    // style endpoint for it could draw a different local account's
                    // banners. The server paints this page with no reader either, so the
                    // visitor stays banner-free.
                    banners=None
                />
            })}
        </Show>
    }
}
