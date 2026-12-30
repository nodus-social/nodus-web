//! The viewer's modal contract, pinned where the server can read it.

use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};

use super::{Lightbox, LightboxProps, preload_sources};
use crate::media_grid::Picture;

fn picture(url: &str, requires_reveal: bool) -> Picture {
    Picture {
        url: url.to_owned(),
        alt: String::new(),
        requires_reveal,
    }
}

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
            preload: None,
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

#[test]
fn preload_sources_are_ordered_deduplicated_and_skip_veiled_or_unsafe_urls() {
    let pictures = vec![
        picture("https://files.example/one.png", false),
        picture("  https://files.example/one.png  ", false),
        picture("", false),
        picture("javascript:alert(1)", false),
        picture("https://files.example/hidden.png", true),
        picture("https://files.example/two.png", false),
    ];
    assert_eq!(
        preload_sources(&pictures),
        vec![
            "https://files.example/one.png".to_owned(),
            "https://files.example/two.png".to_owned(),
        ]
    );
}

#[test]
fn a_gallery_with_only_veiled_pictures_preloads_nothing() {
    let pictures = vec![picture("https://files.example/hidden.png", true)];
    assert_eq!(preload_sources(&pictures), Vec::<String>::new());
}
