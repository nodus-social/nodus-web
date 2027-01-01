//! The thread screen's composer slot: the fallback card carries the fragment target and
//! the stateless paint has no composer to focus.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use leptos::prelude::*;
use nodus_client_core::model::{
    Account, Context, CustomEmoji, MediaAttachment, MediaKind, Mention, Status, Visibility,
};

use super::{ThreadScreen, ThreadScreenProps, reads_through_session};
use crate::components::CardRenderer;
use crate::route::{Runtime, SessionView, TimelineKind, TimelineReply};
use nodus_web::shared::pagination::PageMeta;

fn account() -> Account {
    Account {
        id: "1".to_owned(),
        acct: "ada@example.org".to_owned(),
        display_name: "Ada".to_owned(),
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
        statuses_count: 1,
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

fn status() -> Status {
    Status {
        id: "10".to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: "<p>Root post</p>".to_owned(),
        visibility: Visibility::Public,
        account: account(),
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

struct ThreadRuntime {
    session: Option<SessionView>,
}

impl Runtime for ThreadRuntime {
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

    fn session(&self) -> Option<SessionView> {
        self.session.clone()
    }

    fn status(&self, id: &str) -> Option<Status> {
        (id == "10").then(status)
    }

    fn context(&self, id: &str) -> Option<Context> {
        (id == "10").then_some(Context {
            ancestors: Vec::new(),
            descendants: Vec::new(),
        })
    }
}

fn render(runtime: ThreadRuntime, host: &str) -> String {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::new(runtime),
            host: host.to_owned(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    })
}

/// A thread whose page still has older replies to load and background work pending.
struct PendingThreadRuntime {
    meta: PageMeta,
}

impl Runtime for PendingThreadRuntime {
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

    fn session(&self) -> Option<SessionView> {
        Some(SessionView {
            host: "example.org".to_owned(),
            account_id: "1".to_owned(),
            acct: "ada".to_owned(),
        })
    }

    fn status(&self, id: &str) -> Option<Status> {
        (id == "10").then(status)
    }

    fn context(&self, id: &str) -> Option<Context> {
        (id == "10").then_some(Context {
            ancestors: Vec::new(),
            descendants: Vec::new(),
        })
    }

    fn thread_meta(&self, _target: &crate::route::ThreadTarget) -> PageMeta {
        self.meta.clone()
    }
}

#[test]
fn a_pending_thread_with_more_replies_offers_the_older_page() {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    let html = Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::new(PendingThreadRuntime {
                meta: PageMeta {
                    next: Some("5".to_owned()),
                    backfill_pending: true,
                },
            }),
            host: String::new(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    });

    assert!(html.contains("Load older replies"), "{html}");
    assert!(!html.contains("Loading older replies…"), "{html}");
}

#[test]
fn a_settled_thread_without_a_cursor_offers_no_older_page() {
    let card: CardRenderer =
        Arc::new(|_status: Status, _gallery: nodus_ui::media_grid::GalleryMode| ().into_any());
    let html = Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::new(PendingThreadRuntime {
                meta: PageMeta::default(),
            }),
            host: String::new(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    });

    assert!(!html.contains("Load older replies"), "{html}");
    assert!(!html.contains("Loading older replies…"), "{html}");
}

struct CachedStatusOnlyRuntime;

impl Runtime for CachedStatusOnlyRuntime {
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

    fn status(&self, id: &str) -> Option<Status> {
        (id == "10").then(status)
    }
}

#[test]
fn a_cached_status_renders_immediately_before_context_arrives() {
    let card: CardRenderer =
        Arc::new(|s: Status, _| view! { <p data-focused=s.id>{s.content}</p> }.into_any());
    let html = Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::new(CachedStatusOnlyRuntime),
            host: "example.org".to_owned(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    });

    assert!(html.contains("Root post"), "{html}");
    assert!(!html.contains("Loading thread…"), "{html}");
    assert!(!html.contains("Loading replies…"), "{html}");
}

#[test]
fn a_signed_in_thread_fallback_composer_carries_the_reply_landing_target() {
    let html = render(
        ThreadRuntime {
            session: Some(SessionView {
                host: "example.org".to_owned(),
                account_id: "1".to_owned(),
                acct: "ada@example.org".to_owned(),
            }),
        },
        "",
    );

    assert!(html.contains("id=\"reply\""), "{html}");
    assert!(html.contains("aria-label=\"Write a reply\""), "{html}");
    assert!(html.contains("<textarea"), "{html}");
}

