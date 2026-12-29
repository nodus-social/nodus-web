//! The attachment grid, shared by the server paint and the client mount.
//!
//! A tile keeps the picture's own proportion: it grows to the column width and is capped at
//! a generous height so a hostile file cannot own the viewport. The server and the client
//! use the same classes, so the mount does not move the page.
//!
//! A grid paints at most [`MAX_ATTACHMENTS`] tiles; the rest are counted on the last tile's
//! overlay, while the viewer still receives every picture so expanding the gallery reaches
//! what the grid did not paint. `interactive` is the difference between the two paints: on
//! the server a picture is a picture (no player or gallery position), because there is no
//! way to press it yet; the markup, classes and reserved boxes are otherwise the same.

use leptos::prelude::*;
use nodus_client_core::model::{MediaAttachment, MediaKind};

mod overlay;
#[cfg(test)]
mod tests;
mod tile;

pub use overlay::SensitiveOverlay;
use tile::MediaTile;

/// The most tiles a compact grid paints. Anything beyond this is counted on the fourth tile.
pub(super) const MAX_ATTACHMENTS: usize = 4;

/// How much of a status's media gallery a surface draws.
///
/// Timelines, profile cards and quoted posts keep the compact four-tile grid with its `+N`
/// overflow. A status opened on its own thread page shows the whole gallery: a reader who
/// followed the post has already chosen to read it, so hiding attachments behind a tile
/// count would make them open the viewer just to see what they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GalleryMode {
    /// At most [`MAX_ATTACHMENTS`] tiles, with the rest counted on the last tile.
    #[default]
    Compact,
    /// Every attachment in order, with no overflow tile.
    Full,
}

/// One picture, in the shape a viewer needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The full-size file.
    pub url: String,
    /// The author's description, used as the caption and the alt text.
    pub alt: String,
}

/// The pictures of one status, in order, which is the order a gallery opens in.
#[must_use]
pub fn pictures(items: &[MediaAttachment]) -> Vec<Picture> {
    items
        .iter()
        .filter(|media| media.kind == MediaKind::Image)
        .map(|media| Picture {
            url: media.url.clone().unwrap_or_default(),
            alt: media.description.clone().unwrap_or_default(),
        })
        .collect()
}

/// The full gallery and the position one attachment opens at.
///
/// A non-image tile counts the images before it, so pressing a video's `+N` overlay opens
/// the first picture that would otherwise have been hidden behind the overlay (or the
/// nearest one when there is none).
fn gallery_for(items: &[MediaAttachment], media_id: &str) -> (Vec<Picture>, usize) {
    let all = pictures(items);
    let position = items
        .iter()
        .position(|media| media.id == media_id)
        .map_or(0, |index| {
            items[..index]
                .iter()
                .filter(|media| media.kind == MediaKind::Image)
                .count()
        });
    (all.clone(), position.min(all.len().saturating_sub(1)))
}

/// The height a tile reserves, as an inline style, so a hidden and a revealed picture
/// occupy the same box.
pub(crate) fn veil(blurred: bool) -> &'static str {
    crate::media::veil(blurred)
}

/// Attachment tiles for one status.
///
/// `on_open` receives the gallery and the position the reader pressed. Absent on the
/// server, where nothing can be pressed. `revealed` says the outer gate has already been
/// opened (a status reveal or the saved preference), so an attachment's own flag no longer
/// keeps it blurred.
#[component]
pub fn MediaGrid(
    items: Signal<Vec<MediaAttachment>>,
    hidden: Signal<bool>,
    /// Whether the tiles offer a player or a gallery; false for the server paint.
    #[prop(default = true)]
    interactive: bool,
    #[prop(optional)] on_open: Option<Callback<(Vec<Picture>, usize)>>,
    /// Whether the outer status/quote reveal has already been opened.
    #[prop(default = Signal::stored(false))]
    revealed: Signal<bool>,
    /// Whether this surface shows the whole gallery or the compact four-tile grid.
    #[prop(default = GalleryMode::Compact)]
    gallery: GalleryMode,
) -> impl IntoView {
    // Collected outside the macro: a turbofish inside `view!` ends the tag early.
    let rows = move || {
        let limit = if gallery == GalleryMode::Full {
            usize::MAX
        } else {
            MAX_ATTACHMENTS
        };
        items
            .get()
            .into_iter()
            .take(limit)
            .enumerate()
            .collect::<Vec<_>>()
    };
    // The grid must be exactly as wide as the pictures it holds, or a centred label lands
    // in the gap beside a lone image.
    let columns = move || {
        if items.get().len() == 1 {
            "grid grid-cols-1 items-start gap-2"
        } else {
            "grid grid-cols-2 items-start gap-2"
        }
    };

    view! {
        <ul class=columns aria-hidden=move || hidden.get().to_string()>
            <For each=rows key=|(_, media)| media.id.clone() let:entry>
                <MediaTile
                    items=items
                    index=entry.0
                    media=entry.1.clone()
                    interactive=interactive
                    hidden=hidden
                    revealed=revealed
                    gallery=gallery
                    on_open=on_open
                />
            </For>
        </ul>
    }
}
