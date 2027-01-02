//! The shared card's SSR sensitive-media contract, used by feed, profile and public paints.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal, provide_context};
use nodus_client_core::model::{Account, MediaAttachment, MediaKind, Status, Visibility};

use super::{StatusCard, StatusCardProps};

fn account() -> Account {
    Account {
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
    }
}

fn attachment(id: &str, sensitive: bool) -> MediaAttachment {
    MediaAttachment {
        id: id.to_owned(),
        kind: MediaKind::Image,
        url: Some(format!("https://files.test/{id}.png")),
        preview_url: Some(format!("https://files.test/{id}-preview.png")),
        remote_url: None,
        description: Some(format!("attachment {id}")),
        blurhash: None,
        meta_width: Some(640),
        meta_height: Some(480),
        sensitive,
        processing_state: None,
        processing_progress: None,
    }
}

fn status_with(content: &str, media: Vec<MediaAttachment>) -> Status {
    Status {
        id: "10".to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: content.to_owned(),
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
        media_attachments: media,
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

fn status(media: Vec<MediaAttachment>) -> Status {
    status_with("<p>hello</p>", media)
}

fn painted_with(status: Status, revealed_init: bool, on_open: Option<Callback<String>>) -> String {
    painted_with_focal(status, revealed_init, on_open, false)
}

fn painted_with_focal(
    status: Status,
    revealed_init: bool,
    on_open: Option<Callback<String>>,
    is_thread_focal: bool,
) -> String {
    Owner::new().with(|| {
        StatusCard(StatusCardProps {
            status,
            age: "1h".to_owned(),
            boosted_age: None,
            author_path: "/@alice@example.org".to_owned(),
            thread_path: "/@alice@example.org/10".to_owned(),
            on_navigate: None,
            on_open,
            on_boost: None,
            on_favourite: None,
            on_bookmark: None,
            on_reply: None,
            before_verbs: None,
            after_verbs: None,
            on_open_media: None,
            on_vote: None,
            interactive: false,
            revealed_init,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
            gallery: crate::media_grid::GalleryMode::Compact,
            is_thread_focal,
        })
        .to_html()
    })
}

#[test]
fn the_shared_card_gates_sensitive_media_and_caps_the_fourth_tile() {
    let media = vec![
        attachment("m1", true),
        attachment("m2", false),
        attachment("m3", false),
        attachment("m4", false),
        attachment("m5", false),
    ];

    let mixed_hidden = painted(status(media.clone()), false);
    assert!(mixed_hidden.contains("Sensitive content"), "{mixed_hidden}");
    assert!(mixed_hidden.contains("Show attachment"), "{mixed_hidden}");
    assert_eq!(
        mixed_hidden.matches("filter: blur(18px)").count(),
        1,
        "{mixed_hidden}"
    );
    assert_eq!(
        mixed_hidden
            .matches("<li class=\"relative self-start")
            .count(),
        4,
        "{mixed_hidden}"
    );
    assert!(mixed_hidden.contains("+1"), "{mixed_hidden}");

    let mut flagged = status(media.clone());
    flagged.sensitive = true;
    let hidden = painted(flagged.clone(), false);
    assert!(hidden.contains("Sensitive content"), "{hidden}");
    assert!(hidden.contains("Show 5 attachments"), "{hidden}");
    assert_eq!(hidden.matches("filter: blur(18px)").count(), 4, "{hidden}");
    assert_eq!(
        hidden.matches("<li class=\"relative self-start").count(),
        4,
        "{hidden}"
    );
    assert!(hidden.contains("+1"), "{hidden}");

    let shown = painted(flagged, true);
    assert!(!shown.contains("Sensitive content"), "{shown}");
    assert!(!shown.contains("filter: blur(18px)"), "{shown}");
    assert!(shown.contains("+1"), "{shown}");
}

fn painted(status: Status, revealed_init: bool) -> String {
    painted_with(status, revealed_init, None)
}

#[test]
fn a_static_card_draws_no_press_target() {
    let html = painted(status_with("<p>plain</p>", Vec::new()), false);

    assert!(!html.contains("cursor-pointer"), "{html}");
    assert!(!html.contains("role=\"link\""), "{html}");
    assert!(!html.contains("tabindex=\"0\""), "{html}");
}

#[test]
fn a_card_body_is_selectable_with_no_overlay_link() {
    let html = painted_with(
        status_with("<p>plain</p>", Vec::new()),
        false,
        Some(Callback::new(|_| ())),
    );

    assert!(html.contains(r#"data-status-body="""#), "{html}");
    assert!(html.contains("select-text cursor-pointer"), "{html}");
    assert!(
        !html.contains("cursor-text"),
        "the body does not force an I-beam over empty line space or links: {html}"
    );
    assert!(!html.contains(r#"aria-label="Open post""#), "{html}");
    assert!(!html.contains("absolute inset-0"), "{html}");
    assert!(!html.contains("Open post"), "{html}");
}

#[test]
fn a_reply_card_shows_a_subtle_indicator_except_on_its_thread_focal_post() {
    let mut reply = status_with("<p>answering</p>", Vec::new());
    reply.in_reply_to_id = Some("9".to_owned());

    let html = painted_with_focal(reply.clone(), false, None, false);
    assert!(html.contains("data-reply-indicator"), "{html}");
    assert!(html.contains("Replying to a post"), "{html}");
    assert!(
        html.contains(r#"href="/@alice@example.org/10""#),
        "the indicator links to the post's thread context: {html}"
    );

    let focal = painted_with_focal(reply, false, None, true);
    assert!(!focal.contains("data-reply-indicator"), "{focal}");
    assert!(!focal.contains("Replying to a post"), "{focal}");
}

#[test]
fn a_non_reply_card_draws_no_reply_indicator() {
    let html = painted(status_with("<p>root</p>", Vec::new()), false);
    assert!(!html.contains("data-reply-indicator"), "{html}");
    assert!(!html.contains("Replying to a post"), "{html}");
}

#[test]
fn the_reply_action_links_to_the_thread_composer_fragment() {
    let html = painted(status_with("<p>plain</p>", Vec::new()), false);

    assert!(
        html.contains("href=\"/@alice@example.org/10#reply\""),
        "{html}"
    );
    assert!(html.contains("aria-label=\"Reply to this post\""), "{html}");
}

#[test]
fn the_body_and_quote_content_carry_the_link_styling_class() {
    let mut post = status_with(
        "<p><a href=\"https://example.org/post\">external</a> \
         <a href=\"/@bob\">@bob</a> <a href=\"/tags/rust\">#rust</a></p>",
        Vec::new(),
    );
    let mut quote = status_with(
        "<p><a href=\"https://example.org/quote\">quoted</a></p>",
        Vec::new(),
    );
    quote.id = "2".to_owned();
    post.quote = Some(Box::new(quote));

    let html = painted(post, false);

    assert_eq!(html.matches("nodus-status-body").count(), 2, "{html}");
    assert!(html.contains("href=\"https://example.org/post\""), "{html}");
    assert!(html.contains("href=\"/@bob\""), "{html}");
    assert!(html.contains("href=\"/tags/rust\""), "{html}");
    assert!(
        html.contains("href=\"https://example.org/quote\""),
        "{html}"
    );
}

#[test]
fn an_opened_card_shows_every_attachment_without_the_plus_count() {
    let media = (0..6)
        .map(|index| attachment(&format!("m{index}"), false))
        .collect();
    let html = Owner::new().with(|| {
        StatusCard(StatusCardProps {
            status: status(media),
            age: "1h".to_owned(),
            boosted_age: None,
            author_path: "/@alice@example.org".to_owned(),
            thread_path: "/@alice@example.org/10".to_owned(),
            on_navigate: None,
            on_open: None,
            on_boost: None,
            on_favourite: None,
            on_bookmark: None,
            on_reply: None,
            before_verbs: None,
            after_verbs: None,
            on_open_media: None,
            on_vote: None,
            interactive: false,
            revealed_init: false,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
            gallery: crate::media_grid::GalleryMode::Full,
            is_thread_focal: false,
        })
        .to_html()
    });
    assert_eq!(
        html.matches("<li class=\"relative self-start").count(),
        6,
        "{html}"
    );
    assert!(!html.contains("+2"), "{html}");
}

#[test]
fn a_boost_byline_links_the_boosters_handle_with_one_leading_at() {
    for (acct, handle, path) in [
        ("ada", "@ada", "/@ada"),
        (
            "bob@remote.example",
            "@bob@remote.example",
            "/@bob@remote.example",
        ),
        (
            "@carol@remote.example",
            "@carol@remote.example",
            "/@carol@remote.example",
        ),
    ] {
        let mut inner = status_with("<p>boosted</p>", Vec::new());
        inner.account.acct = "bob@remote.example".to_owned();
        let mut wrapper = status_with("<p></p>", Vec::new());
        wrapper.account.acct = acct.to_owned();
        wrapper.reblog = Some(Box::new(inner));
        let html = painted(wrapper, false);
        assert!(
            html.contains(&format!(r#"href="{path}""#)),
            "{acct}: boost handle links to the booster profile: {html}"
        );
        assert!(
            html.contains(&format!(">{handle}</a>")),
            "{acct}: boost handle prints once: {html}"
        );
        assert!(html.contains("boosted"), "{acct}: {html}");
        assert!(!html.contains("@@"), "{acct}: {html}");
    }
}

#[test]
fn a_boost_line_shows_the_boost_age_while_the_header_keeps_the_original_age() {
    let mut inner = status_with("<p>boosted</p>", Vec::new());
    inner.account.acct = "bob@remote.example".to_owned();
    inner.created_at = "2026-01-01T00:00:00Z".to_owned();
    let mut wrapper = status_with("<p></p>", Vec::new());
    wrapper.account.acct = "ada".to_owned();
    wrapper.created_at = "2026-01-01T00:05:00Z".to_owned();
    wrapper.reblog = Some(Box::new(inner));

    let html = Owner::new().with(|| {
        StatusCard(StatusCardProps {
            status: wrapper,
            age: "3h".to_owned(),
            boosted_age: Some("5m".to_owned()),
            author_path: "/@bob@remote.example".to_owned(),
            thread_path: "/@bob@remote.example/10".to_owned(),
            on_navigate: None,
            on_open: None,
            on_boost: None,
            on_favourite: None,
            on_bookmark: None,
            on_reply: None,
            before_verbs: None,
            after_verbs: None,
            on_open_media: None,
            on_vote: None,
            interactive: false,
            revealed_init: false,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
            gallery: crate::media_grid::GalleryMode::Compact,
            is_thread_focal: false,
        })
        .to_html()
    });

    assert!(html.contains(r#"href="/@ada""#), "{html}");
    assert!(html.contains(">@ada</a>"), "{html}");
    assert!(html.contains(" boosted 5m"), "{html}");
    assert!(
        html.contains(">3h</a>"),
        "the header keeps the boosted post's own age: {html}"
    );
    assert!(html.contains("@bob@remote.example"), "{html}");
    assert!(!html.contains("boosted 3h"), "{html}");
}

#[test]
fn a_boost_group_renders_expandable_boosters_and_latest_boost_age() {
    let mut inner = status_with("<p>boosted</p>", Vec::new());
    inner.id = "orig".to_owned();
    inner.account.acct = "author@remote.example".to_owned();
    let mut older = status_with("<p></p>", Vec::new());
    older.id = "boost-older".to_owned();
    older.created_at = "2026-01-01T00:05:00Z".to_owned();
    older.account.id = "alice-id".to_owned();
    older.account.acct = "alice@remote.example".to_owned();
    older.reblog = Some(Box::new(inner.clone()));
    let mut newer = status_with("<p></p>", Vec::new());
    newer.id = "boost-newer".to_owned();
    newer.created_at = "2026-01-01T00:10:00Z".to_owned();
    newer.account.id = "bob-id".to_owned();
    newer.account.acct = "bob@remote.example".to_owned();
    newer.reblog = Some(Box::new(inner));
    let buffered = crate::boost_group::dedupe_boosted_statuses(&[newer, older]);
    let wrapper = buffered.items[0].clone();
    let groups = buffered.groups;
    let html = Owner::new().with(|| {
        provide_context(Signal::stored(groups));
        StatusCard(StatusCardProps::read_only(
            wrapper,
            "1h".to_owned(),
            Some("10m".to_owned()),
            crate::media_grid::GalleryMode::Full,
        ))
        .to_html()
    });
    assert!(html.contains("data-boost-group"), "{html}");
    assert!(html.contains("Boosted by 2 people"), "{html}");
    assert!(html.contains("10m"), "{html}");
    assert!(html.contains("@bob@remote.example"), "{html}");
    assert!(html.contains("@alice@remote.example"), "{html}");
}
