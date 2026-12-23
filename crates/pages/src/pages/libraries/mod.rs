//! Libraries: the shelf of books an account owns, and the reader that opens one.
//!
//! The shelf is a grid of covers; the reader is a cover, a book, and the chrome that names
//! it. Which layout reads a `format` is [`format::Layout`]'s decision, and the page
//! arithmetic — which attachments share a spread, and where a chapter ends — is
//! [`spreads::Book`]'s. Neither depends on a clock or a transport, so both are unit-tested.
//!
//! The head: the shelf names itself through [`PageHeader`], and so does the cover. Once a
//! book is open the head hides entirely — the reader replaces it with a thin bar that keeps
//! the name, the page counter and the way out, and the chrome toggle hides that bar too.
//! There is no second copy of the library name in the body; a card under a head that already
//! said the name is the duplicate `7a09282` removed.
//!
//! Interaction is not this module's: the client attaches the keyboard, the swipe and the
//! storage, and hands this page their results. The page draws what it is told — including
//! the tap zones, whose sides follow the layout's reading direction rather than the screen.

pub mod format;
pub mod resume;
pub mod spreads;

use leptos::prelude::*;
use nodus_ui::{PageHeader, Screen};

pub use format::{Format, Layout};
pub use spreads::{Book, Spread};

/// One page of a book, after the shelf has mapped the wire's item to what the reader draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// An attachment: the image, its intrinsic size and the uploader's alt text.
    Image(PageImage),
    /// A status with no attachments: its sanitised body, drawn as a page of text.
    Text(String),
    /// A status whose row is gone or soft-deleted.
    Deleted,
    /// A status this viewer may not see.
    Restricted,
}

/// One image page, with the dimensions the scroll height is reserved from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImage {
    /// The compressed variant, which is the largest the reader may request.
    pub url: String,
    /// The 1280-px preview, offered in `srcset` for a small rendered box.
    pub preview_url: Option<String>,
    /// Intrinsic width in pixels, `0` when the wire did not name one.
    pub width: u32,
    /// Intrinsic height in pixels, `0` when the wire did not name one.
    pub height: u32,
    /// The uploader's alt text; empty when they wrote none.
    pub description: String,
}

impl PageImage {
    /// The aspect ratio as a CSS value, when both dimensions are known.
    #[must_use]
    pub fn aspect(&self) -> Option<String> {
        (self.width > 0 && self.height > 0).then(|| format!("{} / {}", self.width, self.height))
    }
}

/// One status of the book: a chapter, with the pages it contributes in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// The status the pages belong to, which is what progress records.
    pub status_id: String,
    /// At least one page: an attachment, a text page, or a placeholder.
    pub pages: Vec<Page>,
}

/// Where the reader is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// The cover, which is not a page.
    Cover,
    /// One spread of one chapter.
    Spread {
        /// Index into [`LibraryView::chapters`].
        chapter: usize,
        /// Index into the chapter's spread list.
        spread: usize,
    },
}

/// A navigation verb, from a key, a swipe or a tap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    /// The next spread in reading order.
    Next,
    /// The previous spread.
    Prev,
    /// The cover.
    Home,
    /// The last spread.
    End,
}

/// The third of the screen a tap landed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// The side that advances in this layout's reading direction.
    Next,
    /// The opposite side.
    Prev,
    /// The middle, which toggles the chrome.
    Chrome,
}

/// The library as the reader's head names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryView {
    /// The library's id, which the progress endpoint names.
    pub id: String,
    /// The author's title.
    pub name: String,
    /// The author's summary, shown under the name and never copied into alt text.
    pub summary: String,
    /// The declared format, quoted verbatim by the unknown-format screen.
    pub format: String,
    /// The cover, when the library has one.
    pub cover: Option<PageImage>,
    /// How many positions the library holds, tombstones included.
    pub item_count: i64,
    /// The chapters, in `position` order.
    pub chapters: Vec<Chapter>,
}

impl LibraryView {
    /// The spread arithmetic over the chapters that carry image pages.
    #[must_use]
    pub fn book(&self) -> Book {
        let counts = self
            .chapters
            .iter()
            .map(|chapter| chapter.pages.len())
            .collect::<Vec<_>>();
        Book::of(&counts)
    }
}

