//! An account a visitor reached from a shared post: its header, posts, and graph.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use crate::components::CardRenderer;
use crate::lists::account_row::AccountRow;
use crate::relative_age;

use super::super::Runtime;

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
    let followers = RwSignal::new(runtime.get_value().public_account_followers(&host, &id));
    let following = RwSignal::new(runtime.get_value().public_account_following(&host, &id));
    // The address may name the account rather than number it. Once the first read comes
    // back the account's own id is known, and every further read uses that: a name is an
    // address, an id is what the graph endpoints take.
    let resolved = RwSignal::new(id.clone());
    let tab = RwSignal::new(Tab::Posts);
    let error = RwSignal::new(None::<String>);
    let alive = crate::Alive::new();

    let load_host = host.clone();
    let load_id = id.clone();
    let effect_host = host.clone();
    let effect_id = id.clone();
    Effect::new(move |_| {
        if account.get_untracked().is_some() && !statuses.get_untracked().is_empty() {
            return;
        }
        let browse_host = effect_host.clone();
        let browse_id = effect_id.clone();
        let done = Callback::new(move |result: Result<Account, String>| {
            alive.if_alive(|| match result {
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
                }
                Err(message) => error.set(Some(message)),
            });
        });
        runtime
            .get_value()
            .load_public_account(load_host.clone(), load_id.clone(), done);
        let done = Callback::new(
            move |result: Result<Vec<nodus_client_core::model::Status>, String>| {
                alive.if_alive(|| match result {
                    Ok(found) => statuses.set(found),
                    Err(message) => error.set(Some(message)),
                });
            },
        );
        let wanted = resolved.get_untracked();
        runtime
            .get_value()
            .load_public_account_statuses(load_host.clone(), wanted, done);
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
            when=move || account.get().is_some()
            fallback=move || {
                view! {
                    <crate::Screen>
                        <Show when=move || error.get().is_some()>
                            <crate::Note class="text-error text-xs">
                                {move || nodus_ui::capabilities::explain(error.get())}
                            </crate::Note>
                        </Show>
                        <crate::Note>"Looking this account up…"</crate::Note>
                    </crate::Screen>
                }
                .into_any()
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
