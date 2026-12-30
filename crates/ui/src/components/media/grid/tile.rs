//! One attachment tile, including the `+N` overlay on the last painted tile.

use leptos::prelude::*;
use nodus_client_core::model::{MediaAttachment, MediaKind};

use super::{GalleryMode, MAX_ATTACHMENTS, Picture, SensitiveOverlay, gallery_for, veil};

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
    hidden: Signal<bool>,
    revealed: Signal<bool>,
    gallery: GalleryMode,
    on_open: Option<Callback<(Vec<Picture>, usize)>>,
) -> impl IntoView {
    let is_image = media.kind == MediaKind::Image;
    // A gallery opened on a post's own page paints every attachment, including the ones
    // below the fold and video posters, so switching or scrolling to one does not wait for
    // its request to start. A timeline card keeps only the tiles near the viewport.
    let loading = if gallery == GalleryMode::Full {
        "eager"
    } else {
        "lazy"
    };
    let kind = media.kind;
    let media_sensitive = media.sensitive;
    // Video and audio are played in place: a link that opens a tab is a worse answer than
    // a player, and the instance already served a poster frame for the video case.
    let plays = matches!(kind, MediaKind::Video | MediaKind::Gifv);
    let listens = kind == MediaKind::Audio;
    let id = StoredValue::new(media.id.clone());
    let tile_key = StoredValue::new(format!("media:{}", media.id));
    let (tile_revealed, set_tile_revealed) =
        signal(crate::sensitive::is_revealed(&tile_key.get_value()));
    let tile_ref = NodeRef::<leptos::html::Li>::new();
    let reveal_tile = Callback::new(move |()| {
        crate::sensitive::reveal(&tile_key.get_value());
        set_tile_revealed.set(true);
        focus_tile_media(tile_ref);
    });
    // Video, audio and unknown attachments stay on the host that served them; image
    // sources (previews and posters) go through the same-origin proxy when remote.
    let (source_url, set_source_url) = signal(super::direct_source(&media));
    let safe_href = move || {
        let href = source_url.get();
        crate::html::safe_url(&href).then_some(href)
    };
    let (preview, _) = signal(super::preview_source(&media).unwrap_or_default());
    let (source, set_source) = signal(super::preview_source(&media).unwrap_or_default());
    let (image_fell_back, set_image_fell_back) = signal(false);
    let (direct_fell_back, set_direct_fell_back) = signal(false);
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
    let is_blurred =
        move || hidden.get() || (media_sensitive && !revealed.get() && !tile_revealed.get());
    let needs_tile_overlay =
        move || !hidden.get() && media_sensitive && !revealed.get() && !tile_revealed.get();

    let veil_style = veil(true);
    let placeholder = StoredValue::new(crate::blurhash::placeholder_style(
        media.blurhash.as_deref().unwrap_or_default(),
    ));
    // A blurred tile paints only the veiled blurhash surface inside the exact same framed
    // box as an unblurred `<img>`/`<video>`, so the preview file is never fetched before
    // reveal and revealing never shifts layout. The veil filter sits on the inner layer so
    // it clips cleanly to the image rectangle and `<OverflowBadge>` / `<SensitiveOverlay>`
    // stay crisp and unblurred.
    let frame_box = StoredValue::new(crate::media::frame_box_style(&media));
    let veiled_surface_style = StoredValue::new({
        let placeholder = placeholder.get_value();
        if placeholder.is_empty() {
            veil_style.to_owned()
        } else {
            format!("{placeholder} {veil_style}")
        }
    });
    let has_placeholder = !placeholder.get_value().is_empty();
    let media_for_images = StoredValue::new(media.clone());
    let media_for_direct = StoredValue::new(media.clone());
    let (box_ratio, _) = signal(crate::media::style_for(media.meta_width, media.meta_height));
    let media_style = move || {
        let ratio = box_ratio.get();
        let placeholder = placeholder.get_value();
        if placeholder.is_empty() {
            ratio
        } else if ratio.is_empty() {
            placeholder
        } else {
            format!("{ratio} {placeholder}")
        }
    };

    view! {
        <li node_ref=tile_ref class="relative self-start overflow-hidden rounded-box">
            <Show when=move || is_image && is_blurred()>
                <div class="relative w-full overflow-hidden rounded-box bg-base-300">
                    <div
                        class="relative mx-auto max-h-[50rem] w-full overflow-hidden"
                        style=move || frame_box.get_value()
                    >
                        <div
                            class="h-full w-full bg-base-content/5"
                            style=move || veiled_surface_style.get_value()
                        ></div>
                    </div>
                    <Show when=move || { overflow.get() > 0 }>
                        <OverflowBadge overflow=overflow/>
                    </Show>
                    <Show when=needs_tile_overlay>
                        <SensitiveOverlay
                            label="Show attachment".to_owned()
                            on_reveal=reveal_tile
                        />
                    </Show>
                </div>
            </Show>
            <Show when=move || is_image && !is_blurred() && interactive>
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
                        open_gallery(items, &id.get_value(), hidden, revealed, on_open);
                    }
                >
                    <div class="relative w-full overflow-hidden rounded-box bg-base-300">
                        <img
                            class="mx-auto block h-auto max-h-[50rem] w-full object-contain"
                            style=media_style
                            src=move || source.get()
                            alt=move || description.get()
                            title=move || description.get()
                            width=move || width.get().map(|width| width.to_string())
                            height=move || height.get().map(|height| height.to_string())
                            loading=loading
                            decoding="async"
                            referrerpolicy="no-referrer"
                            on:load=clear_placeholder_on_load(
                                box_ratio.get_untracked(),
                                has_placeholder,
                            )
                            on:error=image_error_fallback(
                                source,
                                set_source,
                                image_fell_back,
                                set_image_fell_back,
                                media_for_images.get_value(),
                            )
                        />
                        <Show when=move || { overflow.get() > 0 }>
                            <OverflowBadge overflow=overflow/>
                        </Show>
                    </div>
                </button>
            </Show>
            <Show when=move || is_image && !is_blurred() && !interactive>
                <div class="relative w-full overflow-hidden rounded-box bg-base-300">
                    <img
                        class="mx-auto block h-auto max-h-[50rem] w-full object-contain"
                        style=media_style
                        src=move || source.get()
                        alt=move || description.get()
                        width=move || width.get().map(|width| width.to_string())
                        height=move || height.get().map(|height| height.to_string())
                        loading=loading
                        decoding="async"
                        referrerpolicy="no-referrer"
                        on:load=clear_placeholder_on_load(
                            box_ratio.get_untracked(),
                            has_placeholder,
                        )
                        on:error=image_error_fallback(
                            source,
                            set_source,
                            image_fell_back,
                            set_image_fell_back,
                            media_for_images.get_value(),
                        )
                    />
                    <Show when=move || { overflow.get() > 0 }>
                        <OverflowBadge overflow=overflow/>
                    </Show>
                </div>
            </Show>
            <Show when=move || plays && is_blurred()>
                <div class="relative w-full overflow-hidden rounded-box bg-base-300">
                    <div
                        class="relative mx-auto max-h-[50rem] w-full overflow-hidden"
                        style=move || frame_box.get_value()
                    >
                        <div
                            class="h-full w-full bg-base-content/5"
                            style=move || veiled_surface_style.get_value()
                        ></div>
                    </div>
                    <Show when=needs_tile_overlay>
                        <SensitiveOverlay
                            label="Show attachment".to_owned()
                            on_reveal=reveal_tile
                        />
                    </Show>
                </div>
            </Show>
            <Show when=move || plays && interactive && !is_blurred() && playing.get()>
                <video
                    class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                    style=move || format!("{} {}", box_ratio.get(), placeholder.get_value())
                    controls
                    autoplay
                    playsinline
                    preload="metadata"
                    poster=move || preview.get()
                    src=move || source_url.get()
                    aria-label=move || description.get()
                    on:error=direct_error_fallback(
                        source_url,
                        set_source_url,
                        direct_fell_back,
                        set_direct_fell_back,
                        media_for_direct.get_value(),
                    )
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
            <Show when=move || plays && interactive && !is_blurred() && !playing.get()>
                <button
                    type="button"
                    class="relative block w-full cursor-pointer rounded-box focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary focus-visible:ring-4 focus-visible:ring-inset focus-visible:ring-primary"
                    title="Play this video"
                    on:click=move |_| set_playing.set(true)
                >
                    <img
                        class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                        style=media_style
                        src=move || source.get()
                        alt=move || description.get()
                        width=move || width.get().map(|width| width.to_string())
                        height=move || height.get().map(|height| height.to_string())
                        loading=loading
                        decoding="async"
                        referrerpolicy="no-referrer"
                        on:load=clear_placeholder_on_load(
                            box_ratio.get_untracked(),
                            has_placeholder,
                        )
                        on:error=image_error_fallback(
                            source,
                            set_source,
                            image_fell_back,
                            set_image_fell_back,
                            media_for_images.get_value(),
                        )
                    />
                    <span class="absolute inset-0 flex items-center justify-center">
                        <span class="flex h-14 w-14 items-center justify-center rounded-full bg-base-100/80 text-xl">
                            "▶"
                        </span>
                    </span>
                </button>
            </Show>
            <Show when=move || plays && !interactive && !is_blurred()>
                <video
                    class="mx-auto block h-auto max-h-[50rem] w-full rounded-box bg-base-300 object-contain"
                    style=move || format!("{} {}", box_ratio.get(), placeholder.get_value())
                    controls
                    playsinline
                    preload="metadata"
                    loop
                    poster=move || preview.get()
                    src=move || source_url.get()
                    on:error=direct_error_fallback(
                        source_url,
                        set_source_url,
                        direct_fell_back,
                        set_direct_fell_back,
                        media_for_direct.get_value(),
                    )
                ></video>
            </Show>
            <Show when=move || listens && interactive && listening.get()>
                <audio
                    class="w-full"
                    controls
                    preload="metadata"
                    src=move || source_url.get()
                    on:error=direct_error_fallback(
                        source_url,
                        set_source_url,
                        direct_fell_back,
                        set_direct_fell_back,
                        media_for_direct.get_value(),
                    )
                ></audio>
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
                <audio
                    class="w-full"
                    controls
                    preload="metadata"
                    src=move || source_url.get()
                    on:error=direct_error_fallback(
                        source_url,
                        set_source_url,
                        direct_fell_back,
                        set_direct_fell_back,
                        media_for_direct.get_value(),
                    )
                ></audio>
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
                        open_gallery(items, &id.get_value(), hidden, revealed, on_open);
                    }
                >
                    <span aria-hidden="true">{move || format!("+{}", overflow.get())}</span>
                </button>
            </Show>
        </li>
    }
}

