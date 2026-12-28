//! Shared rich follower/following list controls: search, filter, sort, follower count,
//! and relationship badges ("Mutual", "Following", "Follows you").

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Relationship};

use crate::lists::account_row::AccountRow;
use crate::route::Runtime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FollowFilter {
    #[default]
    All,
    Mutuals,
    FollowsYou,
    YouFollow,
    Local,
    Remote,
}

impl FollowFilter {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mutuals => "mutuals",
            Self::FollowsYou => "follows_you",
            Self::YouFollow => "you_follow",
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Mutuals => "Mutuals",
            Self::FollowsYou => "Follows you",
            Self::YouFollow => "You follow",
            Self::Local => "Local",
            Self::Remote => "Remote",
        }
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "infallible parser with fallback default for query parameters"
    )]
    pub fn from_str(value: &str) -> Self {
        match value {
            "mutuals" => Self::Mutuals,
            "follows_you" => Self::FollowsYou,
            "you_follow" => Self::YouFollow,
            "local" => Self::Local,
            "remote" => Self::Remote,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FollowSort {
    #[default]
    Default,
    MostFollowers,
    FewestFollowers,
    NameAsc,
    RecentlyActive,
}

impl FollowSort {
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::MostFollowers,
        Self::FewestFollowers,
        Self::NameAsc,
        Self::RecentlyActive,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::MostFollowers => "followers_desc",
            Self::FewestFollowers => "followers_asc",
            Self::NameAsc => "name",
            Self::RecentlyActive => "recent",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default order",
            Self::MostFollowers => "Most followers",
            Self::FewestFollowers => "Fewest followers",
            Self::NameAsc => "Name A–Z",
            Self::RecentlyActive => "Recently active",
        }
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "infallible parser with fallback default for query parameters"
    )]
    pub fn from_str(value: &str) -> Self {
        match value {
            "followers_desc" => Self::MostFollowers,
            "followers_asc" => Self::FewestFollowers,
            "name" => Self::NameAsc,
            "recent" => Self::RecentlyActive,
            _ => Self::Default,
        }
    }
}

