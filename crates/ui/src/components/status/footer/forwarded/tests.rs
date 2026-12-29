use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{Account, CustomEmoji, ReactionCount, Status, Visibility};

use super::{ReactionChips, ReactionChipsProps};

fn account() -> Account {
    Account {
        id: "1".to_owned(),
        acct: "alice".to_owned(),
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

fn status_with_reactions(reactions: Vec<ReactionCount>) -> Status {
    Status {
        id: "100".to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: String::new(),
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
        reactions,
        viewer_reaction: None,
        place: None,
        event: None,
    }
}

fn render(status: Status) -> String {
    Owner::new().with(|| ReactionChips(ReactionChipsProps { status }).to_html())
}

#[test]
fn forwarded_reactions_are_read_only_chips_with_labels_counts_and_resolved_emojis() {
    let mut status = status_with_reactions(vec![
        ReactionCount {
            reaction: "❤️".to_owned(),
            count: 2,
        },
        ReactionCount {
            reaction: ":blob:".to_owned(),
            count: 1,
        },
        ReactionCount {
            reaction: ":missing:".to_owned(),
            count: 3,
        },
    ]);
    status.emojis.push(CustomEmoji {
        shortcode: "blob".to_owned(),
        url: "https://cdn.test/blob.png".to_owned(),
        static_url: None,
    });
    let html = render(status);

    assert!(html.contains("data-reactions=\"forwarded\""), "{html}");
    assert!(html.contains("aria-label=\"❤️ reaction, 2\""), "{html}");
    assert!(html.contains("aria-label=\":blob: reaction, 1\""), "{html}");
    assert!(
        html.contains("aria-label=\":missing: reaction, 3\""),
        "{html}"
    );
    assert!(html.contains(">2<"), "{html}");
    assert!(html.contains(">1<"), "{html}");
    assert!(html.contains(">3<"), "{html}");
    assert!(html.contains("src=\"https://cdn.test/blob.png\""), "{html}");
    assert!(html.contains("alt=\":blob:\""), "{html}");
    assert!(html.contains(":missing:"), "{html}");
    assert!(!html.contains("<button"), "{html}");
    assert!(html.contains("pointer-events-none"), "{html}");
}

#[test]
fn empty_reactions_draw_no_chips_and_empty_keys_are_skipped() {
    let empty = render(status_with_reactions(Vec::new()));
    assert!(!empty.contains("data-reactions"), "{empty}");

    let blank = render(status_with_reactions(vec![ReactionCount {
        reaction: "  ".to_owned(),
        count: 7,
    }]));
    assert!(!blank.contains("data-reactions"), "{blank}");
}

#[test]
fn a_long_reaction_key_wraps_inside_a_capped_chip() {
    let long = format!(":{}:", "emojiname".repeat(8));
    let html = render(status_with_reactions(vec![ReactionCount {
        reaction: long.clone(),
        count: 9,
    }]));
    assert!(html.contains("max-w-full min-w-0"), "{html}");
    assert!(html.contains("break-all"), "{html}");
    assert!(
        html.contains(&format!("aria-label=\"{long} reaction, 9\"")),
        "{html}"
    );
    assert!(
        html.contains(&format!("title=\"{long} reaction, 9\"")),
        "{html}"
    );
}

#[test]
fn a_misskey_reaction_key_resolves_to_its_origin_emoji_image() {
    let mut status = status_with_reactions(vec![
        ReactionCount {
            reaction: ":usipuppu@.:".to_owned(),
            count: 5,
        },
        ReactionCount {
            reaction: ":blobtoofast@mk.example:".to_owned(),
            count: 2,
        },
    ]);
    status.account.acct = "bob@misskey.test".to_owned();
    let html = render(status);
    assert!(
        html.contains("src=\"https://misskey.test/emoji/usipuppu.webp\""),
        "{html}"
    );
    assert!(
        html.contains("src=\"https://mk.example/emoji/blobtoofast.webp\""),
        "{html}"
    );
    assert!(html.contains("alt=\":usipuppu@.:\""), "{html}");
}

#[test]
fn a_bare_reaction_key_resolves_through_a_host_qualified_declared_emoji() {
    let mut status = status_with_reactions(vec![ReactionCount {
        reaction: ":ferris:".to_owned(),
        count: 1,
    }]);
    status.emojis.push(CustomEmoji {
        shortcode: "ferris@misskey.test".to_owned(),
        url: "https://cdn.test/ferris.png".to_owned(),
        static_url: None,
    });
    let html = render(status);
    assert!(
        html.contains("src=\"https://cdn.test/ferris.png\""),
        "{html}"
    );
}

#[test]
fn reactions_are_sorted_by_count_descending_and_capped_with_expand_toggle() {
    let entries: Vec<ReactionCount> = (1..=14)
        .map(|count| ReactionCount {
            reaction: format!(":e{count}:"),
            count,
        })
        .collect();
    let html = render(status_with_reactions(entries));
    assert_eq!(
        html.matches("data-reaction-chip=\"\"").count(),
        10,
        "{html}"
    );
    assert!(html.contains("data-reaction-expand=\"\""), "{html}");
    assert!(html.contains("+4"), "{html}");
    let first = html.find(":e14:").expect("highest count present");
    let tenth = html.find(":e5:").expect("10th highest count present");
    assert!(first < tenth, "expected descending count order: {html}");
    assert!(
        !html.contains("title=\":e4: reaction, 4\""),
        "11th reaction should be hidden until expanded: {html}"
    );
}
