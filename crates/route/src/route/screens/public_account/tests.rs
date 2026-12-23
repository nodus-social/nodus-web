//! A visitor's profile draws the account's public metadata rows with its posts, and waits
//! for both reads to settle before painting anything.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::prelude::*;
use nodus_client_core::model::{Account, ProfileField as SdkField, Status};

use super::{PublicAccountScreen, PublicAccountScreenProps};
use crate::components::CardRenderer;
use crate::route::{Runtime, TimelineKind, TimelineReply};

/// A host with no session, holding one account and the number of its public posts already
/// read. It offers a banner reader and records whether the screen asks for it.
struct VisitorRuntime {
    account: Option<Account>,
    statuses_loaded: bool,
    banners_asked: Arc<AtomicBool>,
}

impl VisitorRuntime {
    fn settled() -> Self {
        Self {
            account: Some(visitor_account()),
            statuses_loaded: true,
            banners_asked: Arc::new(AtomicBool::new(false)),
        }
    }

    fn pending_statuses() -> Self {
        Self {
            account: Some(visitor_account()),
            statuses_loaded: false,
            banners_asked: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn visitor_account() -> Account {
    Account {
        id: "7".to_owned(),
        acct: "bob".to_owned(),
        display_name: "Bob".to_owned(),
        note: String::new(),
        avatar: String::new(),
        avatar_meta: None,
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
        fields: vec![
            SdkField::new("Blog", "https://example.test").verified_at("2026-01-01T00:00:00Z"),
            SdkField::new("Pronouns", "they/them"),
        ],
        also_known_as: Vec::new(),
        moved_to: None,
    }
}

impl Runtime for VisitorRuntime {
    fn profile_banners(&self) -> Option<nodus_pages::profile::ProfileBanners> {
        self.banners_asked.store(true, Ordering::Relaxed);
        Some(nodus_pages::profile::ProfileBanners {
            load: Callback::new(|_| {}),
        })
    }

    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: None,
            held: true,
            unavailable: false,
        }
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn public_account(&self, host: &str, id: &str) -> Option<Account> {
        if host == "mastodon.test" && id == "7" {
            self.account.clone()
        } else {
            None
        }
    }

    fn public_account_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        Vec::new()
    }

    fn public_account_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        self.statuses_loaded
    }
}

fn render_visitor_profile(runtime: VisitorRuntime) -> (String, Arc<AtomicBool>) {
    let card: CardRenderer = Arc::new(|_status: Status| ().into_any());
    let banners_asked = Arc::clone(&runtime.banners_asked);
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(runtime),
            host: "mastodon.test".to_owned(),
            id: "7".to_owned(),
            card,
        })
        .to_html()
    });
    (html, banners_asked)
}

#[test]
fn a_visitors_profile_shows_the_accounts_public_metadata_rows() {
    let (html, _) = render_visitor_profile(VisitorRuntime::settled());

    assert!(html.contains("Bob"), "{html}");
    assert!(html.contains("https://example.test"), "{html}");
    assert!(html.contains("they/them"), "{html}");
    assert!(
        html.contains(r#"aria-label="Verified link""#),
        "a server-authored verified_at must draw the tick: {html}"
    );
    assert_eq!(
        html.matches(r#"aria-label="Verified link""#).count(),
        1,
        "only the verified row is ticked"
    );
    assert!(!html.contains("data-profile-owner-door"), "{html}");
}

/// The account object arrives before its first page of posts: painting the header then
/// would show "0 posts" as a fact about an account nobody has read yet.
#[test]
fn a_visitors_profile_waits_for_its_posts_before_painting() {
    let (html, _) = render_visitor_profile(VisitorRuntime::pending_statuses());

    assert!(!html.contains("Bob"), "{html}");
    assert!(!html.contains("0 posts"), "{html}");
    assert!(html.contains("Looking this account up…"), "{html}");
}

/// A genuinely empty account settles once its empty read returns; it must paint the
/// profile rather than wait forever for posts it will never have.
#[test]
fn a_settled_zero_post_visitor_profile_paints_the_account() {
    let (html, _) = render_visitor_profile(VisitorRuntime::settled());

    assert!(html.contains("Bob"), "{html}");
    assert!(html.contains("0 posts"), "{html}");
    assert!(!html.contains("Looking this account up…"), "{html}");
}

/// The visitor's account id is the numbering of the account's own instance, so asking the
/// active instance's style endpoint for it could draw a different local account's banners.
#[test]
fn a_visitors_profile_never_asks_for_published_banners() {
    let (html, banners_asked) = render_visitor_profile(VisitorRuntime::settled());

    assert!(html.contains("Bob"), "{html}");
    assert!(
        !banners_asked.load(Ordering::Relaxed),
        "a visitor's page must draw no published banners: {html}"
    );
}
