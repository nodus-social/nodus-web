//! Shared post filter & sort controls for profile Posts tabs.
//!
//! All query types, filtering, sorting, and count-label formatting live in
//! `nodus-client-core::model::profile_query` so both SSR and CSR stay thin.

use leptos::prelude::*;
pub use nodus_client_core::model::{
    ProfilePostFilter as PostFilter, ProfilePostQuery, ProfilePostSort as PostSort,
    ProfilePostsView,
};

/// Filter & sort bar rendered above a profile's Posts list on both SSR and CSR so the
/// row reserves its height from the first paint with zero hydration shift.
#[component]
pub fn PostFilterBar(
    filter: RwSignal<PostFilter>,
    sort: RwSignal<PostSort>,
    #[prop(into)] count_label: Signal<String>,
) -> impl IntoView {
    view! {
        <div class="flex min-h-12 flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2">
            <select
                class="select select-bordered select-sm"
                aria-label="Filter profile posts"
                prop:value=move || filter.get().as_str()
                on:change=move |ev| filter.set(PostFilter::from_str_lossy(&event_target_value(&ev)))
            >
                {PostFilter::ALL.into_iter().map(|opt| {
                    view! { <option value=opt.as_str()>{opt.label()}</option> }
                }).collect_view()}
            </select>
            <select
                class="select select-bordered select-sm"
                aria-label="Sort profile posts"
                prop:value=move || sort.get().as_str()
                on:change=move |ev| sort.set(PostSort::from_str_lossy(&event_target_value(&ev)))
            >
                {PostSort::ALL.into_iter().map(|opt| {
                    view! { <option value=opt.as_str()>{opt.label()}</option> }
                }).collect_view()}
            </select>
            <span class="ml-auto text-xs opacity-60 tabular-nums">
                {move || count_label.get()}
            </span>
        </div>
    }
}
