//! Hashtags, mentions and the permalink, in that order.

use leptos::prelude::*;
use nodus_client_core::model::{Mention, Tag};

use crate::icons::Icon;

/// Percent-encodes what a path segment or query string cannot carry; `encode_query` leaves
/// spaces as `%20`, which is valid in both places.
fn encode(text: &str) -> String {
    crate::html::encode_query(text)
}

/// Hashtags, mentions and the permalink, in that order.
#[component]
pub(super) fn StatusChips(
    /// The hashtags the instance found in the content.
    tags: Vec<Tag>,
    /// The accounts the instance found in the content.
    mentions: Vec<Mention>,
    /// The permalink, when the post is public enough to have one.
    url: Option<String>,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-center gap-1.5">
            <For each=move || tags.clone() key=|tag| format!("tag-{}", tag.name) let:tag>
                {
                    // The tag screen, not a search: a hashtag is a place with a timeline
                    // of its own, and a reader who clicks one expects to land there.
                    let href = format!("/tags/{}", encode(&tag.name));
                    view! {
                        <a class="badge badge-outline badge-sm gap-1" href=href title="Open this hashtag">
                            <Icon icon=Icon::Tag class="size-3"/>
                            {format!("#{}", tag.name)}
                        </a>
                    }
                }
            </For>
            <For
                each=move || mentions.clone()
                key=|mention| format!("mention-{}", mention.acct)
                let:mention
            >
                {
                    let href = crate::links::account_path(&mention.acct);
                    let shown = format!("@{}", mention.acct.trim_start_matches('@'));
                    // The chip draws a glyph and a bound handle, so the name has to be spelled
                    // out: an audit reads `{shown}` as no label, and the visible handle stays
                    // inside the name it announces (HIG C1, WCAG 2.5.3).
                    let label = format!("Open {shown} profile");
                    view! {
                        <a class="badge badge-ghost badge-sm gap-1" href=href title="Open this profile" aria-label=label>
                            <Icon icon=Icon::At class="size-3"/>
                            {shown}
                        </a>
                    }
                }
            </For>
            {url.filter(|href| crate::html::safe_url(href)).map(|url| view! {
                <a
                    class="ml-auto flex items-center gap-1 text-xs opacity-60 hover:opacity-100 focus-visible:opacity-100"
                    href=url
                    target="_blank"
                    rel="nofollow noopener noreferrer"
                    title="Open this post on its own instance"
                >
                    <Icon icon=Icon::Link class="size-3"/>
                    "Original"
                </a>
            })}
        </div>
    }
}
