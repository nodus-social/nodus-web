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

/// Resolves a direct remote-profile query into `("@user@host", "/@user@host")`.
///
/// Accepts `@user@host`, `user@host`, `acct:user@host`, and `https://{host}/@{user}`
/// (with an optional trailing `/`, no extra path segments, and no query/fragment).
pub(super) fn direct_profile_target(query: &str) -> Option<(String, String)> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
    {
        let rest = &trimmed[8..];
        if rest.contains('?') || rest.contains('#') {
            return None;
        }
        let (host, path) = rest.split_once('/')?;
        let user = path.strip_prefix('@')?;
        let user = user.strip_suffix('/').unwrap_or(user);
        return format_profile_target(user, host);
    }
    let rest = match trimmed.get(..5) {
        Some(prefix) if prefix.eq_ignore_ascii_case("acct:") => &trimmed[5..],
        _ => trimmed,
    };
    let rest = rest.strip_prefix('@').unwrap_or(rest);
    let (user, host) = rest.split_once('@')?;
    format_profile_target(user, host)
}

fn format_profile_target(user: &str, host: &str) -> Option<(String, String)> {
    let host_lower = host.to_ascii_lowercase();
    if user.is_empty()
        || user.contains('/')
        || user.contains('@')
        || user.chars().any(char::is_whitespace)
        || host_lower.is_empty()
        || !host_lower.contains('.')
        || host_lower.contains('/')
        || host_lower.contains('@')
        || host_lower.chars().any(char::is_whitespace)
    {
        return None;
    }
    let label = format!("@{user}@{host_lower}");
    let href = format!("/{label}");
    Some((label, href))
}

