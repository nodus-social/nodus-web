//! One account in a list, shared by the server paint and the client mount.
//!
//! The people lists, the mute and block lists and the search results all show the same row:
//! the avatar, the name, the handle, and the one line the account wrote about itself. The
//! bio is HTML from the instance and is sanitised through [`crate::html::prepared`], which
//! also expands the account's custom emoji, before it is injected with `inner_html`, under
//! the same rule status bodies follow.
//!
//! The list-specific verb — unmute, unblock, follow — is not part of the row: which verb
//! applies depends on the list being read, so a screen that has one passes it in the `after`
//! slot. Without a slot the row renders nothing there at all.
//!
//! A missing avatar keeps its rounded box instead of collapsing, so a broken URL does not
//! move the name. A row with no bio has no bio line: an empty paragraph would only cost a
//! line box, and the box it would occupy is already the handle's.

use leptos::prelude::*;
use nodus_client_core::model::Account;

use crate::{display_handle, display_name};

/// One account: who they are and the line under their handle.
///
/// The anchors carry the profile address, so the server's paint is already a working link;
/// on the client `on_open` turns a press into a step inside the app and leaves the address
/// alone when the app has no callback for it.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn AccountRow(
    /// The account this row shows.
    account: Account,
    /// The instance's sanitised bio HTML, drawn under the handle.
    note: String,
    /// Opens the profile inside the app; receives the profile path, not an id.
    #[prop(optional)]
    on_open: Option<Callback<String>>,
    /// The screen's own trailing control, such as an undo verb.
    #[prop(optional)]
    after: Option<ChildrenFn>,
) -> impl IntoView {
    let name = display_name(&account.display_name, &account.acct);
    let emojis = account.emojis.clone();
    let roles = account.roles.clone();
    let handle = display_handle(&account.acct);
    let avatar = crate::picture::avatar(&account.avatar);
    let still = crate::picture::avatar_still(&account.avatar);
    let blurhash = account.avatar_blurhash.clone();
    let decorations_below = account.avatar_decorations.clone();
    let decorations_above = decorations_below.clone();
    let is_cat = account.is_cat;
    let online_status = account.online_status.clone();
    let has_avatar = !avatar.is_empty();
    let href = crate::links::account_path(&account.acct);
    // The path is read by two handlers, so it lives in a stored value: a `String` captured by
    // value would make the first handler `FnOnce`, and a stored value is `Copy`.
    let target = StoredValue::new(href.clone());

    let links = crate::links::hosts();
    let note = crate::html::prepared_with_hosts(&note, &emojis, &links);

    view! {
        <li class="card border border-base-300 bg-base-100 shadow-sm">
            <div class="card-body flex-row items-start gap-3 p-3">
                <a
                    class="avatar relative overflow-visible rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
                    href=href.clone()
                    on:click=move |event| open_account(&event, target, on_open)
                >
                    <crate::picture::CatEars is_cat=is_cat/>
                    <crate::picture::AvatarDecorations decorations=decorations_below below=true/>
                    // The box is drawn whether or not there is a file: the client's row
                    // already reserves it, and a row that grows once the image lands moves
                    // everything under it.
                    <div class="relative z-0 h-10 w-10 shrink-0 overflow-hidden rounded-full bg-base-300">
                        {has_avatar
                            .then(move || {
                                view! {
                                    <crate::picture::Picture
                                        src=avatar
                                        still=still
                                        width=40
                                        height=40
                                        blurhash=blurhash
                                        class="h-10 w-10 rounded-full object-cover"
                                    />
                                }
                            })}
                    </div>
                    <crate::picture::AvatarDecorations decorations=decorations_above below=false/>
                    <crate::picture::OnlineIndicator status=online_status/>
                </a>
                <div class="min-w-0 flex-1">
                    <div class="flex min-w-0 flex-wrap items-center gap-1">
                        <a
                            class="rounded-sm px-0.5 -mx-0.5 font-medium hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                            href=href
                            on:click=move |event| open_account(&event, target, on_open)
                        >
                            <crate::EmojiText text=name emojis=emojis/>
                        </a>
                        {crate::components::account_roles::RoleChips(
                            crate::components::account_roles::RoleChipsProps {
                                roles,
                                badges_only: true,
                                limit: 3,
                                chip_class: "badge badge-outline badge-xs gap-1",
                            },
                        )}
                    </div>
                    <p class="truncate text-xs opacity-60">{handle}</p>
                    {(!note.is_empty())
                        .then(move || {
                            view! {
                                <p class="nodus-status-body line-clamp-2 text-sm opacity-70" inner_html=note></p>
                            }
                        })}
                </div>
                {after.map(|children| children())}
            </div>
        </li>
    }
}

/// Opens the profile inside the app when there is a callback for it.
///
/// Without one the press is left alone: the `href` is the whole answer, which is what the
/// server's paint relies on (it emits no listener at all). The non-wasm build keeps a use of
/// `event` so the listener argument is not reported as unused on the target that has no
/// `prevent_default`.
fn open_account(
    event: &leptos::ev::MouseEvent,
    path: StoredValue<String>,
    on_open: Option<Callback<String>>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    if let Some(on_open) = on_open {
        #[cfg(target_arch = "wasm32")]
        event.prevent_default();
        on_open.run(path.get_value());
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_client_core::model::{Account, AccountRole, CustomEmoji};

    use super::{AccountRow, AccountRowProps};

    #[test]
    fn account_row_sanitizes_note_xss() {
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
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        };
        let rendered = Owner::new().with(|| {
            AccountRow(AccountRowProps {
                account,
                note: "<p>hello</p><img src=x onerror=\"alert(1)\"><script>steal()</script>"
                    .to_owned(),
                on_open: None,
                after: None,
            })
            .to_html()
        });
        assert!(!rendered.contains("onerror"), "{rendered}");
        assert!(!rendered.contains("<script"), "{rendered}");
        assert!(rendered.contains("<p>hello</p>"), "{rendered}");
        assert!(
            rendered.contains("href=\"/@alice@example.org\""),
            "{rendered}"
        );
        assert!(!rendered.contains("/accounts/"), "{rendered}");
    }

    #[test]
    fn account_row_draws_custom_emojis_in_the_name_and_the_bio() {
        let blob = CustomEmoji {
            shortcode: "blob".to_owned(),
            url: "https://cdn.test/blob.png".to_owned(),
            static_url: None,
        };
        let account = Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: ":blob: Alice".to_owned(),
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
            emojis: vec![blob],
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        };
        let rendered = Owner::new().with(|| {
            AccountRow(AccountRowProps {
                account,
                note: "<p>bio :blob:</p>".to_owned(),
                on_open: None,
                after: None,
            })
            .to_html()
        });
        assert_eq!(
            rendered
                .matches("src=\"https://cdn.test/blob.png\"")
                .count(),
            2,
            "the name and bio each expand the emoji: {rendered}"
        );
    }
    #[test]
    fn account_row_draws_badge_roles_escaped_and_capped() {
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
                AccountRole {
                    name: "<b>Role</b>".to_owned(),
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
        let rendered = Owner::new().with(|| {
            AccountRow(AccountRowProps {
                account,
                note: String::new(),
                on_open: None,
                after: None,
            })
            .to_html()
        });
        assert!(rendered.contains("18+"), "{rendered}");
        assert!(rendered.contains("+2"), "{rendered}");
        assert!(!rendered.contains("<b>Role</b>"), "{rendered}");
        assert!(rendered.contains("&lt;b&gt;Role&lt;/b&gt;"), "{rendered}");
    }
}
