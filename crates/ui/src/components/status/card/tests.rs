//! The shared card's SSR sensitive-media contract, used by feed, profile and public paints.

use leptos::prelude::{Owner, RenderHtml as _};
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
    }
}

fn attachment(id: &str, sensitive: bool) -> MediaAttachment {
    MediaAttachment {
        id: id.to_owned(),
        kind: MediaKind::Image,
        url: Some(format!("https://files.test/{id}.png")),
        preview_url: Some(format!("https://files.test/{id}-preview.png")),
        description: Some(format!("attachment {id}")),
        blurhash: None,
        meta_width: Some(640),
        meta_height: Some(480),
        sensitive,
        processing_state: None,
        processing_progress: None,
    }
}

fn status(media: Vec<MediaAttachment>) -> Status {
    Status {
        id: "10".to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: "<p>hello</p>".to_owned(),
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
    }
}

fn painted(status: Status, revealed_init: bool) -> String {
    Owner::new().with(|| {
        StatusCard(StatusCardProps {
            status,
            age: "1h".to_owned(),
            author_path: "/@alice@example.org".to_owned(),
            thread_path: "/status/example.org/10".to_owned(),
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
            revealed_init,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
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

    let hidden = painted(status(media.clone()), false);
    assert!(hidden.contains("Sensitive content"), "{hidden}");
    assert!(hidden.contains("Show 5 attachments"), "{hidden}");
    assert_eq!(hidden.matches("filter: blur(18px)").count(), 4, "{hidden}");
    assert_eq!(
        hidden.matches("<li class=\"relative self-start").count(),
        4,
        "{hidden}"
    );
    assert!(hidden.contains("+1"), "{hidden}");

    let shown = painted(status(media), true);
    assert!(!shown.contains("Sensitive content"), "{shown}");
    assert!(!shown.contains("filter: blur(18px)"), "{shown}");
    assert!(shown.contains("+1"), "{shown}");
}
