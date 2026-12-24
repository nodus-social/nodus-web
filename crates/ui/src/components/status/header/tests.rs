use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{Account, CustomEmoji, Status, Visibility};

use super::{StatusHeader, StatusHeaderProps};

fn status_with(display_name: &str, emojis: Vec<CustomEmoji>) -> Status {
    Status {
        id: "1".to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: String::new(),
        visibility: Visibility::Public,
        account: Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: display_name.to_owned(),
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
            emojis,
            roles: Vec::new(),
        },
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
        media_attachments: Vec::new(),
        mentions: Vec::new(),
        tags: Vec::new(),
        poll: None,
        edited_at: None,
        pinned: None,
        card: None,
        reactions: Vec::new(),
    }
}

fn render(status: Status) -> String {
    Owner::new().with(|| {
        StatusHeader(StatusHeaderProps {
            status,
            age: "1h".to_owned(),
            author_path: "/@alice@example.org".to_owned(),
            thread_path: "/@alice@example.org/1".to_owned(),
            on_navigate: None,
        })
        .to_html()
    })
}

#[test]
fn the_author_name_draws_declared_emojis_and_escapes_the_plain_text() {
    let html = render(status_with(
        ":blob: <b>Alice</b>",
        vec![CustomEmoji {
            shortcode: "blob".to_owned(),
            url: "https://cdn.test/blob.png".to_owned(),
            static_url: None,
        }],
    ));
    assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
    assert!(html.contains("&lt;b&gt;Alice&lt;/b&gt;"), "{html}");
    assert!(!html.contains("<b>"), "{html}");
    assert!(html.contains("href=\"/@alice@example.org\""), "{html}");
}

#[test]
fn the_author_name_stays_plain_text_without_emojis() {
    let html = render(status_with("Alice & Bob", Vec::new()));
    assert!(html.contains("Alice &amp; Bob"), "{html}");
    assert!(!html.contains("class=\"emoji"), "{html}");
}
