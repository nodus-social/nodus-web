//! Pure visual skeleton placeholders for SSR and cold-backfill states.
//!
//! Marked `aria-hidden="true"` with no headings, buttons, or passive `"Loading…"` text
//! so accessibility guards stay clean and real content swaps in with minimal layout shift.

use leptos::prelude::*;

/// Skeleton cards shaped like status cards while the first page is absent or backfilling.
#[component]
pub fn StatusCardSkeletonList(#[prop(default = 3)] count: usize) -> impl IntoView {
    view! {
        <div class="flex flex-col gap-3" aria-hidden="true" data-skeleton-list="status">
            {(0..count)
                .map(|_| {
                    view! {
                        <article
                            class="card border border-base-300 bg-base-100 p-4 [contain:layout_style]"
                            aria-hidden="true"
                            data-skeleton="status"
                        >
                            <div class="flex items-start gap-3">
                                <div class="h-10 w-10 shrink-0 animate-pulse rounded-full bg-base-300/60"></div>
                                <div class="flex min-w-0 flex-1 flex-col gap-2">
                                    <div class="h-3.5 w-36 animate-pulse rounded bg-base-300/70"></div>
                                    <div class="h-3 w-24 animate-pulse rounded bg-base-300/50"></div>
                                </div>
                            </div>
                            <div class="mt-3 flex flex-col gap-2">
                                <div class="h-3.5 w-full animate-pulse rounded bg-base-300/60"></div>
                                <div class="h-3.5 w-5/6 animate-pulse rounded bg-base-300/60"></div>
                                <div class="h-3.5 w-2/3 animate-pulse rounded bg-base-300/50"></div>
                            </div>
                            <div class="mt-4 flex gap-6">
                                <div class="h-3 w-10 animate-pulse rounded bg-base-300/40"></div>
                                <div class="h-3 w-10 animate-pulse rounded bg-base-300/40"></div>
                                <div class="h-3 w-10 animate-pulse rounded bg-base-300/40"></div>
                            </div>
                        </article>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// Skeleton rows shaped like account rows while a followers/following list is loading.
#[component]
pub fn AccountRowSkeletonList(#[prop(default = 4)] count: usize) -> impl IntoView {
    view! {
        <ul class="flex flex-col gap-2" aria-hidden="true" data-skeleton-list="account">
            {(0..count)
                .map(|_| {
                    view! {
                        <li
                            class="flex items-center gap-3 rounded-box border border-base-300 bg-base-100 p-3"
                            aria-hidden="true"
                            data-skeleton="account"
                        >
                            <div class="h-10 w-10 shrink-0 animate-pulse rounded-full bg-base-300/60"></div>
                            <div class="flex min-w-0 flex-1 flex-col gap-2">
                                <div class="h-3.5 w-32 animate-pulse rounded bg-base-300/70"></div>
                                <div class="h-3 w-44 max-w-full animate-pulse rounded bg-base-300/50"></div>
                            </div>
                            <div class="h-3 w-16 shrink-0 animate-pulse rounded bg-base-300/50"></div>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
    }
}