/// One library as the shelf card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCard {
    /// The id the card opens.
    pub id: String,
    /// The author's title.
    pub name: String,
    /// The author's summary.
    pub summary: String,
    /// The cover, when there is one.
    pub cover: Option<PageImage>,
    /// How many positions the library holds.
    pub item_count: i64,
}

/// The shelf: every library this account owns, as covers.
#[component]
pub fn LibrariesPage(
    /// The libraries, in the order the instance returned them.
    libraries: Signal<Vec<LibraryCard>>,
    /// A refusal, shown under the grid.
    error: Signal<Option<String>>,
    /// Opens one library, by id.
    #[prop(optional)]
    on_open: Option<Callback<String>>,
) -> impl IntoView {
    view! {
        <Screen>
            <PageHeader
                title="Libraries"
                description="Your books, in the order you shelved them"
            />
            <Show when=move || libraries.get().is_empty() && error.get().is_none()>
                <p class="text-sm opacity-60">"No libraries yet. A library is a book of your own posts."</p>
            </Show>
            <ul class="grid grid-cols-2 gap-3 sm:grid-cols-3">
                <For each=move || libraries.get() key=|card| card.id.clone() let:card>
                    <li>
                        <button
                            type="button"
                            class="card block w-full text-left"
                            on:click=move |_| {
                                if let Some(on_open) = on_open {
                                    on_open.run(card.id.clone());
                                }
                            }
                        >
                            {card.cover.clone().map(|cover| view! {
                                <img
                                    class="aspect-[3/4] w-full object-cover"
                                    src=cover.url
                                    width=cover.width
                                    height=cover.height
                                    alt=cover.description
                                    referrerpolicy="no-referrer"
                                    loading="lazy"
                                />
                            })}
                            <div class="card-body gap-1 p-3">
                                <h2 class="card-title text-base">{card.name.clone()}</h2>
                                <p class="line-clamp-2 text-xs opacity-60">{card.summary.clone()}</p>
                                <p class="text-xs opacity-50">
                                    {format!("{} pages", card.item_count)}
                                </p>
                            </div>
                        </button>
                    </li>
                </For>
            </ul>
            <Show when=move || error.get().is_some()>
                <p class="text-error text-xs">{move || error.get().unwrap_or_default()}</p>
            </Show>
        </Screen>
    }
}

/// The reader: the cover, or the current spread, or the strip.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn LibraryReader(
    /// The library being read.
    library: LibraryView,
    /// The chapters to draw. The strip follows this signal so a later page can append
    /// without rebuilding the scroll container; the paged reader reads it at mount.
    chapters: Signal<Vec<Chapter>>,
    /// The layout the format registry resolved.
    layout: Layout,
    /// Where the reader is. Ignored by the strip, which scrolls instead.
    at: Signal<At>,
    /// Whether the thin bar above the book is visible.
    chrome: Signal<bool>,
    /// A tap landed in a third of the screen.
    #[prop(optional)]
    on_zone: Option<Callback<Zone>>,
    /// A navigation verb from a tap or the cover button.
    #[prop(optional)]
    on_nav: Option<Callback<Nav>>,
    /// The strip's scroll container, for the client that tracks the viewport.
    #[prop(optional)]
    scroll: Option<NodeRef<leptos::html::Div>>,
    /// A scroll tick on the strip, for progressive loading.
    #[prop(optional)]
    on_scroll: Option<Callback<()>>,
) -> impl IntoView {
    // The unknown format is a screen of its own: it names what the library is, and says
    // which value this reader does not know. It never guesses a layout.
    match Layout::of(&library.format) {
        None => metadata_screen(&library),
        Some(_) if layout.format() != library.format => metadata_screen(&library),
        Some(Layout::Strip) => strip_screen(&library, chapters, chrome, scroll, on_scroll),
        Some(Layout::PagesRtl) => pages_screen(&library, layout, at, chrome, on_zone, on_nav),
    }
}

