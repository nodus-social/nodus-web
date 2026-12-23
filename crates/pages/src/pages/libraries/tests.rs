//! The strip's reading order: one section per chapter and page numbers that continue
//! across chapter boundaries.

use leptos::prelude::{Owner, RenderHtml as _, Signal};

use super::{At, Chapter, Layout, LibraryReader, LibraryReaderProps, LibraryView, Page};

fn chapter(status_id: &str, pages: Vec<Page>) -> Chapter {
    Chapter {
        status_id: status_id.to_owned(),
        pages,
    }
}

fn library(chapters: Vec<Chapter>) -> LibraryView {
    LibraryView {
        id: "1".to_owned(),
        name: "Shelf".to_owned(),
        summary: String::new(),
        format: "strip".to_owned(),
        cover: None,
        item_count: 2,
        chapters,
    }
}

fn render_strip(chapters: Vec<Chapter>) -> String {
    Owner::new().with(|| {
        let library = library(chapters.clone());
        LibraryReader(LibraryReaderProps {
            library,
            chapters: Signal::derive(move || chapters.clone()),
            layout: Layout::Strip,
            at: Signal::derive(|| At::Cover),
            chrome: Signal::derive(|| true),
            on_zone: None,
            on_nav: None,
            scroll: None,
            on_scroll: None,
        })
        .to_html()
    })
}

#[test]
fn the_strip_draws_one_section_per_chapter_with_continuous_page_numbers() {
    let html = render_strip(vec![
        chapter(
            "11",
            vec![Page::Text("one".to_owned()), Page::Text("two".to_owned())],
        ),
        chapter("12", vec![Page::Text("three".to_owned())]),
    ]);

    assert_eq!(html.matches("data-status").count(), 2, "{html}");
    for number in 1..=3 {
        assert!(
            html.contains(&format!("data-page=\"{number}\"")),
            "page {number} is numbered wrong: {html}"
        );
    }
}
