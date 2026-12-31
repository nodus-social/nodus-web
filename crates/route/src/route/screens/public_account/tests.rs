//! A visitor's profile draws the account's public metadata rows with its posts, and waits
//! for both reads to settle before painting anything.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::prelude::*;
use nodus_client_core::model::{Account, ProfileField as SdkField, Status, Visibility};

use super::{PublicAccountScreen, PublicAccountScreenProps};
use crate::components::CardRenderer;
use crate::route::{Runtime, TimelineKind, TimelineReply};
use nodus_web::shared::pagination::PageMeta;

/// A host with no session, holding one account and the public posts already read for it.
/// It offers a banner reader and records whether the screen asks for it.
struct VisitorRuntime {
    account: Option<Account>,
    statuses: Vec<Status>,
    statuses_loaded: bool,
    banners_asked: Arc<AtomicBool>,
}

impl VisitorRuntime {
    fn settled() -> Self {
        Self {
            account: Some(visitor_account()),
            statuses: Vec::new(),
            statuses_loaded: true,
            banners_asked: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A profile whose first page of posts arrived, so there is an id to ask older ones by.
    fn paged() -> Self {
        Self {
            statuses: vec![visitor_status("90")],
            ..Self::settled()
        }
    }

    fn pending_statuses() -> Self {
        Self {
            account: Some(visitor_account()),
            statuses: Vec::new(),
            statuses_loaded: false,
            banners_asked: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// One of the visitor's own posts, as the instance returns it.
fn visitor_status(id: &str) -> Status {
    Status {
        id: id.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: "<p>Hello</p>".to_owned(),
        visibility: Visibility::Public,
        account: visitor_account(),
        favourites_count: 0,
        reblogs_count: 0,
        replies_count: 0,
        favourited: false,
        reblogged: false,
        bookmarked: false,
        reblog: None,
        quote: None,
        in_reply_to_id: None,
        group_id: None,
        emojis: Vec::new(),
        url: None,
        sensitive: false,
        spoiler_text: String::new(),
        language: None,
        content_format: None,
        content_source: None,
        media_attachments: Vec::new(),
        mentions: Vec::new(),
        tags: Vec::new(),
        poll: None,
        edited_at: None,
        pinned: None,
        card: None,
        reactions: Vec::new(),
        viewer_reaction: None,
        place: None,
        event: None,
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
        fields: vec![
            SdkField::new("Blog", "https://example.test").verified_at("2026-01-01T00:00:00Z"),
            SdkField::new("Pronouns", "they/them"),
        ],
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
        self.statuses.clone()
    }

    fn public_account_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        self.statuses_loaded
    }

    /// The scroll trigger paints the state the screen handed it, so a test reads the
    /// screen's decision out of the HTML.
    fn infinite_more(&self, active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            if active.get_untracked() {
                view! { <div data-auto-more="asking"></div> }.into_any()
            } else {
                view! { <div data-auto-more="idle"></div> }.into_any()
            }
        }))
    }
}

fn render_visitor_profile(runtime: VisitorRuntime) -> (String, Arc<AtomicBool>) {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    let banners_asked = Arc::clone(&runtime.banners_asked);
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(runtime),
            host: "mastodon.test".to_owned(),
            id: "7".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    });
    (html, banners_asked)
}

/// A visitor's profile whose public API reported a cursor and pending backfill.
struct PagedMetaRuntime;

impl Runtime for PagedMetaRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply::default()
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn public_account(&self, host: &str, id: &str) -> Option<Account> {
        (host == "mastodon.test" && id == "7").then(visitor_account)
    }

    fn public_account_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        vec![visitor_status("90")]
    }

    fn public_account_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        true
    }

    fn public_account_meta(&self, _host: &str, _id: &str) -> Option<PageMeta> {
        Some(PageMeta {
            next: Some("80".to_owned()),
            backfill_pending: true,
        })
    }

    fn infinite_more(&self, active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            if active.get_untracked() {
                view! { <div data-auto-more="asking"></div> }.into_any()
            } else {
                view! { <div data-auto-more="idle"></div> }.into_any()
            }
        }))
    }
}

