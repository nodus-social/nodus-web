use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};
use nodus_client_core::model::{
    Account, CustomEmoji, MediaAttachment, MediaKind, Status, Visibility,
};

use super::public::{PublicThreadPage, PublicThreadPageProps};
use super::{ThreadPage, ThreadPageProps};

fn account(acct: &str, display_name: &str) -> Account {
    Account {
        id: "9".to_owned(),
        acct: acct.to_owned(),
        display_name: display_name.to_owned(),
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

fn status(id: &str, content: &str, emojis: Vec<CustomEmoji>) -> Status {
    Status {
        id: id.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: content.to_owned(),
        visibility: Visibility::Public,
        account: account("ada@local.example", "Ada"),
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
        emojis,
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

fn render_thread(focused: Status) -> String {
    Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Signal::derive(Vec::new),
            focused: Signal::derive(move || focused.clone()),
            replies: Signal::derive(Vec::new),
            card: None,
            age_of: None,
            reply_slot: None,
            after: None,
        })
        .to_html()
    })
}

#[test]
fn thread_replies_render_in_order_inside_the_keyed_list() {
    let focused = status("1", "<p>root</p>", Vec::new());
    let replies = vec![
        status("3", "<p>second reply</p>", Vec::new()),
        status("2", "<p>first reply</p>", Vec::new()),
    ];
    let html = Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Signal::derive(Vec::new),
            focused: Signal::derive(move || focused.clone()),
            replies: Signal::derive(move || replies.clone()),
            card: None,
            age_of: None,
            reply_slot: None,
            after: None,
        })
        .to_html()
    });

    assert!(html.contains("data-thread-replies"), "{html}");
    assert!(html.contains("2 replies"), "{html}");
    let first = html.find(r#"data-status-id="3""#).expect("first reply");
    let second = html.find(r#"data-status-id="2""#).expect("second reply");
    assert!(first < second, "{html}");
}

#[test]
fn thread_page_marks_the_focal_post_and_nests_replies_under_a_connector() {
    let focused = status("1", "<p>root</p>", Vec::new());
    let mut reply = status("2", "<p>reply</p>", Vec::new());
    reply.in_reply_to_id = Some("1".to_owned());
    let replies = vec![reply];
    let html = Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Signal::derive(Vec::new),
            focused: Signal::derive(move || focused.clone()),
            replies: Signal::derive(move || replies.clone()),
            card: None,
            age_of: None,
            reply_slot: None,
            after: None,
        })
        .to_html()
    });

    assert!(html.contains("data-thread-focal-frame"), "{html}");
    assert!(html.contains("data-thread-focal"), "{html}");
    assert!(html.contains("data-thread-reply-branch"), "{html}");
    assert!(
        html.contains("border-l-2 border-base-300"),
        "replies are nested under a left connector line: {html}"
    );
    assert!(html.contains("aria-label=\"Replies\""), "{html}");
    assert_eq!(
        html.matches("data-reply-indicator").count(),
        1,
        "the nested reply carries the reply indicator: {html}"
    );
    assert!(
        html.contains("Replying to a post"),
        "the reply indicator names the relationship: {html}"
    );
}

#[test]
fn thread_focal_post_with_a_parent_does_not_show_a_reply_indicator() {
    let mut focused = status("1", "<p>root</p>", Vec::new());
    focused.in_reply_to_id = Some("0".to_owned());
    let html = render_thread(focused);
    assert!(!html.contains("data-reply-indicator"), "{html}");
    assert!(!html.contains("Replying to a post"), "{html}");
}

#[test]
fn public_thread_page_marks_the_focal_post_and_nests_replies() {
    let focused = status("120", "<p>public post</p>", Vec::new());
    let mut reply = status("121", "<p>public reply</p>", Vec::new());
    reply.in_reply_to_id = Some("120".to_owned());
    let html = Owner::new().with(|| {
        PublicThreadPage(PublicThreadPageProps {
            host: "example.org".to_owned(),
            status: Signal::derive(move || Some(focused.clone())),
            ancestors: Signal::derive(Vec::new),
            replies: Signal::derive(move || vec![reply.clone()]),
            loading: Signal::derive(|| false),
            error: Signal::derive(|| None),
            age_of: Callback::new(|created: String| created),
        })
        .to_html()
    });

    assert!(html.contains("data-public-thread-focal"), "{html}");
    assert!(html.contains("data-public-thread-replies"), "{html}");
    assert!(
        html.contains("border-l-2 border-base-300"),
        "public replies are nested under a left connector line: {html}"
    );
    assert_eq!(
        html.matches("data-reply-indicator").count(),
        1,
        "only the nested reply shows the reply indicator: {html}"
    );
}

