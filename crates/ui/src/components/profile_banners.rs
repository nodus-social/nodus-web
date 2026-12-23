//! The banners an account published for other readers, drawn where a gutter exists.
//!
//! A published banner belongs to the account's page, not to the reader's shell, so it lives
//! in the page's normal flow and scrolls away with it. The two that lie sideways are not
//! more rows under the top one: they take the frame's outer gutter columns, one region per
//! column, and exist only from `xl` up where a gutter exists at all. Below that they are not
//! drawn, because a side picture squeezed into a strip under the top banner is exactly the
//! confusion this split exists to remove.
//!
//! A published banner is also not the account's `header`: that picture is the account's own
//! and stays inside the profile card. The cover a sensitive slot wears is the shell's own
//! session-slot cover — blur, overlay, "show" button — but the reveal signal is this view's:
//! it is per view, and nothing about it is written back.

use leptos::prelude::*;

use crate::html::safe_url;
use crate::session_style::{
    BannerRegion, BannerRegionKind, ImageSlot, PublishedStyle, SplitDirection,
};

/// The published top banner, drawn above the profile card.
///
/// Drawing nothing for `None` is deliberate: a 404, a failed read and an instance without
/// the capability all look like this, and none of them is a broken profile. A region that is
/// hidden, empty or unrenderable draws nothing either, so it leaves no gap.
#[component]
pub fn PublishedTopBanner(#[prop(into)] style: Signal<Option<PublishedStyle>>) -> impl IntoView {
    view! {{move || {
        style
            .get()
            .filter(|style| drawable(&style.top))
            .map(|style| view! { <PublishedRegion kind=BannerRegionKind::Top region=style.top /> })
    }}}
}

/// One published side banner, drawn in the page's gutter column for `kind`.
///
/// The frame owns the column; this component only fills it. The column is the same one the
/// shell gives its own side pictures, and it exists from `xl` up, so the region is drawn
/// there and nowhere else.
#[component]
pub fn PublishedGutterBanner(
    kind: BannerRegionKind,
    #[prop(into)] style: Signal<Option<PublishedStyle>>,
) -> impl IntoView {
    view! {{
        move || {
            let kind = kind;
            style
                .get()
                .map(|style| match kind {
                    BannerRegionKind::Left => style.left,
                    BannerRegionKind::Right => style.right,
                    BannerRegionKind::Top => style.top,
                })
                .filter(drawable)
                .map(|region| {
                    view! {
                        <div class="hidden w-full min-w-0 max-w-[43rem] xl:flex xl:flex-col">
                            <PublishedRegion kind=kind region=region />
                        </div>
                    }
                })
        }
    }}
}

/// Whether a region has a picture a reader may draw.
///
/// A hidden banner, an empty one and one whose only address this client refuses are all
/// "nothing to draw": they must not leave a gap where a banner would have been.
fn drawable(region: &BannerRegion) -> bool {
    !region.is_hidden() && region.slots.iter().any(|slot| safe_url(&slot.url))
}

