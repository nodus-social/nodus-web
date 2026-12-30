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

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use crate::AccountIdentity;
use crate::picture::AvatarSize;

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
    let href = crate::links::account_path(&account.acct);
    let emojis = account.emojis.clone();
    let links = crate::links::hosts();
    let note = crate::html::prepared_with_hosts(&note, &emojis, &links);
    let bio: Option<ChildrenFn> = (!note.is_empty()).then(|| {
        let note = note.clone();
        Arc::new(move || {
            view! {
                <p class="nodus-status-body line-clamp-2 text-sm opacity-70" inner_html=note.clone()></p>
            }
            .into_any()
        }) as ChildrenFn
    });

    view! {
        <li class="card border border-base-300 bg-base-100 shadow-sm">
            <div class="card-body flex-row items-start gap-3 p-3">
                <AccountIdentity
                    account=account
                    href=href
                    on_open=on_open
                    size=AvatarSize::Md40
                    show_handle=true
                    inline=false
                    role_limit=3
                    children=bio
                />
                {after.map(|children| children())}
            </div>
        </li>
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
