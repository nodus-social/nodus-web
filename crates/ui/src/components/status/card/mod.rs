//! The whole status card, shared by the server paint and the client mount.
//!
//! A boost is unwrapped here rather than at the call site, because the wrapper carries an
//! empty body: the line above the card names who boosted, and everything below it is the
//! boosted status read from `reblog`.
//!
//! The card is one box of four parts — the header, the body, the action row and whatever the
//! client adds under it — so a paint cannot assemble three of them and forget the fourth.
//! What separates the paints is the press target around the body: on the client a press opens
//! the post unless it landed on something that owns its own click, and knowing that is
//! `web-sys`. The client therefore supplies its own wrapped body through `body`; a card this
//! component wraps itself only becomes a press target when `on_open` is present, so a static
//! paint draws the body plain rather than offering an affordance with nothing behind it.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::media_grid::{GalleryMode, Picture};
use crate::status_body::{StatusBody, StatusBodyProps};
use crate::status_footer::{ReactionTally, StatusFooter, StatusFooterProps};
use crate::status_header::{StatusHeader, StatusHeaderProps};

#[cfg(test)]
mod tests;

/// A status card: who wrote it, what it says, and what can be done with it.
///
/// The verbs take the status id; the open and reply callbacks take the post's thread
/// path, because the address bar keeps the handle address it was given. On the server all
/// callbacks are absent, so the verbs keep their boxes and drop only their affordance.
#[component]
pub fn StatusCard(
    /// The status to draw, boost wrapper or not.
    status: Status,
    /// How old the post is, already formatted.
    age: String,
    /// Where the author's profile lives.
    author_path: String,
    /// Where the thread lives.
    thread_path: String,
    /// Follows an address in the header.
    #[prop(optional)]
    on_navigate: Option<Callback<String>>,
    /// Opens the post from the body, with its thread path; absent when the body is static
    /// and draws plain.
    #[prop(optional)]
    on_open: Option<Callback<String>>,
    /// Boosts, or undoes the boost; absent when the instance has no boost verb.
    ///
    /// `optional_no_strip` keeps this an `Option` in the builder, because a client that
    /// knows the provider may pass `None` at run time — a plain `optional` would accept the
    /// callback and wrap it, leaving no way to say "this dialect cannot boost".
    #[prop(optional_no_strip)]
    on_boost: Option<Callback<String>>,
    /// Favourites, or removes the favourite.
    #[prop(optional_no_strip)]
    on_favourite: Option<Callback<String>>,
    /// Bookmarks, or removes the bookmark.
    #[prop(optional_no_strip)]
    on_bookmark: Option<Callback<String>>,
    /// Opens the thread from the action row, with its thread path.
    #[prop(optional_no_strip)]
    on_reply: Option<Callback<String>>,
    /// The client's own controls, drawn where the menu sits.
    #[prop(optional)]
    before_verbs: Option<ChildrenFn>,
    /// The client's own controls, drawn after the verbs.
    #[prop(optional)]
    after_verbs: Option<ChildrenFn>,
    /// Opens the viewer on one picture; absent where nothing can be pressed.
    #[prop(optional)]
    on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
    /// Sends the picked options of a poll; absent where there is nowhere to send them.
    #[prop(optional)]
    on_vote: Option<Callback<(String, Vec<usize>)>>,
    /// Whether media offers a player or a gallery; false for the server paint.
    #[prop(default = true)]
    interactive: bool,
    /// Whether the reader already asked to see sensitive media.
    #[prop(default = false)]
    revealed_init: bool,
    /// The client's body, already wrapped in the press target it needs.
    #[prop(optional)]
    body: Option<ChildrenFn>,
    /// The client's own addition under the action row, such as its transport error.
    #[prop(optional)]
    extra: Option<ChildrenFn>,
    /// The note's reactions, on a server that keeps a tally.
    #[prop(optional_no_strip)]
    reactions: Option<ReactionTally>,
    /// Sets the reader's reaction; absent when the instance cannot take one.
    #[prop(optional_no_strip)]
    on_react: Option<Callback<String>>,
    /// Removes the reader's reaction; absent when the instance cannot take one.
    #[prop(optional_no_strip)]
    on_unreact: Option<Callback<()>>,
    /// Why the reaction row offers no control, when the instance serves none.
    #[prop(optional_no_strip)]
    reactions_note: Option<String>,
    /// The client's full reaction picker, drawn instead of the palette fallback.
    #[prop(optional_no_strip)]
    picker: Option<ChildrenFn>,
    /// Whether the card keeps the compact four-tile media grid or shows its whole gallery.
    #[prop(default = GalleryMode::Compact)]
    gallery: GalleryMode,
) -> impl IntoView {
    // The line and the unwrapping are one decision: a boost shows the boosted status, so the
    // wrapper contributes its author's name and nothing else.
    let booster = status
        .reblog
        .as_ref()
        .map(|_| crate::display_handle(&status.account.acct));
    let inner = match status.reblog {
        Some(reblog) => *reblog,
        None => status,
    };
    let open_path = StoredValue::new(thread_path.clone());
    let edited = inner.edited_at.is_some();
    // Stored for the same reason `NotificationCard` stores its slots: the body of the card is
    // built once, and a captured `ChildrenFn` would have to be cloned out of a `Fn` closure.
    let body = StoredValue::new(body);
    let extra = StoredValue::new(extra);
    let picker = StoredValue::new(picker);

    view! {
        <li class="card border border-base-300 bg-base-100 shadow-sm">
            <div class="card-body gap-3 p-4">
                {booster.as_ref().map(|account| view! {
                    <p class="text-xs opacity-60">{format!("{account} boosted")}</p>
                })}
                {StatusHeader(StatusHeaderProps {
                    status: inner.clone(),
                    age,
                    author_path,
                    thread_path: thread_path.clone(),
                    on_navigate,
                })}

                // The whole body opens the post: reading it in place is the point of a
                // timeline, and reaching for the timestamp to do it is a second step nobody
                // wants. Without a callback there is nothing to open, so the body is a plain
                // wrapper and does not advertise a press.
                {body.with_value(|body| {
                    body.as_ref().map_or_else(
                        || {
                            let content = StatusBody(StatusBodyProps {
                                status: inner.clone(),
                                on_open_media,
                                on_open_quote: None,
                                on_vote,
                                interactive,
                                revealed_init,
                                target_language: "en".to_owned(),
                                gallery,
                            });
                            if let Some(on_open) = on_open {
                                let href = open_path.get_value();
                                view! {
                                    <div class="relative">
                                        <a
                                            href=href
                                            aria-label="Open post"
                                            class="absolute inset-0 z-0 rounded-box focus-visible:outline-2 focus-visible:outline-primary"
                                            on:click=move |event| {
                                                #[cfg(target_arch = "wasm32")]
                                                event.prevent_default();
                                                #[cfg(not(target_arch = "wasm32"))]
                                                let _ = &event;
                                                on_open.run(open_path.get_value());
                                            }
                                        >
                                            <span class="sr-only">"Open post"</span>
                                        </a>
                                        <div class="pointer-events-none relative z-10 [&_a]:pointer-events-auto [&_button]:pointer-events-auto [&_details]:pointer-events-auto [&_img]:pointer-events-auto [&_input]:pointer-events-auto [&_summary]:pointer-events-auto [&_video]:pointer-events-auto">
                                            {content}
                                        </div>
                                    </div>
                                }
                                .into_any()
                            } else {
                                view! { <div>{content}</div> }.into_any()
                            }
                        },
                        |children| children(),
                    )
                })}

                {StatusFooter(StatusFooterProps {
                    status: inner,
                    edited,
                    thread_path: Some(thread_path),
                    on_reply,
                    on_boost,
                    on_favourite,
                    on_bookmark,
                    before_verbs,
                    after_verbs,
                    reactions,
                    on_react,
                    on_unreact,
                    reactions_note,
                    picker: picker.with_value(std::clone::Clone::clone),
                })}
                {extra.with_value(|extra| extra.as_ref().map(|children| children()))}
            </div>
        </li>
    }
}

/// Whether a key event belongs to a control inside the body rather than to the row.
///
/// A link to a hashtag, a poll option and a picture button all have their own Enter, so
/// the row must not also open the post when one of them has focus.
fn key_from_control(event: &leptos::ev::KeyboardEvent) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;

        event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| {
                element
                    .closest("a, button, input, textarea, select, summary, video, audio")
                    .ok()
                    .flatten()
            })
            .is_some()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = event;
        false
    }
}
