//! The reply anchor's click gate: only a plain primary click is taken over.

use leptos::prelude::{Owner, RenderHtml as _};
use nodus_client_core::model::{Account, ReactionCount, Status, Visibility};

use super::{ReactionTally, StatusFooter, StatusFooterProps, is_plain_click};

#[test]
fn reply_only_intercepts_unmodified_primary_clicks() {
    assert!(is_plain_click(0, false));

    assert!(!is_plain_click(1, false), "middle click");
    assert!(!is_plain_click(2, false), "secondary click");
    assert!(!is_plain_click(0, true), "modified click");
}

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

fn painted(status: Status, reactions: Option<ReactionTally>) -> String {
    Owner::new().with(|| {
        StatusFooter(StatusFooterProps {
            status,
            edited: false,
            thread_path: None,
            on_reply: None,
            on_boost: None,
            on_favourite: None,
            on_bookmark: None,
            before_verbs: None,
            after_verbs: None,
            reactions,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
        })
        .to_html()
    })
}

#[test]
fn the_footer_draws_forwarded_reactions_as_read_only_chips() {
    let status = status_with_reactions(vec![ReactionCount {
        reaction: "👍".to_owned(),
        count: 4,
    }]);
    let html = painted(status, None);

    assert!(html.contains("data-reactions=\"forwarded\""), "{html}");
    assert!(html.contains("aria-label=\"👍 reaction, 4\""), "{html}");
    assert!(!html.contains("<button"), "{html}");
}

#[test]
fn the_footer_prefers_the_bridge_tally_and_never_draws_two_rows() {
    let status = status_with_reactions(vec![ReactionCount {
        reaction: "👍".to_owned(),
        count: 4,
    }]);
    let bridge = ReactionTally {
        entries: vec![("❤️".to_owned(), 2)],
        mine: Some("❤️".to_owned()),
        reacted: true,
    };
    let html = painted(status, Some(bridge));

    assert!(html.contains("aria-label=\"❤️ reaction, 2\""), "{html}");
    assert!(!html.contains("data-reactions=\"forwarded\""), "{html}");
    assert!(!html.contains("👍"), "{html}");
}

#[test]
fn a_status_without_forwarded_reactions_draws_no_reaction_row() {
    let html = painted(status_with_reactions(Vec::new()), None);
    assert!(!html.contains("data-reactions"), "{html}");
    assert!(!html.contains("reaction,"), "{html}");
}
