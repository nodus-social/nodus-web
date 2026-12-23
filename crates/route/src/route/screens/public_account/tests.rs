//! A visitor's profile draws the account, never a row table: rows belong to the signed-in
//! reader, and a page with no session has no reader to attribute them to.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::prelude::*;
use nodus_client_core::model::{Account, ProfileField as SdkField, Status};
use nodus_pages::profile::ProfileBanners;

use super::{PublicAccountScreen, PublicAccountScreenProps};
use crate::components::CardRenderer;
use crate::route::{Runtime, TimelineKind, TimelineReply};

/// A host with no session, holding an account that answers with rows anyway — the instance
/// sends whatever it sends; this screen decides not to draw them. It offers a banner reader
/// and records whether the screen asks for it.
struct VisitorRuntime {
    banners_asked: Arc<AtomicBool>,
}

impl VisitorRuntime {
    fn new() -> Self {
        Self {
            banners_asked: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Runtime for VisitorRuntime {
    fn profile_banners(&self) -> Option<ProfileBanners> {
        self.banners_asked.store(true, Ordering::Relaxed);
        Some(ProfileBanners {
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
        (host == "mastodon.test" && id == "7").then(|| Account {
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
        })
    }
}

fn render_visitor_profile() -> (String, Arc<AtomicBool>) {
    let card: CardRenderer = Arc::new(|_status: Status| ().into_any());
    let runtime = VisitorRuntime::new();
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
fn a_visitors_profile_renders_no_rows() {
    let (html, _) = render_visitor_profile();

    assert!(html.contains("Bob"), "{html}");
    assert!(!html.contains("https://example.test"), "{html}");
    assert!(!html.contains("they/them"), "{html}");
    assert!(!html.contains("Verified link"), "{html}");
}

/// The visitor's account id is the numbering of the account's own instance, so asking the
/// active instance's style endpoint for it could draw a different local account's banners.
#[test]
fn a_visitors_profile_never_asks_for_published_banners() {
    let (html, banners_asked) = render_visitor_profile();

    assert!(html.contains("Bob"), "{html}");
    assert!(
        !banners_asked.load(Ordering::Relaxed),
        "a visitor's page must draw no published banners: {html}"
    );
}
