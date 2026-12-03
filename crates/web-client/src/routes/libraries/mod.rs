//! The libraries shelf and the reader, wired to the instance.
//!
//! The page shapes are in `nodus_pages::pages::libraries`; this module owns what only a
//! browser can do: the request, the localStorage copy of progress, the keyboard, the
//! swipe and the preloads. It also owns the mapping from wire items to chapters, because
//! that is where a deleted or restricted status becomes a visible page rather than a hole.

use gloo_timers::callback::Timeout;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::pages::libraries::{
    At, Chapter, Layout, LibrariesPage, LibraryCard, LibraryReader, LibraryView, Nav, Page,
    PageImage, Zone, resume,
};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlImageElement, PointerEvent};

use crate::router::{self, Route};
use crate::state::bridge::libraries::{self, Item};

/// The shelf: every library this account owns.
#[component]
pub fn LibrariesScreen() -> impl IntoView {
    let (cards, set_cards) = signal(Vec::<LibraryCard>::new());
    let (error, set_error) = signal(None::<String>);

    spawn_local(async move {
        match libraries::shelf().await {
            Ok(shelf) => set_cards.set(shelf.into_iter().map(card_of).collect()),
            Err(message) => set_error.set(Some(message)),
        }
    });

    let open = Callback::new(|id: String| router::navigate(Route::Library(id)));

    view! { <LibrariesPage libraries=Signal::from(cards) error=Signal::from(error) on_open=open/> }
}