/// Moves keyboard focus to the revealed attachment control on the next animation frame.
fn focus_tile_media(tile: NodeRef<leptos::html::Li>) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast as _;
        use wasm_bindgen::closure::Closure;

        let Some(window) = web_sys::window() else {
            return;
        };
        let cb = Closure::once_into_js(move || {
            let Some(node) = tile.get_untracked() else {
                return;
            };
            let element: &web_sys::Element = node.as_ref();
            if let Some(html) = element
                .query_selector("button, video, audio, a")
                .ok()
                .flatten()
                .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = html.focus();
            }
        });
        let _ = window.request_animation_frame(cb.unchecked_ref());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = tile;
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

/// Swaps a broken image source to the proxied `remote_url` once, when one was retained.
///
/// The flag keeps a remote URL that also fails from re-triggering the handler forever.
fn image_error_fallback(
    current: ReadSignal<String>,
    set_current: WriteSignal<String>,
    fell_back: ReadSignal<bool>,
    set_fell_back: WriteSignal<bool>,
    media: MediaAttachment,
) -> impl Fn(leptos::ev::ErrorEvent) + 'static {
    move |_| {
        if fell_back.get_untracked() {
            return;
        }
        let source = current.get_untracked();
        if let Some(fallback) = super::image_fallback(&source, &media) {
            set_fell_back.set(true);
            set_current.set(fallback);
        }
    }
}