#[test]
fn a_visitor_profile_with_pending_meta_pages_by_its_link_cursor() {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(PagedMetaRuntime),
            host: "mastodon.test".to_owned(),
            id: "7".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    });

    assert!(html.contains(r#"data-auto-more="asking""#), "{html}");
    assert!(!html.contains("Loading older posts…"), "{html}");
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

/// The account object arrives before its first page of posts: painting the header right
/// away keeps the profile frame instant while posts stream in underneath.
#[test]
fn a_visitors_profile_paints_immediately_while_posts_load() {
    let (html, _) = render_visitor_profile(VisitorRuntime::pending_statuses());

    assert!(html.contains("Bob"), "{html}");
    assert!(!html.contains("Looking this account up…"), "{html}");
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

/// Without an authoritative page cursor, the last status id is not a cursor: the sentinel
/// stays quiet instead of immediately requesting a page the server never offered.
#[test]
fn a_visitors_profile_without_a_page_cursor_leaves_auto_more_idle() {
    let (html, _) = render_visitor_profile(VisitorRuntime::paged());

    assert!(html.contains(r#"data-auto-more="idle""#), "{html}");
}

/// An account with no posts has no id to ask older ones by, so the sentinel stays quiet
/// rather than asking the instance for a page that has nothing to start from.
#[test]
fn a_visitors_profile_with_no_posts_leaves_the_scroll_trigger_idle() {
    let (html, _) = render_visitor_profile(VisitorRuntime::settled());

    assert!(html.contains(r#"data-auto-more="idle""#), "{html}");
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

#[test]
fn a_visitor_media_tab_paints_only_posts_with_media() {
    let mut media = visitor_status("91");
    media.media_attachments = vec![nodus_client_core::model::MediaAttachment {
        id: "m1".to_owned(),
        kind: nodus_client_core::model::MediaKind::Image,
        url: Some("https://files.test/full.png".to_owned()),
        preview_url: Some("https://files.test/thumb.png".to_owned()),
        remote_url: None,
        description: None,
        blurhash: None,
        meta_width: None,
        meta_height: None,
        sensitive: false,
        processing_state: None,
        processing_progress: None,
    }];
    let mut runtime = VisitorRuntime::settled();
    runtime.statuses = vec![media, visitor_status("92")];
    let card: CardRenderer = Arc::new(|status: Status, _gallery| {
        view! { <div data-card-status=status.id.clone()></div> }.into_any()
    });
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(runtime),
            host: "mastodon.test".to_owned(),
            id: "7".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Media,
            card,
        })
        .to_html()
    });

    assert!(html.contains(r#"data-card-status="91""#), "{html}");
    assert!(!html.contains(r#"data-card-status="92""#), "{html}");
    assert!(html.contains(r#"href="/@bob/media""#), "{html}");
    assert!(html.contains("Media only"), "{html}");
}

/// A visitor runtime with a pinned page already read, mirroring the SSR/seed state.
struct PinnedVisitorRuntime {
    inner: VisitorRuntime,
}

impl Runtime for PinnedVisitorRuntime {
    fn revision(&self) -> Signal<u64> {
        self.inner.revision()
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, kind: &TimelineKind) -> TimelineReply {
        self.inner.timeline(kind)
    }

    fn load_timeline(
        &self,
        kind: TimelineKind,
        cursor: Option<String>,
        done: Callback<Result<(), String>>,
    ) {
        self.inner.load_timeline(kind, cursor, done);
    }

    fn public_account(&self, host: &str, id: &str) -> Option<Account> {
        self.inner.public_account(host, id)
    }

    fn public_account_statuses(&self, host: &str, id: &str) -> Vec<Status> {
        self.inner.public_account_statuses(host, id)
    }

    fn public_account_statuses_loaded(&self, host: &str, id: &str) -> bool {
        self.inner.public_account_statuses_loaded(host, id)
    }

    fn public_account_pinned_statuses(&self, _host: &str, _id: &str) -> Vec<Status> {
        let mut pinned = visitor_status("90");
        pinned.pinned = Some(true);
        vec![pinned]
    }

    fn public_account_pinned_statuses_loaded(&self, _host: &str, _id: &str) -> bool {
        true
    }

    fn infinite_more(&self, active: Signal<bool>, on_load: Callback<()>) -> Option<ChildrenFn> {
        self.inner.infinite_more(active, on_load)
    }
}

#[test]
fn a_visitor_profile_paints_pinned_posts_above_the_timeline_without_duplicates() {
    let card: CardRenderer = Arc::new(|status: Status, _gallery| {
        view! { <div data-card-status=status.id.clone()></div> }.into_any()
    });
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(PinnedVisitorRuntime {
                inner: VisitorRuntime::paged(),
            }),
            host: "mastodon.test".to_owned(),
            id: "7".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    });
    let pinned_section = html.find("data-profile-pinned").expect("pinned section");
    let pinned_card = html.find(r#"data-card-status="90""#).expect("pinned card");
    assert!(pinned_section < pinned_card, "{html}");
    assert_eq!(
        html.matches(r#"data-card-status="90""#).count(),
        1,
        "pinned post must not repeat in the regular list: {html}"
    );
}

/// A visitor runtime whose account is cached under the resolved id, while the route names
/// the unresolved uppercase handle (as production does for `/@Colon_BR@misskey.io`).
struct ResolvedHandleRuntime {
    loads: Arc<std::sync::atomic::AtomicUsize>,
}

impl Runtime for ResolvedHandleRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply::default()
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn public_account(&self, host: &str, id: &str) -> Option<Account> {
        let mut account = visitor_account();
        account.id = "7".to_owned();
        account.acct = "Colon_BR@misskey.io".to_owned();
        (host == "misskey.io"
            && (id == "Colon_BR" || id == "7" || id.eq_ignore_ascii_case("colon_br")))
        .then_some(account)
    }

    fn public_account_statuses(&self, host: &str, id: &str) -> Vec<Status> {
        if host == "misskey.io" && id == "7" {
            vec![visitor_status("90")]
        } else {
            Vec::new()
        }
    }

    fn public_account_statuses_loaded(&self, host: &str, id: &str) -> bool {
        host == "misskey.io" && id == "7"
    }

    fn public_account_meta(&self, host: &str, id: &str) -> Option<PageMeta> {
        (host == "misskey.io" && id == "7").then(|| PageMeta {
            next: Some("80".to_owned()),
            backfill_pending: true,
        })
    }

    fn load_public_account_statuses(
        &self,
        _host: String,
        _id: String,
        done: Callback<Result<Vec<Status>, String>>,
    ) {
        self.loads.fetch_add(1, Ordering::Relaxed);
        done.run(Ok(Vec::new()));
    }

    fn infinite_more(&self, active: Signal<bool>, _on_load: Callback<()>) -> Option<ChildrenFn> {
        Some(Arc::new(move || {
            if active.get_untracked() {
                view! { <div data-auto-more="asking"></div> }.into_any()
            } else {
                view! { <div data-auto-more="idle"></div> }.into_any()
            }
        }))
    }
}

#[test]
fn an_uppercase_route_handle_reads_statuses_and_meta_by_the_resolved_account_id() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let card: CardRenderer = Arc::new(|status: Status, _gallery| {
        view! { <div data-card-status=status.id.clone()></div> }.into_any()
    });
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(ResolvedHandleRuntime {
                loads: Arc::clone(&loads),
            }),
            host: "misskey.io".to_owned(),
            id: "Colon_BR".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    });

    assert!(html.contains("@Colon_BR@misskey.io"), "{html}");
    assert!(html.contains(r#"data-card-status="90""#), "{html}");
    assert!(
        html.contains(r#"data-auto-more="asking""#),
        "the resolved-id cursor arms the sentinel: {html}"
    );
    assert_eq!(
        loads.load(Ordering::Relaxed),
        0,
        "seeded statuses and meta must not trigger a redundant first-page refresh"
    );
}

#[test]
fn a_seeded_uppercase_profile_renders_without_a_loading_placeholder() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let card: CardRenderer = Arc::new(|_status: Status, _gallery| ().into_any());
    let html = Owner::new().with(|| {
        PublicAccountScreen(PublicAccountScreenProps {
            runtime: Arc::new(ResolvedHandleRuntime {
                loads: Arc::clone(&loads),
            }),
            host: "misskey.io".to_owned(),
            id: "Colon_BR".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    });

    assert!(!html.contains("Looking this account up"), "{html}");
    assert!(html.contains("Load older posts"), "{html}");
}