/// The reader for one library.
#[component]
pub fn LibraryScreen(id: String) -> impl IntoView {
    let (library, set_library) = signal(None::<LibraryView>);
    let (error, set_error) = signal(None::<String>);
    let (at, set_at) = signal(At::Cover);
    let (chrome, set_chrome) = signal(true);
    let (next_after, set_next_after) = signal(None::<i64>);
    let (loading, set_loading) = signal(false);
    let scroll = NodeRef::<leptos::html::Div>::new();

    // The first load: the library, its first page of items, and the saved position.
    let opening = id.clone();
    spawn_local(async move {
        match libraries::open(&opening).await {
            Ok(page) => {
                let view = view_of(page.library, &page.items);
                let saved = saved_position(&opening).await;
                let opening_at = restore(&view, saved.as_ref());
                // A strip has no spread to land on: its saved page is a status, and the
                // section carrying it is scrolled to once the DOM has drawn the items.
                // A saved row without a status id records no page — a tombstone whose
                // post is gone — so there is nothing to scroll to and the strip keeps
                // the library's start, as it does when the named section is not drawn.
                let strip_target = Layout::of(&view.format)
                    .filter(|layout| *layout == Layout::Strip)
                    .and_then(|_| saved.as_ref().and_then(|row| row.status_id.clone()));
                set_library.set(Some(view));
                set_at.set(opening_at);
                set_next_after.set(page.next_after_position);
                if let Some(status_id) = strip_target {
                    let scroll = scroll;
                    Timeout::new(120, move || scroll_to_status(&scroll, &status_id)).forget();
                }
            }
            Err(message) => set_error.set(Some(message)),
        }
    });

    // Progress is written from one place, whichever gesture moved the page.
    let save_now = {
        let id = id.clone();
        Callback::new(move |()| {
            let Some(view) = library.get_untracked() else {
                return;
            };
            let Some((status_id, page_index)) = position_now(&view, at.get_untracked(), &scroll)
            else {
                return;
            };
            store_local(&id, &status_id, page_index);
            let id = id.clone();
            spawn_local(async move {
                // A failure is not worth a banner: the local copy already holds the place,
                // and the next navigation writes again.
                let _ = libraries::save_progress(&id, &status_id, page_index).await;
            });
        })
    };

    // A settled page is due 500 ms later. A later gesture bumps the ticket, so the
    // timeout that lands first finds itself stale and writes nothing.
    let settle = StoredValue::new(resume::Settle::new());
    let ticket = StoredValue::new(0_u32);
    let schedule = Callback::new(move |()| {
        let now = js_sys::Date::now() as u64;
        settle.update_value(move |settle| settle.touch(now));
        let due = ticket.get_value().wrapping_add(1);
        ticket.set_value(due);
        Timeout::new(resume::SETTLE_MS as u32, move || {
            if ticket.get_value() == due {
                save_now.run(());
            }
        })
        .forget();
    });

    Effect::new(move |_| {
        if matches!(at.get(), At::Spread { .. }) {
            schedule.run(());
        }
    });

    // `visibilitychange` and `pagehide` flush without waiting for the debounce. The
    // listener handles remove themselves when this screen's owner is disposed.
    let _ = window_event_listener_untyped("visibilitychange", move |_| save_now.run(()));
    let _ = window_event_listener_untyped("pagehide", move |_| save_now.run(()));

    let on_nav = step_callback(library, at, set_at);

    // Keyboard: the book's own keys, not the app's. Escape leaves.
    let _ = window_event_listener_untyped("keydown", move |event: web_sys::Event| {
        let Ok(event) = event.dyn_into::<web_sys::KeyboardEvent>() else {
            return;
        };
        let typing = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
            .is_some_and(|element| {
                matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
            });
        if typing {
            return;
        }
        // The arrow keys turn a bound book; in a strip they scroll, which is the browser's
        // own job, so only Escape is taken there.
        let pages = library
            .get_untracked()
            .is_some_and(|view| Layout::of(&view.format) == Some(Layout::PagesRtl));
        match event.key().as_str() {
            "ArrowLeft" if pages => {
                event.prevent_default();
                on_nav.run(Nav::Next);
            }
            "ArrowRight" if pages => {
                event.prevent_default();
                on_nav.run(Nav::Prev);
            }
            " " if pages && event.shift_key() => {
                event.prevent_default();
                on_nav.run(Nav::Prev);
            }
            " " if pages => {
                event.prevent_default();
                on_nav.run(Nav::Next);
            }
            "Home" if pages => {
                event.prevent_default();
                on_nav.run(Nav::Home);
            }
            "End" if pages => {
                event.prevent_default();
                on_nav.run(Nav::End);
            }
            "Escape" => {
                event.prevent_default();
                router::navigate(Route::Libraries);
            }
            _ => {}
        }
    });

    let on_zone = {
        let set_chrome = set_chrome;
        Callback::new(move |zone: Zone| match zone {
            Zone::Next => on_nav.run(Nav::Next),
            Zone::Prev => on_nav.run(Nav::Prev),
            Zone::Chrome => set_chrome.update(|shown| *shown = !*shown),
        })
    };

    // Preload: the current spread ±1. The previous batch is dropped first, which aborts
    // whatever the browser had not finished fetching for the page just left.
    let preloads = StoredValue::new(Vec::<HtmlImageElement>::new());
    Effect::new(move |_| {
        let Some(view) = library.get() else {
            return;
        };
        if Layout::of(&view.format) != Some(Layout::PagesRtl) {
            return;
        }
        let previous = preloads.get_value();
        preloads.set_value(preload_around(&view, at.get(), previous));
    });

    let on_scroll = {
        let id = id.clone();
        Callback::new(move |()| {
            let Some(view) = library.get_untracked() else {
                return;
            };
            if Layout::of(&view.format) != Some(Layout::Strip) {
                return;
            }
            // A scroll is a settle too: the status at the top is the saved place, and the
            // write waits until the reader stops.
            schedule.run(());
            preload_next_two(&scroll);
            let Some(after) = next_after.get_untracked() else {
                return;
            };
            let near_end = scroll.get().is_some_and(|element| {
                f64::from(element.scroll_top()) + f64::from(element.client_height()) * 1.5
                    >= f64::from(element.scroll_height())
            });
            if !near_end || loading.get_untracked() {
                return;
            }
            set_loading.set(true);
            let id = id.clone();
            spawn_local(async move {
                if let Ok(more) = libraries::items(&id, after).await {
                    let mut view = library.get_untracked();
                    if let Some(view) = view.as_mut() {
                        for item in &more {
                            if let Some(chapter) = chapter_of(item) {
                                view.chapters.push(chapter);
                            }
                        }
                        set_library.set(Some(view.clone()));
                    }
                    let last = more.last().map(|item| item.position);
                    set_next_after.set(if more.len() >= libraries::PAGE_MAX {
                        last
                    } else {
                        None
                    });
                }
                set_loading.set(false);
            });
        })
    };

    // A swipe of 48 CSS px, or a quick flick past 24, turns the page. A vertical drag is
    // the reader scrolling and is left to the browser.
    let gesture = StoredValue::new(None::<(f64, f64, f64)>);
    let on_down = move |event: PointerEvent| {
        gesture.set_value(Some((
            f64::from(event.client_x()),
            f64::from(event.client_y()),
            js_sys::Date::now(),
        )));
    };
    let on_up = {
        let on_nav = on_nav;
        move |event: PointerEvent| {
            let Some((x, y, started)) = gesture.get_value() else {
                return;
            };
            gesture.set_value(None);
            let dx = f64::from(event.client_x()) - x;
            let dy = f64::from(event.client_y()) - y;
            if dy.abs() >= dx.abs() {
                return;
            }
            let flick = js_sys::Date::now() - started < 300.0 && dx.abs() >= 24.0;
            if dx.abs() < 48.0 && !flick {
                return;
            }
            // A right-bound book advances when the page is pushed left; a future
            // `pages-ltr` would swap these two.
            let right_to_left = library
                .get_untracked()
                .is_some_and(|view| Layout::of(&view.format).is_some_and(Layout::right_to_left));
            let advance = if right_to_left { dx < 0.0 } else { dx > 0.0 };
            on_nav.run(if advance { Nav::Next } else { Nav::Prev });
        }
    };

    view! {
        <Show when=move || error.get().is_some() fallback=|| ().into_any()>
            <nodus_ui::Screen>
                <nodus_ui::PageHeader
                    title="Libraries"
                    description="The reader could not open this book."
                />
                <p class="text-error text-sm">{move || error.get().unwrap_or_default()}</p>
                <a class="link link-hover text-sm" href=Route::Libraries.path()>
                    "Back to the shelf"
                </a>
            </nodus_ui::Screen>
        </Show>
        <div
            class="h-[100dvh] touch-pan-y"
            on:pointerdown=on_down
            on:pointerup=on_up
        >
            {move || library.get().map(|view| {
                view! {
                    <LibraryReader
                        layout=Layout::of(&view.format).unwrap_or(Layout::Strip)
                        library=view
                        at=Signal::from(at)
                        chrome=Signal::from(chrome)
                        on_zone=on_zone
                        on_nav=on_nav
                        scroll=scroll
                        on_scroll=on_scroll
                    />
                }
            })}
        </div>
    }
}

