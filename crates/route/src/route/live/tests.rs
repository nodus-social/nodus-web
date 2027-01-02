use nodus_client_core::model::{
    Account, CustomEmoji, MediaAttachment, MediaKind, Mention, Status, Visibility,
};

use super::{
    append_unique_statuses, apply_thread_update, authored_by, cursor_after_page,
    merge_newest_statuses, prepend_older_statuses,
};

fn account(id: &str) -> Account {
    Account {
        id: id.to_owned(),
        acct: "ada@example.org".to_owned(),
        display_name: "Ada".to_owned(),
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

fn status(id: &str, author: &str, parent: Option<&str>) -> Status {
    Status {
        id: id.to_owned(),
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        content: format!("<p>{id}</p>"),
        visibility: Visibility::Public,
        account: account(author),
        favourites_count: 0,
        reblogs_count: 0,
        replies_count: 0,
        favourited: false,
        reblogged: false,
        bookmarked: false,
        reblog: None,
        quote: None,
        in_reply_to_id: parent.map(ToOwned::to_owned),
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

#[test]
fn a_newer_live_post_joins_the_head_of_a_timeline() {
    let mut held = vec![status("9", "1", None), status("8", "1", None)];
    assert!(merge_newest_statuses(&mut held, [status("99", "1", None)]));
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["99", "9", "8"],
        "a new head row is inserted above the visible rows rather than appended"
    );
}

#[test]
fn appending_updates_a_known_row_and_adds_only_new_ids() {
    let mut held = vec![status("10", "1", None), status("9", "1", None)];
    let changed = append_unique_statuses(
        &mut held,
        vec![status("9", "1", None), status("8", "1", None)],
    );

    assert!(changed);
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["10", "9", "8"],
        "existing order stays and unseen statuses append at the older end"
    );
}

#[test]
fn appending_an_edit_replaces_the_row_in_place() {
    let mut held = vec![status("10", "1", None), status("9", "1", None)];
    let mut edited = status("10", "1", None);
    edited.favourites_count = 4;

    assert!(append_unique_statuses(&mut held, [edited]));

    assert_eq!(held.len(), 2);
    assert_eq!(held[0].favourites_count, 4);
    assert_eq!(held[1].id, "9");
}

#[test]
fn older_replies_go_before_the_window_already_shown_without_duplicates() {
    let mut held = vec![status("4", "1", Some("1")), status("5", "1", Some("1"))];
    let changed = prepend_older_statuses(
        &mut held,
        vec![
            status("2", "1", Some("1")),
            status("3", "1", Some("1")),
            status("4", "1", Some("1")),
        ],
    );

    assert!(changed);
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["2", "3", "4", "5"],
        "the older page precedes the first window and the repeated row is dropped"
    );
}

#[test]
fn an_older_row_already_appended_by_a_live_update_moves_to_its_page() {
    // A backfilled reply can arrive on the stream before its page is scrolled: it was
    // appended to the newest window, and the older page must put it in its real place.
    let mut held = vec![status("5", "1", Some("1")), status("3", "1", Some("1"))];
    let changed = prepend_older_statuses(
        &mut held,
        vec![status("2", "1", Some("1")), status("3", "1", Some("1"))],
    );

    assert!(changed);
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["2", "3", "5"],
        "the streamed row is re-ordered into the older page instead of staying at the end"
    );
}

#[test]
fn an_empty_pending_page_keeps_the_cursor_that_asked_for_it() {
    assert_eq!(
        cursor_after_page(Some("10".to_owned()), None, true, true),
        Some("10".to_owned())
    );
    assert_eq!(
        cursor_after_page(Some("10".to_owned()), None, true, false),
        None,
        "a completed empty page ends paging"
    );
    assert_eq!(
        cursor_after_page(Some("10".to_owned()), Some("5".to_owned()), false, true),
        Some("5".to_owned()),
        "a non-empty page advances to the origin's cursor"
    );
}

#[test]
fn a_non_empty_pending_page_without_a_next_cursor_keeps_the_previous_cursor() {
    assert_eq!(
        cursor_after_page(Some("10".to_owned()), None, false, true),
        Some("10".to_owned()),
        "pending backfill with rows must still resume instead of ending"
    );
}