/// What an unknown format draws: the metadata, and the value that was not recognised.
fn metadata_screen(library: &LibraryView) -> AnyView {
    let unknown = library.format.clone();
    let name = library.name.clone();
    let summary = library.summary.clone();
    let pages = library.item_count;
    let cover = library.cover.clone();
    view! {
        <Screen>
            <PageHeader title=name description=summary/>
            {cover.map(|cover| view! {
                <img
                    class="max-h-96 w-full object-cover"
                    src=cover.url
                    width=cover.width
                    height=cover.height
                    alt=cover.description
                    referrerpolicy="no-referrer"
                />
            })}
            <p class="text-sm">{format!("{pages} pages")}</p>
            <p class="text-warning text-sm">
                {format!("This reader does not know the format `{unknown}`")}
            </p>
        </Screen>
    }
    .into_any()
}

/// The strip: one scroll container, zero gaps, folders flattened into one run.
fn strip_screen(
    library: &LibraryView,
    chapters: Signal<Vec<Chapter>>,
    chrome: Signal<bool>,
    scroll: Option<NodeRef<leptos::html::Div>>,
    on_scroll: Option<Callback<()>>,
) -> AnyView {
    let header_name = library.name.clone();
    let chapter_library = library.name.clone();
    // The rows carry the page number each chapter's first page starts at in the whole
    // book. Recomputing them on an append leaves the rows already mounted on the numbers
    // they were drawn with, because pages are appended and never renumbered.
    let rows = move || {
        let mut number = 0_usize;
        chapters
            .get()
            .into_iter()
            .enumerate()
            .map(|(index, chapter)| {
                let first = number;
                number += chapter.pages.len();
                (index, first, chapter)
            })
            .collect::<Vec<_>>()
    };
    view! {
        <div
            class="relative h-[100dvh] overflow-y-auto bg-base-100"
            node_ref=scroll.unwrap_or_default()
            on:scroll=move |_| {
                if let Some(on_scroll) = on_scroll {
                    on_scroll.run(());
                }
            }
        >
            <Show when=move || chrome.get()>
                <div class="sticky top-0 z-10 flex items-center justify-between bg-base-100/90 px-3 py-2 backdrop-blur">
                    <p class="truncate text-sm font-semibold">{header_name.clone()}</p>
                    <a class="link link-hover text-xs" href="/libraries">"Leave"</a>
                </div>
            </Show>
            <div class="flex flex-col gap-0">
                <For each=rows key=|(index, _, _)| *index let:entry>
                    {
                        let library = chapter_library.clone();
                        strip_chapter(&entry.2, entry.1, &library)
                    }
                </For>
            </div>
        </div>
    }
    .into_any()
}

/// One chapter of the strip: a section of pages with zero gap to the next section.
fn strip_chapter(chapter: &Chapter, first_page: usize, library: &str) -> AnyView {
    let pages = chapter
        .pages
        .iter()
        .enumerate()
        .map(|(offset, page)| strip_page(page, first_page + offset + 1, library))
        .collect_view();
    view! {
        // A chapter is a section, not a card: it has no padding, border or gap, so the
        // image run stays continuous. An optional heading would sit inside this section
        // and would therefore not open a gap either.
        <section class="flex flex-col gap-0" data-status=chapter.status_id.clone()>
            {pages}
        </section>
    }
    .into_any()
}

/// One page inside the strip: full width, aspect reserved from the intrinsic size.
fn strip_page(page: &Page, number: usize, library: &str) -> AnyView {
    match page {
        Page::Image(image) => image_page(image, number),
        Page::Text(content) => text_page(content, number),
        Page::Deleted => placeholder(number, library, "this page was deleted."),
        Page::Restricted => placeholder(number, library, "this page is not available to you."),
    }
}