fn public_attachment(id: &str, sensitive: bool) -> MediaAttachment {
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

#[test]
fn an_opened_public_thread_shows_its_whole_media_gallery_under_the_sensitive_gate() {
    let mut focused = status("120", "<p>public media</p>", Vec::new());
    focused.sensitive = true;
    focused.media_attachments = (0..5)
        .map(|index| public_attachment(&format!("m{index}"), index == 0))
        .collect();

    let html = Owner::new().with(|| {
        PublicThreadPage(PublicThreadPageProps {
            host: "example.org".to_owned(),
            status: Signal::derive(move || Some(focused.clone())),
            ancestors: Signal::derive(Vec::new),
            replies: Signal::derive(Vec::new),
            loading: Signal::derive(|| false),
            error: Signal::derive(|| None),
            age_of: Callback::new(|created: String| created),
        })
        .to_html()
    });

    assert!(html.contains("Sensitive content"), "{html}");
    assert!(html.contains("Show 5 attachments"), "{html}");
    assert!(html.contains("filter: blur(18px)"), "{html}");
    assert_eq!(
        html.matches("<li class=\"relative self-start").count(),
        5,
        "an opened thread page shows every attachment with no +N cap: {html}"
    );
    assert!(!html.contains("+1"), "{html}");
    assert!(!html.contains("more attachments"), "{html}");
}

#[test]
fn a_thread_post_without_a_quote_draws_no_quote_card() {
    let html = render_thread(status("1", "<p>plain</p>", Vec::new()));
    assert!(!html.contains("data-quote"), "{html}");
}

#[test]
fn a_read_only_thread_card_offers_no_press_target() {
    let html = render_thread(status(
        "1",
        "<p><a href=\"https://example.com/post\">link</a></p>",
        Vec::new(),
    ));

    assert!(!html.contains("cursor-pointer"), "{html}");
    assert!(!html.contains("role=\"link\""), "{html}");
    assert!(!html.contains("tabindex=\"0\""), "{html}");
    assert!(html.contains("nodus-status-body"), "{html}");
}

#[test]
fn a_thread_post_with_a_quote_draws_the_quoted_post_once() {
    let mut nested = status("118", "<p>deeply nested secret</p>", Vec::new());
    nested.id = "118".to_owned();
    let wave = CustomEmoji {
        shortcode: "wave".to_owned(),
        url: "https://cdn.test/wave.png".to_owned(),
        static_url: None,
    };
    let mut quoted = status("119", "<p>quoted :wave:</p>", vec![wave]);
    quoted.account = account("bob@remote.example", "Bob");
    quoted.url = Some("https://remote.example/@bob/119".to_owned());
    quoted.quote = Some(Box::new(nested));
    let mut focused = status("120", "<p>quoting</p>", Vec::new());
    focused.quote = Some(Box::new(quoted));

    let html = render_thread(focused);

    assert_eq!(
        html.matches("<aside data-quote").count(),
        1,
        "a quote is drawn one level deep: {html}"
    );
    assert!(html.contains("href=\"/@bob@remote.example/119\""), "{html}");
    assert!(html.contains("quoted"), "{html}");
    assert!(html.contains("src=\"https://cdn.test/wave.png\""), "{html}");
    assert!(html.contains("nodus-status-body"), "{html}");
    assert!(!html.contains("deeply nested secret"), "{html}");
}

#[test]
fn a_thread_row_draws_the_preview_card_and_forwarded_reactions() {
    let mut focused = status("120", "<p>public post</p>", Vec::new());
    focused.card = Some(nodus_client_core::model::PreviewCard {
        url: "https://example.test/article".to_owned(),
        title: "A page".to_owned(),
        kind: nodus_client_core::model::PreviewCardKind::Link,
        ..nodus_client_core::model::PreviewCard::default()
    });
    focused.reactions = vec![nodus_client_core::model::ReactionCount {
        reaction: "👍".to_owned(),
        count: 2,
    }];

    let html = render_thread(focused.clone());
    assert!(html.contains("data-preview-card"), "{html}");
    assert!(html.contains("A page"), "{html}");
    assert!(html.contains("aria-label=\"👍 reaction, 2\""), "{html}");

    let public_html = Owner::new().with(|| {
        PublicThreadPage(PublicThreadPageProps {
            host: "example.org".to_owned(),
            status: Signal::derive(move || Some(focused.clone())),
            ancestors: Signal::derive(Vec::new),
            replies: Signal::derive(Vec::new),
            loading: Signal::derive(|| false),
            error: Signal::derive(|| None),
            age_of: Callback::new(|created: String| created),
        })
        .to_html()
    });
    assert!(public_html.contains("data-preview-card"), "{public_html}");
    assert!(public_html.contains("A page"), "{public_html}");
    assert!(
        public_html.contains("aria-label=\"👍 reaction, 2\""),
        "{public_html}"
    );
}

#[test]
fn a_public_thread_handle_prints_exactly_one_leading_at() {
    for (acct, expected) in [
        ("ada", "@ada"),
        ("bob@remote.example", "@bob@remote.example"),
        ("@carol@remote.example", "@carol@remote.example"),
    ] {
        let mut focused = status("120", "<p>public post</p>", Vec::new());
        focused.account = account(acct, "Name");
        let html = Owner::new().with(|| {
            PublicThreadPage(PublicThreadPageProps {
                host: "example.org".to_owned(),
                status: Signal::derive(move || Some(focused.clone())),
                ancestors: Signal::derive(Vec::new),
                replies: Signal::derive(Vec::new),
                loading: Signal::derive(|| false),
                error: Signal::derive(|| None),
                age_of: Callback::new(|_| "1h".to_owned()),
            })
            .to_html()
        });
        assert!(
            html.contains(&format!(">{expected}</a>")),
            "handle {expected} missing for {acct}: {html}"
        );
        assert!(html.contains(">1h</a>"), "age missing for {acct}: {html}");
        assert!(!html.contains("@@"), "handle doubled for {acct}: {html}");
    }
}

fn boost_age_label(created: &str) -> String {
    match created {
        "2026-01-01T00:00:00Z" => "3h".to_owned(),
        "2026-01-02T00:00:00Z" => "5m".to_owned(),
        other => format!("unexpected:{other}"),
    }
}

fn boosted_status() -> Status {
    let mut inner = status("200", "<p>original post</p>", Vec::new());
    inner.account = account("bob@remote.example", "Bob");
    let mut wrapper = status("201", "<p></p>", Vec::new());
    wrapper.created_at = "2026-01-02T00:00:00Z".to_owned();
    wrapper.account = account("ada@local.example", "Ada");
    wrapper.reblog = Some(Box::new(inner));
    wrapper
}

#[test]
fn a_read_only_thread_boost_shows_its_boost_age_and_keeps_the_original_age() {
    let boosted = boosted_status();
    let html = Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Signal::derive(Vec::new),
            focused: Signal::derive(move || boosted.clone()),
            replies: Signal::derive(Vec::new),
            card: None,
            age_of: Some(Callback::new(|created: String| boost_age_label(&created))),
            reply_slot: None,
            after: None,
        })
        .to_html()
    });
    assert!(html.contains(">@ada@local.example</a>"), "{html}");
    assert!(html.contains(" boosted 5m"), "{html}");
    assert!(
        html.contains(">3h</a>"),
        "the header shows the boosted post's age: {html}"
    );
    assert!(!html.contains("boosted 3h"), "{html}");

    let boosted = boosted_status();
    let public_html = Owner::new().with(|| {
        PublicThreadPage(PublicThreadPageProps {
            host: "example.org".to_owned(),
            status: Signal::derive(move || Some(boosted.clone())),
            ancestors: Signal::derive(Vec::new),
            replies: Signal::derive(Vec::new),
            loading: Signal::derive(|| false),
            error: Signal::derive(|| None),
            age_of: Callback::new(|created: String| boost_age_label(&created)),
        })
        .to_html()
    });
    assert!(
        public_html.contains(">@ada@local.example</a>"),
        "{public_html}"
    );
    assert!(public_html.contains(" boosted 5m"), "{public_html}");
    assert!(
        public_html.contains(">3h</a>"),
        "the public header shows the boosted post's age: {public_html}"
    );
    assert!(!public_html.contains("boosted 3h"), "{public_html}");
}

