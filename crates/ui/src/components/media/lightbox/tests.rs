//! The viewer's modal contract, pinned where the server can read it.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};

use super::{Lightbox, LightboxProps};

fn render(open: bool, many: bool) -> String {
    Owner::new().with(|| {
        Lightbox(LightboxProps {
            open: Signal::derive(move || open),
            url: Signal::derive(|| "https://files.example/one.png".to_owned()),
            alt: Signal::derive(|| "A picture".to_owned()),
            many: Signal::derive(move || many),
            position: Signal::derive(|| "1 / 2".to_owned()),
            swiped: Signal::derive(|| false),
            on_close: Some(Callback::new(|()| ())),
            on_previous: Some(Callback::new(|()| ())),
            on_next: Some(Callback::new(|()| ())),
            on_press: None,
            on_move: None,
            on_release: None,
            on_cancel: None,
            on_swipe_consumed: None,
            drag_offset: None,
            dragging: None,
        })
        .to_html()
    })
}

#[test]
fn lightbox_is_a_named_modal_with_a_keyboard_reachable_close() {
    let html = render(true, false);
    assert!(html.contains("role=\"dialog\""), "{html}");
    assert!(html.contains("aria-modal=\"true\""), "{html}");
    assert!(html.contains("aria-label=\"Image viewer\""), "{html}");
    assert!(html.contains("tabindex=\"-1\""), "{html}");
    assert!(html.contains("id=\"nodus-lightbox-close\""), "{html}");
    assert!(html.contains("aria-label=\"Close\""), "{html}");
}

#[test]
fn lightbox_renders_nothing_while_closed() {
    let html = render(false, true);
    assert!(!html.contains("role=\"dialog\""), "{html}");
    assert!(!html.contains("nodus-lightbox-close"), "{html}");
}
