//! Display-only reaction chips forwarded on a status document.
//!
//! The Nodus backend folds a remote Misskey reaction tally into `status.reactions`; a
//! Mastodon client cannot place or remove one of those keys, so the chips are read-only.
//! Misskey sessions keep their interactive row from the bridge and pass that tally
//! separately, which is why the footer chooses one row or the other and never both.
//!
//! A key is either a Unicode emoji or a `:shortcode:` the account or status declares. The
//! shortcode resolves through the declared custom emoji when it has a usable URL; an
//! unknown or unsafe one stays as the literal text the instance sent.

use leptos::prelude::*;
use nodus_client_core::model::{CustomEmoji, Status};

/// The display-only chips for `status.reactions`; draws nothing when the list is empty.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn ReactionChips(
    /// The status whose forwarded tally to draw.
    status: Status,
) -> AnyView {
    let entries: Vec<(String, u64)> = status
        .reactions
        .iter()
        .filter(|reaction| !reaction.reaction.trim().is_empty())
        .map(|reaction| (reaction.reaction.clone(), reaction.count))
        .collect();
    if entries.is_empty() {
        return ().into_any();
    }
    let mut emojis = status.account.emojis.clone();
    emojis.extend(status.emojis.clone());
    let emojis: Vec<CustomEmoji> = emojis
        .into_iter()
        .map(|emoji| CustomEmoji {
            shortcode: emoji.shortcode,
            url: crate::picture::remote_image(&emoji.url),
            static_url: emoji
                .static_url
                .as_deref()
                .map(crate::picture::remote_image),
        })
        .collect();
    let chips: Vec<AnyView> = entries
        .iter()
        .map(|(key, count)| {
            let label = format!("{key} reaction, {count}");
            let key_html = crate::html::text_with_emojis(key, &emojis);
            view! {
                <span
                    class="btn btn-ghost btn-sm pointer-events-none h-auto min-h-8 max-w-full min-w-0 cursor-default whitespace-normal px-2 py-1 tabular-nums"
                    aria-label=label.clone()
                    title=label
                    data-reaction-chip=""
                >
                    <span class="inline-flex min-w-0 flex-wrap items-center break-all" inner_html=key_html></span>
                    <span class="ml-1 shrink-0 text-xs">{*count}</span>
                </span>
            }
            .into_any()
        })
        .collect();
    view! {
        <div class="flex w-full min-w-0 flex-wrap items-center gap-1" data-reactions="forwarded">
            {chips}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests;