/// Swaps a failed video/audio source to the direct `remote_url` once, never through the
/// image proxy.
fn direct_error_fallback(
    current: ReadSignal<String>,
    set_current: WriteSignal<String>,
    fell_back: ReadSignal<bool>,
    set_fell_back: WriteSignal<bool>,
    media: MediaAttachment,
) -> impl Fn(leptos::ev::ErrorEvent) + 'static {
    move |_| {
        if fell_back.get_untracked() {
            return;
        }
        let source = current.get_untracked();
        if let Some(fallback) = super::direct_fallback(&source, &media) {
            set_fell_back.set(true);
            set_current.set(fallback);
        }
    }
}

/// Restores an image element's `style` to its layout shape once the real bytes load,
/// clearing any inline blurhash background image.
fn clear_placeholder_on_load(
    shape_only: String,
    has_placeholder: bool,
) -> impl Fn(leptos::ev::Event) + 'static {
    move |event: leptos::ev::Event| {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast as _;
            if !has_placeholder {
                return;
            }
            if let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            {
                if shape_only.is_empty() {
                    let _ = element.remove_attribute("style");
                } else {
                    let _ = element.set_attribute("style", &shape_only);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (&event, &shape_only, has_placeholder);
        }
    }
}

/// Opens the viewer with every picture, at the position belonging to this attachment.
///
/// Attachments behind a closed sensitive-media gate stay marked for deferred preload, so
/// opening a gallery on a safe attachment never fetches an unrevealed sensitive one.
fn open_gallery(
    items: Signal<Vec<MediaAttachment>>,
    media_id: &str,
    hidden: Signal<bool>,
    revealed: Signal<bool>,
    on_open: Option<Callback<(Vec<Picture>, usize)>>,
) {
    let Some(on_open) = on_open else { return };
    let all = items.get_untracked();
    let outer_hidden = hidden.get_untracked();
    let outer_revealed = revealed.get_untracked();
    let (pictures, position) = gallery_for(&all, media_id, |media| {
        !outer_hidden
            && (outer_revealed
                || !media.sensitive
                || crate::sensitive::is_revealed(&format!("media:{}", media.id)))
    });
    on_open.run((pictures, position));
}