#[test]
fn a_session_local_thread_reads_through_the_session() {
    let runtime: Arc<dyn Runtime> = Arc::new(ThreadRuntime {
        session: Some(SessionView {
            host: "example.org".to_owned(),
            account_id: "1".to_owned(),
            acct: "ada".to_owned(),
        }),
    });
    assert!(
        reads_through_session(&runtime, ""),
        "the session's own numbering is a local read"
    );
    assert!(
        reads_through_session(&runtime, "example.org"),
        "an explicit host naming the session's instance is the same authenticated read"
    );
    assert!(
        reads_through_session(&runtime, "https://EXAMPLE.org:8443/"),
        "the host spelling does not decide which instance holds the post"
    );
    assert!(
        !reads_through_session(&runtime, "other.test"),
        "another instance is a public read"
    );
}

#[test]
fn a_thread_without_a_session_is_always_a_public_read() {
    let runtime: Arc<dyn Runtime> = Arc::new(ThreadRuntime { session: None });
    assert!(!reads_through_session(&runtime, ""));
    assert!(!reads_through_session(&runtime, "example.org"));
}

#[test]
fn a_signed_in_thread_of_its_own_instance_keeps_the_authenticated_view() {
    let html = render(
        ThreadRuntime {
            session: Some(SessionView {
                host: "example.org".to_owned(),
                account_id: "1".to_owned(),
                acct: "ada@example.org".to_owned(),
            }),
        },
        "example.org",
    );

    // An explicit host equal to the session's instance is the reader's own post, not a
    // public page: the thread paints with its reply composer instead of asking for a host.
    assert!(html.contains("id=\"reply\""), "{html}");
    assert!(html.contains("aria-label=\"Write a reply\""), "{html}");
}

#[test]
fn a_stateless_thread_paints_no_reply_composer_or_fragment_target() {
    let html = render(ThreadRuntime { session: None }, "example.org");

    assert!(!html.contains("id=\"reply\""), "{html}");
    assert!(!html.contains("Write a reply"), "{html}");
}

struct FreshThreadRuntime {
    topic: Mutex<Option<(String, Callback<()>)>>,
    pending: AtomicBool,
    loads: AtomicUsize,
}

impl FreshThreadRuntime {
    fn new() -> Self {
        Self {
            topic: Mutex::new(None),
            pending: AtomicBool::new(true),
            loads: AtomicUsize::new(0),
        }
    }
}

fn named_status(id: &str, content: &str, parent: Option<&str>) -> Status {
    let mut post = status();
    post.id = id.to_owned();
    post.content = content.to_owned();
    post.in_reply_to_id = parent.map(ToOwned::to_owned);
    post
}

fn initial_thread_context() -> Context {
    Context {
        ancestors: vec![named_status("9", "<p>old ancestor</p>", None)],
        descendants: vec![named_status("11", "<p>old reply</p>", Some("10"))],
    }
}

fn fresh_reply() -> Status {
    let mut reply = named_status("11", "<p>fresh reply</p>", Some("10"));
    reply.emojis = vec![CustomEmoji {
        shortcode: "wave".to_owned(),
        url: "https://cdn.test/wave.png".to_owned(),
        static_url: None,
    }];
    reply.mentions = vec![Mention {
        id: "2".to_owned(),
        username: "ada".to_owned(),
        acct: "ada@example.org".to_owned(),
        url: "https://example.org/@ada".to_owned(),
    }];
    reply.media_attachments = vec![MediaAttachment {
        id: "m1".to_owned(),
        kind: MediaKind::Image,
        url: Some("https://cdn.test/pic.png".to_owned()),
        preview_url: None,
        remote_url: None,
        description: None,
        blurhash: None,
        meta_width: None,
        meta_height: None,
        sensitive: false,
        processing_state: None,
        processing_progress: None,
    }];
    reply
}

fn fresh_thread_context() -> Context {
    Context {
        ancestors: vec![named_status("9", "<p>fresh ancestor</p>", None)],
        descendants: vec![
            fresh_reply(),
            named_status("12", "<p>new reply</p>", Some("10")),
        ],
    }
}

