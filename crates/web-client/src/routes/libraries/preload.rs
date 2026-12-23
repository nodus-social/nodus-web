//! Preloading the images the reader is about to show.
//!
//! A paged book preloads the spreads on either side of the current one; a strip starts
//! the next two images beyond the viewport as the reader scrolls.

use leptos::prelude::*;
use nodus_pages::pages::libraries::{At, LibraryView, Page};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlImageElement};

use super::index_of;

/// How many images past the strip's viewport are started ahead of the reader.
const PRELOAD_AHEAD: usize = 2;

/// Starts the browser's loader for the spreads around the current one.
///
/// The previous batch is cancelled first: its images are no longer on the way anywhere,
/// and a reader who turns three pages should not be waiting behind three old requests.
pub(super) fn preload_around(
    view: &LibraryView,
    at: At,
    previous: Vec<HtmlImageElement>,
) -> Vec<HtmlImageElement> {
    for image in previous {
        image.set_src("");
    }
    let Some(index) = index_of(view, at) else {
        return Vec::new();
    };
    let book = view.book();
    let mut wanted: Vec<&str> = Vec::new();
    for neighbour in index.saturating_sub(1)..=index + 1 {
        let Some(spread) = book.at(neighbour) else {
            continue;
        };
        let pages = &view.chapters[spread.chapter].pages;
        for page in [
            spread.first_page,
            spread.second_page.unwrap_or(spread.first_page),
        ] {
            if let Some(Page::Image(image)) = pages.get(page) {
                wanted.push(&image.url);
                if let Some(preview) = &image.preview_url {
                    wanted.push(preview);
                }
            }
        }
    }
    let mut started = Vec::new();
    for url in wanted {
        if started
            .iter()
            .any(|image: &HtmlImageElement| image.src().ends_with(url))
        {
            continue;
        }
        if let Ok(image) = HtmlImageElement::new() {
            image.set_src(url);
            started.push(image);
        }
    }
    started
}

/// Preloads the two images after the strip's current end.
///
/// The viewport's bottom edge and each image's top edge are both bounding-client
/// coordinates. Comparing the image's viewport offset with a scroll-content offset missed
/// every image once the reader had scrolled.
pub(super) fn preload_next_two(
    scroll: &NodeRef<leptos::html::Div>,
    started: &StoredValue<Vec<String>>,
) {
    let Some(element) = scroll.get() else {
        return;
    };
    let element = element.unchecked_ref::<Element>();
    let bottom = element.get_bounding_client_rect().bottom();
    let Ok(images) = element.query_selector_all("img") else {
        return;
    };
    let candidates = (0..images.length()).filter_map(|index| {
        let node = images.item(index)?;
        let image = node.dyn_into::<Element>().ok()?;
        let src = image.get_attribute("src")?;
        Some((image.get_bounding_client_rect().top(), src))
    });
    let wanted = started.with_value(|seen| next_preload_urls(candidates, bottom, seen));
    for url in wanted {
        if let Ok(preload) = HtmlImageElement::new() {
            preload.set_src(&url);
            started.update_value(|seen| seen.push(url));
        }
    }
}

/// The URLs of the next [`PRELOAD_AHEAD`] images whose top edge is at or below the
/// viewport's bottom edge, skipping any already started in this batch or an earlier one.
fn next_preload_urls(
    candidates: impl IntoIterator<Item = (f64, String)>,
    bottom: f64,
    started: &[String],
) -> Vec<String> {
    let mut wanted: Vec<String> = Vec::new();
    for (top, url) in candidates {
        if top < bottom || started.contains(&url) || wanted.contains(&url) {
            continue;
        }
        wanted.push(url);
        if wanted.len() == PRELOAD_AHEAD {
            break;
        }
    }
    wanted
}

#[cfg(test)]
mod tests;
