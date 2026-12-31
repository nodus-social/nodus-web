use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{
    Account, CustomEmoji, PreviewCard as CardData, PreviewCardKind, PreviewStatus, Visibility,
};

use super::{PreviewCard, PreviewCardProps};

fn account(acct: &str, display_name: &str) -> Account {
    Account {
        id: "1".to_owned(),
        acct: acct.to_owned(),
        display_name: display_name.to_owned(),
        note: String::new(),
        avatar: "https://cdn.test/alice.png".to_owned(),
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

fn render(card: CardData) -> String {
    Owner::new().with(|| PreviewCard(PreviewCardProps { card }).to_html())
}

fn render_with_hosts(card: CardData, hosts: crate::links::LinkHosts) -> String {
    Owner::new().with(|| {
        crate::links::provide_links(hosts);
        PreviewCard(PreviewCardProps { card }).to_html()
    })
}

fn link_card() -> CardData {
    CardData {
        url: "https://example.test/article".to_owned(),
        title: "A page".to_owned(),
        description: "A description of the page".to_owned(),
        card_type: "link".to_owned(),
        provider_name: "Example".to_owned(),
        image: Some("https://files.test/card.png".to_owned()),
        image_description: Some("Card image".to_owned()),
        favicon: Some("https://files.test/favicon.ico".to_owned()),
        kind: PreviewCardKind::Link,
        ..CardData::default()
    }
}

#[test]
fn a_link_card_draws_its_thumbnail_title_description_provider_and_safe_external_link() {
    let html = render(link_card());

    assert!(html.contains("data-preview-card"), "{html}");
    assert!(html.contains("data-card-kind=\"link\""), "{html}");
    assert!(
        html.contains("href=\"https://example.test/article\""),
        "{html}"
    );
    assert!(html.contains("target=\"_blank\""), "{html}");
    assert!(
        html.contains("rel=\"nofollow noopener noreferrer\""),
        "{html}"
    );
    assert!(html.contains("A page"), "{html}");
    assert!(html.contains("A description of the page"), "{html}");
    assert!(html.contains("Example"), "{html}");
    assert!(
        html.contains("src=\"https://files.test/card.png\""),
        "{html}"
    );
    assert!(html.contains("alt=\"Card image\""), "{html}");
    assert!(
        html.contains("src=\"https://files.test/favicon.ico\""),
        "{html}"
    );
}

#[test]
fn an_empty_or_unsafe_card_drops_the_link_and_the_unsafe_media() {
    let empty = render(CardData::default());
    assert!(!empty.contains("data-preview-card"), "{empty}");

    let unsafe_card = CardData {
        url: "javascript:alert(1)".to_owned(),
        title: "Safe title".to_owned(),
        image: Some("data:image/png;base64,AAAA".to_owned()),
        favicon: Some("javascript:alert(2)".to_owned()),
        kind: PreviewCardKind::Link,
        ..CardData::default()
    };
    let html = render(unsafe_card);
    assert!(html.contains("Safe title"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(!html.contains("data:image"), "{html}");
    assert!(!html.contains("<a "), "{html}");
}

#[test]
fn an_account_card_links_through_the_host_aware_account_path() {
    let card = CardData {
        kind: PreviewCardKind::Account,
        description: "Writes tests.".to_owned(),
        account: Some(account("alice", "Alice")),
        ..CardData::default()
    };
    let html = render_with_hosts(
        card,
        crate::links::LinkHosts::new(Some("nodus.test"), Some("pages.example")),
    );

    assert!(html.contains("data-card-kind=\"account\""), "{html}");
    assert!(html.contains("href=\"/@alice@pages.example\""), "{html}");
    assert!(html.contains("Alice"), "{html}");
    assert!(html.contains("@alice"), "{html}");
    assert!(html.contains("Writes tests."), "{html}");
    assert!(
        html.contains("src=\"https://cdn.test/alice.png\""),
        "{html}"
    );
    assert!(!html.contains("target=\"_blank\""), "{html}");
}

fn status_preview() -> PreviewStatus {
    let mut alice = account("alice", "Alice");
    alice.emojis = vec![CustomEmoji {
        shortcode: "wave".to_owned(),
        url: "https://cdn.test/wave.png".to_owned(),
        static_url: None,
    }];
    PreviewStatus {
        id: "400".to_owned(),
        uri: "https://social.test/@alice/400".to_owned(),
        url: "https://social.test/@alice/400".to_owned(),
        created_at: "2026-11-10T00:00:00Z".to_owned(),
        content: Some("<p>the target body</p>".to_owned()),
        content_text: Some("the target body :wave:".to_owned()),
        spoiler_text: String::new(),
        sensitive: false,
        visibility: Visibility::Public,
        account: alice,
        media_attachments: Vec::new(),
        emojis: Vec::new(),
    }
}

#[test]
fn a_status_card_draws_the_preview_and_links_to_its_host_aware_thread() {
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(status_preview()),
        ..CardData::default()
    };
    let html = render_with_hosts(
        card,
        crate::links::LinkHosts::new(Some("nodus.test"), Some("pages.example")),
    );

    assert!(html.contains("data-card-kind=\"status\""), "{html}");
    assert!(
        html.contains("href=\"/@alice@pages.example/400\""),
        "{html}"
    );
    assert!(html.contains("Alice"), "{html}");
    assert!(html.contains("the target body"), "{html}");
    assert!(html.contains("src=\"https://cdn.test/wave.png\""), "{html}");
    assert!(html.contains("datetime=\"2026-11-10T00:00:00Z\""), "{html}");
    assert!(html.contains("2026-11-10"), "{html}");
    assert_eq!(html.matches("data-preview-card").count(), 1, "{html}");
}

#[test]
fn remote_account_and_status_cards_draw_one_leading_at_sign() {
    let remote = account("alice@remote.example", "Alice");
    let account_html = render(CardData {
        kind: PreviewCardKind::Account,
        account: Some(remote.clone()),
        ..CardData::default()
    });
    assert!(
        account_html.contains("@alice@remote.example"),
        "{account_html}"
    );
    assert!(
        !account_html.contains(">alice@remote.example<"),
        "{account_html}"
    );

    let mut preview = status_preview();
    preview.account = remote;
    let status_html = render(CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    });
    assert!(
        status_html.contains("@alice@remote.example"),
        "{status_html}"
    );
    assert!(
        !status_html.contains(">alice@remote.example<"),
        "{status_html}"
    );
}

#[test]
fn a_sensitive_status_card_hides_content_and_shows_the_warning() {
    let mut preview = status_preview();
    preview.sensitive = true;
    preview.spoiler_text = "CW warning 914".to_owned();
    preview.content = Some("<p>leaked body</p>".to_owned());
    preview.content_text = Some("leaked body".to_owned());
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    };
    let html = render(card);

    assert!(html.contains("CW warning 914"), "{html}");
    assert!(html.contains("Sensitive content"), "{html}");
    assert!(!html.contains("leaked body"), "{html}");
    assert!(!html.contains("data-card-snippet"), "{html}");
}

#[test]
fn a_sensitive_status_card_expands_custom_emoji_in_the_warning() {
    let mut preview = status_preview();
    preview.sensitive = true;
    preview.spoiler_text = ":wave:".to_owned();
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    };
    let html = render(card);
    assert!(html.contains("src=\"https://cdn.test/wave.png\""), "{html}");
    assert!(!html.contains("Sensitive content: :wave:"), "{html}");
}