impl Runtime for FreshThreadRuntime {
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

    fn session(&self) -> Option<SessionView> {
        Some(SessionView {
            host: "example.org".to_owned(),
            account_id: "1".to_owned(),
            acct: "ada@example.org".to_owned(),
        })
    }

    fn status(&self, id: &str) -> Option<Status> {
        (id == "10").then(|| named_status("10", "<p>old focal</p>", None))
    }

    fn context(&self, id: &str) -> Option<Context> {
        (id == "10").then(initial_thread_context)
    }

    fn thread_meta(&self, _target: &crate::route::ThreadTarget) -> PageMeta {
        PageMeta {
            next: None,
            backfill_pending: self.pending.load(Ordering::SeqCst),
        }
    }

    fn watch_topic(&self, topic: &str, on_event: Callback<()>) -> Option<Callback<()>> {
        *self.topic.lock().expect("topic slot") = Some((topic.to_owned(), on_event));
        // Deliver one topic event, as the client-sync socket does when a crawl finishes.
        on_event.run(());
        Some(Callback::new(|()| ()))
    }

    fn load_thread(
        &self,
        _id: String,
        status_done: Callback<Result<Status, String>>,
        context_done: Callback<Result<Context, String>>,
    ) {
        self.loads.fetch_add(1, Ordering::SeqCst);
        self.pending.store(false, Ordering::SeqCst);
        status_done.run(Ok(named_status("10", "<p>fresh focal</p>", None)));
        context_done.run(Ok(fresh_thread_context()));
    }
}

#[test]
fn a_thread_topic_event_reloads_focal_ancestors_and_merges_existing_replies() {
    let runtime = Arc::new(FreshThreadRuntime::new());
    let card: CardRenderer = Arc::new(|post: Status, _| {
        let emojis = post.emojis.len().to_string();
        let media = post.media_attachments.len().to_string();
        let mentions = post.mentions.len().to_string();
        view! {
            <p
                data-id=post.id
                data-emojis=emojis
                data-media=media
                data-mentions=mentions
            >
                {post.content}
            </p>
        }
        .into_any()
    });
    let html = Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::clone(&runtime) as Arc<dyn Runtime>,
            host: String::new(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    });

    let topic = runtime
        .topic
        .lock()
        .expect("topic slot")
        .as_ref()
        .map(|(topic, _)| topic.clone());
    assert_eq!(topic.as_deref(), Some("thread:10"));
    assert_eq!(runtime.loads.load(Ordering::SeqCst), 1);
    assert!(html.contains("fresh focal"), "{html}");
    assert!(!html.contains("old focal"), "{html}");
    assert!(html.contains("fresh ancestor"), "{html}");
    assert!(!html.contains("old ancestor"), "{html}");
    assert!(html.contains("fresh reply"), "{html}");
    assert!(!html.contains("old reply"), "{html}");
    assert!(html.contains("new reply"), "{html}");
    assert_eq!(
        html.matches("data-id=\"11\"").count(),
        1,
        "a refreshed reply replaces its existing row instead of duplicating it: {html}"
    );
    assert!(html.contains("data-emojis=\"1\""), "{html}");
    assert!(html.contains("data-media=\"1\""), "{html}");
    assert!(html.contains("data-mentions=\"1\""), "{html}");
}

#[test]
fn an_opened_thread_asks_its_card_renderer_for_the_full_gallery() {
    let card: CardRenderer = Arc::new(|_status: Status, gallery| {
        view! { <p data-gallery=format!("{gallery:?}")>"card"</p> }.into_any()
    });
    let html = Owner::new().with(|| {
        ThreadScreen(ThreadScreenProps {
            runtime: Arc::new(ThreadRuntime {
                session: Some(SessionView {
                    host: "example.org".to_owned(),
                    account_id: "1".to_owned(),
                    acct: "ada@example.org".to_owned(),
                }),
            }),
            host: String::new(),
            id: "10".to_owned(),
            card,
        })
        .to_html()
    });
    assert!(
        html.contains("data-gallery=\"Full\""),
        "an opened thread page paints its status cards with the full gallery: {html}"
    );
}