/// Accounts, hashtags and posts that matched.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "renders the direct profile jump alongside account, hashtag and status result lists"
)]
pub fn Results(
    /// The search query, used to offer a direct profile jump for remote handles or URLs.
    #[prop(optional)]
    query: Option<Signal<String>>,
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
    let direct_profile = Signal::derive(move || {
        let text = query.map(|q| q.get()).unwrap_or_default();
        let (label, href) = direct_profile_target(&text)?;
        let wanted = label.trim_start_matches('@');
        let already_present = accounts.get().iter().any(|account| {
            account
                .acct
                .trim()
                .trim_start_matches('@')
                .eq_ignore_ascii_case(wanted)
        });
        (!already_present).then_some((label, href))
    });

    view! {
        {move || {
            direct_profile.get().map(|(label, href)| {
                let heading = format!("Open {label}");
                view! {
                    <div class="card border border-base-300 bg-base-100 shadow-sm">
                        <a
                            class="card-body flex-row items-center justify-between gap-3 p-3"
                            href=href
                        >
                            <div class="min-w-0">
                                <p class="truncate text-sm font-semibold">{heading}</p>
                                <p class="text-xs opacity-60">"View remote profile"</p>
                            </div>
                            <span class="text-sm opacity-60" aria-hidden="true">"→"</span>
                        </a>
                    </div>
                }
            })
        }}

        <Show when=move || {
            searched.get()
                && direct_profile.get().is_none()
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
                        let decorations_below = account.avatar_decorations.clone();
                        let decorations_above = decorations_below.clone();
                        let is_cat = account.is_cat;
                        let online_status = account.online_status.clone();
                        let handle = display_handle(&account.acct);
                        view! {
                    <li class="card border border-base-300 bg-base-100 shadow-sm">
                        <a
                            class="card-body flex-row items-center gap-3 p-3"
                            href=nodus_ui::links::account_path(&account.acct)
                        >
                            <div class="avatar relative overflow-visible">
                                <nodus_ui::picture::CatEars is_cat=is_cat/>
                                <nodus_ui::picture::AvatarDecorations decorations=decorations_below below=true/>
                                <div class="relative z-0 h-10 w-10 shrink-0 overflow-hidden rounded-full bg-base-300">
                                    <nodus_ui::picture::Picture
                                        src=nodus_ui::picture::avatar(&account.avatar)
                                        still=nodus_ui::picture::avatar_still(&account.avatar)
                                        blurhash=account.avatar_blurhash.clone()
                                        width=40
                                        height=40
                                        class=""
                                    />
                                </div>
                                <nodus_ui::picture::AvatarDecorations decorations=decorations_above below=false/>
                                <nodus_ui::picture::OnlineIndicator status=online_status/>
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

    use super::{Results, ResultsProps, direct_profile_target};

    fn sample_account(acct: &str, blurhash: Option<&str>) -> Account {
        Account {
            id: "1".to_owned(),
            acct: acct.to_owned(),
            display_name: "Alice".to_owned(),
            note: String::new(),
            avatar: "https://example.org/avatar.png".to_owned(),
            avatar_meta: None,
            created_at: None,
            language: None,
            location: None,
            birthday: None,
            avatar_blurhash: blurhash.map(str::to_owned),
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
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        }
    }

    #[test]
    fn hashtag_results_render_as_search_links() {
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                query: None,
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
                    icon_blurhash: None,
                    description: "Adults only".to_owned(),
                    badge: true,
                },
                AccountRole {
                    name: "Alpha".to_owned(),
                    color: None,
                    icon_url: None,
                    icon_blurhash: None,
                    description: String::new(),
                    badge: true,
                },
                AccountRole {
                    name: "Beta".to_owned(),
                    color: None,
                    icon_url: None,
                    icon_blurhash: None,
                    description: String::new(),
                    badge: true,
                },
                AccountRole {
                    name: "Gamma".to_owned(),
                    color: None,
                    icon_url: None,
                    icon_blurhash: None,
                    description: String::new(),
                    badge: true,
                },
            ],
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        };
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                query: None,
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

    #[test]
    fn direct_profile_target_parses_remote_handles_and_urls() {
        let expected = Some((
            "@123456seven89x@misskey.io".to_owned(),
            "/@123456seven89x@misskey.io".to_owned(),
        ));
        assert_eq!(
            direct_profile_target("@123456seven89x@misskey.io"),
            expected
        );
        assert_eq!(direct_profile_target("123456seven89x@MISSKEY.IO"), expected);
        assert_eq!(
            direct_profile_target("acct:123456seven89x@misskey.io"),
            expected
        );
        assert_eq!(
            direct_profile_target("https://misskey.io/@123456seven89x"),
            expected
        );
        assert_eq!(
            direct_profile_target("https://misskey.io/@123456seven89x/"),
            expected
        );
        assert_eq!(
            direct_profile_target("https://misskey.io/@123456seven89x/notes/1"),
            None
        );
        assert_eq!(
            direct_profile_target("https://misskey.io/@123456seven89x?tab=all"),
            None
        );
        assert_eq!(direct_profile_target("#rust"), None);
        assert_eq!(direct_profile_target("rust"), None);
    }

    #[test]
    fn direct_profile_card_renders_when_missing_and_hides_nothing_matched() {
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                query: Some(Signal::derive(|| "@123456seven89x@misskey.io".to_owned())),
                accounts: Signal::derive(Vec::new),
                statuses: Signal::derive(Vec::new),
                tags: Signal::derive(Vec::new),
                searched: Signal::derive(|| true),
                age_of: None,
                card: None,
            })
            .to_html()
        });
        assert!(html.contains("Open @123456seven89x@misskey.io"), "{html}");
        assert!(html.contains("View remote profile"), "{html}");
        assert!(
            html.contains("href=\"/@123456seven89x@misskey.io\""),
            "{html}"
        );
        assert!(!html.contains("Nothing matched."), "{html}");
    }

    #[test]
    fn direct_profile_card_deduplicates_matching_account() {
        let account = sample_account("123456seven89x@MISSKEY.IO", None);
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                query: Some(Signal::derive(|| "@123456seven89x@misskey.io".to_owned())),
                accounts: Signal::derive(move || vec![account.clone()]),
                statuses: Signal::derive(Vec::new),
                tags: Signal::derive(Vec::new),
                searched: Signal::derive(|| true),
                age_of: None,
                card: None,
            })
            .to_html()
        });
        assert!(!html.contains("Open @123456seven89x@misskey.io"), "{html}");
        assert!(!html.contains("View remote profile"), "{html}");
    }

    #[test]
    fn account_results_render_avatar_blurhash_placeholder() {
        let account = sample_account("alice@example.org", Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj"));
        let html = Owner::new().with(|| {
            Results(ResultsProps {
                query: None,
                accounts: Signal::derive(move || vec![account.clone()]),
                statuses: Signal::derive(Vec::new),
                tags: Signal::derive(Vec::new),
                searched: Signal::derive(|| true),
                age_of: None,
                card: None,
            })
            .to_html()
        });
        assert!(html.contains("background-image:"), "{html}");
    }
}