/// Formats a follower count compactly without needing extra crates.
#[expect(
    clippy::cast_precision_loss,
    reason = "compact display rounding for counts >= 10k"
)]
pub fn format_count(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 10_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// Shared rich follower/following list with client-side search, optional server `?q=`
/// callback, filter chips, sort selector, follower counts, viewer relationship badges,
/// and cross-list mutual badges.
#[component]
#[expect(
    clippy::implicit_hasher,
    reason = "Leptos Signal prop holds the standard HashSet"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one component owns search, filter chips, sort, badges, and pagination"
)]
pub fn RichFollowList(
    runtime: Arc<dyn Runtime>,
    rows: Signal<Vec<Account>>,
    #[prop(optional)] peer_ids: Option<Signal<HashSet<String>>>,
    #[prop(into)] placeholder: String,
    #[prop(into)] has_more: Signal<bool>,
    #[prop(into)] loading: Signal<bool>,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
    #[prop(optional)] on_server_search: Option<Callback<String>>,
    #[prop(optional)] row_host: String,
) -> impl IntoView {
    let runtime = StoredValue::new(runtime);
    let mounted = RwSignal::new(false);
    Effect::new(move |_| mounted.set(true));

    let signed_in = runtime.get_value().session_host().is_some();
    let local_host = runtime
        .get_value()
        .session_host()
        .unwrap_or_else(|| row_host.clone())
        .to_ascii_lowercase();

    let (query, set_query) = signal(String::new());
    let (filter, set_filter) = signal(FollowFilter::All);
    let (sort, set_sort) = signal(FollowSort::Default);
    let relationships = RwSignal::new(HashMap::<String, Relationship>::new());
    let requested_ids = RwSignal::new(HashSet::<String>::new());
    let alive = crate::Alive::new();

    // Fetch viewer relationships in batches when signed in.
    Effect::new(move |_| {
        if !signed_in {
            return;
        }
        let missing: Vec<String> = rows.with(|items| {
            requested_ids.with_untracked(|seen| {
                items
                    .iter()
                    .map(|a| a.id.clone())
                    .filter(|id| !seen.contains(id))
                    .collect()
            })
        });
        if missing.is_empty() {
            return;
        }
        requested_ids.update(|seen| {
            for id in &missing {
                seen.insert(id.clone());
            }
        });
        let done = Callback::new(move |result: Result<Vec<Relationship>, String>| {
            alive.if_alive(|| {
                if let Ok(list) = result {
                    relationships.update(|map| {
                        for rel in list {
                            map.insert(rel.id.0.clone(), rel);
                        }
                    });
                }
            });
        });
        runtime.get_value().load_relationships(missing, done);
    });

    let qualify_host = row_host.clone();
    let processed = Memo::new(move |_| {
        let q = query.get().trim().to_ascii_lowercase();
        let active_filter = filter.get();
        let active_sort = sort.get();
        let rels = relationships.get();
        let peers = peer_ids.map(|s| s.get()).unwrap_or_default();
        let local_host = local_host.clone();

        let mut list: Vec<Account> = rows
            .get()
            .into_iter()
            .map(|mut account| {
                let acct = account.acct.trim_start_matches('@').to_owned();
                if !acct.contains('@') && !qualify_host.is_empty() {
                    account.acct = format!("{acct}@{qualify_host}");
                }
                account
            })
            .filter(|account| {
                if !q.is_empty()
                    && !account.acct.to_ascii_lowercase().contains(&q)
                    && !account.display_name.to_ascii_lowercase().contains(&q)
                {
                    return false;
                }
                let rel = rels.get(&account.id);
                let is_mutual = rel.is_some_and(|r| r.following && r.followed_by)
                    || peers.contains(&account.id);
                let is_local = match account.acct.trim_start_matches('@').split_once('@') {
                    Some((_, host)) => {
                        !local_host.is_empty() && host.eq_ignore_ascii_case(&local_host)
                    }
                    None => true,
                };
                match active_filter {
                    FollowFilter::All => true,
                    FollowFilter::Mutuals => is_mutual,
                    FollowFilter::FollowsYou => rel.is_some_and(|r| r.followed_by),
                    FollowFilter::YouFollow => rel.is_some_and(|r| r.following),
                    FollowFilter::Local => is_local,
                    FollowFilter::Remote => !is_local,
                }
            })
            .collect();

        match active_sort {
            FollowSort::Default => {}
            FollowSort::MostFollowers => {
                list.sort_by_key(|a| std::cmp::Reverse(a.followers_count));
            }
            FollowSort::FewestFollowers => {
                list.sort_by_key(|a| a.followers_count);
            }
            FollowSort::NameAsc => {
                list.sort_by(|a, b| {
                    let an = if a.display_name.is_empty() {
                        &a.acct
                    } else {
                        &a.display_name
                    };
                    let bn = if b.display_name.is_empty() {
                        &b.acct
                    } else {
                        &b.display_name
                    };
                    an.to_ascii_lowercase().cmp(&bn.to_ascii_lowercase())
                });
            }
            FollowSort::RecentlyActive => {
                list.sort_by(|a, b| b.last_status_at.cmp(&a.last_status_at));
            }
        }
        list
    });

    let filter_options: Vec<FollowFilter> = if signed_in {
        vec![
            FollowFilter::All,
            FollowFilter::Mutuals,
            FollowFilter::FollowsYou,
            FollowFilter::YouFollow,
            FollowFilter::Local,
            FollowFilter::Remote,
        ]
    } else {
        vec![
            FollowFilter::All,
            FollowFilter::Mutuals,
            FollowFilter::Local,
            FollowFilter::Remote,
        ]
    };

    view! {
        <div class="flex flex-col gap-3">
            <div class="flex min-h-12 flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2">
                <input
                    type="search"
                    class="input input-bordered input-sm min-w-44 flex-1"
                    placeholder=placeholder.clone()
                    aria-label=placeholder.clone()
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        let val = event_target_value(&ev);
                        set_query.set(val.clone());
                        if has_more.get_untracked()
                            && let Some(cb) = on_server_search
                        {
                            cb.run(val);
                        }
                    }
                />
                <select
                    class="select select-bordered select-sm"
                    aria-label="Filter accounts"
                    prop:value=move || filter.get().as_str()
                    on:change=move |ev| {
                        set_filter.set(FollowFilter::from_str(&event_target_value(&ev)));
                    }
                >
                    {filter_options.clone().into_iter().map(|opt| {
                        view! { <option value=opt.as_str()>{opt.label()}</option> }
                    }).collect_view()}
                </select>
                <select
                    class="select select-bordered select-sm"
                    aria-label="Sort accounts"
                    prop:value=move || sort.get().as_str()
                    on:change=move |ev| {
                        set_sort.set(FollowSort::from_str(&event_target_value(&ev)));
                    }
                >
                    {FollowSort::ALL.into_iter().map(|opt| {
                        view! { <option value=opt.as_str()>{opt.label()}</option> }
                    }).collect_view()}
                </select>
                <span class="text-xs opacity-60 tabular-nums">
                    {move || {
                        let shown = processed.with(Vec::len);
                        let loaded = rows.with(Vec::len);
                        if has_more.get() {
                            format!("{shown} shown · {loaded}+ loaded")
                        } else {
                            format!("{shown} of {loaded}")
                        }
                    }}
                </span>
            </div>

            <ul class="flex flex-col gap-2">
                <For each=move || processed.get() key=|a| a.id.clone() let:account>
                    {
                        let count = account.followers_count;
                        let id = account.id.clone();
                        let after: ChildrenFn = Arc::new(move || {
                            let id = id.clone();
                            view! {
                                <div class="flex min-h-8 min-w-[5.5rem] shrink-0 flex-col items-end gap-1 text-right">
                                    <span class="text-xs opacity-70 tabular-nums">
                                        {format!("{} followers", format_count(count))}
                                    </span>
                                    <Show when=move || mounted.get()>
                                        {
                                            let id = id.clone();
                                            move || {
                                                let rel = relationships.with(|m| m.get(&id).cloned());
                                                let cross_mutual = peer_ids
                                                    .is_some_and(|p| p.with(|s| s.contains(&id)));
                                                if rel.as_ref().is_some_and(|r| r.following && r.followed_by)
                                                    || cross_mutual
                                                {
                                                    view! { <span class="badge badge-primary badge-xs">"Mutual"</span> }.into_any()
                                                } else if rel.as_ref().is_some_and(|r| r.followed_by) {
                                                    view! { <span class="badge badge-outline badge-xs">"Follows you"</span> }.into_any()
                                                } else if rel.as_ref().is_some_and(|r| r.following) {
                                                    view! { <span class="badge badge-ghost badge-xs">"Following"</span> }.into_any()
                                                } else {
                                                    ().into_any()
                                                }
                                            }
                                        }
                                    </Show>
                                </div>
                            }
                            .into_any()
                        });
                        view! {
                            <AccountRow
                                note=account.note.clone()
                                account=account
                                after=after
                                on_open=Callback::new(move |path: String| {
                                    runtime.get_value().navigate(path);
                                })
                            />
                        }
                    }
                </For>
            </ul>

            <Show when=move || has_more.get()>
                <button
                    type="button"
                    class="btn btn-outline btn-sm self-center"
                    disabled=move || loading.get()
                    on:click=move |_| {
                        if let Some(cb) = on_load_more {
                            cb.run(());
                        }
                    }
                >
                    {move || if loading.get() { "Loading more…" } else { "Load more" }}
                </button>
            </Show>
        </div>
    }
}