/// One wire library as the shelf card shows it.
fn card_of(library: libraries::Library) -> LibraryCard {
    LibraryCard {
        id: library.id,
        name: library.name,
        summary: library.summary,
        cover: library.cover.map(cover_image),
        item_count: library.item_count,
    }
}

/// A cover attachment as a page image.
fn cover_image(cover: libraries::Cover) -> PageImage {
    PageImage {
        url: cover.url,
        preview_url: cover.preview_url,
        width: cover.width,
        height: cover.height,
        description: cover.description.unwrap_or_default(),
    }
}

/// The reader's view of a library, with every item turned into a chapter.
fn view_of(library: libraries::Library, items: &[Item]) -> LibraryView {
    LibraryView {
        id: library.id,
        name: library.name,
        summary: library.summary,
        format: library.format,
        cover: library.cover.map(cover_image),
        item_count: library.item_count,
        chapters: items.iter().filter_map(chapter_of).collect(),
    }
}

/// One item as a chapter: image pages, a text page, or a visible placeholder.
///
/// A deleted or restricted status still answers with its position, so the chapter exists
/// even though it carries one placeholder page — the book's page count never shrinks.
fn chapter_of(item: &Item) -> Option<Chapter> {
    let status = item.status.as_ref();
    let pages = match (status, item.reason.as_deref()) {
        (None, Some("restricted")) => vec![Page::Restricted],
        (None, _) => vec![Page::Deleted],
        (Some(status), _) if status.media_attachments.is_empty() => {
            vec![Page::Text(status.content.clone())]
        }
        (Some(status), _) => status
            .media_attachments
            .iter()
            .map(|attachment| match attachment.url.as_ref() {
                Some(url) => {
                    let (width, height) = attachment.dimensions();
                    Page::Image(PageImage {
                        url: url.clone(),
                        preview_url: attachment.preview_url.clone(),
                        width,
                        height,
                        description: attachment.description(),
                    })
                }
                None => Page::Deleted,
            })
            .collect(),
    };
    let status_id = status.map_or_else(
        || item.status_uri.clone().unwrap_or_default(),
        |status| status.id.clone(),
    );
    Some(Chapter { status_id, pages })
}

