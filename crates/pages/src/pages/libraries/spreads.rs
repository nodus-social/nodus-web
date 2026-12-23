//! The page arithmetic: attachment counts to spreads, and a book's spreads across chapters.
//!
//! A spread is at most two consecutive pages of one status. Two pages belong together only
//! when they sit under the same status, so the page count resets at every chapter and a
//! spread can never name pages from two posts. The cover is not a page and is not counted
//! here; the reader draws it before the first spread and never includes it in a spread.

/// One spread: one page alone, or the two pages drawn together.
///
/// `chapter` indexes the status the pages belong to; `first_page` and `second_page` index
/// the status's `media_attachments` in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spread {
    /// Which status this spread belongs to.
    pub chapter: usize,
    /// The left-most page in reading order, which is the right-hand page for RTL.
    pub first_page: usize,
    /// The second page of the spread, when there is one.
    pub second_page: Option<usize>,
}

impl Spread {
    /// How many pages this spread shows.
    #[must_use]
    #[expect(
        clippy::len_without_is_empty,
        reason = "a spread always holds at least one page, so is_empty would always be false"
    )]
    pub fn len(self) -> usize {
        if self.second_page.is_some() { 2 } else { 1 }
    }

    /// Whether `page` is drawn in this spread.
    #[must_use]
    pub fn holds(self, chapter: usize, page: usize) -> bool {
        self.chapter == chapter && (self.first_page == page || self.second_page == Some(page))
    }
}

/// The spreads one status contributes, by attachment count.
///
/// 1 is a single page, 2 one spread, 3 a spread plus a single page, 4 two spreads. A status
/// with no attachments is a text page and contributes no image spread; the reader draws its
/// content instead.
#[must_use]
pub fn spreads_of(count: usize) -> Vec<(usize, Option<usize>)> {
    let mut spreads = Vec::with_capacity(count.div_ceil(2));
    let mut page = 0;
    while page < count {
        let second = (page + 1 < count).then_some(page + 1);
        spreads.push((page, second));
        page += 2;
    }
    spreads
}

/// Every spread of a book, in reading order.
///
/// `chapters` is the page count of each status, in library `position` order. A zero-count
/// status contributes no spread here; it is a text page, not an image page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Book {
    spreads: Vec<Spread>,
}

impl Book {
    /// Builds the spread list from each chapter's attachment count.
    #[must_use]
    pub fn of(chapters: &[usize]) -> Self {
        let mut spreads = Vec::new();
        for (chapter, &count) in chapters.iter().enumerate() {
            for (first_page, second_page) in spreads_of(count) {
                spreads.push(Spread {
                    chapter,
                    first_page,
                    second_page,
                });
            }
        }
        Self { spreads }
    }

    /// The spreads, in reading order.
    #[must_use]
    pub fn spreads(&self) -> &[Spread] {
        &self.spreads
    }

    /// How many spreads the book has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.spreads.len()
    }

    /// Whether the book has no image pages at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.spreads.is_empty()
    }

    /// The spread at `index`, clamped to the book.
    #[must_use]
    pub fn at(&self, index: usize) -> Option<Spread> {
        self.spreads.get(index).copied()
    }

    /// The index of the spread holding `(chapter, page)`, when the page is in the book.
    #[must_use]
    pub fn index_of(&self, chapter: usize, page: usize) -> Option<usize> {
        self.spreads
            .iter()
            .position(|spread| spread.holds(chapter, page))
    }

    /// The last spread, for `End`.
    #[must_use]
    pub fn last(&self) -> Option<Spread> {
        self.spreads.last().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::{Book, Spread, spreads_of};

    fn pairs(count: usize) -> Vec<(usize, Option<usize>)> {
        spreads_of(count)
    }

    #[test]
    fn one_attachment_is_one_single_page() {
        assert_eq!(pairs(1), vec![(0, None)]);
    }

    #[test]
    fn two_attachments_are_one_spread() {
        assert_eq!(pairs(2), vec![(0, Some(1))]);
    }

    #[test]
    fn three_attachments_are_a_spread_and_a_single() {
        assert_eq!(pairs(3), vec![(0, Some(1)), (2, None)]);
    }

    #[test]
    fn four_attachments_are_two_spreads() {
        assert_eq!(pairs(4), vec![(0, Some(1)), (2, Some(3))]);
    }

    #[test]
    fn no_attachments_are_no_image_spreads() {
        assert_eq!(pairs(0), Vec::new());
    }

    #[test]
    fn a_spread_never_crosses_a_status_boundary() {
        // Three pages then three pages: the second status starts a new spread at page 0
        // even though the first status's last page is single.
        let book = Book::of(&[3, 3]);
        assert_eq!(
            book.spreads(),
            &[
                Spread {
                    chapter: 0,
                    first_page: 0,
                    second_page: Some(1)
                },
                Spread {
                    chapter: 0,
                    first_page: 2,
                    second_page: None
                },
                Spread {
                    chapter: 1,
                    first_page: 0,
                    second_page: Some(1)
                },
                Spread {
                    chapter: 1,
                    first_page: 2,
                    second_page: None
                },
            ]
        );
        // An odd count followed by a page must not pair across the boundary either.
        let book = Book::of(&[1, 1]);
        assert_eq!(book.len(), 2);
        assert_eq!(book.at(0).unwrap().chapter, 0);
        assert_eq!(book.at(1).unwrap().chapter, 1);
    }

    #[test]
    fn a_page_index_finds_the_spread_that_shows_it() {
        let book = Book::of(&[1, 2, 3]);
        assert_eq!(book.index_of(0, 0), Some(0));
        assert_eq!(book.index_of(1, 0), Some(1));
        assert_eq!(book.index_of(1, 1), Some(1));
        assert_eq!(book.index_of(2, 2), Some(3));
        assert_eq!(book.index_of(2, 3), None);
    }

    #[test]
    fn a_spread_holds_only_its_own_pages() {
        let spread = Spread {
            chapter: 2,
            first_page: 0,
            second_page: Some(1),
        };
        assert!(spread.holds(2, 0));
        assert!(spread.holds(2, 1));
        assert!(!spread.holds(2, 2));
        assert!(!spread.holds(1, 0));
    }

    #[test]
    fn the_last_spread_is_the_end_of_the_book() {
        let book = Book::of(&[4, 1]);
        assert_eq!(book.last(), book.at(book.len() - 1));
        assert_eq!(book.last().unwrap().chapter, 1);
        assert!(Book::of(&[]).last().is_none());
    }
}