/// The paged reader, one spread at a time.
fn pages_screen(
    library: &LibraryView,
    layout: Layout,
    at: Signal<At>,
    chrome: Signal<bool>,
    on_zone: Option<Callback<Zone>>,
    on_nav: Option<Callback<Nav>>,
) -> AnyView {
    let book = library.book();
    // The section is rebuilt whenever the book grows, so its props are stored values:
    // every use clones instead of consuming the one copy the component was given.
    let chapters = StoredValue::new(library.chapters.clone());
    let name = StoredValue::new(library.name.clone());
    let cover = StoredValue::new(library.cover.clone());
    // `page number` is the position of the page in the whole book, which is what a reader
    // means by "page 7" and what a missing page has to keep.
    let mut running = 0_usize;
    let starts = library
        .chapters
        .iter()
        .map(|chapter| {
            let start = running;
            running += chapter.pages.len();
            start
        })
        .collect::<Vec<_>>();
    let starts = StoredValue::new(starts);

    let spread = Memo::new(move |_| match at.get() {
        At::Cover => None,
        At::Spread { chapter, spread } => {
            let chapters = chapters.get_value();
            let count = chapters.get(chapter)?.pages.len();
            spreads::spreads_of(count)
                .get(spread)
                .map(|&(first_page, second_page)| Spread {
                    chapter,
                    first_page,
                    second_page,
                })
        }
    });
    let book_len = book.len();
    let position = Memo::new(move |_| match at.get() {
        // The cover is not a page: it carries no number.
        At::Cover => String::new(),
        At::Spread { chapter, spread } => {
            let first = book
                .spreads()
                .iter()
                .position(|candidate| candidate.chapter == chapter)
                .unwrap_or(0);
            format!("{} / {}", first + spread + 1, book_len)
        }
    });

    view! {
        <section
            class="relative flex h-[100dvh] flex-col bg-base-100"
            aria-label=name.get_value()
        >
            <Show when=move || chrome.get()>
                <div class="flex items-center justify-between gap-2 px-3 py-2">
                    <p class="truncate text-sm font-semibold">{name.get_value()}</p>
                    <p class="text-xs opacity-60">{position}</p>
                    <a class="link link-hover text-xs" href="/libraries">"Leave"</a>
                </div>
            </Show>
            <div class="relative flex-1">
                {move || match spread.get() {
                    None => cover_view(cover.get_value(), on_nav),
                    Some(spread) => {
                        let chapters = chapters.get_value();
                        let name = name.get_value();
                        chapters.get(spread.chapter).cloned().map_or_else(
                            || ().into_any(),
                            |chapter| spread_view(&chapter, spread, &starts.get_value(), &name),
                        )
                    }
                }}
                // The tap zones belong to the book, not the cover: a zone drawn over the
                // cover would swallow the button that opens it.
                {move || spread.get().is_some().then(|| zone_buttons(on_zone, layout))}
            </div>
        </section>
    }
    .into_any()
}

/// The cover: full bleed, alone, with no page number.
fn cover_view(cover: Option<PageImage>, on_nav: Option<Callback<Nav>>) -> AnyView {
    view! {
        <div class="flex h-full flex-col">
            {cover.map(|cover| view! {
                <img
                    class="min-h-0 w-full flex-1 object-contain"
                    src=cover.url
                    width=cover.width
                    height=cover.height
                    alt=cover.description
                    referrerpolicy="no-referrer"
                />
            })}
            <button
                type="button"
                class="btn btn-primary m-4"
                on:click=move |_| {
                    if let Some(on_nav) = on_nav {
                        on_nav.run(Nav::Next);
                    }
                }
            >
                "Open"
            </button>
        </div>
    }
    .into_any()
}

/// One spread, drawn in reading order: page 0 sits on the right for RTL.
fn spread_view(chapter: &Chapter, spread: Spread, starts: &[usize], library: &str) -> AnyView {
    let start = starts.get(spread.chapter).copied().unwrap_or(0);
    let first = chapter.pages.get(spread.first_page);
    let second = spread.second_page.and_then(|page| chapter.pages.get(page));
    let name = library.to_owned();
    // Visual order, left to right. A right-bound book puts page 0 in the right-hand cell,
    // so the second page is drawn first; a lone page takes that same right-hand cell,
    // because it is page 0 of its spread either way.
    let (left, right) = if spread.second_page.is_some() {
        (second, first)
    } else {
        (None, first)
    };
    let left_number = match (spread.second_page, left) {
        (Some(_), _) => start + spread.first_page + 2,
        (None, _) => start + spread.first_page + 1,
    };
    let right_number = start + spread.first_page + 1;
    let left = left
        .cloned()
        .map(|page| page_view(&page, left_number, &name));
    let right = right
        .cloned()
        .map(|page| page_view(&page, right_number, &name));
    view! {
        <div
            class="grid h-full grid-cols-2 items-center gap-0"
            data-chapter=spread.chapter
            data-spread=spread.first_page
        >
            <div class="flex h-full items-center justify-center">{left}</div>
            <div class="flex h-full items-center justify-center">{right}</div>
        </div>
    }
    .into_any()
}