/// Where a saved `{status_id, page_index}` lands in a freshly loaded book.
///
/// Present status → its exact spread. Absent status → the first following present item,
/// then the last present item, then the cover. The saved row is not rewritten here.
fn restore(view: &LibraryView, saved: Option<&libraries::ProgressRow>) -> At {
    let Some(saved) = saved else {
        return At::Cover;
    };
    let page = usize::try_from(saved.page_index).unwrap_or(0);
    let target = view
        .chapters
        .iter()
        .position(|chapter| Some(chapter.status_id.as_str()) == saved.status_id.as_deref())
        .and_then(|index| {
            if view.chapters[index].pages.is_empty() {
                None
            } else {
                Some((index, page))
            }
        })
        .or_else(|| {
            view.chapters
                .iter()
                .enumerate()
                .find(|(_, chapter)| !chapter.pages.is_empty())
                .map(|(index, _)| (index, 0))
        })
        .or_else(|| {
            view.chapters
                .iter()
                .rposition(|chapter| !chapter.pages.is_empty())
                .map(|index| (index, 0))
        });
    let Some((chapter, page)) = target else {
        return At::Cover;
    };
    let book = view.book();
    let last = view.chapters[chapter].pages.len().saturating_sub(1);
    let page = page.min(last);
    match book.index_of(chapter, page / 2 * 2) {
        Some(index) => at_of(&book, index),
        None => At::Cover,
    }
}

/// A book position as the page's `At`, or the cover when the index is out of range.
fn at_of(book: &nodus_pages::pages::libraries::Book, index: usize) -> At {
    match book.at(index) {
        // Spreads pair pages two at a time from zero, so a spread's first page is even and
        // its index within the chapter is half of it.
        Some(spread) => At::Spread {
            chapter: spread.chapter,
            spread: spread.first_page / 2,
        },
        None => At::Cover,
    }
}

/// The global spread index of a position, if it is a spread at all.
fn index_of(view: &LibraryView, at: At) -> Option<usize> {
    let At::Spread { chapter, spread } = at else {
        return None;
    };
    view.book().index_of(chapter, spread * 2)
}

/// The `(status_id, page_index)` a position records.
///
/// In a strip the page is whatever chapter is at the top of the viewport, and its
/// `page_index` is always zero.
fn position_now(
    view: &LibraryView,
    at: At,
    scroll: &NodeRef<leptos::html::Div>,
) -> Option<(String, usize)> {
    if Layout::of(&view.format) == Some(Layout::Strip) {
        // A strip has no pages of its own: its progress names the status at the top and
        // keeps `page_index` at zero, which is what the endpoint requires for this format.
        return strip_position(scroll).map(|status_id| (status_id, 0));
    }
    let book = view.book();
    let spread = book.at(index_of(view, at)?)?;
    Some((
        view.chapters[spread.chapter].status_id.clone(),
        spread.first_page,
    ))
}

/// The status whose section holds the top of the strip's viewport.
fn strip_position(scroll: &NodeRef<leptos::html::Div>) -> Option<String> {
    let element = scroll.get()?;
    let element = element.unchecked_ref::<Element>();
    let container_top = element.get_bounding_client_rect().top();
    let sections = element.query_selector_all("[data-status]").ok()?;
    for index in 0..sections.length() {
        let node = sections.item(index)?;
        let section = node.dyn_into::<Element>().ok()?;
        let rect = section.get_bounding_client_rect();
        // The first section still reaching below the top edge is the one being read.
        if rect.bottom() - container_top > 8.0 && rect.height() > 0.0 {
            return section.get_attribute("data-status");
        }
    }
    None
}

