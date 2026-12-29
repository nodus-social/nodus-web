//! The reaction row under a status, for a server that keeps a reaction tally.
//!
//! A reaction is not a verb on a note: it is a *map* the note carries, one entry per key,
//! with a count and — for the signed-in account — at most one entry of its own. So the row
//! draws the map the instance reported, keyed the way the instance spells the key (a
//! Unicode emoji, or a `:shortcode:` for a custom one), and offers the palette beside it.
//!
//! The row is drawn only when a caller brings a tally or an explanation for its absence: a
//! Mastodon status has neither, and the row must not add a line of empty space to it.

use leptos::prelude::*;

use nodus_client_core::model::CustomEmoji;

use crate::icons::Icon;

/// One note's reactions, as the instance reported them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReactionTally {
    /// One entry per key, in the instance's order.
    pub entries: Vec<(String, u64)>,
    /// The key this session placed, when it placed one; the instance's own report does not
    /// name it, so a freshly loaded note has counts and no `mine`.
    pub mine: Option<String>,
    /// Whether the account has any reaction on the note.
    pub reacted: bool,
}

/// What the picker offers without asking the reader to type.
///
/// Misskey accepts any emoji key, including a custom `:shortcode:` the instance defines; a
/// full picker would have to carry the emoji data the composer already loads. The footer
/// offers the handful a reader reaches for, and the palettes elsewhere stay the way to pick
/// an unusual one.
pub const PALETTE: [&str; 6] = ["❤️", "👍", "😂", "🎉", "👀", "🔥"];