#[test]
fn a_status_card_without_plain_text_sanitizes_its_html_snippet() {
    let mut preview = status_preview();
    preview.content_text = None;
    preview.content =
        Some("<p>target :wave:</p><img src=x onerror=alert(1)><script>steal()</script>".to_owned());
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    };
    let html = render(card);

    assert!(html.contains("target"), "{html}");
    assert!(html.contains("src=\"https://cdn.test/wave.png\""), "{html}");
    assert!(!html.contains("onerror"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("steal()"), "{html}");
}

#[test]
fn a_status_card_draws_the_previewed_posts_media_and_hides_it_behind_a_warning() {
    let mut preview = status_preview();
    preview
        .media_attachments
        .push(nodus_client_core::model::PreviewMedia {
            kind: "image".to_owned(),
            url: "https://cdn.test/full.png".to_owned(),
            preview_url: "https://cdn.test/thumb.png".to_owned(),
            description: Some("a drawing".to_owned()),
            blurhash: None,
            sensitive: false,
        });
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview.clone()),
        ..CardData::default()
    };
    let html = render_with_hosts(
        card,
        crate::links::LinkHosts::new(Some("nodus.test"), Some("pages.example")),
    );
    assert!(html.contains("data-card-media"), "{html}");
    assert!(
        html.contains("src=\"https://cdn.test/thumb.png\""),
        "{html}"
    );
    assert!(html.contains("alt=\"a drawing\""), "{html}");

    preview.sensitive = true;
    preview.content = None;
    preview.content_text = None;
    preview.spoiler_text = "spoiler".to_owned();
    let hidden = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    };
    let html = render_with_hosts(
        hidden,
        crate::links::LinkHosts::new(Some("nodus.test"), Some("pages.example")),
    );
    assert!(!html.contains("data-card-media"), "{html}");
    assert!(html.contains("Sensitive content"), "{html}");
}

#[test]
fn a_status_preview_draws_the_status_own_custom_emoji_in_its_snippet() {
    let mut preview = status_preview();
    preview.content = None;
    preview.content_text = Some("hello :blob:".to_owned());
    preview.emojis = vec![CustomEmoji {
        shortcode: "blob".to_owned(),
        url: "https://cdn.test/blob.png".to_owned(),
        static_url: None,
    }];
    let card = CardData {
        kind: PreviewCardKind::Status,
        status: Some(preview),
        ..CardData::default()
    };
    let html = render_with_hosts(
        card,
        crate::links::LinkHosts::new(Some("nodus.test"), Some("pages.example")),
    );
    assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
    assert!(html.contains("alt=\":blob:\""), "{html}");
}

#[test]
fn a_link_card_with_blurhash_paints_its_placeholder_behind_the_thumbnail() {
    let mut card = link_card();
    card.blurhash = Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj".to_owned());
    let html = render(card);

    assert!(html.contains("background-image: url("), "{html}");
    assert!(html.contains("data:image/png;base64,"), "{html}");
    assert!(html.contains("background-size: 100% 100%"), "{html}");
}
