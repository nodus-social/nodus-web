//! The strip's preload window: viewport-relative coordinates, two at a time, once per URL.

use super::{PRELOAD_AHEAD, next_preload_urls};

fn url(name: &str) -> String {
    format!("https://files.example/{name}.png")
}

#[test]
fn an_image_above_the_viewport_edge_is_not_preloaded() {
    let candidates = vec![
        (120.0, url("above")),
        (640.0, url("below")),
        (700.0, url("under")),
    ];
    assert_eq!(
        next_preload_urls(candidates, 600.0, &[]),
        vec![url("below"), url("under")]
    );
}

#[test]
fn at_most_two_images_are_started() {
    let candidates = vec![
        (610.0, url("one")),
        (620.0, url("two")),
        (630.0, url("three")),
    ];
    let wanted = next_preload_urls(candidates, 600.0, &[]);
    assert_eq!(wanted.len(), PRELOAD_AHEAD);
    assert_eq!(wanted, vec![url("one"), url("two")]);
}

#[test]
fn a_url_started_on_an_earlier_scroll_is_not_started_again() {
    let started = vec![url("one")];
    let candidates = vec![
        (610.0, url("one")),
        (620.0, url("two")),
        (630.0, url("three")),
    ];
    assert_eq!(
        next_preload_urls(candidates, 600.0, &started),
        vec![url("two"), url("three")]
    );
}

#[test]
fn a_duplicate_url_in_one_batch_is_started_once() {
    let candidates = vec![
        (610.0, url("one")),
        (620.0, url("one")),
        (630.0, url("two")),
    ];
    assert_eq!(
        next_preload_urls(candidates, 600.0, &[]),
        vec![url("one"), url("two")]
    );
}
