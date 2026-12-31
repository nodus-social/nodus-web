//! The part of a status that is content: warning, text, permalink, media and poll.
//!
//! Shared by both paints for the reason the media grid is: this markup used to be built
//! twice, and a class that exists on one paint and not the other is a difference nobody
//! chose. Everything a shared component may not touch — the viewer, the vote transport, the
//! reader's saved preference — arrives as a callback or as an initial state, and its absence
//! is a branch of this markup, never a second layout.
//!
//! Both paints share the same allowlist sanitiser ([`crate::html::prepared`]) so status
//! bodies and translations are sanitised and custom emoji are expanded in text nodes before
//! `inner_html` is set. The sanitised body carries the shared `nodus-status-body` class so
//! the theme can style its links without reaching the rest of the interface.

use leptos::prelude::*;
use nodus_client_core::model::{Attendance, MediaAttachment, Status};

use crate::media::{attachments_label, gates_whole_gallery};
use crate::media_grid::{GalleryMode, Picture};
use crate::mfm;

use self::permalink::StatusPermalink;
use self::place_event::{EventBlock, EventBlockProps, PlaceBlock, PlaceBlockProps};
use self::poll::{PollBlock, PollBlockProps};
use self::translate::Translation;
use super::preview::{PreviewCard, PreviewCardProps};
use super::quote::{QuoteCard, QuoteCardProps};

mod permalink;
mod place_event;
mod poll;
pub mod translate;

#[cfg(test)]
mod tests;

