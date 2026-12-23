//! The send button's rule: media alone is a post.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};

use super::{ComposerActions, ComposerActionsProps};

fn render(text: &str, media_ready: bool) -> String {
    let text = text.to_owned();
    Owner::new().with(|| {
        ComposerActions(ComposerActionsProps {
            text: Signal::derive(move || text.clone()),
            busy: Signal::derive(|| false),
            editing: false,
            media_ready: Signal::derive(move || media_ready),
            limit: Signal::derive(|| 500_usize),
            extra: None,
            thread_mode: Signal::derive(|| false),
            invalid: None,
            on_thread: None,
            on_submit: Some(Callback::new(|()| {})),
            on_cancel: Some(Callback::new(|()| {})),
        })
        .to_html()
    })
}

fn post_button(html: &str) -> &str {
    let at = html
        .find(">Post<")
        .unwrap_or_else(|| panic!("no Post button in: {html}"));
    let start = html[..at]
        .rfind("<button")
        .unwrap_or_else(|| panic!("the Post label is not in a button: {html}"));
    &html[start..at]
}

#[test]
fn a_blank_body_with_media_can_be_posted() {
    let html = render("", true);
    assert!(!post_button(&html).contains("disabled"), "{html}");
}

#[test]
fn a_blank_draft_with_nothing_attached_keeps_the_button_disabled() {
    let html = render("", false);
    assert!(post_button(&html).contains("disabled"), "{html}");
}
