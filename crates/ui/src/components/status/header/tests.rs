use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{Account, AccountRole, CustomEmoji, Status, Visibility};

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

fn render(status: Status) -> String {
    let author_path = crate::links::account_path(&status.account.acct);
    let thread_path =
        crate::links::status_path(&status.account.acct, &status.id, status.url.as_deref());
    Owner::new().with(|| {
        StatusHeader(StatusHeaderProps {
            status,
            age: "1h".to_owned(),
            author_path,
            thread_path,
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

#[test]
fn the_author_line_shows_badge_roles_and_keeps_18_plus_visible_in_a_compact_row() {
    let mut status = status_with("Alice", Vec::new());
    status.account.roles = vec![
        AccountRole {
            name: "Member".to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: String::new(),
            badge: true,
        },
        AccountRole {
            name: "Artist".to_owned(),
            color: Some("#ff0000".to_owned()),
            icon_url: None,
            icon_blurhash: None,
            description: "Draws things".to_owned(),
            badge: true,
        },
        AccountRole {
            name: "18+".to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: "Adults only".to_owned(),
            badge: true,
        },
        AccountRole {
            name: "Writer".to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: String::new(),
            badge: true,
        },
        AccountRole {
            name: "Descriptive".to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: String::new(),
            badge: false,
        },
    ];
    let html = render(status);
    assert!(html.contains("data-role-chips"), "{html}");
    assert!(html.contains("18+"), "{html}");
    assert!(html.contains("title=\"Adults only\""), "{html}");
    assert!(
        html.contains("+1"),
        "the compact line caps and counts the rest: {html}"
    );
    assert!(
        !html.contains("Descriptive"),
        "non-badge roles stay off status lines: {html}"
    );
}

#[test]
fn the_author_handle_prints_exactly_one_leading_at() {
    for (acct, expected) in [
        ("ada", "@ada"),
        ("bob@remote.example", "@bob@remote.example"),
        ("@carol@remote.example", "@carol@remote.example"),
    ] {
        let mut status = status_with("Name", Vec::new());
        status.account.acct = acct.to_owned();
        let html = render(status);
        assert!(
            html.contains(&format!(">{expected}</a>")),
            "handle {expected} missing for {acct}: {html}"
        );
        assert!(!html.contains("@@"), "handle doubled for {acct}: {html}");
    }
}
