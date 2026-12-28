//! Shared rich follower/following list controls: search, filter, sort, follower count,
//! and relationship badges ("Mutual", "Following", "Follows you").
//!
//! Query models, local fallback filtering/sorting, and count-label formatting live in
//! `nodus-client-core::model::profile_query`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{Account, Relationship};
pub use nodus_client_core::model::{
    FollowListFilter as FollowFilter, FollowListQuery, FollowListSort as FollowSort, FollowListView,
};

use crate::lists::account_row::AccountRow;
use crate::route::Runtime;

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

/// Shared rich follower/following list backed by `FollowListView` from `nodus-sdk`.
#[component]
#[expect(
    clippy::implicit_hasher,
    reason = "Leptos Signal prop holds the standard HashSet"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one component owns search, filter chips, sort, badges, skeletons, and pagination"
)]
pub fn RichFollowList(
    runtime: Arc<dyn Runtime>,
    rows: Signal<Vec<Account>>,
    #[prop(optional)] peer_ids: Option<Signal<HashSet<String>>>,
    #[prop(into)] placeholder: String,
    #[prop(into)] has_more: Signal<bool>,
    #[prop(into)] loading: Signal<bool>,
    #[prop(optional)] total_count: Option<Signal<Option<u64>>>,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
    #[prop(optional)] on_query_change: Option<Callback<FollowListQuery>>,
    #[prop(optional)] server_driven: bool,
    #[prop(optional)] auto_more: Option<ChildrenFn>,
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

    let (query_text, set_query_text) = signal(String::new());
    let (filter, set_filter) = signal(FollowFilter::All);
    let (sort, set_sort) = signal(FollowSort::Default);
    let search_seq = RwSignal::new(0_u64);
    let relationships = RwSignal::new(HashMap::<String, Relationship>::new());
    let requested_ids = RwSignal::new(HashSet::<String>::new());
    let alive = crate::Alive::new();

    // Fetch viewer relationships in batches of at most 40 when signed in.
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
    let projected = Memo::new(move |_| {
        let query = FollowListQuery {
            q: query_text.get(),
            filter: filter.get(),
            sort: sort.get(),
        };
        let rels = relationships.get();
        let peers = peer_ids.map_or_default(|s| s.get());
        let total = total_count.and_then(|s| s.get());
        let next_cursor = has_more.get().then(|| "more".to_owned());
        FollowListView::project(
            rows.get(),
            total,
            next_cursor,
            &query,
            server_driven,
            &rels,
            &peers,
            &local_host,
            &qualify_host,
        )
    });

    let filter_options = FollowFilter::options(signed_in);
    let emit_query = move |q: String, f: FollowFilter, s: FollowSort| {
        if let Some(cb) = on_query_change {
            cb.run(
                FollowListQuery {
                    q,
                    filter: f,
                    sort: s,
                }
                .normalized(),
            );
        }
    };

    view! {
        <div class="flex flex-col gap-3">
            <div class="flex min-h-12 flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2">
                <input
                    type="search"
                    class="input input-bordered input-sm min-w-44 flex-1"
                    placeholder=placeholder.clone()
                    aria-label=placeholder.clone()
                    prop:value=move || query_text.get()
                    on:input=move |ev| {
                        let val = event_target_value(&ev);
                        set_query_text.set(val.clone());
                        if on_query_change.is_some() {
                            let seq = search_seq.get_untracked().wrapping_add(1);
                            search_seq.set(seq);
                            let active_filter = filter.get_untracked();
                            let active_sort = sort.get_untracked();
                            runtime.get_value().after(
                                250,
                                Callback::new(move |()| {
                                    alive.if_alive(|| {
                                        if search_seq.get_untracked() == seq {
                                            emit_query(val.clone(), active_filter, active_sort);
                                        }
                                    });
                                }),
                            );
                        }
                    }
                />
                <select
                    class="select select-bordered select-sm"
                    aria-label="Filter accounts"
                    prop:value=move || filter.get().as_str()
                    on:change=move |ev| {
                        let next = FollowFilter::from_str_lossy(&event_target_value(&ev));
                        set_filter.set(next);
                        emit_query(query_text.get_untracked(), next, sort.get_untracked());
                    }
                >
                    {filter_options.into_iter().map(|opt| {
                        view! { <option value=opt.as_str()>{opt.label()}</option> }
                    }).collect_view()}
                </select>
                <select
                    class="select select-bordered select-sm"
                    aria-label="Sort accounts"
                    prop:value=move || sort.get().as_str()
                    on:change=move |ev| {
                        let next = FollowSort::from_str_lossy(&event_target_value(&ev));
                        set_sort.set(next);
                        emit_query(query_text.get_untracked(), filter.get_untracked(), next);
                    }
                >
                    {FollowSort::ALL.into_iter().map(|opt| {
                        view! { <option value=opt.as_str()>{opt.label()}</option> }
                    }).collect_view()}
                </select>
                <span class="text-xs opacity-60 tabular-nums">
                    {move || projected.with(FollowListView::count_label)}
                </span>
            </div>

            <Show when=move || loading.get() && projected.with(|view| view.items.is_empty())>
                <nodus_ui::AccountRowSkeletonList count=4/>
            </Show>

            <Show when=move || {
                !loading.get() && projected.with(|view| view.items.is_empty() && view.filtered)
            }>
                <p class="rounded-box border border-base-300 bg-base-100 p-4 text-sm opacity-70">
                    "No matching accounts."
                </p>
            </Show>

            <ul class="flex flex-col gap-2">
                <For each=move || projected.get().items key=|a| a.id.clone() let:account>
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
                    "Load more"
                </button>
            </Show>
            {auto_more.map(|more| more())}
        </div>
    }
}
