//! The permalink under a status, when the post is public enough to have one.
//!
//! Mentions and hashtags already arrive as links inside the sanitised body, so repeating
//! them as a second row of badges only duplicated the post's own text. The one link that
//! has nowhere else to live is the post's address on its own instance.

use leptos::prelude::*;

use crate::icons::Icon;

/// The "Original" permalink, right-aligned on its own row when the post has one.
#[component]
pub(super) fn StatusPermalink(
    /// The permalink, when the post is public enough to have one.
    url: Option<String>,
) -> AnyView {
    url.filter(|href| crate::html::safe_url(href)).map_or_else(
        || ().into_any(),
        |url| {
            view! {
                <div class="flex items-center justify-end">
                    <a
                        class="flex items-center gap-1 text-xs opacity-60 hover:opacity-100 focus-visible:opacity-100"
                        href=url
                        target="_blank"
                        rel="nofollow noopener noreferrer"
                        title="Open this post on its own instance"
                    >
                        <Icon icon=Icon::Link class="size-3"/>
                        "Original"
                    </a>
                </div>
            }
            .into_any()
        },
    )
}
