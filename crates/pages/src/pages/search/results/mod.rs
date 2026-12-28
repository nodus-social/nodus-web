//! The three result lists: accounts, hashtags, and posts.
//!
//! A separate file because each list is a full card layout, and because the page above only
//! owns the question: keeping the lists here is what stops the search screen from becoming a
//! file nobody wants to edit.
//!
//! Records are the only section with anything to press, so its cards arrive as a call for one
//! status — the caller's card knows the age, the addresses and the verbs. Without one the
//! shared read-only card is drawn, which is the same boxes with the verbs it cannot own.

use leptos::prelude::*;
use nodus_client_core::model::{Account, Status, Tag};

use crate::status_card::{StatusCard, StatusCardProps};
use crate::{display_handle, display_name};

/// Accounts, hashtags and posts that matched.
#[component]
pub fn Results(
    /// The accounts the search found.
    accounts: Signal<Vec<Account>>,
    /// The posts the search found.
    statuses: Signal<Vec<Status>>,
    /// The hashtags the search found.
    tags: Signal<Vec<Tag>>,
    /// Whether a search has answered yet, which is what separates "nothing matched" from
    /// "nothing asked".
    searched: Signal<bool>,
    /// Formats a timestamp as an age, for the card this section draws itself. Absent when the
    /// caller has no clock to lend, and the card then carries no age rather than a made up
    /// one.
    age_of: Option<Callback<String, String>>,
    /// The client's own status card, drawn in place of the shared read-only one.
    card: Option<Callback<Status, AnyView>>,
) -> impl IntoView {
    view! {
        <Show when=move || {
            searched.get()
                && accounts.get().is_empty()
                && statuses.get().is_empty()
                && tags.get().is_empty()
        }>
            <p class="text-sm opacity-60">"Nothing matched."</p>
        </Show>

        <Show when=move || !accounts.get().is_empty()>
            <h2 class="text-sm font-semibold opacity-70">"Accounts"</h2>
            <ul class="flex flex-col gap-2">
                <For each=move || accounts.get() key=|account| account.id.clone() let:account>
                    {
                        let name = display_name(&account.display_name, &account.acct);
                        let emojis = account.emojis.clone();
                        let roles = account.roles.clone();
                        let handle = display_handle(&account.acct);
                        view! {
                    <li class="card border border-base-300 bg-base-100 shadow-sm">
                        <a
                            class="card-body flex-row items-center gap-3 p-3"
                            href=nodus_ui::links::account_path(&account.acct)
                        >
                            <div class="avatar">
                                <div class="h-10 w-10 shrink-0 overflow-hidden rounded-full bg-base-300">
                                    <nodus_ui::picture::Picture
                                        src=nodus_ui::picture::avatar(&account.avatar)
                                        still=nodus_ui::picture::avatar_still(&account.avatar)
                                        width=40
                                        height=40
                                        class=""
                                    />
                                </div>
                            </div>
                            <div class="min-w-0">
                                <p class="flex flex-wrap items-center gap-1 text-sm font-semibold">
                                    <crate::EmojiText text=name emojis=emojis/>
                                    {nodus_ui::components::account_roles::RoleChips(
                                        nodus_ui::components::account_roles::RoleChipsProps {
                                            roles,
                                            badges_only: true,
                                            limit: 3,
                                            chip_class: "badge badge-outline badge-xs gap-1",
                                        },
                                    )}
                                </p>
                                <p class="truncate text-xs opacity-60">{handle}</p>
                            </div>
                        </a>
                    </li>
                        }
                    }
                </For>
            </ul>
        </Show>

        <Show when=move || !tags.get().is_empty()>
            <h2 class="text-sm font-semibold opacity-70">"Hashtags"</h2>
            <div class="flex flex-wrap gap-2">
                <For each=move || tags.get() key=|tag| tag.name.clone() let:tag>
                    {
                        let href = format!(
                            "/search?q={}",
                            nodus_ui::html::encode_query(&format!("#{}", tag.name)),
                        );
                        view! {
                            <a
                                class="badge badge-outline transition-colors hover:badge-primary"
                                href=href
                                title="Search this hashtag"
                            >
                                {format!("#{}", tag.name)}
                            </a>
                        }
                    }
                </For>
            </div>
        </Show>

        <Show when=move || !statuses.get().is_empty()>
            <h2 class="text-sm font-semibold opacity-70">"Posts"</h2>
            <ul class="flex flex-col gap-3">
                <For each=move || statuses.get() key=|status| status.id.clone() let:status>
                    {
                        card.map_or_else(
                            || {
                                let age = age_of.map_or_else(String::new, |age_of| {
                                    age_of.run(status.created_at.clone())
                                });
                                read_only_card(status.clone(), age)
                            },
                            |card| card.run(status.clone()),
                        )
                    }
                </For>
            </ul>
        </Show>
    }
}