/// Scrolls the strip to the section a saved position names.
fn scroll_to_status(scroll: &NodeRef<leptos::html::Div>, status_id: &str) {
    let Some(element) = scroll.get() else {
        return;
    };
    let element = element.unchecked_ref::<Element>();
    let Ok(sections) = element.query_selector_all("[data-status]") else {
        return;
    };
    for index in 0..sections.length() {
        let Some(node) = sections.item(index) else {
            continue;
        };
        let Ok(section) = node.dyn_into::<Element>() else {
            continue;
        };
        if section.get_attribute("data-status").as_deref() != Some(status_id) {
            continue;
        }
        let offset = f64::from(section.unchecked_ref::<HtmlElement>().offset_top())
            - f64::from(element.unchecked_ref::<HtmlElement>().offset_top());
        element.set_scroll_top(offset.max(0.0) as i32);
        return;
    }
}

/// The saved position, server first, then this browser's copy.
async fn saved_position(id: &str) -> Option<libraries::ProgressRow> {
    if let Ok(Some(row)) = libraries::progress(id).await {
        return Some(row);
    }
    local_position(id)
}

/// A navigation callback that walks the book and stops at its ends.
fn step_callback(
    library: ReadSignal<Option<LibraryView>>,
    at: ReadSignal<At>,
    set_at: WriteSignal<At>,
) -> Callback<Nav> {
    Callback::new(move |nav: Nav| {
        let Some(view) = library.get_untracked() else {
            return;
        };
        let book = view.book();
        let total = book.len();
        let now = at.get_untracked();
        let next = match nav {
            Nav::Home => At::Cover,
            Nav::End if total == 0 => At::Cover,
            Nav::End => at_of(&book, total - 1),
            Nav::Next => match index_of(&view, now) {
                None if total == 0 => At::Cover,
                None => at_of(&book, 0),
                Some(index) if index + 1 < total => at_of(&book, index + 1),
                Some(_) => now,
            },
            Nav::Prev => match index_of(&view, now) {
                Some(index) if index > 0 => at_of(&book, index - 1),
                _ => At::Cover,
            },
        };
        set_at.set(next);
    })
}

/// Starts the browser's loader for the spreads around the current one.
///
/// The previous batch is cancelled first: its images are no longer on the way anywhere,
/// and a reader who turns three pages should not be waiting behind three old requests.
fn preload_around(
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
fn preload_next_two(scroll: &NodeRef<leptos::html::Div>) {
    let Some(element) = scroll.get() else {
        return;
    };
    let element = element.unchecked_ref::<Element>();
    let bottom = f64::from(element.scroll_top()) + f64::from(element.client_height());
    let Ok(images) = element.query_selector_all("img") else {
        return;
    };
    let mut next = Vec::new();
    for index in 0..images.length() {
        let Some(node) = images.item(index) else {
            continue;
        };
        let Ok(image) = node.dyn_into::<Element>() else {
            continue;
        };
        if f64::from(image.get_bounding_client_rect().top()) >= bottom {
            next.push(image);
            if next.len() == 2 {
                break;
            }
        }
    }
    for image in next {
        if let Some(src) = image.get_attribute("src") {
            if let Ok(preload) = HtmlImageElement::new() {
                preload.set_src(&src);
            }
        }
    }
}

/// The browser-local copy of a position, for a reader with no session.
fn local_position(id: &str) -> Option<libraries::ProgressRow> {
    let storage = web_sys::window()?.local_storage().ok()??;
    let raw = storage.get_item(&local_key(id)).ok()??;
    serde_json::from_str(&raw).ok()
}

/// Writes the same shape the endpoint returns, so restore has one format.
fn store_local(id: &str, status_id: &str, page_index: usize) {
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return;
    };
    let row = serde_json::json!({
        "status_id": status_id,
        "page_index": page_index,
        "updated_at": null,
    });
    let _ = storage.set_item(&local_key(id), &row.to_string());
}

/// The key one library's position lives under.
fn local_key(id: &str) -> String {
    format!("nodus-library-progress/{id}")
}