/// One published banner that already passed [`drawable`].
#[component]
fn PublishedRegion(kind: BannerRegionKind, region: BannerRegion) -> impl IntoView {
    let slots = region
        .slots
        .into_iter()
        .filter(|slot| safe_url(&slot.url))
        .collect::<Vec<_>>();
    let hidden = region.hidden || slots.is_empty();
    // The two side banners are read as columns even when the stored split says horizontal:
    // a gutter is tall and narrow, and a row of full-width pictures would shrink each one to
    // a thumbnail. The top banner keeps the owner's split.
    let split = match kind {
        BannerRegionKind::Top => region.split,
        BannerRegionKind::Left | BannerRegionKind::Right => SplitDirection::Vertical,
    };
    let layout = match split {
        SplitDirection::Horizontal => "flex flex-row flex-wrap gap-2",
        SplitDirection::Vertical => "flex flex-col gap-2",
    };
    view! {
        <div class=layout data-profile-banner=banner_name(kind) class:hidden=hidden>
            {slots
                .into_iter()
                .map(|slot| {
                    view! {
                        <div class="min-w-0 flex-1 overflow-hidden rounded-box border border-base-300 bg-base-100">
                            <PublishedPicture image=slot />
                        </div>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// One picture, covered before it is drawn when its slot was published as sensitive.
#[component]
fn PublishedPicture(image: ImageSlot) -> impl IntoView {
    let src = image.url;
    let alt = image.alt.unwrap_or_default();
    if !image.sensitive {
        return view! {
            <img src=src alt=alt class="h-auto w-full object-cover" loading="lazy" />
        }
        .into_any();
    }
    let revealed = RwSignal::new(false);
    view! {
        <div class="relative flex w-full min-w-0" data-style-sensitive="">
            <img
                src=src
                alt=alt
                class="h-auto w-full object-cover"
                class=("blur-2xl", move || !revealed.get())
                loading="lazy"
            />
            <button
                type="button"
                class="absolute inset-0 z-10 flex items-center justify-center bg-base-100/70 text-xs font-medium"
                data-style-sensitive-reveal=""
                class:hidden=move || revealed.get()
                title="This picture is marked sensitive; it stays covered until you ask"
                on:click=move |_| revealed.set(true)
            >
                "Sensitive picture — show"
            </button>
        </div>
    }
    .into_any()
}

/// The attribute value each region carries, named after the backend's own document keys.
fn banner_name(kind: BannerRegionKind) -> &'static str {
    match kind {
        BannerRegionKind::Top => "top",
        BannerRegionKind::Left => "left",
        BannerRegionKind::Right => "right",
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _, Signal};

    use super::{
        PublishedGutterBanner, PublishedGutterBannerProps, PublishedTopBanner,
        PublishedTopBannerProps,
    };
    use crate::session_style::{
        BannerRegion, BannerRegionKind, ImageSlot, PublishedStyle, SplitDirection,
    };

    fn slot(url: &str, sensitive: bool) -> ImageSlot {
        let mut slot = ImageSlot::new(url, Some("A banner"), None).expect("the test URL is safe");
        slot.sensitive = sensitive;
        slot
    }

    fn top(style: PublishedStyle) -> String {
        Owner::new().with(|| {
            PublishedTopBanner(PublishedTopBannerProps {
                style: Signal::derive(move || Some(style.clone())),
            })
            .to_html()
        })
    }

    fn gutter(kind: BannerRegionKind, style: PublishedStyle) -> String {
        Owner::new().with(|| {
            PublishedGutterBanner(PublishedGutterBannerProps {
                kind,
                style: Signal::derive(move || Some(style.clone())),
            })
            .to_html()
        })
    }

    /// The top banner is drawn where it always was, and an empty published style draws no
    /// banner at all — the shape a never-published account returns.
    #[test]
    fn the_published_top_banner_is_drawn_above_the_card() {
        let mut style = PublishedStyle::default();
        style
            .top
            .add_slot(slot("https://cdn.example/top.png", false));
        let html = top(style);
        assert!(html.contains(r#"data-profile-banner="top""#), "{html}");
        assert!(html.contains("https://cdn.example/top.png"), "{html}");
        assert!(!html.contains("fixed"), "{html}");
        assert!(!html.contains("sticky"), "{html}");

        let empty = top(PublishedStyle::default());
        assert!(!empty.contains("data-profile-banner=\""), "{empty}");
    }

    /// A side banner goes into the gutter column and only exists from `xl` up: it is not a
    /// strip under the top banner, and it is not drawn at all where there is no gutter.
    #[test]
    fn a_published_side_banner_is_drawn_in_the_gutter_only() {
        let mut style = PublishedStyle::default();
        style
            .left
            .add_slot(slot("https://cdn.example/left.png", false));
        style
            .right
            .add_slot(slot("https://cdn.example/right.png", false));

        let left = gutter(BannerRegionKind::Left, style.clone());
        assert!(left.contains(r#"data-profile-banner="left""#), "{left}");
        assert!(left.contains("https://cdn.example/left.png"), "{left}");
        assert!(!left.contains("right.png"), "{left}");
        assert!(left.contains("hidden"), "{left}");
        assert!(left.contains("xl:flex"), "{left}");
        assert!(!left.contains("fixed"), "{left}");
        assert!(!left.contains("sticky"), "{left}");

        let right = gutter(BannerRegionKind::Right, style);
        assert!(right.contains(r#"data-profile-banner="right""#), "{right}");
        assert!(right.contains("https://cdn.example/right.png"), "{right}");
        assert!(!right.contains("left.png"), "{right}");

        // The page above the card draws the top banner only, never the sides.
        let page = top(PublishedStyle {
            left: BannerRegion {
                split: SplitDirection::default(),
                hidden: false,
                slots: vec![slot("https://cdn.example/left.png", false)],
            },
            ..PublishedStyle::default()
        });
        assert!(!page.contains(r#"data-profile-banner="left""#), "{page}");
    }

    /// The cover is the session slot's: blurred, labelled, and revealed only by the button.
    /// The click itself is a browser event, exercised by `e2e/tests/profile-banners.spec.mjs`.
    #[test]
    fn a_sensitive_published_picture_starts_covered_and_offers_the_reveal() {
        let mut style = PublishedStyle::default();
        style
            .left
            .add_slot(slot("https://cdn.example/left.png", true));
        let html = gutter(BannerRegionKind::Left, style);
        assert!(html.contains("data-style-sensitive"), "{html}");
        assert!(html.contains("blur-2xl"), "{html}");
        assert!(html.contains("Sensitive picture — show"), "{html}");
        assert!(html.contains("data-style-sensitive-reveal"), "{html}");
    }

    /// A region that was hidden or that holds only an unsafe address is not an empty box.
    #[test]
    fn a_hidden_or_unsafe_banner_reserves_no_box() {
        let mut style = PublishedStyle::default();
        style
            .top
            .add_slot(slot("https://cdn.example/top.png", false));
        style.top.set_hidden(true);
        let mut unsafe_region = BannerRegion::default();
        unsafe_region.slots.push(ImageSlot {
            url: "javascript:alert(1)".to_owned(),
            ..ImageSlot::new("https://cdn.example/x.png", None, None).expect("safe URL")
        });
        style.left = unsafe_region;
        let page = top(style.clone());
        assert!(!page.contains("data-profile-banner=\""), "{page}");
        assert!(!page.contains("javascript:"), "{page}");
        let side = gutter(BannerRegionKind::Left, style);
        assert!(!side.contains("data-profile-banner=\""), "{side}");
        assert!(!side.contains("javascript:"), "{side}");
    }
}
