//! The reply anchor's click gate: only a plain primary click is taken over.

use super::is_plain_click;

#[test]
fn reply_only_intercepts_unmodified_primary_clicks() {
    assert!(is_plain_click(0, false));

    assert!(!is_plain_click(1, false), "middle click");
    assert!(!is_plain_click(2, false), "secondary click");
    assert!(!is_plain_click(0, true), "modified click");
}
