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
use nodus_client_core::model::Status;

/// The number of highest-count reaction chips shown before offering an expand toggle.
pub(crate) const DEFAULT_VISIBLE_REACTIONS: usize = 10;

/// Sorts reaction entries by count descending, preserving relative order on ties.
pub(crate) fn sort_reactions(entries: &mut [(String, u64)], mine: Option<&str>) {
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    if entries.len() <= DEFAULT_VISIBLE_REACTIONS {
        return;
    }
    let Some(mine_key) = mine else {
        return;
    };
    let Some(pos) = entries.iter().position(|(key, _)| key == mine_key) else {
        return;
    };
    if pos >= DEFAULT_VISIBLE_REACTIONS {
        entries[DEFAULT_VISIBLE_REACTIONS - 1..=pos].rotate_right(1);
    }
}

/// The display-only chips for `status.reactions`; draws nothing when the list is empty.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "a Leptos component receives its props by value and renders the capped chip row + expand toggle"
)]
pub fn ReactionChips(
    /// The status whose forwarded tally to draw.
    status: Status,
) -> AnyView {
    let mut entries: Vec<(String, u64)> = status
        .reactions
        .iter()
        .filter(|reaction| !reaction.reaction.trim().is_empty())
        .map(|reaction| (reaction.reaction.clone(), reaction.count))
        .collect();
    if entries.is_empty() {
        return ().into_any();
    }
    sort_reactions(&mut entries, None);
    let total = entries.len();
    let expanded = RwSignal::new(false);
    let mut emojis = status.account.emojis.clone();
    emojis.extend(status.emojis.clone());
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
        .map(|emoji| {
            let url = if emoji.url.trim().is_empty() {
                emoji.static_url.clone().unwrap_or_default()
            } else {
                emoji.url.clone()
            };
            (emoji.shortcode.clone(), crate::picture::remote_image(&url))
        })
        .collect();
    let declared = StoredValue::new(declared);
    let origin_host = StoredValue::new(origin_host);
    let entries = StoredValue::new(entries);
    view! {
        <div class="flex w-full min-w-0 flex-wrap items-center gap-1" data-reactions="forwarded">
            {move || {
                let is_expanded = expanded.get();
                let limit = if is_expanded || total <= DEFAULT_VISIBLE_REACTIONS {
                    total
                } else {
                    DEFAULT_VISIBLE_REACTIONS
                };
                let hidden = total.saturating_sub(limit);
                let chips = entries.with_value(|list| {
                    declared.with_value(|declared| {
                        origin_host.with_value(|host| {
                            list.iter()
                                .take(limit)
                                .map(|(key, count)| {
                                    let label = format!("{key} reaction, {count}");
                                    let glyph = StoredValue::new(reaction_glyph(
                                        key,
                                        declared,
                                        host.as_deref(),
                                    ));
                                    view! {
                                        <span
                                            class="btn btn-ghost btn-sm pointer-events-none h-auto min-h-8 max-w-full min-w-0 cursor-default whitespace-normal px-2 py-1 tabular-nums"
                                            aria-label=label.clone()
                                            title=label
                                            data-reaction-chip=""
                                        >
                                            <span class="inline-flex min-w-0 flex-wrap items-center break-all">
                                                <ReactionGlyph glyph=glyph/>
                                            </span>
                                            <span class="ml-1 shrink-0 text-xs">{*count}</span>
                                        </span>
                                    }
                                    .into_any()
                                })
                                .collect::<Vec<AnyView>>()
                        })
                    })
                });
                let toggle = (total > DEFAULT_VISIBLE_REACTIONS).then(|| {
                    if is_expanded {
                        view! {
                            <button
                                type="button"
                                class="btn btn-ghost btn-xs h-8 min-h-8 px-2 text-xs opacity-70"
                                data-reaction-collapse=""
                                aria-label="Show fewer reactions"
                                on:click=move |_| expanded.set(false)
                            >
                                "Show less"
                            </button>
                        }
                        .into_any()
                    } else {
                        view! {
                            <button
                                type="button"
                                class="btn btn-ghost btn-xs h-8 min-h-8 px-2 text-xs tabular-nums opacity-70"
                                data-reaction-expand=""
                                aria-label=format!("Show all {total} reactions")
                                on:click=move |_| expanded.set(true)
                            >
                                {format!("+{hidden}")}
                            </button>
                        }
                        .into_any()
                    }
                });
                view! {
                    {chips}
                    {toggle}
                }
            }}
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests;

/// The emoji image for a reaction key, or its literal text.
#[derive(Clone)]
pub(crate) enum Glyph {
    /// A Unicode emoji, a literal key with no known emoji, or a key that failed to load.
    Text(String),
    /// A custom emoji image, resolved from declarations or the origin's emoji endpoint.
    Image { token: String, src: String },
}

/// Resolves one reaction key: Unicode stays text; a `:shortcode:` uses a declared custom
/// emoji when the status or its author carries one, else Misskey's `:name@host:` (or
/// `:name@.:` for the note's own host) resolves against `https://{host}/emoji/{name}.webp`.
pub(crate) fn reaction_glyph(
    key: &str,
    declared: &[(String, String)],
    origin_host: Option<&str>,
) -> Glyph {
    let Some(token) = key
        .strip_prefix(':')
        .and_then(|rest| rest.strip_suffix(':'))
        .filter(|token| !token.is_empty())
    else {
        return Glyph::Text(key.to_owned());
    };
    if let Some((_, src)) = declared.iter().find(|(shortcode, _)| shortcode == token) {
        return Glyph::Image {
            token: key.to_owned(),
            src: src.clone(),
        };
    }
    let (name, host) = match token.split_once('@') {
        Some((name, host)) => (name, Some(host)),
        None => (token, None),
    };
    let mut basic = declared.iter().find(|(shortcode, _)| shortcode == name);
    if basic.is_none() && (host.is_none() || host == Some(".")) {
        basic = declared.iter().find(|(shortcode, _)| {
            shortcode
                .split_once('@')
                .is_some_and(|(base, _)| base == name)
        });
    }
    if let Some((_, src)) = basic {
        return Glyph::Image {
            token: key.to_owned(),
            src: src.clone(),
        };
    }
    let safe_name = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'));
    if !safe_name {
        return Glyph::Text(key.to_owned());
    }
    let target_host = match host {
        Some(".") | None => origin_host,
        Some(host) => Some(host),
    };
    let Some(target_host) = target_host.filter(|host| safe_host(host)) else {
        return Glyph::Text(key.to_owned());
    };
    Glyph::Image {
        token: key.to_owned(),
        src: crate::picture::remote_image(&format!(
            "https://{}/emoji/{name}.webp",
            target_host.trim()
        )),
    }
}

/// One reaction glyph; a failed image falls back to the key text instead of a broken icon.
#[component]
pub(crate) fn ReactionGlyph(glyph: StoredValue<Glyph>) -> AnyView {
    match glyph.get_value() {
        Glyph::Text(text) => view! { {text} }.into_any(),
        Glyph::Image { token, src } => {
            let failed = RwSignal::new(false);
            let image = NodeRef::<leptos::html::Img>::new();
            // An image that already failed before the wasm hydrated fires no error event,
            // so the mount check catches that case too.
            Effect::new(move |_| {
                #[cfg(target_arch = "wasm32")]
                if let Some(element) = image.get() {
                    let complete = js_sys::Reflect::get(&element, &"complete".into())
                        .ok()
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    let width = js_sys::Reflect::get(&element, &"naturalWidth".into())
                        .ok()
                        .and_then(|value| value.as_f64())
                        .unwrap_or(1.0);
                    if complete && width <= 0.0 {
                        failed.set(true);
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = &image;
            });
            let alt = token.clone();
            let title = token.clone();
            if failed.get() {
                return view! { {token} }.into_any();
            }
            view! {
                <img
                    node_ref=image
                    class="emoji inline-block h-[1.2em] w-auto align-[-0.2em]"
                    src=src
                    alt=alt
                    title=title
                    loading="lazy"
                    decoding="async"
                    referrerpolicy="no-referrer"
                    on:error=move |_| failed.set(true)
                />
            }
            .into_any()
        }
    }
}

/// Whether `host` is a plain instance host name the emoji endpoint can be built from.
fn safe_host(host: &str) -> bool {
    let host = host.trim();
    !host.is_empty()
        && host.contains('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}
