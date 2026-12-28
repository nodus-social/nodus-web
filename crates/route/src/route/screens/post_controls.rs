//! Shared post filter & sort controls for profile Posts tabs.
//!
//! Both `AccountScreen` and `PublicAccountScreen` share this helper so filtering and
//! sorting behave identically whether the reader is signed in or visiting publicly.

use leptos::prelude::*;
use nodus_client_core::model::Status;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostFilter {
    #[default]
    All,
    PostsOnly,
    RepliesOnly,
    MediaOnly,
    NoBoosts,
}

impl PostFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::PostsOnly,
        Self::RepliesOnly,
        Self::MediaOnly,
        Self::NoBoosts,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::PostsOnly => "posts",
            Self::RepliesOnly => "replies",
            Self::MediaOnly => "media",
            Self::NoBoosts => "no_boosts",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::PostsOnly => "Posts only",
            Self::RepliesOnly => "Replies only",
            Self::MediaOnly => "Media only",
            Self::NoBoosts => "No boosts",
        }
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "infallible parser with fallback default for query parameters"
    )]
    pub fn from_str(value: &str) -> Self {
        match value {
            "posts" => Self::PostsOnly,
            "replies" => Self::RepliesOnly,
            "media" => Self::MediaOnly,
            "no_boosts" => Self::NoBoosts,
            _ => Self::All,
        }
    }

    pub fn matches(self, status: &Status) -> bool {
        let inner = status.reblog.as_deref().unwrap_or(status);
        match self {
            Self::All => true,
            Self::PostsOnly => status.in_reply_to_id.is_none() && status.reblog.is_none(),
            Self::RepliesOnly => status.in_reply_to_id.is_some(),
            Self::MediaOnly => !inner.media_attachments.is_empty(),
            Self::NoBoosts => status.reblog.is_none(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostSort {
    #[default]
    Newest,
    Oldest,
    MostLiked,
    MostBoosted,
}

impl PostSort {
    pub const ALL: [Self; 4] = [
        Self::Newest,
        Self::Oldest,
        Self::MostLiked,
        Self::MostBoosted,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Oldest => "oldest",
            Self::MostLiked => "liked",
            Self::MostBoosted => "boosted",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest",
            Self::Oldest => "Oldest",
            Self::MostLiked => "Most liked",
            Self::MostBoosted => "Most boosted",
        }
    }

    #[expect(
        clippy::should_implement_trait,
        reason = "infallible parser with fallback default for query parameters"
    )]
    pub fn from_str(value: &str) -> Self {
        match value {
            "oldest" => Self::Oldest,
            "liked" => Self::MostLiked,
            "boosted" => Self::MostBoosted,
            _ => Self::Newest,
        }
    }
}

/// Applies filter and sort order to loaded profile statuses.
pub fn filter_and_sort(statuses: Vec<Status>, filter: PostFilter, sort: PostSort) -> Vec<Status> {
    let mut out: Vec<Status> = statuses.into_iter().filter(|s| filter.matches(s)).collect();
    match sort {
        PostSort::Newest => out.sort_by(|a, b| b.created_at.cmp(&a.created_at)),
        PostSort::Oldest => out.sort_by(|a, b| a.created_at.cmp(&b.created_at)),
        PostSort::MostLiked => out.sort_by(|a, b| {
            let af = a.reblog.as_deref().unwrap_or(a).favourites_count;
            let bf = b.reblog.as_deref().unwrap_or(b).favourites_count;
            bf.cmp(&af).then_with(|| b.created_at.cmp(&a.created_at))
        }),
        PostSort::MostBoosted => out.sort_by(|a, b| {
            let ar = a.reblog.as_deref().unwrap_or(a).reblogs_count;
            let br = b.reblog.as_deref().unwrap_or(b).reblogs_count;
            br.cmp(&ar).then_with(|| b.created_at.cmp(&a.created_at))
        }),
    }
    out
}

/// Filter & sort bar rendered above a profile's Posts list on both SSR and CSR so the
/// row reserves its height from the first paint with zero hydration shift.
#[component]
pub fn PostFilterBar(
    filter: RwSignal<PostFilter>,
    sort: RwSignal<PostSort>,
    total: Signal<usize>,
    shown: Signal<usize>,
) -> impl IntoView {
    view! {
        <div class="flex min-h-12 flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2">
            <select
                class="select select-bordered select-sm"
                aria-label="Filter profile posts"
                prop:value=move || filter.get().as_str()
                on:change=move |ev| filter.set(PostFilter::from_str(&event_target_value(&ev)))
            >
                {PostFilter::ALL.into_iter().map(|opt| {
                    view! { <option value=opt.as_str()>{opt.label()}</option> }
                }).collect_view()}
            </select>
            <select
                class="select select-bordered select-sm"
                aria-label="Sort profile posts"
                prop:value=move || sort.get().as_str()
                on:change=move |ev| sort.set(PostSort::from_str(&event_target_value(&ev)))
            >
                {PostSort::ALL.into_iter().map(|opt| {
                    view! { <option value=opt.as_str()>{opt.label()}</option> }
                }).collect_view()}
            </select>
            <span class="ml-auto text-xs opacity-60 tabular-nums">
                {move || format!("{} of {} loaded", shown.get(), total.get())}
            </span>
        </div>
    }
}