/// The shared card for one post, with the seams this section has no way to fill.
///
/// The props are built as a struct rather than through `view!` because every seam is
/// optional: a setter for one takes the bare value, and a section that only has the option to
/// forward it would have to invent one.
fn read_only_card(status: Status, age: String) -> AnyView {
    let author_path = nodus_ui::links::account_path(&status.account.acct);
    let thread_path =
        nodus_ui::links::status_path(&status.account.acct, &status.id, status.url.as_deref());

    StatusCard(StatusCardProps {
        status,
        age,
        author_path,
        thread_path,
        on_navigate: None,
        on_open: None,
        on_boost: None,
        on_favourite: None,
        on_bookmark: None,
        on_reply: None,
        before_verbs: None,
        after_verbs: None,
        on_open_media: None,
        on_vote: None,
        interactive: false,
        revealed_init: false,
        body: None,
        extra: None,
        reactions: None,
        on_react: None,
        on_unreact: None,
        reactions_note: None,
        picker: None,
        gallery: nodus_ui::media_grid::GalleryMode::Compact,
    })
    .into_any()
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _, Signal};
    use nodus_client_core::model::{Account, AccountRole, Tag};

    use super::{Results, ResultsProps};

    #[test]
    fn hashtag_results_render_as_search_links() {
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                accounts: Signal::derive(Vec::new),
                statuses: Signal::derive(Vec::new),
                tags: Signal::derive(|| {
                    vec![Tag {
                        id: None,
                        name: "rust".to_owned(),
                        url: "https://example.org/tags/rust".to_owned(),
                        history: Vec::new(),
                        following: false,
                        statuses_count: None,
                        following_count: None,
                    }]
                }),
                searched: Signal::derive(|| true),
                age_of: None,
                card: None,
            })
            .to_html()
        });

        assert!(html.contains("<a "), "{html}");
        assert!(html.contains("href=\"/search?q=%23rust\""), "{html}");
        assert!(html.contains("#rust</a>"), "{html}");
    }
    #[test]
    fn account_results_show_badge_roles_as_capped_chips() {
        let account = Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: "Alice".to_owned(),
            note: String::new(),
            avatar: String::new(),
            avatar_meta: None,
            created_at: None,
            language: None,
            location: None,
            birthday: None,
            avatar_blurhash: None,
            banner_blurhash: None,
            header: String::new(),
            header_meta: None,
            bot: false,
            locked: false,
            followers_count: 0,
            following_count: 0,
            statuses_count: 0,
            last_status_at: None,
            discoverable: None,
            indexable: None,
            noindex: None,
            fields: Vec::new(),
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: vec![
                AccountRole {
                    name: "18+".to_owned(),
                    color: None,
                    icon_url: None,
                    description: "Adults only".to_owned(),
                    badge: true,
                },
                AccountRole {
                    name: "Alpha".to_owned(),
                    color: None,
                    icon_url: None,
                    description: String::new(),
                    badge: true,
                },
                AccountRole {
                    name: "Beta".to_owned(),
                    color: None,
                    icon_url: None,
                    description: String::new(),
                    badge: true,
                },
                AccountRole {
                    name: "Gamma".to_owned(),
                    color: None,
                    icon_url: None,
                    description: String::new(),
                    badge: true,
                },
            ],
        };
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                accounts: Signal::derive(move || vec![account.clone()]),
                statuses: Signal::derive(Vec::new),
                tags: Signal::derive(Vec::new),
                searched: Signal::derive(|| true),
                age_of: None,
                card: None,
            })
            .to_html()
        });
        assert!(html.contains("18+"), "{html}");
        assert!(html.contains("+1"), "{html}");
        assert!(html.contains("data-role-chip"), "{html}");
    }
}