/// Content, media and poll of one status.
///
/// `interactive` is false on the server paint, where media has no viewer to open.
/// `revealed_init` carries the reader's saved preference, because reading it is storage and
/// this crate has none: the caller decides whether the veil starts open.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "a Leptos component receives its props by value; the body is one disclosure tree"
)]
pub fn StatusBody(
    /// The status whose content this is.
    status: Status,
    /// Opens the viewer on one picture; absent where nothing can be pressed.
    #[prop(optional)]
    on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
    /// Opens the quoted post inside the app; absent where the paint has no router.
    #[prop(optional)]
    on_open_quote: Option<Callback<String>>,
    /// Sends the picked options of a poll; absent where there is nowhere to send them.
    ///
    /// `optional_no_strip` because the caller decides per instance whether polls exist at
    /// all, and forwards its own `Option` unchanged rather than wrapping it.
    #[prop(optional_no_strip)]
    on_vote: Option<Callback<(String, Vec<usize>)>>,
    /// Sends the viewer's attendance answer for an event status (`None` clears it); absent
    /// where there is nowhere to send it or the reader is not signed in.
    #[prop(optional_no_strip)]
    on_attendance: Option<Callback<(String, Option<Attendance>)>>,
    /// Whether media offers a player or a gallery; false for the server paint.
    #[prop(default = true)]
    interactive: bool,
    /// Whether the reader already asked to see sensitive media.
    #[prop(default = false)]
    revealed_init: bool,
    /// The language the reader wants translations in, when this browser has no preference.
    #[prop(default = "en".to_owned())]
    target_language: String,
    /// Whether this status is compact on a feed card or opened on its own page.
    #[prop(default = GalleryMode::Compact)]
    gallery: GalleryMode,
) -> impl IntoView {
    // Per status, not global: a reader who opens one post's warning has not consented to the
    // next one, and the flag is a claim about this attachment set only.
    let (revealed, set_revealed) =
        signal(revealed_init || crate::sensitive::is_revealed(&status.id));
    let (translated, set_translated) = signal(Option::<Translation>::None);
    let (translating, set_translating) = signal(false);
    let (translation_error, set_translation_error) = signal(Option::<String>::None);
    let post_id = StoredValue::new(status.id.clone());
    // Which status the one automatic request was already sent for. Storing the id rather
    // than a `bool` keeps a recycled row from treating the previous post's attempt as its
    // own.
    let attempted = StoredValue::new(None::<String>);

    let gallery_sensitive = gates_whole_gallery(&status);
    let spoiler = StoredValue::new(status.spoiler_text.trim().to_owned());
    let warned = !status.spoiler_text.trim().is_empty();
    // A warning hides the post the same way sensitivity does. Leaving the text behind a
    // <details> while the media grid stayed below it showed the part most people use a
    // warning for before they had consented to it. When the status itself or every
    // attachment is sensitive, the whole gallery shares one reveal gate; mixed Misskey
    // posts let each sensitive tile carry its own reveal button.
    let hidden = move || gallery_sensitive && !revealed.get();
    let opened = move || !warned || revealed.get();

    let content = status.content.clone();
    let source = status.content_source.clone();
    let format = status.content_format.clone();
    let emojis = status.emojis.clone();
    let links = crate::links::hosts();
    let original_html = StoredValue::new(if format.as_deref() == Some("mfm") {
        mfm::render(source.as_deref().unwrap_or(&content), &emojis)
    } else {
        crate::html::prepared_with_hosts(&content, &emojis, &links)
    });
    let translated_for_body = translated;
    let body_html = StoredValue::new(move || {
        if let Some(translation) = translated_for_body.get() {
            return crate::html::prepared_with_hosts(&translation.content, &emojis, &links);
        }
        original_html.get_value()
    });
    let spoiler_text = StoredValue::new(move || {
        translated
            .get()
            .and_then(|translation| translation.spoiler)
            .unwrap_or_else(|| spoiler.get_value())
    });
    let spoiler_emojis = StoredValue::new(status.emojis.clone());

    let language = status.language.clone();
    let request_source = language.clone();
    // The browser's language wins once `translation::install()` has read it; before that
    // (and on the server) the caller's prop is the target.
    let target = Signal::derive(move || {
        crate::translation::target_language().unwrap_or_else(|| target_language.clone())
    });
    let has_text = !status.content.is_empty() || !status.spoiler_text.trim().is_empty();
    let can_translate = Signal::derive(move || {
        translate::can_translate(language.as_deref(), &target.get(), has_text)
    });
    let request_text = status.content.clone();
    let request_spoiler =
        (!status.spoiler_text.trim().is_empty()).then(|| status.spoiler_text.trim().to_owned());
    // One request for the card, whether the reader pressed Translate or the automatic switch
    // asked for it. Guarded here so two triggers racing cannot send two requests, and marks
    // this status as attempted for the automatic path.
    let request_translation = Callback::new(move |()| {
        if translating.get_untracked() || translated.get_untracked().is_some() {
            return;
        }
        attempted.set_value(Some(post_id.get_value()));
        translate::request(
            target.get_untracked(),
            request_text.clone(),
            request_spoiler.clone(),
            request_source.clone(),
            set_translated,
            set_translating,
            set_translation_error,
        );
    });
    let start_translation = Callback::new(move |()| {
        let id = post_id.get_value();
        if translated.get_untracked().is_some() {
            // Show original: remember the choice for this post so a reload does not bring
            // the translation back on its own.
            crate::translation::dismiss(&id);
            set_translated.set(None);
            set_translation_error.set(None);
            return;
        }
        if translating.get_untracked() {
            return;
        }
        // A manual Translate is a fresh request for this post, so the remembered original
        // no longer blocks either this request or a later automatic one.
        crate::translation::clear_dismissed(&id);
        request_translation.run(());
    });

    // Only the browser acts on the automatic switch: the server paint has no effects and the
    // global preference stays at its default until `translation::install()` runs after the
    // first mount.
    #[cfg(target_arch = "wasm32")]
    {
        Effect::new(move |_| {
            let id = post_id.get_value();
            let progress = if translating.get_untracked() {
                translate::TranslationProgress::InFlight
            } else if translated.get_untracked().is_some() {
                translate::TranslationProgress::Shown
            } else {
                translate::TranslationProgress::Idle
            };
            let wanted = translate::auto_wanted(
                crate::translation::auto_enabled() && can_translate.get(),
                crate::translation::is_dismissed(&id),
                progress,
                attempted.get_value().as_deref() == Some(id.as_str()),
            );
            if !wanted {
                return;
            }
            request_translation.run(());
        });
    }

    let attachments = status.media_attachments.clone();
    let items = Signal::derive(move || attachments.clone());
    let has_media = !status.media_attachments.is_empty();
    // A quote is drawn one level deep: `QuoteCard` never renders the quoted status's own
    // quote, so a payload that names another quote cannot recurse through the page.
    let quote = StoredValue::new(status.quote.as_deref().cloned());
    let veil_label = StoredValue::new(attachments_label(&status));
    let media_box = NodeRef::<leptos::html::Div>::new();
    let reveal_media = Callback::new(move |()| {
        crate::sensitive::reveal(&post_id.get_value());
        set_revealed.set(true);
        focus_first_media(media_box);
    });
    let poll = StoredValue::new(status.poll.clone());
    let preview_card = status.card.clone();
    let place = StoredValue::new(status.place.clone());
    let event = StoredValue::new(status.event.clone());
    let event_status_id = StoredValue::new(status.id.clone());

    view! {
        <Show when=move || warned>
            <div class="rounded-box bg-base-200 p-3">
                <p
                    class="text-sm font-medium"
                    inner_html=move || {
                        let text = spoiler_text.with_value(|text| text());
                        spoiler_emojis
                            .with_value(|emojis| crate::html::text_with_emojis(&text, emojis))
                    }
                ></p>
                <div class="mt-2 flex flex-wrap items-center gap-2">
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm"
                        on:click=move |_| {
                            let next = !revealed.get_untracked();
                            if next {
                                crate::sensitive::reveal(&post_id.get_value());
                            } else {
                                crate::sensitive::hide(&post_id.get_value());
                            }
                            set_revealed.set(next);
                        }
                    >
                        {move || if revealed.get() { "Hide content" } else { "Show content" }}
                    </button>
                    {translate::control(
                        can_translate,
                        translating,
                        translated,
                        translation_error,
                        start_translation,
                    )}
                </div>
                <Show when=move || revealed.get()>
                    // The body is block markup (`<p>` from the sanitiser), so it must not be
                    // painted inside a `<p>`: the parser would close that paragraph at the
                    // first block child, hoist the text out of the span, and a hydrated
                    // client would then look for the next marker beside the hoisted node.
                    <div class="nodus-status-body mt-2 whitespace-pre-line text-sm leading-relaxed">
                        <span inner_html=move || body_html.with_value(|html| html())></span>
                    </div>
                </Show>
            </div>
        </Show>
        <Show when=move || !warned>
            <div class="nodus-status-body whitespace-pre-line text-sm leading-relaxed">
                <span inner_html=move || body_html.with_value(|html| html())></span>
            </div>
            {translate::control(
                can_translate,
                translating,
                translated,
                translation_error,
                start_translation,
            )}
        </Show>

        <StatusPermalink url=status.url.clone()/>

        {preview_card.map(|card| PreviewCard(PreviewCardProps { card }))}

        <Show when=move || opened()>
            {move || {
                place
                    .with_value(|place| place.clone().map(|place| PlaceBlock(PlaceBlockProps { place })))
            }}

            {move || {
                event.with_value(|event| {
                    event.clone().map(|event| {
                        EventBlock(EventBlockProps {
                            status_id: event_status_id.get_value(),
                            event,
                            on_attendance,
                        })
                    })
                })
            }}

            <div node_ref=media_box>
                <Show when=move || has_media>
                    // Blurred *and* labelled: a blur alone leaves the reader guessing whether the
                    // hidden thing is a photo, a chart or a joke, which is worse than a warning.
                    // Keeping one MediaGrid mounted across reveal avoids unmount/remount layout
                    // shift; blurred tiles stay non-interactive so keyboard focus lands on
                    // SensitiveOverlay first and never dives behind the veil.
                    <div class="relative overflow-hidden rounded-box">
                        {grid(
                            items,
                            Signal::derive(hidden),
                            interactive,
                            on_open_media,
                            Signal::derive(move || revealed.get()),
                            gallery,
                        )}
                        <Show when=hidden>
                            <crate::media_grid::SensitiveOverlay
                                label=veil_label.get_value()
                                on_reveal=reveal_media
                            />
                        </Show>
                    </div>
                </Show>
            </div>

            {move || {
                poll.with_value(|poll| {
                    poll.clone()
                        .map(|poll| PollBlock(PollBlockProps { poll, on_vote }))
                })
            }}

            {move || {
                quote.with_value(|quote| {
                    quote
                        .clone()
                        .map(|quote| {
                            QuoteCard(QuoteCardProps {
                                quote,
                                on_open_media,
                                interactive,
                                on_open: on_open_quote,
                                revealed_init,
                            })
                        })
                })
            }}
        </Show>
    }
}