#[test]
fn thread_replies_group_into_nested_expandable_branches() {
    let focused = status("1", "<p>root</p>", Vec::new());
    let mut parent = status("2", "<p>parent reply</p>", Vec::new());
    parent.in_reply_to_id = Some("1".to_owned());
    let mut child = status("3", "<p>nested reply</p>", Vec::new());
    child.in_reply_to_id = Some("2".to_owned());
    let mut sibling = status("4", "<p>second branch</p>", Vec::new());
    sibling.in_reply_to_id = Some("1".to_owned());
    let replies = vec![child, parent, sibling];
    let html = Owner::new().with(|| {
        ThreadPage(ThreadPageProps {
            ancestors: Signal::derive(Vec::new),
            focused: Signal::derive(move || focused.clone()),
            replies: Signal::derive(move || replies.clone()),
            card: None,
            age_of: None,
            reply_slot: None,
            after: None,
        })
        .to_html()
    });
    assert!(html.contains("data-thread-branch"), "{html}");
    assert!(html.contains(r#"data-reply-depth="1""#), "{html}");
    assert!(html.contains("1 reply"), "{html}");
    let parent_pos = html.find(r#"data-status-id="2""#).expect("parent reply");
    let child_pos = html.find(r#"data-status-id="3""#).expect("nested reply");
    let sibling_pos = html.find(r#"data-status-id="4""#).expect("sibling reply");
    assert!(
        parent_pos < child_pos,
        "nested reply stays under its parent: {html}"
    );
    assert!(
        child_pos < sibling_pos,
        "branches keep their input order: {html}"
    );
}
