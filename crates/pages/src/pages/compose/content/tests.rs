//! The content rule both composers share.

use super::super::has_content;

#[test]
fn media_alone_makes_a_draft_postable() {
    assert!(has_content(&[""], true, false));
    assert!(has_content(&["  ", "\n"], true, false));
}

#[test]
fn a_poll_alone_makes_a_draft_postable() {
    assert!(has_content(&[""], false, true));
}

#[test]
fn text_on_any_page_makes_a_draft_postable() {
    assert!(has_content(&["first", ""], false, false));
    assert!(has_content(&["", "second"], false, false));
}

#[test]
fn an_empty_draft_is_not_postable() {
    assert!(!has_content(&[""], false, false));
    assert!(!has_content(&["", "  ", "\n"], false, false));
}
