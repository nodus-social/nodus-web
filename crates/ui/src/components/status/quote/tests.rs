use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{
    Account, CustomEmoji, MediaAttachment, MediaKind, Status, Visibility,
};

use super::{QuoteCard, QuoteCardProps};

fn quoted_media(id: &str, sensitive: bool) -> MediaAttachment {
    MediaAttachment {
        id: id.to_owned(),
        kind: MediaKind::Image,
        url: Some(format!("https://remote.example/media/{id}.png")),
        preview_url: Some(format!("https://remote.example/media/{id}-preview.png")),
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

fn account(acct: &str, display_name: &str, emojis: Vec<CustomEmoji>) -> Account {
    Account {
        id: "2".to_owned(),
        acct: acct.to_owned(),
        display_name: display_name.to_owned(),
        note: String::new(),
        avatar: "https://remote.example/avatar.png".to_owned(),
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
        emojis,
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
        account: account("bob@remote.example", ":blob: Bob", Vec::new()),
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
        url: Some("https://remote.example/@bob/119".to_owned()),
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

fn painted(quote: Status) -> String {
    painted_with_reveal(quote, false)
}

fn painted_with_reveal(quote: Status, revealed_init: bool) -> String {
    Owner::new().with(|| {
        QuoteCard(QuoteCardProps {
            quote,
            on_open_media: None,
            interactive: false,
            revealed_init,
            on_open: None,
        })
        .to_html()
    })
}

#[test]
fn a_quote_draws_the_author_content_and_a_link_to_the_quoted_post() {
    let blob = CustomEmoji {
        shortcode: "blob".to_owned(),
        url: "https://cdn.test/blob.png".to_owned(),
        static_url: None,
    };
    let mut quoted = status("119", "<p>quoted :blob:</p>", vec![blob]);
    quoted.account.emojis = vec![CustomEmoji {
        shortcode: "bob".to_owned(),
        url: "https://cdn.test/bob.png".to_owned(),
        static_url: None,
    }];
    quoted.account.display_name = ":bob: Bob".to_owned();
    let html = painted(quoted);

    assert!(html.contains("data-quote"), "{html}");
    assert!(html.contains("href=\"/@bob@remote.example/119\""), "{html}");
    assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
    assert!(html.contains("src=\"https://cdn.test/bob.png\""), "{html}");
    assert!(html.contains("Bob"), "{html}");
    assert!(html.contains("@bob@remote.example"), "{html}");
}

#[test]
fn a_quote_sanitizes_its_content_and_never_renders_a_nested_quote() {
    let mut nested = status("118", "<p>deeply nested secret</p>", Vec::new());
    nested.id = "118".to_owned();
    let mut quoted = status(
        "119",
        "<p>quoted</p><img src=x onerror=\"alert(1)\"><script>steal()</script>",
        Vec::new(),
    );
    quoted.quote = Some(Box::new(nested));

    let html = painted(quoted);

    assert!(!html.contains("onerror"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("deeply nested secret"), "{html}");
    assert_eq!(
        html.matches("<aside data-quote").count(),
        1,
        "only one quote level is drawn: {html}"
    );
}

#[test]
fn a_quote_draws_its_media_attachment() {
    let mut quoted = status("119", "<p>with a picture</p>", Vec::new());
    quoted.media_attachments = vec![MediaAttachment {
        id: "m1".to_owned(),
        kind: MediaKind::Image,
        url: Some("https://remote.example/media/1.png".to_owned()),
        preview_url: Some("https://remote.example/media/1-preview.png".to_owned()),
        remote_url: None,
        description: Some("a picture".to_owned()),
        blurhash: None,
        meta_width: Some(640),
        meta_height: Some(480),
        sensitive: false,
        processing_state: None,
        processing_progress: None,
    }];

    let html = painted(quoted);

    assert!(
        html.contains("src=\"https://remote.example/media/1-preview.png\""),
        "{html}"
    );
    assert!(html.contains("alt=\"a picture\""), "{html}");
}

#[test]
fn a_sensitive_quote_gates_its_media_until_revealed() {
    let mut quoted = status("119", "<p>with a picture</p>", Vec::new());
    quoted.media_attachments = vec![quoted_media("m1", true)];

    let hidden = painted_with_reveal(quoted.clone(), false);
    assert!(hidden.contains("Sensitive content"), "{hidden}");
    assert!(hidden.contains("Show 1 attachment"), "{hidden}");
    assert!(hidden.contains("filter: blur(18px)"), "{hidden}");

    let shown = painted_with_reveal(quoted, true);
    assert!(!shown.contains("Sensitive content"), "{shown}");
    assert!(!shown.contains("filter: blur(18px)"), "{shown}");
}

#[test]
fn a_quote_draws_its_own_preview_card_and_reactions_but_not_a_nested_card() {
    let mut nested = status("118", "<p>nested</p>", Vec::new());
    nested.card = Some(nodus_client_core::model::PreviewCard {
        title: "Nested hidden card".to_owned(),
        kind: nodus_client_core::model::PreviewCardKind::Link,
        ..nodus_client_core::model::PreviewCard::default()
    });
    let mut quoted = status("119", "<p>quoted</p>", Vec::new());
    quoted.quote = Some(Box::new(nested));
    quoted.card = Some(nodus_client_core::model::PreviewCard {
        url: "https://example.test/article".to_owned(),
        title: "Quoted link".to_owned(),
        kind: nodus_client_core::model::PreviewCardKind::Link,
        ..nodus_client_core::model::PreviewCard::default()
    });
    quoted.reactions = vec![nodus_client_core::model::ReactionCount {
        reaction: "👍".to_owned(),
        count: 2,
    }];

    let html = painted(quoted);

    assert_eq!(html.matches("data-preview-card").count(), 1, "{html}");
    assert!(html.contains("Quoted link"), "{html}");
    assert!(!html.contains("Nested hidden card"), "{html}");
    assert!(html.contains("aria-label=\"👍 reaction, 2\""), "{html}");
    assert!(html.contains("data-reactions=\"forwarded\""), "{html}");
}

#[test]
fn a_quote_author_line_shows_badge_roles_escaped() {
    use nodus_client_core::model::AccountRole;

    let mut quoted = status("119", "<p>quoted</p>", Vec::new());
    quoted.account.roles = vec![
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
    ];
    let html = painted(quoted);
    assert!(html.contains("18+"), "{html}");
    assert!(html.contains("title=\"Adults only\""), "{html}");
    assert!(!html.contains("<b>Host</b>"), "{html}");
    assert!(html.contains("&lt;b&gt;Host&lt;/b&gt;"), "{html}");

    let author_start = html.find("data-quote-author").expect("the author anchor");
    let author_end = author_start
        + html[author_start..]
            .find("</a>")
            .expect("the author anchor closes");
    let author = &html[author_start..author_end];
    assert!(!author.contains("data-role-chip"), "{html}");
    assert!(!author.contains("18+"), "{html}");
    assert!(html[author_end..].contains("data-role-chip"), "{html}");
}
