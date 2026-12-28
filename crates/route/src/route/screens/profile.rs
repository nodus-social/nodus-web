//! A profile addressed by its handle: the router turns `/@name` and `/@name@server` into the
//! canonical `/accounts/{host}/{name}` route segment.
//!
//! The address names the instance that holds the account and the name that instance knows
//! it by, which is what makes it portable: an id is private numbering, a name is a handle.
//! A signed-in reader resolves the handle through their own instance (so follows, blocks
//! and mutes all apply), and the account that comes back is the local row for it — the
//! same row every other screen links to.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Account;

use crate::components::CardRenderer;

use super::super::Runtime;
use super::public_account::PublicAccountScreen;

/// Whether `wanted` is the account the instance answered with.
///
/// Compared on the `acct`, because that is what both sides agree on: our instance may
/// print a remote account with its own id, but never with a different handle.
///
/// A local account is the one place the two sides spell the same person differently: our
/// instance answers with the bare name (`admin`), while the address that named it carries
/// the instance too (`@admin@nodus.test`). So a bare `acct` also matches that name at
/// `local_host`, and only there — a remote account still has to carry its own host.
fn matches_handle(acct: &str, wanted: &str, local_host: Option<&str>) -> bool {
    let left = normalize_handle(acct);
    let right = normalize_handle(wanted);
    if left == right {
        return true;
    }
    let Some((name, host)) = right.split_once('@') else {
        return false;
    };
    // An `acct` that carries a host is a remote one: a bare name is not its identity, and
    // the address only names the same person when it names that same host.
    !left.contains('@')
        && left == name
        && local_host.is_some_and(|mine| normalize_handle(mine) == host)
}

/// A handle with the leading `@` and the case taken off, which are not part of an identity.
fn normalize_handle(handle: &str) -> String {
    handle.trim().trim_start_matches('@').to_lowercase()
}