/// One image or text page, with its reserved box and its accessible name.
fn page_view(page: &Page, number: usize, library: &str) -> AnyView {
    match page {
        Page::Image(image) => image_page(image, number),
        Page::Text(content) => text_page(content, number),
        Page::Deleted => placeholder(number, library, "this page was deleted."),
        Page::Restricted => placeholder(number, library, "this page is not available to you."),
    }
}

/// One attachment: its box is reserved before it loads, and its name is the uploader's.
fn image_page(image: &PageImage, number: usize) -> AnyView {
    let style = image
        .aspect()
        .map(|aspect| format!("aspect-ratio: {aspect};"))
        .unwrap_or_default();
    let description = image.description.trim().to_owned();
    let missing = description.is_empty();
    // The accessible name is the uploader's description. An empty one is announced with its
    // page number rather than passing as decorative, and the badge makes the omission
    // visible to the author who can fix it.
    let alt = if missing {
        format!("page {number}, no description")
    } else {
        description
    };
    let srcset = image
        .preview_url
        .as_ref()
        .filter(|_| image.width > 0)
        .map(|preview| format!("{preview} 1280w, {} {}w", image.url, image.width));
    view! {
        <figure
            class="m-0 flex h-full w-full flex-col items-center justify-center"
            data-page=number
        >
            <img
                class="max-h-full max-w-full bg-base-200 object-contain"
                style=style
                src=image.url.clone()
                srcset=srcset
                width=image.width
                height=image.height
                alt=alt
                referrerpolicy="no-referrer"
                loading="eager"
            />
            <Show when=move || missing>
                <figcaption class="badge badge-warning badge-sm mt-2">"No alt text"</figcaption>
            </Show>
        </figure>
    }
    .into_any()
}

/// A text page: the sanitised body, drawn as content rather than skipped.
fn text_page(content: &str, number: usize) -> AnyView {
    view! {
        <article
            class="prose prose-sm max-h-full w-full max-w-none overflow-y-auto p-4"
            data-page=number
            aria-label=format!("page {number}")
            inner_html=nodus_ui::html::body(content)
        />
    }
    .into_any()
}

/// A missing page stays at its position and is named: page number, library, reason.
fn placeholder(number: usize, library: &str, sentence: &'static str) -> AnyView {
    view! {
        <div
            class="flex h-full w-full flex-col items-center justify-center gap-2 bg-base-200 p-6 text-center"
            data-page=number
        >
            <p class="text-xs tracking-wide opacity-60">
                {format!("page {number}")}
            </p>
            <p class="text-sm font-semibold">{library.to_owned()}</p>
            <p class="text-sm opacity-70">{sentence}</p>
        </div>
    }
    .into_any()
}

/// Three tap targets over the page. The third that advances is the side the next page
/// appears on — the left for a right-bound book — so the mapping follows the layout's
/// reading direction rather than the screen, and a left-bound layout mirrors it for free.
fn zone_buttons(on_zone: Option<Callback<Zone>>, layout: Layout) -> AnyView {
    let zone = move |which: Zone| {
        if let Some(on_zone) = on_zone {
            on_zone.run(which);
        }
    };
    let (left, right) = if layout.right_to_left() {
        (Zone::Next, Zone::Prev)
    } else {
        (Zone::Prev, Zone::Next)
    };
    view! {
        <div class="absolute inset-0 grid grid-cols-3">
            <button
                type="button"
                class="h-full w-full"
                aria-label=zone_label(left)
                on:click=move |_| zone(left)
            ></button>
            <button
                type="button"
                class="h-full w-full"
                aria-label=zone_label(Zone::Chrome)
                on:click=move |_| zone(Zone::Chrome)
            ></button>
            <button
                type="button"
                class="h-full w-full"
                aria-label=zone_label(right)
                on:click=move |_| zone(right)
            ></button>
        </div>
    }
    .into_any()
}

/// What a tap zone does, in words a screen reader can read out.
fn zone_label(zone: Zone) -> &'static str {
    match zone {
        Zone::Next => "next page",
        Zone::Prev => "previous page",
        Zone::Chrome => "toggle controls",
    }
}

#[cfg(test)]
mod tests;