/// The tally and the two controls that change it.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "a Leptos component receives its props by value; the chip row and picker live together"
)]
pub fn ReactionRow(
    /// The reactions the note carries.
    tally: ReactionTally,
    /// Sets the reader's reaction to a key; absent when the instance serves no reactions.
    ///
    /// Required rather than `#[prop(optional)]`, because the absence is the thing the row
    /// draws differently: an optional prop would make `None` unreachable from the caller.
    on_react: Option<Callback<String>>,
    /// Removes the reader's reaction, whichever key it is.
    on_unreact: Option<Callback<()>>,
    /// Why the row offers no control, when the instance refused one.
    note: Option<String>,
    /// Custom emoji the status or its author declares, drawn in chips and offered in the
    /// picker so a reader can answer with a custom reaction.
    #[prop(optional)]
    emojis: Vec<CustomEmoji>,
    /// The server that hosts the status's custom emoji, used to qualify a reaction key
    /// whose shortcode arrives bare (every canonical key names its host).
    #[prop(optional)]
    emoji_host: String,
    /// The client's full picker, drawn where the row's palette sits. Absent on the server
    /// paint, which keeps the small palette fallback below.
    #[prop(optional_no_strip)]
    picker: Option<ChildrenFn>,
) -> impl IntoView {
    // Taken apart rather than read through the struct: the row draws the tally and never
    // keeps it, so the parts belong to the row now.
    let ReactionTally {
        mut entries, mine, ..
    } = tally;
    super::forwarded::sort_reactions(&mut entries, mine.as_deref());
    let total = entries.len();
    let expanded = RwSignal::new(false);
    // Reaction keys name the emoji's host (`:name@host:`) while the account/status emoji
    // list may carry the shortcode bare. Aliasing each key's token to the declared picture
    // lets the chip draw the image instead of the literal key.
    let mut lookup: Vec<CustomEmoji> = emojis.clone();
    for (key, _) in &entries {
        let Some(token) = key
            .strip_prefix(':')
            .and_then(|rest| rest.strip_suffix(':'))
            .filter(|token| !token.is_empty())
        else {
            continue;
        };
        if lookup.iter().any(|emoji| emoji.shortcode == token) {
            continue;
        }
        let name = token.split_once('@').map_or(token, |(name, _)| name);
        let declared = emojis
            .iter()
            .find(|emoji| emoji.shortcode == name)
            .or_else(|| {
                emojis.iter().find(|emoji| {
                    emoji
                        .shortcode
                        .split_once('@')
                        .is_some_and(|(base, _)| base == name)
                })
            })
            .cloned();
        if let Some(declared) = declared {
            lookup.push(CustomEmoji {
                shortcode: token.to_owned(),
                ..declared
            });
        }
    }
    let emojis = lookup;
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
    let origin_host = (!emoji_host.is_empty()).then_some(emoji_host.as_str());
    let entries = StoredValue::new(entries);
    let mine = StoredValue::new(mine);
    let declared_stored = StoredValue::new(declared.clone());
    let origin_host_stored = StoredValue::new(origin_host.map(str::to_owned));
    let chips_view = move || {
        let is_expanded = expanded.get();
        let limit = if is_expanded || total <= super::forwarded::DEFAULT_VISIBLE_REACTIONS {
            total
        } else {
            super::forwarded::DEFAULT_VISIBLE_REACTIONS
        };
        let hidden = total.saturating_sub(limit);
        let chips = entries.with_value(|list| {
            mine.with_value(|mine_key| {
                declared_stored.with_value(|declared_list| {
                    origin_host_stored.with_value(|host| {
                        list.iter()
                            .take(limit)
                            .map(|(key, count)| {
                                let is_mine = mine_key.as_deref() == Some(key.as_str());
                                let glyph = StoredValue::new(super::forwarded::reaction_glyph(
                                    key,
                                    declared_list,
                                    host.as_deref(),
                                ));
                                chip(key, *count, is_mine, on_react, on_unreact, glyph)
                            })
                            .collect::<Vec<AnyView>>()
                    })
                })
            })
        });
        let toggle = (total > super::forwarded::DEFAULT_VISIBLE_REACTIONS).then(|| {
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
    };
    let picker_slot = picker.is_some();
    let picker = StoredValue::new(picker);
    let palette = if picker_slot {
        None
    } else {
        on_react.map(|on_react| {
            let details_ref = NodeRef::<leptos::html::Details>::new();
            let summary_ref = NodeRef::<leptos::html::Summary>::new();
            view! {
                <details
                    class="dropdown"
                    node_ref=details_ref
                    on:keydown=move |event: leptos::ev::KeyboardEvent| {
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = &event;
                        #[cfg(target_arch = "wasm32")]
                        if event.key() == "Escape"
                            && let Some(details) = details_ref.get()
                            && details.open()
                        {
                            event.prevent_default();
                            details.set_open(false);
                            if let Some(summary) = summary_ref.get() {
                                let _ = summary.focus();
                            }
                        }
                    }
                >
                    <summary
                        node_ref=summary_ref
                        class="btn btn-ghost btn-sm h-11 min-h-11 px-2.5 sm:h-8 sm:min-h-8 sm:px-2"
                        aria-label="Add a reaction"
                    >
                        <Icon icon=Icon::Plus/>
                    </summary>
                    <ul class="dropdown-content menu z-10 mt-1 flex-row gap-1 rounded-box bg-base-100 p-1 shadow">
                        {PALETTE
                            .iter()
                            .map(|key| {
                                let key = (*key).to_owned();
                                react_option(key, &declared, origin_host, on_react)
                            })
                            .chain(
                                emojis
                                    .iter()
                                    .filter(|emoji| !emoji.shortcode.trim().is_empty())
                                    .take(12)
                                    .map(|emoji| {
                                        let token = crate::emoji::qualified_shortcode(
                                            emoji.shortcode.trim(),
                                            &emoji_host,
                                        );
                                        react_option(format!(":{token}:"), &declared, origin_host, on_react)
                                    }),
                            )
                            .collect_view()}
                    </ul>
                </details>
            }
        })
    };
    view! {
        <div class="flex w-full flex-wrap items-center gap-1">
            {chips_view}
            {picker.with_value(|picker| picker.as_ref().map(|picker| picker()))}
            {palette}
            {note.map(|note| view! { <span class="text-xs opacity-60">{note}</span> })}
        </div>
    }
}

/// One reaction: its key as the instance spells it, and its count.
///
/// The key is the label because it *is* the emoji; a count of one is still shown, so the row
/// reads the same whether a reaction is the reader's own or a stranger's.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the key is owned so the press handler can move it"
)]
fn react_option(
    key: String,
    declared: &[(String, String)],
    origin_host: Option<&str>,
    on_react: Callback<String>,
) -> AnyView {
    let label = format!("React with {key}");
    let picked = key.clone();
    let glyph = StoredValue::new(super::forwarded::reaction_glyph(
        &key,
        declared,
        origin_host,
    ));
    view! {
        <li>
            <button
                class="btn btn-ghost btn-sm h-8 min-h-8 px-2"
                aria-label=label
                on:click=move |_| on_react.run(picked.clone())
            >
                <super::forwarded::ReactionGlyph glyph=glyph/>
            </button>
        </li>
    }
    .into_any()
}

