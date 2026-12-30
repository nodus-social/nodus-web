//! One notification: who did it, what they did, and the status it happened to.

use std::sync::Arc;

use leptos::prelude::*;

use super::format::describe_notification;
use crate::AccountIdentity;

/// One notification: who, what, when, and whatever the caller renders beneath.
///
/// `body` is the status the instance inlined (a card on both paints) and `extra` is the
/// client's follow-request controls, which the server has no business drawing. Everything
/// else — the avatar, the phrase, the age, the card — is here, so the two paints cannot
/// drift apart on it.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn NotificationCard(
    #[prop(into)] notification: nodus_client_core::model::Notification,
    #[prop(into)] age: String,
    body: Option<ChildrenFn>,
    extra: Option<ChildrenFn>,
) -> impl IntoView {
    let who = notification.account.clone();
    let profile = crate::links::account_path(&who.acct);
    let said = describe_notification(notification.kind);
    let created_at = notification.created_at.clone();
    let trailing: ChildrenFn =
        Arc::new(move || view! { <span class="opacity-70">{said}</span> }.into_any());
    let body = StoredValue::new(body);
    let extra = StoredValue::new(extra);

    view! {
        <li class="card border border-base-300 bg-base-100 shadow-sm">
            <div class="card-body gap-2 p-4">
                <div class="flex items-center gap-2">
                    <AccountIdentity
                        account=who
                        href=profile
                        size=crate::picture::AvatarSize::Sm32
                        inline=true
                        show_handle=false
                        role_limit=2
                        trailing=Some(trailing)
                    />
                    <time class="text-xs opacity-50" datetime=created_at>{age}</time>
                </div>
                {extra.with_value(|extra| extra.as_ref().map(|extra| extra()))}
                <div class="nodus-notification-body min-w-0">
                    {body.with_value(|body| body.as_ref().map(|body| body()))}
                </div>
            </div>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_client_core::model::{Account, AccountRole, Notification, NotificationKind};

    use super::{NotificationCard, NotificationCardProps};

    #[test]
    fn a_notification_line_shows_badge_roles_and_escapes_them() {
        let notification = Notification {
            id: "1".to_owned(),
            kind: NotificationKind::Follow,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            account: Account {
                id: "2".to_owned(),
                acct: "bob@remote.example".to_owned(),
                display_name: "Bob".to_owned(),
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
                        name: "<b>Host</b>".to_owned(),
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
            },
            status: None,
        };
        let html = Owner::new().with(|| {
            NotificationCard(NotificationCardProps {
                notification,
                age: "1m".to_owned(),
                body: None,
                extra: None,
            })
            .to_html()
        });
        assert!(html.contains("18+"), "{html}");
        assert!(html.contains("title=\"Adults only\""), "{html}");
        assert!(!html.contains("<b>Host</b>"), "{html}");
        assert!(html.contains("&lt;b&gt;Host&lt;/b&gt;"), "{html}");
    }
}