#[test]
fn a_live_reply_joins_its_parent_in_the_thread() {
    let mut focal = Some(status("10", "1", None));
    let mut ancestors = Vec::new();
    let mut replies = vec![status("11", "2", Some("10"))];

    assert!(apply_thread_update(
        &mut focal,
        &mut ancestors,
        &mut replies,
        status("12", "3", Some("11"))
    ));
    assert_eq!(
        replies
            .iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["11", "12"],
        "a nested reply whose parent is already shown is appended"
    );
    assert!(!apply_thread_update(
        &mut focal,
        &mut ancestors,
        &mut replies,
        status("99", "3", Some("88"))
    ));
}

#[test]
fn a_live_ancestor_is_put_in_place_of_the_chain() {
    let mut focal = Some(status("10", "1", Some("9")));
    let mut ancestors = vec![status("8", "1", Some("7"))];
    let mut replies = Vec::new();

    assert!(apply_thread_update(
        &mut focal,
        &mut ancestors,
        &mut replies,
        status("9", "1", Some("8"))
    ));
    assert_eq!(
        ancestors
            .iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["8", "9"],
        "the parent of the focal post sits closest to it"
    );

    assert!(apply_thread_update(
        &mut focal,
        &mut ancestors,
        &mut replies,
        status("7", "1", None)
    ));
    assert_eq!(
        ancestors
            .iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["7", "8", "9"],
        "a missing root is inserted before the child that names it"
    );
}

#[test]
fn an_edit_of_a_shown_status_updates_it_without_duplicating() {
    let mut focal = Some(status("10", "1", None));
    let mut ancestors = vec![status("9", "1", Some("10"))];
    let mut replies = vec![status("11", "2", Some("10"))];
    let mut edited = status("11", "2", Some("10"));
    edited.content = "<p>edited</p>".to_owned();

    assert!(apply_thread_update(
        &mut focal,
        &mut ancestors,
        &mut replies,
        edited
    ));
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].content, "<p>edited</p>");
    assert_eq!(ancestors.len(), 1);
}

#[test]
fn fresh_replies_update_content_emoji_mentions_and_media_while_keeping_older_pages() {
    let mut held = vec![
        status("2", "1", Some("1")),
        status("4", "1", Some("1")),
        status("11", "2", Some("1")),
    ];
    let mut repaired = status("11", "2", Some("1"));
    repaired.content = "<p>repaired :wave:</p>".to_owned();
    repaired.emojis = vec![CustomEmoji {
        shortcode: "wave".to_owned(),
        url: "https://cdn.test/wave.png".to_owned(),
        static_url: None,
    }];
    repaired.mentions = vec![Mention {
        id: "2".to_owned(),
        username: "ada".to_owned(),
        acct: "ada@example.org".to_owned(),
        url: "https://example.org/@ada".to_owned(),
    }];
    repaired.media_attachments = vec![MediaAttachment {
        id: "m1".to_owned(),
        kind: MediaKind::Image,
        url: Some("https://cdn.test/pic.png".to_owned()),
        preview_url: None,
        remote_url: None,
        description: None,
        blurhash: None,
        meta_width: None,
        meta_height: None,
        sensitive: false,
        processing_state: None,
        processing_progress: None,
    }];
    let added = status("12", "3", Some("11"));

    assert!(append_unique_statuses(&mut held, [repaired, added]));
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["2", "4", "11", "12"],
        "older loaded pages stay in place, matching ids update, and new replies append"
    );
    let row = held
        .iter()
        .find(|status| status.id == "11")
        .expect("the repaired row is still present once");
    assert_eq!(row.content, "<p>repaired :wave:</p>");
    assert_eq!(row.emojis.len(), 1);
    assert_eq!(row.mentions.len(), 1);
    assert_eq!(row.media_attachments.len(), 1);
}

#[test]
fn a_profile_live_update_matches_only_the_viewed_author() {
    let post = status("10", "7", None);
    assert!(authored_by(&post, "7"));
    assert!(!authored_by(&post, "8"));
}

#[test]
fn newest_merge_orders_fractional_seconds_and_offsets_by_instant() {
    let mut base = status("a", "1", None);
    base.created_at = "2026-01-01T00:00:00Z".to_owned();
    let mut fraction = status("b", "1", None);
    fraction.created_at = "2026-01-01T00:00:00.900Z".to_owned();
    let mut held = vec![base, fraction];
    let changed = merge_newest_statuses(&mut held, []);
    assert!(changed, "the unsorted input is corrected");
    assert_eq!(
        held.iter()
            .map(|status| status.id.as_str())
            .collect::<Vec<_>>(),
        vec!["b", "a"],
        "900ms is newer than the whole second even though 'Z' sorts after '.'"
    );
}
