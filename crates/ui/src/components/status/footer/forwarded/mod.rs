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
    // Misskey reaction keys name custom emoji as `:name@host:` (or `:name@.:` for the
    // note's own host). The emoji list a note carries covers its body, not reactions, so a
    // key whose shortcode is not declared is resolved against the origin's emoji endpoint:
    // `https://{host}/emoji/{name}.webp`. The image proxy fetches it like any other remote
    // picture, and a host that does not serve that route leaves the literal key in place.
    let origin_host = status
        .account
        .acct
        .rsplit_once('@')
        .map(|(_, host)| host.trim().to_owned())
        .or_else(|| {
            status
                .url
                .as_deref()
                .and_then(|url| url.split_once("://").map(|(_, rest)| rest))
                .and_then(|rest| rest.split(['/', '?', '#']).next())
                .map(|host| host.trim().to_owned())
        });
    let declared: Vec<(String, String)> = emojis
        .iter()
        .map(|emoji| (emoji.shortcode.clone(), emoji.url.clone()))
        .collect();
    let mut derived: Vec<CustomEmoji> = Vec::new();
    for (key, _) in &entries {
        let Some(token) = key
            .strip_prefix(':')
            .and_then(|rest| rest.strip_suffix(':'))
            .filter(|token| !token.is_empty())
        else {
            continue;
        };
        if declared.iter().any(|(shortcode, _)| shortcode == token)
            || derived.iter().any(|emoji| emoji.shortcode == token)
        {
            continue;
        }
        let (name, host) = match token.split_once('@') {
            Some((name, host)) => (name, Some(host)),
            None => (token, None),
        };
        let safe_name = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'));
        if !safe_name {
            continue;
        }
        if let Some((_, url)) = declared.iter().find(|(shortcode, _)| shortcode == name) {
            derived.push(CustomEmoji {
                shortcode: token.to_owned(),
                url: crate::picture::remote_image(url),
                static_url: None,
            });
            continue;
        }
        let target_host = match host {
            Some(".") | None => origin_host.clone(),
            Some(host) => Some(host.to_owned()),
        };
        let Some(target_host) = target_host.filter(|host| safe_host(host)) else {
            continue;
        };
        derived.push(CustomEmoji {
            shortcode: token.to_owned(),
            url: crate::picture::remote_image(&format!("https://{target_host}/emoji/{name}.webp")),
            static_url: None,
        });
    }
    emojis.extend(derived);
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

/// Whether `host` is a plain instance host name the emoji endpoint can be built from.
fn safe_host(host: &str) -> bool {
    !host.is_empty()
        && host.contains('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}
