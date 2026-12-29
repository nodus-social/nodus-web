//! The send button's rule: media alone is a post.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};
use nodus_client_core::model::Visibility;

use super::{ComposerBar, ComposerBarProps};

fn render(text: &str, poll_ready: bool, media_ready: bool) -> String {
    let text = text.to_owned();
    Owner::new().with(|| {
        ComposerBar(ComposerBarProps {
            text: Signal::derive(move || text.clone()),
            visibility: Signal::derive(|| Visibility::Public),
            busy: Signal::derive(|| false),
            scheduling: Signal::derive(|| false),
            when: Signal::derive(String::new),
            limit: Signal::derive(|| 500_usize),
            schedule_open: Signal::derive(|| false),
            place_event_open: Signal::derive(|| false),
            on_visibility: None,
            on_add_media: None,
            poll_ready: Signal::derive(move || poll_ready),
            media_ready: Signal::derive(move || media_ready),
            on_add_poll: None,
            on_toggle_schedule: None,
            on_toggle_place_event: None,
            on_thread: None,
            on_submit: Some(Callback::new(|()| {})),
            language: None,
            emoji_picker: None,
            schedule_panel: None,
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
    let html = render("", false, true);
    assert!(!post_button(&html).contains("disabled"), "{html}");
}

#[test]
fn a_poll_or_text_still_makes_a_blank_body_postable() {
    assert!(
        !post_button(&render("", true, false)).contains("disabled"),
        "a ready poll is content"
    );
    assert!(
        !post_button(&render("hello", false, false)).contains("disabled"),
        "text is content"
    );
}

#[test]
fn a_blank_draft_with_nothing_attached_keeps_the_button_disabled() {
    let html = render("", false, false);
    assert!(post_button(&html).contains("disabled"), "{html}");
}

#[test]
fn place_event_toggle_declares_aria_expanded() {
    let html = render("", false, false);
    assert!(html.contains(r#"aria-expanded="false""#), "{html}");
    assert!(html.contains("Place &amp; event"), "{html}");
}
