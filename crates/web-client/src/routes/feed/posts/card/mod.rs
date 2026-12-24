//! One recommended post, drawn by the shared card.
//!
//! The card itself lives in `nodus_pages::pages::feed::posts`; what stays here is the
//! part that is the browser's: reading the recommendation's HTML body as text, and
//! writing the impression when the card leaves the screen (D36).

use leptos::prelude::*;
use nodus_shared::PostItem;
use nodus_ui::media_grid::Picture;

use super::text::plain_text;
use crate::routes::format::relative_time;
use crate::state::bridge::{begin_impression, finish_impression};

/// A post card: who wrote it, what it says, and where to read the original.
#[component]
pub fn PostCard(
    item: PostItem,
    #[prop(optional_no_strip)] on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
) -> impl IntoView {
    let body = plain_text(&item.text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let age = relative_time(&item.published_at);
    // Feed cards draw the shared card without the client body seam, so the saved sensitive
    // preference must reach the shared body explicitly here too.
    let revealed = crate::routes::status::sensitive::reveals_automatically();
    let seen = Callback::new(begin_impression);
    // Unlike a `Callback`, a direct call survives the card's owner disposal.
    let item_id = item.item_id;
    on_cleanup(move || finish_impression(item_id));

    view! {
        <nodus_pages::pages::feed::posts::PostCard
            item=item
            body=body
            age=age
            on_seen=seen
            on_open_media=on_open_media
            revealed_init=revealed
        />
    }
}
