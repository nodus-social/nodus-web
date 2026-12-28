//! One attachment tile, including the `+N` overlay on the last painted tile.

use leptos::prelude::*;
use nodus_client_core::model::{MediaAttachment, MediaKind};

use super::{GalleryMode, MAX_ATTACHMENTS, Picture, gallery_for, veil};

/// One attachment.
///
/// The strings live in signals rather than locals because `Show`'s children closure must
/// be `Fn`: a `String` captured by value makes it `FnOnce`, and a signal is `Copy`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "a Leptos component receives its props by value; one tile owns its image, player and overlay states"
)]
pub(super) fn MediaTile(
    items: Signal<Vec<MediaAttachment>>,
    index: usize,
    media: MediaAttachment,
    interactive: bool,
    hidden: bool,
    revealed: bool,
    gallery: GalleryMode,
    on_open: Option<Callback<(Vec<Picture>, usize)>>,
) -> impl IntoView {
    let is_image = media.kind == MediaKind::Image;
    let kind = media.kind;
    // Video and audio are played in place: a link that opens a tab is a worse answer than
    // a player, and the instance already served a poster frame for the video case.
    let plays = matches!(kind, MediaKind::Video | MediaKind::Gifv);
    let listens = kind == MediaKind::Audio;
    let id = StoredValue::new(media.id.clone());
    let (url, _) = signal(media.url.clone().unwrap_or_default());
    let safe_href = move || {
        let href = url.get();
        crate::html::safe_url(&href).then_some(href)
    };
    let (preview, _) = signal(media.preview_url.clone().unwrap_or_default());
    let (source, _) = signal(media.preview_url.clone().unwrap_or_default());
    let (description, _) = signal(media.description.clone().unwrap_or_default());
    // The instance reports the original's size, and the preview keeps the same ratio, so
    // declaring it reserves the row before a byte arrives. Without it every image load
    // pushed the page down by its own height, which is what "the website jumps" means.
    let (width, _) = signal(media.meta_width);
    let (height, _) = signal(media.meta_height);
    // A `<video>` element owns a decoder from the moment it exists, even with
    // `preload="metadata"`, and a timeline of a hundred posts mounted a hundred of them:
    // the tab grew until scrolling stuttered. A video sits behind its poster until asked.
    let (playing, set_playing) = signal(false);
    let (listening, set_listening) = signal(false);
    // The last painted tile carries the count of attachments the grid did not paint. The
    // total includes every kind, so a mixed set still reports the number it holds.
    let overflow = Signal::derive(move || {
        if gallery == GalleryMode::Compact && index.saturating_add(1) == MAX_ATTACHMENTS {
            items.get().len().saturating_sub(MAX_ATTACHMENTS)
        } else {
            0
        }
    });
    let blurred = hidden || (media.sensitive && !revealed);

    let veil = veil(blurred);
    let placeholder = StoredValue::new(crate::blurhash::placeholder_style(
        media.blurhash.as_deref().unwrap_or_default(),
    ));
    // A blurred tile paints only the veiled blurhash box until revealed, so the preview
    // file is never fetched for content the reader has not asked to see.
    let reserved_box = StoredValue::new(crate::media::box_style(&media));
    let container_style = StoredValue::new({
        let placeholder = placeholder.get_value();
        if blurred {
            if placeholder.is_empty() {
                veil.to_owned()
            } else {
                format!("{placeholder} {veil}")
            }
        } else {
            placeholder
        }
    });
    let (box_ratio, _) = signal(crate::media::style_for(media.meta_width, media.meta_height));

    view! {
        <li class="relative self-start overflow-hidden rounded-box">
            <Show when=move || is_image && interactive>
                <button
                    type="button"
                    class="block w-full cursor-zoom-in rounded-box focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-primary"
                    on:click=move |event| {
                        // The DOM methods exist only on the browser target; the server
                        // never renders this branch (`interactive` is false there), so the
                        // event is merely unused in that build.
                        #[cfg(target_arch = "wasm32")]
                        {
                            event.prevent_default();
                            event.stop_propagation();
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = &event;
                        open_gallery(items, &id.get_value(), on_open);
                    }
                >
                    <div
                        class="relative w-full overflow-hidden rounded-box bg-base-300"
                        style=move || container_style.get_value()
                    >
                        <Show when=move || blurred>
                            <div style=move || reserved_box.get_value()></div>
                        </Show>
                        <Show when=move || !blurred>
                            <img
                                class="mx-auto block h-auto max-h-[50rem] w-full object-contain"
                                style=move || box_ratio.get()
                                src=move || source.get()
                                alt=move || description.get()
                                title=move || description.get()
                                width=move || width.get().map(|width| width.to_string())
                                height=move || height.get().map(|height| height.to_string())
                                loading="lazy"
                                decoding="async"
                                referrerpolicy="no-referrer"
                            />
                        </Show>
                        <Show when=move || { overflow.get() > 0 }>
                            <OverflowBadge overflow=overflow/>
                        </Show>
                    </div>
                </button>
            </Show>
            <Show when=move || is_image && !interactive>
                <div
                    class="relative w-full overflow-hidden rounded-box bg-base-300"
                    style=move || container_style.get_value()
                >
                    <Show when=move || blurred>
                        <div style=move || reserved_box.get_value()></div>
                    </Show>
                    <Show when=move || !blurred>
                        <img
                            class="mx-auto block h-auto max-h-[50rem] w-full object-contain"
                            style=move || box_ratio.get()
                            src=move || source.get()
                            alt=move || description.get()
                            width=move || width.get().map(|width| width.to_string())
                            height=move || height.get().map(|height| height.to_string())
                            loading="lazy"
                            decoding="async"
                            referrerpolicy="no-referrer"
                        />
                    </Show>
                    <Show when=move || { overflow.get() > 0 }>
                        <OverflowBadge overflow=overflow/>
                    </Show>
                </div>
            </Show>
            <Show when=move || plays && interactive && playing.get()>
                <video
                    class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                    style=move || format!("{} {} {}", box_ratio.get(), placeholder.get_value(), veil)
                    controls
                    autoplay
                    playsinline
                    preload="metadata"
                    poster=move || preview.get()
                    src=move || url.get()
                    aria-label=move || description.get()
                ></video>
                <p class="mt-1 flex flex-wrap gap-x-3 text-xs opacity-60">
                    <span>{move || description.get()}</span>
                    <a
                        class="link link-hover"
                        href=safe_href
                        target="_blank"
                        rel="nofollow noopener noreferrer"
                    >
                        "Open original"
                    </a>
                </p>
            </Show>
            <Show when=move || plays && interactive && !playing.get()>
                <button
                    type="button"
                    class="relative block w-full cursor-pointer rounded-box focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-primary"
                    title="Play this video"
                    on:click=move |_| set_playing.set(true)
                >
                    <img
                        class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                        style=move || format!("{} {} {}", box_ratio.get(), placeholder.get_value(), veil)
                        src=move || source.get()
                        alt=move || description.get()
                        width=move || width.get().map(|width| width.to_string())
                        height=move || height.get().map(|height| height.to_string())
                        loading="lazy"
                        decoding="async"
                        referrerpolicy="no-referrer"
                    />
                    <span class="absolute inset-0 flex items-center justify-center">
                        <span class="flex h-14 w-14 items-center justify-center rounded-full bg-base-100/80 text-xl">
                            "▶"
                        </span>
                    </span>
                </button>
            </Show>
            <Show when=move || plays && !interactive>
                <video
                    class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                    style=move || format!("{} {} {}", box_ratio.get(), placeholder.get_value(), veil)
                    controls
                    playsinline
                    preload="metadata"
                    loop
                    poster=move || preview.get()
                    src=move || url.get()
                ></video>
            </Show>
            <Show when=move || listens && interactive && listening.get()>
                <audio class="w-full" controls preload="metadata" src=move || url.get()></audio>
            </Show>
            <Show when=move || listens && interactive && !listening.get()>
                <button
                    type="button"
                    class="btn btn-outline btn-sm"
                    on:click=move |_| set_listening.set(true)
                >
                    "Play audio"
                </button>
            </Show>
            <Show when=move || listens && !interactive>
                <audio class="w-full" controls preload="metadata" src=move || url.get()></audio>
            </Show>
            <Show when=move || !is_image && !plays && !listens && interactive>
                <a
                    class="btn btn-ghost btn-sm w-full"
                    href=safe_href
                    target="_blank"
                    rel="nofollow noopener noreferrer"
                    referrerpolicy="no-referrer"
                >
                    {format!("Open {kind:?}")}
                </a>
            </Show>
            <Show when=move || { !is_image && !interactive && overflow.get() > 0 }>
                <OverflowBadge overflow=overflow/>
            </Show>
            <Show when=move || { !is_image && interactive && overflow.get() > 0 }>
                <button
                    type="button"
                    class="absolute inset-0 z-10 flex cursor-zoom-in items-center justify-center rounded-box bg-base-300/80 text-2xl font-semibold text-base-content focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-primary"
                    aria-label=move || format!("Open gallery, {} more attachments", overflow.get())
                    on:click=move |event| {
                        #[cfg(target_arch = "wasm32")]
                        {
                            event.prevent_default();
                            event.stop_propagation();
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = &event;
                        open_gallery(items, &id.get_value(), on_open);
                    }
                >
                    <span aria-hidden="true">{move || format!("+{}", overflow.get())}</span>
                </button>
            </Show>
        </li>
    }
}

/// The visible `+N` and the screen-reader wording carried by the fourth tile.
#[component]
fn OverflowBadge(overflow: Signal<usize>) -> impl IntoView {
    view! {
        <span class="pointer-events-none absolute inset-0 flex items-center justify-center bg-base-300/80 text-2xl font-semibold text-base-content">
            <span aria-hidden="true">{move || format!("+{}", overflow.get())}</span>
            <span class="sr-only">{move || format!("{} more attachments", overflow.get())}</span>
        </span>
    }
}

/// Opens the viewer with every picture, at the position belonging to this attachment.
fn open_gallery(
    items: Signal<Vec<MediaAttachment>>,
    media_id: &str,
    on_open: Option<Callback<(Vec<Picture>, usize)>>,
) {
    let Some(on_open) = on_open else { return };
    let all = items.get_untracked();
    let (pictures, position) = gallery_for(&all, media_id);
    on_open.run((pictures, position));
}
