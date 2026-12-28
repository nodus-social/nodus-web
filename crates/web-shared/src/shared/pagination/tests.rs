use super::{PageMeta, backfill_pending_header, max_id_from_link};

#[test]
fn the_next_cursor_is_read_from_a_link_header() {
    assert_eq!(
        max_id_from_link(Some(
            r#"</api/v1/statuses/01ABC/context?max_id=01HZY9&limit=20>; rel="next""#
        )),
        Some("01HZY9".to_owned())
    );
    assert_eq!(
        max_id_from_link(Some(
            "<https://instance.test/api/v1/accounts/7/statuses?limit=20&max_id=42>; rel=\"next\""
        )),
        Some("42".to_owned())
    );
    assert_eq!(
        max_id_from_link(Some(
            r#"</api/v1/accounts/7/statuses?max_id=10>; rel="next", </other>; rel="prev""#
        )),
        Some("10".to_owned())
    );
}

#[test]
fn a_link_without_a_next_cursor_ends_the_page() {
    assert_eq!(max_id_from_link(None), None);
    assert_eq!(max_id_from_link(Some("")), None);
    assert_eq!(
        max_id_from_link(Some(
            r#"</api/v1/accounts/7/statuses?limit=20>; rel="prev""#
        )),
        None
    );
    assert_eq!(max_id_from_link(Some("max_id=")), None);
}

#[test]
fn only_the_pending_header_asks_for_polling() {
    assert!(backfill_pending_header(Some("pending")));
    assert!(backfill_pending_header(Some(" PENDING ")));
    assert!(!backfill_pending_header(Some("complete")));
    assert!(!backfill_pending_header(Some("")));
    assert!(!backfill_pending_header(None));
}

#[test]
fn a_page_meta_reads_both_headers_together() {
    let meta = PageMeta::from_headers(
        Some(r#"</api/v1/statuses/1/context?max_id=99&limit=20>; rel="next""#),
        Some("pending"),
    );
    assert_eq!(meta.next.as_deref(), Some("99"));
    assert!(meta.backfill_pending);

    let done = PageMeta::from_headers(None, Some("complete"));
    assert_eq!(done.next, None);
    assert!(!done.backfill_pending);
}

#[test]
fn an_offset_cursor_is_encoded_from_a_link_header() {
    let meta = PageMeta::from_headers(
        Some(r#"</api/v1/accounts/7/followers?offset=40&limit=40&filter=remote>; rel="next""#),
        None,
    );
    assert_eq!(meta.next.as_deref(), Some("offset:40"));
}