/// One attachment grid, with the viewer callback forwarded exactly as it arrived.
///
/// The props are built as a struct rather than through `view!` because `on_open` is optional:
/// its setter takes the bare callback, and a component that only has the option to forward
/// would have to invent one.
fn grid(
    items: Signal<Vec<MediaAttachment>>,
    hidden: Signal<bool>,
    interactive: bool,
    on_open: Option<Callback<(Vec<Picture>, usize)>>,
    revealed: Signal<bool>,
    gallery: GalleryMode,
) -> AnyView {
    crate::media_grid::MediaGrid(crate::media_grid::MediaGridProps {
        items,
        hidden,
        interactive,
        on_open,
        revealed,
        gallery,
    })
    .into_any()
}

/// Moves keyboard focus to the first revealed attachment control on the next animation frame
/// so uncensoring a sensitive image or gallery immediately highlights the first image.
pub(super) fn focus_first_media(container: NodeRef<leptos::html::Div>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;
        use wasm_bindgen::closure::Closure;

        let Some(window) = web_sys::window() else {
            return;
        };
        let cb = Closure::once_into_js(move || {
            let Some(node) = container.get_untracked() else {
                return;
            };
            let element: &web_sys::Element = node.as_ref();
            if let Ok(Some(target)) = element.query_selector("button, video, audio, a")
                && let Ok(html) = target.dyn_into::<web_sys::HtmlElement>()
            {
                let _ = html.focus();
            }
        });
        let _ = window.request_animation_frame(cb.unchecked_ref());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = container;
}
