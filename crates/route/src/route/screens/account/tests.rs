use std::sync::Arc;

use leptos::prelude::{
    Callback, CustomAttribute as _, IntoAny as _, Owner, RenderHtml as _, Signal,
};
use nodus_client_core::model::{
    Account, CustomEmoji, ProfileField as SdkField, Relationship, Status,
};

use super::{AccountScreen, AccountScreenProps};
use crate::components::CardRenderer;
use crate::route::{Runtime, SessionView, TimelineKind, TimelineReply};

mod scroll;

fn profile_account(fields: Vec<SdkField>, statuses_count: u64) -> Account {
    Account {
        id: "42".to_owned(),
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
        statuses_count,
        last_status_at: None,
        discoverable: None,
        indexable: None,
        noindex: None,
        fields,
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

struct HeldAccountRuntime;

impl Runtime for HeldAccountRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: Some("next-cursor".to_owned()),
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

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 3))
    }
}

/// A profile whose first page of posts has not settled yet, or cannot be read here.
struct PostsStateRuntime {
    held: bool,
    unavailable: bool,
}

impl Runtime for PostsStateRuntime {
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
            held: self.held,
            unavailable: self.unavailable,
        }
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 0))
    }
}

/// A profile whose account document has not arrived yet.
struct MissingAccountRuntime;

impl Runtime for MissingAccountRuntime {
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
}

/// The signed-in reader of the stub instance, holding the rows given to it.
struct OwnProfileRuntime {
    fields: Vec<SdkField>,
    emojis: Vec<CustomEmoji>,
    relationship: Option<Relationship>,
    /// The account the session belongs to; `42` is the profile the screen opens.
    viewer: &'static str,
}

impl Runtime for OwnProfileRuntime {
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

    fn session(&self) -> Option<SessionView> {
        Some(SessionView {
            host: "stub.instance".to_owned(),
            account_id: self.viewer.to_owned(),
            acct: "alice".to_owned(),
        })
    }

    fn relationship(&self, id: &str) -> Option<Relationship> {
        (id == "42").then(|| self.relationship.clone()).flatten()
    }

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| {
            let mut account = profile_account(self.fields.clone(), 0);
            account.emojis = self.emojis.clone();
            account
        })
    }
}

fn render_with(runtime: Arc<dyn Runtime>) -> String {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    Owner::new().with(|| {
        AccountScreen(AccountScreenProps {
            runtime,
            id: "42".to_owned(),
            initial_tab: nodus_web::shared::router::ProfileTab::Posts,
            card,
        })
        .to_html()
    })
}

fn render_tab_with(
    runtime: Arc<dyn Runtime>,
    initial_tab: nodus_web::shared::router::ProfileTab,
) -> String {
    let card: CardRenderer = Arc::new(|status: Status, _gallery| {
        leptos::view! { <div data-card-status=status.id.clone()></div> }.into_any()
    });
    Owner::new().with(|| {
        AccountScreen(AccountScreenProps {
            runtime,
            id: "42".to_owned(),
            initial_tab,
            card,
        })
        .to_html()
    })
}

fn status_with_media(id: &str, with_media: bool) -> Status {
    Status {
        id: id.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: format!("<p>{id}</p>"),
        visibility: nodus_client_core::model::Visibility::Public,
        account: profile_account(Vec::new(), 0),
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
        media_attachments: if with_media {
            vec![nodus_client_core::model::MediaAttachment {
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
            }]
        } else {
            Vec::new()
        },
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

/// A profile whose timeline is already held (the SSR paint) and whose runtime supports
/// the server-backed filtered pages the Media tab dispatches.
struct MediaTabRuntime;

impl Runtime for MediaTabRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: vec![status_with_media("plain-2", false)],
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

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 2))
    }

    fn server_profile_queries(&self) -> Signal<bool> {
        Signal::derive(|| true)
    }

    fn page(&self, kind: &nodus_state::page::PageKind) -> Option<nodus_state::page::PageEntry> {
        match kind {
            nodus_state::page::PageKind::AccountStatuses(id, query)
                if id == "42"
                    && query.filter == super::super::post_controls::PostFilter::MediaOnly =>
            {
                Some(nodus_state::page::PageEntry {
                    items: nodus_state::page::PageItems::Statuses(vec![status_with_media(
                        "media-1", true,
                    )]),
                    cursor: None,
                    fetched_at: None,
                })
            }
            _ => None,
        }
    }
}

fn render_own_profile(fields: Vec<SdkField>) -> String {
    render_own_profile_with(fields, None)
}

