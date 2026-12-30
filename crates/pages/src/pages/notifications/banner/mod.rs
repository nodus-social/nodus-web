//! The follow requests waiting for an answer, above the notifications they arrived as.
//!
//! Mastodon delivers each request as a notification, but a request is a decision rather than
//! an event: it is listed once, above the queue, and disappears when it is answered. The strip
//! keeps its own box so it reads as a pending list and not as one more thing that happened.
//!
//! What it shows is the caller's list, so one piece of markup paints a request the client has
//! just read and one the server read a moment earlier. It renders nothing when the list is
//! empty, and it needs no instance to do that.
//!
//! Both links carry the account's address, so the server's paint is a working profile link and
//! the client cancels the navigation and routes in place. Only the name is a routing target:
//! the avatar keeps the plain link on both paints, as it always has.

use leptos::prelude::*;
use nodus_client_core::model::Account;

use super::request::{FollowRequestActions, FollowRequestActionsProps};
use nodus_ui::picture::{AccountIdentity, AccountIdentityProps, AvatarSize};

/// The pending-request strip, or nothing when nothing is pending.
#[component]
pub fn RequestBanner(
    /// The requests waiting, as the caller last read them.
    requests: Signal<Vec<Account>>,
    /// Whether an answer is already on its way.
    #[prop(optional)]
    busy: Option<Signal<bool>>,
    /// Sends `(account id, accepted)`. Absent on the server.
    #[prop(optional)]
    on_answer: Option<Callback<(String, bool)>>,
    /// Opens the profile address inside the app; receives the handle path, not an id.
    #[prop(optional)]
    on_open: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <Show when=move || !requests.get().is_empty()>
            <section class="card border border-base-300 bg-base-100 shadow-sm">
                <div class="card-body gap-2 p-4">
                    <h2 class="card-title text-base">"Follow Requests"</h2>
                    <ul class="flex flex-col gap-2">
                        <For
                            each=move || requests.get()
                            key=|account| account.id.clone()
                            let:account
                        >
                            {
                                // The handle path keeps the reader on this origin: `/@name`
                                // for a local account and `/@name@server` for a remote one.
                                let href = nodus_ui::links::account_path(&account.acct);
                                view! {
                                    <li class="flex items-center gap-2">
                                        {AccountIdentity(
                                            AccountIdentityProps {
                                                account: account.clone(),
                                                href,
                                                size: AvatarSize::Sm32,
                                                on_open,
                                                show_handle: true,
                                                inline: false,
                                                role_limit: 2,
                                                role_class: "badge badge-outline badge-xs gap-1",
                                                online_indicator: true,
                                                online_badge: false,
                                                avatar_priority: false,
                                                trailing: None,
                                                children: None,
                                            },
                                        )}
                                        {FollowRequestActions(FollowRequestActionsProps {
                                            account_id: account.id.clone(),
                                            busy,
                                            on_answer,
                                        })}
                                    </li>
                                }
                            }
                        </For>
                    </ul>
                </div>
            </section>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _, Signal};
    use nodus_client_core::model::{Account, AccountRole};

    use super::{RequestBanner, RequestBannerProps};

    #[test]
    fn a_follow_request_row_shows_badge_roles_and_escapes_them() {
        let account = Account {
            id: "1".to_owned(),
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
        };
        let html = Owner::new().with(|| {
            RequestBanner(RequestBannerProps {
                requests: Signal::stored(vec![account]),
                busy: None,
                on_answer: None,
                on_open: None,
            })
            .to_html()
        });
        assert!(html.contains("18+"), "{html}");
        assert!(html.contains("title=\"Adults only\""), "{html}");
        assert!(!html.contains("<b>Host</b>"), "{html}");
        assert!(html.contains("&lt;b&gt;Host&lt;/b&gt;"), "{html}");
    }
}
