use leptos::prelude::{Owner, RenderHtml as _};
use nodus_shared::{PostItem, PostMedia, Reason};

use super::{PostCard, PostCardProps, status_of};

fn post_item(acct: &str, instance_host: &str) -> PostItem {
    PostItem {
        item_id: 1,
        status_id: "10".to_owned(),
        status_remote_id: "10".to_owned(),
        account_acct: acct.to_owned(),
        account_remote_id: "9".to_owned(),
        account_display_name: "Ada".to_owned(),
        account_avatar_url: String::new(),
        text: "<p>hello</p>".to_owned(),
        published_at: "2026-01-01T00:00:00Z".to_owned(),
        favourites_count: 0,
        reblogs_count: 0,
        replies_count: 0,
        instance_host: instance_host.to_owned(),
        url: String::new(),
        account_url: format!("https://{instance_host}/@{acct}"),
        media: Vec::new(),
        sensitive: false,
        spoiler_text: String::new(),
        emojis: Vec::new(),
        reason: Reason {
            code: "popular".to_owned(),
            support: 0,
            sample_followers: Vec::new(),
            via: None,
        },
    }
}

fn media(id: &str) -> PostMedia {
    PostMedia {
        id: id.to_owned(),
        kind: "image".to_owned(),
        url: Some(format!("https://files.test/{id}.png")),
        preview_url: Some(format!("https://files.test/{id}-preview.png")),
        description: Some(format!("attachment {id}")),
        blurhash: None,
        meta_width: Some(640),
        meta_height: Some(480),
    }
}

fn render_with(item: PostItem, revealed_init: bool) -> String {
    Owner::new().with(|| {
        PostCard(PostCardProps {
            item,
            body: "<p>hello</p>".to_owned(),
            age: "1h".to_owned(),
            on_seen: None,
            on_left: None,
            on_open_media: None,
            revealed_init,
        })
        .to_html()
    })
}

fn render(item: PostItem) -> String {
    render_with(item, false)
}

#[test]
fn a_post_card_links_the_author_by_handle_and_never_to_the_remote_profile() {
    let html = render(post_item("alice@remote.example", "remote.example"));
    assert!(html.contains("href=\"/@alice@remote.example\""), "{html}");
    assert!(!html.contains("https://remote.example"), "{html}");
    assert!(!html.contains("/accounts/"), "{html}");
    assert!(
        html.contains("href=\"/@alice@remote.example/10\""),
        "{html}"
    );
}

#[test]
fn a_bare_author_handle_is_qualified_with_the_posts_instance() {
    let html = render(post_item("ada", "local.example"));
    assert!(html.contains("href=\"/@ada@local.example\""), "{html}");
    assert!(html.contains("href=\"/@ada@local.example/10\""), "{html}");
    assert!(!html.contains("/accounts/"), "{html}");
}

#[test]
fn feed_media_mapping_carries_the_post_sensitivity_to_its_attachments() {
    let mut item = post_item("ada", "local.example");
    item.sensitive = true;
    item.media = vec![media("m1"), media("m2")];

    let status = status_of(&item, "<p>hello</p>".to_owned());

    assert!(status.sensitive);
    assert!(
        status
            .media_attachments
            .iter()
            .all(|attachment| attachment.sensitive),
        "the recommendation has no per-media flag, so the status flag covers its media"
    );
}

#[test]
fn a_sensitive_feed_post_uses_the_shared_four_tile_grid_and_sensitive_gate() {
    let mut item = post_item("ada", "local.example");
    item.sensitive = true;
    item.media = (0..6).map(|index| media(&format!("m{index}"))).collect();

    let html = render(item);

    assert_eq!(
        html.matches("<li class=\"relative self-start").count(),
        4,
        "{html}"
    );
    assert!(html.contains("+2"), "{html}");
    assert!(html.contains("2 more attachments"), "{html}");
    assert!(html.contains("Sensitive content"), "{html}");
    assert!(html.contains("Show 6 attachments"), "{html}");
    assert!(html.contains("filter: blur(18px)"), "{html}");
}

#[test]
fn the_saved_reveal_preference_unblurs_feed_media() {
    let mut item = post_item("ada", "local.example");
    item.sensitive = true;
    item.media = vec![media("m1")];

    let html = render_with(item, true);

    assert!(!html.contains("Sensitive content"), "{html}");
    assert!(!html.contains("filter: blur(18px)"), "{html}");
}

#[test]
fn a_non_sensitive_feed_post_caps_its_grid_without_a_sensitive_cover() {
    let mut item = post_item("ada", "local.example");
    item.media = (0..5).map(|index| media(&format!("m{index}"))).collect();

    let html = render(item);

    assert_eq!(
        html.matches("<li class=\"relative self-start").count(),
        4,
        "{html}"
    );
    assert!(html.contains("+1"), "{html}");
    assert!(!html.contains("Sensitive content"), "{html}");
    assert!(!html.contains("filter: blur(18px)"), "{html}");
}