fn render_own_profile_with(fields: Vec<SdkField>, relationship: Option<Relationship>) -> String {
    render_with(Arc::new(OwnProfileRuntime {
        fields,
        emojis: Vec::new(),
        relationship,
        viewer: "42",
    }))
}

fn render_visitor_profile(fields: Vec<SdkField>) -> String {
    render_with(Arc::new(OwnProfileRuntime {
        fields,
        emojis: Vec::new(),
        relationship: None,
        viewer: "7",
    }))
}

/// A relationship the instance reports without any flag set: the state in which every
/// verb would offer to follow, mute or block.
fn plain_relationship() -> Relationship {
    Relationship {
        id: nodus_client_core::model::LocalId("42".to_owned()),
        following: false,
        requested: false,
        followed_by: false,
        blocking: false,
        blocked_by: false,
        muting: false,
        muting_notifications: false,
        domain_blocking: false,
        endorsed: false,
    }
}

/// An account whose post list still has background history filling.
struct PendingAccountRuntime;

impl Runtime for PendingAccountRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        TimelineReply {
            items: Vec::new(),
            cursor: Some("next-cursor".to_owned()),
            held: true,
            unavailable: false,
        }
    }

    fn timeline_pending(&self, _kind: &TimelineKind) -> bool {
        true
    }

    fn load_timeline(
        &self,
        _kind: TimelineKind,
        _cursor: Option<String>,
        _done: Callback<Result<(), String>>,
    ) {
    }

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 3))
    }
}

#[test]
fn a_pending_profile_omits_passive_loading_text() {
    let html = render_with(Arc::new(PendingAccountRuntime));
    assert!(!html.contains("Loading older posts…"), "{html}");
}

#[test]
fn held_account_with_cursor_renders_idle_load_more() {
    let html = render_with(Arc::new(HeldAccountRuntime));
    let load_more_pos = html.find(">Load more</button>").expect("Load more button");
    let button_start = html[..load_more_pos].rfind("<button").expect("button tag");
    let load_more_tag = &html[button_start..load_more_pos];
    assert!(
        !load_more_tag.contains("disabled"),
        "Load more button must not be disabled when timeline is held: {load_more_tag}"
    );
}