fn chip(
    key: &str,
    count: u64,
    mine: bool,
    on_react: Option<Callback<String>>,
    on_unreact: Option<Callback<()>>,
    glyph: StoredValue<super::forwarded::Glyph>,
) -> AnyView {
    let label = format!("{key} reaction, {count}");
    let class = if mine {
        "btn btn-ghost btn-sm btn-active h-8 min-h-8 px-2 tabular-nums"
    } else {
        "btn btn-ghost btn-sm h-8 min-h-8 px-2 tabular-nums"
    };
    // Built twice rather than once: a view is moved into the tree it is placed in, so the
    // button and the span each need their own.
    let body = || {
        view! {
            <span class="inline-flex min-w-0 items-center">
                <super::forwarded::ReactionGlyph glyph=glyph/>
            </span>
            <span class="ml-1 text-xs">{count}</span>
        }
    };
    // A chip that is already the reader's own is the way to take it back: pressing it again
    // says "not this one", which is the only thing a second press of the same emoji could
    // mean — the instance would otherwise just re-place the reaction it already holds.
    if mine {
        if let Some(on_unreact) = on_unreact {
            return view! {
                <button
                    class=class
                    title="Remove your reaction"
                    aria-label=label
                    on:click=move |_| on_unreact.run(())
                >
                    {body()}
                </button>
            }
            .into_any();
        }
    } else if let Some(on_react) = on_react {
        let pressed = key.to_owned();
        return view! {
            <button
                class=class
                title="React with this"
                aria-label=label
                on:click=move |_| on_react.run(pressed.clone())
            >
                {body()}
            </button>
        }
        .into_any();
    }
    view! {
        <span class=format!("{class} cursor-default pointer-events-none") aria-label=label>
            {body()}
        </span>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use leptos::prelude::*;

    use super::{ReactionRow, ReactionRowProps, ReactionTally};

    /// The map one note reported, with the reader's own key in it.
    fn tally() -> ReactionTally {
        ReactionTally {
            entries: vec![("❤️".to_owned(), 3), (":blob:".to_owned(), 1)],
            mine: Some("❤️".to_owned()),
            reacted: true,
        }
    }

    fn render(on_react: bool, note: Option<&str>) -> String {
        Owner::new().with(|| {
            ReactionRow(ReactionRowProps {
                emojis: Vec::new(),
                emoji_host: String::new(),
                picker: None,
                tally: tally(),
                on_react: on_react.then(|| Callback::new(|_: String| ())),
                on_unreact: on_react.then(|| Callback::new(|(): ()| ())),
                note: note.map(str::to_owned),
            })
            .to_html()
        })
    }

    #[test]
    fn reaction_row_draws_each_key_the_way_the_instance_spells_it_with_its_count() {
        let rendered = render(false, None);
        assert!(rendered.contains("❤️"), "{rendered}");
        assert!(rendered.contains(":blob:"), "{rendered}");
        assert!(rendered.contains(">3<"), "{rendered}");
        assert!(rendered.contains(">1<"), "{rendered}");
        // Read-only here, so a chip is not a button and says so: there is nothing to press.
        assert!(!rendered.contains("<button"), "{rendered}");
        assert!(rendered.contains("pointer-events-none"), "{rendered}");
    }

    #[test]
    fn reaction_row_offers_a_palette_and_the_way_back_when_the_instance_can_react() {
        let rendered = render(true, None);
        assert!(rendered.contains("Add a reaction"), "{rendered}");
        assert!(rendered.contains("React with ❤️"), "{rendered}");
        // The reader's own key is the one chip that takes it back; there is no separate
        // remove button beside it.
        assert_eq!(
            rendered.matches("Remove your reaction").count(),
            1,
            "{rendered}"
        );
        assert!(rendered.contains("btn-active"), "{rendered}");
    }

    #[test]
    fn reaction_row_renders_the_client_picker_instead_of_the_palette_fallback() {
        let picker: ChildrenFn =
            Arc::new(|| view! { <span data-client-picker="">"full picker"</span> }.into_any());
        let rendered = Owner::new().with(|| {
            ReactionRow(ReactionRowProps {
                emojis: Vec::new(),
                emoji_host: String::new(),
                picker: Some(picker),
                tally: tally(),
                on_react: Some(Callback::new(|_: String| ())),
                on_unreact: Some(Callback::new(|(): ()| ())),
                note: None,
            })
            .to_html()
        });
        assert!(rendered.contains("data-client-picker"), "{rendered}");
        assert!(!rendered.contains("Add a reaction"), "{rendered}");
        assert!(!rendered.contains("React with ❤️"), "{rendered}");
    }

    #[test]
    fn reaction_row_explains_an_unsupported_instance_instead_of_offering_a_control() {
        let rendered = render(false, Some("This instance does not serve reactions."));
        assert!(
            rendered.contains("This instance does not serve reactions."),
            "{rendered}"
        );
        assert!(!rendered.contains("Add a reaction"), "{rendered}");
        assert!(!rendered.contains("Remove your reaction"), "{rendered}");
    }

    #[test]
    fn reaction_row_caps_at_ten_and_keeps_viewer_reaction_visible() {
        let mut entries: Vec<(String, u64)> = (1..=13)
            .map(|count| (format!(":e{count}:"), count))
            .collect();
        entries.push(("❤️".to_owned(), 1));
        let rendered = Owner::new().with(|| {
            ReactionRow(ReactionRowProps {
                emojis: Vec::new(),
                emoji_host: String::new(),
                picker: None,
                tally: ReactionTally {
                    entries,
                    mine: Some("❤️".to_owned()),
                    reacted: true,
                },
                on_react: Some(Callback::new(|_: String| ())),
                on_unreact: Some(Callback::new(|(): ()| ())),
                note: None,
            })
            .to_html()
        });
        assert!(rendered.contains("data-reaction-expand=\"\""), "{rendered}");
        assert!(rendered.contains("+4"), "{rendered}");
        assert!(
            rendered.contains("Remove your reaction"),
            "viewer's own reaction must stay visible: {rendered}"
        );
        assert!(rendered.contains(":e13:"), "{rendered}");
    }
}
