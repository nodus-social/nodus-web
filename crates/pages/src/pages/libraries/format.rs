//! Which layout reads a library's `format`.
//!
//! The wire carries `format` byte-for-byte as the author stored it; the API never validates
//! it against a registry, so a build that guessed a layout from an unfamiliar value would
//! read the wrong book. The registry is therefore a total lookup with an explicit miss: a
//! known name maps to a layout, and an unknown one is kept as it arrived so the metadata
//! screen can quote it back.

/// A layout this build can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// One or two pages at a time, bound on the right, read right to left.
    PagesRtl,
    /// Every attachment in one continuous scrolling strip.
    Strip,
}

impl Layout {
    /// Every layout this build registers, in the order a future picker should list them.
    pub const ALL: [Self; 2] = [Self::PagesRtl, Self::Strip];

    /// The layout a wire value names, or `None` when this build has never heard of it.
    ///
    /// Case-sensitive on purpose: the value is opaque, and `Pages-RTL` is a different
    /// format from `pages-rtl` as far as the author's row is concerned.
    #[must_use]
    pub fn of(format: &str) -> Option<Self> {
        match format {
            "pages-rtl" => Some(Self::PagesRtl),
            "strip" => Some(Self::Strip),
            _ => None,
        }
    }

    /// The wire value this layout is registered under.
    #[must_use]
    pub fn format(self) -> &'static str {
        match self {
            Self::PagesRtl => "pages-rtl",
            Self::Strip => "strip",
        }
    }

    /// Whether the first page of a spread is drawn on the right, which is what mirrors
    /// every keyboard, swipe and tap mapping.
    #[must_use]
    pub fn right_to_left(self) -> bool {
        matches!(self, Self::PagesRtl)
    }

    /// Whether the reader pages one spread at a time rather than scrolling a strip.
    #[must_use]
    pub fn pages(self) -> bool {
        matches!(self, Self::PagesRtl)
    }
}

/// A library's declared format, kept as the wire returned it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    raw: String,
}

impl Format {
    /// Keeps `raw` exactly; interpretation is [`Format::layout`]'s job.
    #[must_use]
    pub fn new(raw: impl Into<String>) -> Self {
        Self { raw: raw.into() }
    }

    /// The value the author stored.
    #[must_use]
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// The layout this build reads it with, or `None` for a format it does not know.
    #[must_use]
    pub fn layout(&self) -> Option<Layout> {
        Layout::of(&self.raw)
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, Layout};

    #[test]
    fn every_registered_layout_round_trips_its_wire_value() {
        for layout in Layout::ALL {
            assert_eq!(Layout::of(layout.format()), Some(layout));
        }
    }

    #[test]
    fn the_two_phase_b_layouts_are_registered() {
        assert_eq!(Layout::of("pages-rtl"), Some(Layout::PagesRtl));
        assert_eq!(Layout::of("strip"), Some(Layout::Strip));
    }

    #[test]
    fn an_unknown_format_is_kept_verbatim_and_claims_no_layout() {
        let format = Format::new("pages-ltr");
        assert_eq!(format.layout(), None);
        assert_eq!(format.raw(), "pages-ltr");
        // The value is opaque: a case change is a different format, not a near miss.
        assert_eq!(Format::new("Pages-RTL").layout(), None);
        assert_eq!(Format::new("").layout(), None);
    }

    #[test]
    fn reading_direction_follows_the_layout() {
        assert!(Layout::PagesRtl.right_to_left());
        assert!(!Layout::Strip.right_to_left());
        assert!(Layout::PagesRtl.pages());
        assert!(!Layout::Strip.pages());
    }
}