#[test]
fn own_profile_shows_the_rows_with_the_instances_verification() {
    let html = render_own_profile(vec![
        SdkField::new("Blog", "https://example.test").verified_at("2026-01-01T00:00:00Z"),
        SdkField::new("Pronouns", "she/her"),
    ]);

    assert!(html.contains("https://example.test"), "{html}");
    assert!(html.contains("she/her"), "{html}");
    assert!(
        html.contains(r#"aria-label="Verified link""#),
        "a server-authored verified_at must draw the tick: {html}"
    );
    assert_eq!(
        html.matches(r#"aria-label="Verified link""#).count(),
        1,
        "only the verified row is ticked"
    );
}

#[test]
fn a_visitors_profile_shows_the_accounts_public_metadata_rows() {
    let html = render_visitor_profile(vec![
        SdkField::new("Blog", "https://example.test").verified_at("2026-01-01T00:00:00Z"),
        SdkField::new("Pronouns", "they/them"),
    ]);

    assert!(html.contains("https://example.test"), "{html}");
    assert!(html.contains("they/them"), "{html}");
    assert!(
        html.contains(r#"aria-label="Verified link""#),
        "the visitor sees the instance's verification too: {html}"
    );
    assert!(!html.contains("data-profile-owner-door"), "{html}");
}

#[test]
fn a_profile_paints_immediately_while_its_first_posts_load() {
    let html = render_with(Arc::new(PostsStateRuntime {
        held: false,
        unavailable: false,
    }));

    assert!(html.contains("Alice"), "{html}");
    assert!(!html.contains("Loading posts…"), "{html}");
}

#[test]
fn a_settled_zero_post_profile_paints_the_account() {
    let html = render_with(Arc::new(PostsStateRuntime {
        held: true,
        unavailable: false,
    }));

    assert!(html.contains("Alice"), "{html}");
    assert!(html.contains("0 posts"), "{html}");
    assert!(!html.contains("Loading posts…"), "{html}");
    assert!(!html.contains("Looking this account up…"), "{html}");
}

#[test]
fn unavailable_posts_read_is_an_inline_error_keeping_the_profile() {
    let html = render_with(Arc::new(PostsStateRuntime {
        held: false,
        unavailable: true,
    }));

    assert!(html.contains("Alice"), "{html}");
    assert!(html.contains("not available without the app"), "{html}");
    assert!(!html.contains(">Retry</button>"), "{html}");
}

#[test]
fn a_profile_without_its_account_read_yet_paints_a_rough_header() {
    let html = render_with(Arc::new(MissingAccountRuntime));

    assert!(html.contains("0 posts"), "{html}");
    assert!(!html.contains("Looking this account up…"), "{html}");
}

#[test]
fn own_profile_offers_one_door_into_settings_instead_of_inline_controls() {
    let html = render_own_profile(Vec::new());
    assert!(html.contains("data-profile-owner-door"), "{html}");
    assert_eq!(
        html.matches(r#"href="/settings/profile""#).count(),
        1,
        "one link, to the settings section that owns the account pictures: {html}"
    );
    assert!(
        !html.contains(r#"href="/settings/styling/editor""#),
        "the profile links to Settings, not over it into the editor: {html}"
    );
    for label in [
        "Change profile picture",
        "Change header image",
        "Add a left side banner",
        "Add a right side banner",
    ] {
        assert!(!html.contains(label), "{label} still on the page: {html}");
    }
}

#[test]
fn another_accounts_profile_offers_no_media_controls_even_if_the_runtime_can_write() {
    let html = render_with(Arc::new(HeldAccountRuntime));
    assert!(!html.contains("data-profile-owner-door"), "{html}");
    assert!(!html.contains("Change profile picture"), "{html}");
    assert!(!html.contains("Change header image"), "{html}");
    assert!(!html.contains("Add a left side banner"), "{html}");
    assert!(!html.contains("Add a right side banner"), "{html}");
}

#[test]
fn the_owner_sees_no_relationship_verbs_on_their_own_profile() {
    // The instance answers a relationship for one's own account like any other, and
    // every flag is false, so an ungated header would offer Follow, Mute and Block.
    let html = render_own_profile_with(Vec::new(), Some(plain_relationship()));
    for label in ["Follow", "Mute", "Block"] {
        assert!(
            !html.contains(&format!(">{label}</button>")),
            "the owner must not be offered {label} on themselves: {html}"
        );
    }
}

#[test]
fn another_accounts_profile_still_offers_its_verbs() {
    // The same relationship, viewed by someone who is not that account: the gate hides
    // the owner's own verbs and nothing else.
    let html = render_with(Arc::new(OwnProfileRuntime {
        fields: Vec::new(),
        emojis: Vec::new(),
        relationship: Some(plain_relationship()),
        viewer: "7",
    }));
    for label in ["Follow", "Mute", "Block"] {
        assert!(
            html.contains(&format!(">{label}</button>")),
            "a signed-in reader must be offered {label}: {html}"
        );
    }
}

#[test]
fn clearing_every_row_leaves_the_profile_row_free() {
    let html = render_own_profile(Vec::new());

    assert!(!html.contains("Verified link"), "{html}");
    assert!(!html.contains("https://example.test"), "{html}");
}

#[test]
fn account_screen_draws_account_emojis_in_profile_fields() {
    let html = render_with(Arc::new(OwnProfileRuntime {
        fields: vec![
            SdkField::new(":pixiv:", "https://pixiv.net/users/1"),
            SdkField::new(":booth_logo:", ":unicode_1d54f_bg_black:"),
        ],
        emojis: vec![
            CustomEmoji {
                shortcode: "pixiv".to_owned(),
                url: "https://cdn.test/pixiv.png".to_owned(),
                static_url: None,
            },
            CustomEmoji {
                shortcode: "booth_logo".to_owned(),
                url: "https://cdn.test/booth.png".to_owned(),
                static_url: None,
            },
        ],
        relationship: None,
        viewer: "42",
    }));
    assert!(
        html.contains("src=\"https://cdn.test/pixiv.png\""),
        "{html}"
    );
    assert!(
        html.contains("src=\"https://cdn.test/booth.png\""),
        "{html}"
    );
    assert!(
        html.contains("href=\"https://pixiv.net/users/1\""),
        "{html}"
    );
    assert!(html.contains(":unicode_1d54f_bg_black:"), "{html}");
}

#[test]
fn media_tab_paints_only_posts_with_media_and_marks_itself_active() {
    struct LocalMediaRuntime(Vec<Status>);
    impl Runtime for LocalMediaRuntime {
        fn revision(&self) -> Signal<u64> {
            Signal::derive(|| 0)
        }
        fn now_millis(&self) -> f64 {
            0.0
        }
        fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
            TimelineReply {
                items: self.0.clone(),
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
        fn account(&self, id: &str) -> Option<Account> {
            (id == "42").then(|| profile_account(Vec::new(), 2))
        }
    }

    let html = render_tab_with(
        Arc::new(LocalMediaRuntime(vec![
            status_with_media("media-1", true),
            status_with_media("plain-2", false),
        ])),
        nodus_web::shared::router::ProfileTab::Media,
    );
    assert!(html.contains(r#"data-card-status="media-1""#), "{html}");
    assert!(!html.contains(r#"data-card-status="plain-2""#), "{html}");
    assert!(
        html.contains(r#"href="/@alice@example.org/media""#),
        "{html}"
    );
    assert!(html.contains("Media only"), "{html}");
}

#[test]
fn media_tab_reads_the_server_backed_media_only_page() {
    let html = render_tab_with(
        Arc::new(MediaTabRuntime),
        nodus_web::shared::router::ProfileTab::Media,
    );
    assert!(html.contains(r#"data-card-status="media-1""#), "{html}");
    assert!(!html.contains(r#"data-card-status="plain-2""#), "{html}");
}

/// A profile whose server-backed pinned page holds one post that also appears in the
/// regular timeline, so the screen's dedup and ordering can be checked in SSR/CSR paint.
struct PinnedProfileRuntime;

impl Runtime for PinnedProfileRuntime {
    fn revision(&self) -> Signal<u64> {
        Signal::derive(|| 0)
    }

    fn now_millis(&self) -> f64 {
        0.0
    }

    fn timeline(&self, _kind: &TimelineKind) -> TimelineReply {
        let mut pinned = status_with_media("pinned-1", false);
        pinned.pinned = Some(true);
        TimelineReply {
            items: vec![pinned, status_with_media("regular-2", false)],
            cursor: Some("older-cursor".to_owned()),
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

    fn account(&self, id: &str) -> Option<Account> {
        (id == "42").then(|| profile_account(Vec::new(), 2))
    }

    fn page(&self, kind: &nodus_state::page::PageKind) -> Option<nodus_state::page::PageEntry> {
        match kind {
            nodus_state::page::PageKind::AccountStatuses(id, query)
                if id == "42" && query.pinned =>
            {
                let mut pinned = status_with_media("pinned-1", false);
                pinned.pinned = Some(true);
                Some(nodus_state::page::PageEntry {
                    items: nodus_state::page::PageItems::Statuses(vec![pinned]),
                    cursor: None,
                    fetched_at: None,
                })
            }
            _ => None,
        }
    }
}

#[test]
fn profile_pinned_page_paints_above_the_timeline_without_duplicates() {
    let html = render_tab_with(
        Arc::new(PinnedProfileRuntime),
        nodus_web::shared::router::ProfileTab::Posts,
    );
    let pinned_section = html.find("data-profile-pinned").expect("pinned section");
    let pinned_card = html
        .find(r#"data-card-status="pinned-1""#)
        .expect("pinned card");
    let regular_card = html
        .find(r#"data-card-status="regular-2""#)
        .expect("regular card");
    assert!(pinned_section < pinned_card, "{html}");
    assert!(pinned_card < regular_card, "{html}");
    assert_eq!(
        html.matches(r#"data-card-status="pinned-1""#).count(),
        1,
        "pinned post must not repeat in the regular list: {html}"
    );
}

#[test]
fn backfill_poll_uses_capped_exponential_backoff_and_stops_when_items_arrive_or_max_reached() {
    use crate::route::live::{MAX_BACKFILL_POLL_ATTEMPTS, next_backfill_poll_ms};

    assert_eq!(next_backfill_poll_ms(0, false), Some(1_500));
    assert_eq!(next_backfill_poll_ms(1, false), Some(3_000));
    assert_eq!(next_backfill_poll_ms(2, false), Some(6_000));
    assert_eq!(next_backfill_poll_ms(3, false), Some(10_000));
    assert_eq!(next_backfill_poll_ms(4, false), Some(10_000));
    assert_eq!(
        next_backfill_poll_ms(MAX_BACKFILL_POLL_ATTEMPTS, false),
        None
    );
    assert_eq!(next_backfill_poll_ms(99, false), None);

    // Pending work keeps polling even after items have arrived, so saved cursors resume.
    assert_eq!(next_backfill_poll_ms(0, true), Some(1_500));
    assert_eq!(next_backfill_poll_ms(1, true), Some(3_000));
    assert_eq!(
        next_backfill_poll_ms(MAX_BACKFILL_POLL_ATTEMPTS, true),
        None
    );
}