#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one route screen coordinates profile lookup, cache preview, and tabs"
)]
pub fn ProfileScreen(
    runtime: Arc<dyn Runtime>,
    host: String,
    name: String,
    card: CardRenderer,
    #[prop(optional)] initial_tab: nodus_web::shared::router::ProfileTab,
) -> impl IntoView {
    let runtime_stored = StoredValue::new(runtime);
    let cached = runtime_stored.get_value().account_by_handle(&host, &name);
    let initial_found = cached
        .as_ref()
        .filter(|acct| runtime_stored.get_value().account(&acct.id).is_some())
        .cloned();
    let preview = StoredValue::new(cached);
    let found = RwSignal::new(initial_found);
    let failed = RwSignal::new(false);
    let alive = crate::Alive::new();

    let wanted = format!("@{}@{}", name.trim_start_matches('@'), host);
    let search_term = wanted.clone();
    // The instance that may answer a local account with a bare name: the reader's own.
    let own_host = runtime_stored.get_value().session_host();
    Effect::new(move |_| {
        if found.get_untracked().is_some() || failed.get_untracked() {
            return;
        }
        let wanted = search_term.clone();
        let match_against = wanted.clone();
        let own_host = own_host.clone();
        let done = Callback::new(move |result: Result<Vec<Account>, String>| {
            alive.if_alive(|| match result {
                Ok(accounts) => match accounts.iter().find(|account| {
                    matches_handle(&account.acct, &match_against, own_host.as_deref())
                }) {
                    Some(account) => found.set(Some(account.clone())),
                    // A name that resolves to nothing is not an error to shout about: the
                    // account may simply be unknown here, so the visitor path takes over.
                    None => failed.set(true),
                },
                Err(_) => failed.set(true),
            });
        });
        runtime_stored
            .get_value()
            .search_accounts(wanted.clone(), done);
    });

    // A visitor path, and a safety net for a name this instance has not heard of: the
    // account's own instance is asked directly instead of being guessed at.
    let fallback_card = card.clone();
    let fallback_host = host.clone();
    let fallback_name = name.clone();
    let rough_host = host;
    let rough_name = name;
    let fallback = move || {
        view! {
            <PublicAccountScreen
                runtime=runtime_stored.get_value()
                host=fallback_host.clone()
                id=fallback_name.clone()
                initial_tab=initial_tab
                card=fallback_card.clone()
            />
        }
        .into_any()
    };

    let tab_base = format!("/@{}@{}", rough_name.trim_start_matches('@'), rough_host);
    let resolving_tabs: ChildrenFn = Arc::new(move || {
        let base = tab_base.clone();
        view! {
            <nav
                class="tabs tabs-box flex flex-wrap gap-1 bg-base-200 p-1"
                role="tablist"
                aria-label="Profile sections"
            >
                {[
                    (nodus_web::shared::router::ProfileTab::Posts, "Posts"),
                    (nodus_web::shared::router::ProfileTab::Media, "Media"),
                    (nodus_web::shared::router::ProfileTab::Followers, "Followers"),
                    (nodus_web::shared::router::ProfileTab::Following, "Following"),
                ]
                .into_iter()
                .map(|(which, label)| {
                    let href = format!("{base}{}", which.suffix());
                    let is_active = initial_tab == which;
                    view! {
                        <a
                            href=href
                            role="tab"
                            class="tab min-h-10 rounded-lg px-3 text-sm font-medium transition-colors"
                            class:tab-active=is_active
                            aria-selected=is_active.to_string()
                        >
                            {label}
                        </a>
                    }
                })
                .collect_view()}
            </nav>
            {matches!(
                initial_tab,
                nodus_web::shared::router::ProfileTab::Posts
                    | nodus_web::shared::router::ProfileTab::Media
            )
            .then(|| view! {
                <div
                    class="mt-2 min-h-12 rounded-box border border-base-300 bg-base-100 p-2"
                    aria-hidden="true"
                ></div>
            })}
        }
        .into_any()
    });

    view! {
        {move || match found.get() {
            Some(account) => {
                view! {
                    <super::account::AccountScreen
                        runtime=runtime_stored.get_value()
                        id=account.id.clone()
                        initial_tab=initial_tab
                        card=card.clone()
                    />
                }
                    .into_any()
            }
            None if failed.get() => fallback().into_any(),
            None => {
                let held = preview.get_value();
                let is_loading = held.is_none();
                let rough = held.unwrap_or_else(|| {
                    super::profile_state::rough_account(
                        rough_name.clone(),
                        format!("{}@{}", rough_name.trim_start_matches('@'), rough_host),
                        rough_name.trim_start_matches('@').to_owned(),
                    )
                });
                let empty_statuses = Signal::derive(Vec::new);
                let fields_vec = super::account::profile_rows(&rough.fields);
                let empty_fields = Signal::derive(move || fields_vec.clone());
                let age_of = Callback::new(|_: String| String::new());
                view! {
                    <crate::profile::ProfilePage
                        account=Signal::stored(rough)
                        relationship=Signal::stored(None)
                        statuses=empty_statuses
                        show_statuses=Signal::stored(false)
                        show_verbs=Signal::stored(false)
                        tabs=resolving_tabs.clone()
                        card=card.clone()
                        age_of=age_of
                        fields=empty_fields
                        banners=None
                        owner=Signal::stored(false)
                        loading=Signal::stored(is_loading)
                    />
                }
                .into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::matches_handle;

    #[test]
    fn a_handle_is_compared_without_case_or_an_at_sign() {
        assert!(matches_handle(
            "gargron@mastodon.social",
            "@Gargron@mastodon.social",
            None
        ));
        assert!(matches_handle("@luxuride", "luxuride", None));
        assert!(!matches_handle("luxuride", "someone-else", None));
        assert!(!matches_handle(
            "luxuride@nodus.luxuride.eu",
            "luxuride@mastodon.social",
            None
        ));
    }

    /// The instance answers a local account with its bare name, while the address that
    /// named it carries this instance's host. Those are the same person.
    #[test]
    fn a_bare_acct_matches_its_own_host() {
        assert!(matches_handle(
            "admin",
            "@admin@nodus.test",
            Some("nodus.test")
        ));
        // Case and a leading `@` are not part of an identity, on either side.
        assert!(matches_handle(
            "@Admin",
            "@admin@NODUS.test",
            Some("nodus.test")
        ));
    }

    /// A bare name only means a local account. The same name at another instance is a
    /// different person, and the instance that holds them answers with a qualified `acct`.
    #[test]
    fn a_bare_acct_does_not_match_another_host() {
        assert!(!matches_handle(
            "admin",
            "@admin@mastodon.social",
            Some("nodus.test")
        ));
        // Without a session there is no instance to be local to, so nothing is local.
        assert!(!matches_handle("admin", "@admin@nodus.test", None));
        assert!(!matches_handle(
            "someone-else",
            "@admin@nodus.test",
            Some("nodus.test")
        ));
    }

    /// A remote account is identified by its whole handle, so the host is required.
    #[test]
    fn a_remote_acct_matches_only_with_its_host() {
        assert!(matches_handle(
            "gargron@mastodon.social",
            "@gargron@mastodon.social",
            Some("nodus.test")
        ));
        assert!(!matches_handle(
            "gargron@mastodon.social",
            "@gargron@nodus.test",
            Some("nodus.test")
        ));
        assert!(!matches_handle(
            "gargron@mastodon.social",
            "@gargron",
            Some("nodus.test")
        ));
    }

    struct CachedHandleRuntime;

    impl crate::route::Runtime for CachedHandleRuntime {
        fn revision(&self) -> leptos::prelude::Signal<u64> {
            leptos::prelude::Signal::derive(|| 0)
        }

        fn now_millis(&self) -> f64 {
            0.0
        }

        fn timeline(&self, _kind: &crate::route::TimelineKind) -> crate::route::TimelineReply {
            crate::route::TimelineReply::default()
        }

        fn load_timeline(
            &self,
            _kind: crate::route::TimelineKind,
            _cursor: Option<String>,
            _done: leptos::prelude::Callback<Result<(), String>>,
        ) {
        }

        fn account(&self, id: &str) -> Option<nodus_client_core::model::Account> {
            (id == "cached-99").then(|| {
                let mut a = crate::route::screens::profile_state::rough_account(
                    "cached-99".to_owned(),
                    "ada@example.org".to_owned(),
                    "Ada Cached".to_owned(),
                );
                a.followers_count = 42;
                a.following_count = 7;
                a.statuses_count = 13;
                a
            })
        }

        fn account_by_handle(
            &self,
            host: &str,
            name: &str,
        ) -> Option<nodus_client_core::model::Account> {
            (host == "example.org" && name == "ada")
                .then(|| self.account("cached-99"))
                .flatten()
        }
    }

    #[test]
    fn profile_screen_renders_immediately_from_cached_handle() {
        use leptos::prelude::{IntoAny, Owner, RenderHtml};
        use std::sync::Arc;
        let card: crate::components::CardRenderer = Arc::new(|_, _| ().into_any());
        let html = Owner::new().with(|| {
            super::ProfileScreen(super::ProfileScreenProps {
                runtime: Arc::new(CachedHandleRuntime),
                host: "example.org".to_owned(),
                name: "ada".to_owned(),
                initial_tab: nodus_web::shared::router::ProfileTab::Posts,
                card,
            })
            .to_html()
        });
        assert!(html.contains("Ada Cached"), "{html}");
        assert!(html.contains("13 posts"), "{html}");
        assert!(html.contains("7 following"), "{html}");
        assert!(html.contains("42 followers"), "{html}");
        assert!(!html.contains("data-profile-banner-placeholder"), "{html}");
    }
}
