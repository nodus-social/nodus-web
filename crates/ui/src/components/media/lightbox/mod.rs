//! The image viewer's chrome: the backdrop, the arrows, the caption and the count.
//!
//! Which picture is open and how the gallery moves is the caller's state; this module only
//! paints it. The gesture arithmetic stays with the caller too, because it needs the same
//! press/release bookkeeping the keyboard handler uses.

use leptos::prelude::*;

use super::grid::Picture;
use crate::icons::Icon;

/// The URLs the opened viewer should start loading.
///
/// Every picture that is not still behind a closed reveal gate, in gallery order, with
/// blanks, unsafe schemes and repeats dropped. The server paint has no loader; the browser
/// starts these detached so the markup stays identical and unrevealed media is not fetched.
#[must_use]
pub fn preload_sources(pictures: &[Picture]) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for picture in pictures.iter().filter(|picture| !picture.requires_reveal) {
        let url = picture.url.trim();
        if url.is_empty() || !crate::html::safe_url(url) || sources.iter().any(|seen| seen == url) {
            continue;
        }
        sources.push(url.to_owned());
    }
    sources
}

/// Starts the browser's loader for every preloadable picture when the viewer opens.
///
/// The detached images are held until the next gallery opens: dropping one before its
/// request settles lets the browser cancel it, and keeping them out of the document means
/// they never take part in layout.
#[cfg(target_arch = "wasm32")]
fn install_preload(open: Signal<bool>, preload: Signal<Vec<String>>) {
    let held = StoredValue::new(Vec::<web_sys::Element>::new());
    Effect::new(move |was_open: Option<bool>| {
        let now = open.get();
        if now && was_open != Some(true) {
            let urls = preload.get_untracked();
            held.update_value(|images| {
                for image in images.drain(..) {
                    let _ = image.remove_attribute("src");
                }
                let document = web_sys::window().and_then(|window| window.document());
                for url in urls {
                    if let Some(image) = document
                        .as_ref()
                        .and_then(|document| document.create_element("img").ok())
                    {
                        let _ = image.set_attribute("src", &url);
                        images.push(image);
                    }
                }
            });
        }
        now
    });
}

/// The server has no images to start loading; the view still calls one name in both builds.
#[cfg(not(target_arch = "wasm32"))]
fn install_preload(_open: Signal<bool>, _preload: Signal<Vec<String>>) {}

/// One picture, filling the screen.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one viewer overlay: the image, its gesture wiring and the controls are one dialog"
)]
pub fn Lightbox(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] url: Signal<String>,
    #[prop(into)] alt: Signal<String>,
    #[prop(into)] many: Signal<bool>,
    #[prop(into)] position: Signal<String>,
    #[prop(into)] swiped: Signal<bool>,
    #[prop(optional_no_strip)] on_close: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_previous: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_next: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_press: Option<Callback<(f64, f64)>>,
    #[prop(optional_no_strip)] on_move: Option<Callback<(f64, f64)>>,
    #[prop(optional_no_strip)] on_release: Option<Callback<(f64, f64)>>,
    #[prop(optional_no_strip)] on_cancel: Option<Callback<()>>,
    #[prop(optional_no_strip)] on_swipe_consumed: Option<Callback<()>>,
    #[prop(optional, into)] drag_offset: Option<Signal<f64>>,
    #[prop(optional, into)] dragging: Option<Signal<bool>>,
    /// Every image URL the gallery may prefetch once open; empty when nothing is known.
    #[prop(optional, into)]
    preload: Option<Signal<Vec<String>>>,
) -> impl IntoView {
    let panel_element = NodeRef::<leptos::html::Div>::new();
    let panel_for_focus = panel_element;
    let close = on_close.unwrap_or_else(|| Callback::new(|()| ()));

    crate::focus::install(
        open,
        Signal::derive(|| Some("nodus-lightbox-close".to_owned())),
        panel_for_focus,
    );
    install_preload(
        open,
        preload.unwrap_or_else(|| Signal::derive(Vec::<String>::new)),
    );

    view! {
        <Show when=move || open.get()>
            <div
                node_ref=panel_element
                class="modal modal-open cursor-zoom-out"
                role="dialog"
                aria-modal="true"
                aria-label="Image viewer"
                tabindex="-1"
                on:click=move |_| close.run(())
                on:keydown=move |event| {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(panel) = panel_for_focus.get() {
                        crate::focus::keydown(&event, &panel, close);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    let _ = event;
                }
            >
                <button
                    type="button"
                    id="nodus-lightbox-close"
                    class="btn btn-circle btn-sm absolute top-2 right-2 cursor-pointer"
                    aria-label="Close"
                    on:click=move |event| {
                        event.stop_propagation();
                        close.run(());
                    }
                >
                    <Icon icon=Icon::Close/>
                </button>
                <div
                    class="pointer-events-none absolute inset-0 flex items-center justify-center p-4"
                    role="presentation"
                >
                    <img
                        class="pointer-events-auto max-h-[92vh] max-w-[96vw] select-none touch-pan-y rounded-box object-contain will-change-transform"
                        class:cursor-grab=move || many.get() && !dragging.is_some_and(|d| d.get())
                        class:cursor-grabbing=move || many.get() && dragging.is_some_and(|d| d.get())
                        draggable="false"
                        style=move || {
                            let dx = drag_offset.map_or(0.0, |d| d.get());
                            let active = dragging.is_some_and(|d| d.get());
                            let opacity = (1.0 - (dx.abs() / 600.0).min(0.35)).max(0.65);
                            let transition = if active {
                                "none"
                            } else {
                                "transform 220ms cubic-bezier(0.22, 1, 0.36, 1), opacity 180ms ease-out"
                            };
                            format!(
                                "transform: translate3d({dx:.1}px, 0, 0); opacity: {opacity:.3}; transition: {transition};"
                            )
                        }
                        src=move || url.get()
                        alt=move || alt.get()
                        referrerpolicy="no-referrer"
                        on:pointerdown=move |event| {
                            event.stop_propagation();
                            #[cfg(target_arch = "wasm32")]
                            if let Some(target) = event.current_target()
                                && let Ok(el) = wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(target)
                            {
                                let _ = el.set_pointer_capture(event.pointer_id());
                            }
                            if let Some(on_press) = on_press {
                                on_press.run((
                                    f64::from(event.client_x()),
                                    f64::from(event.client_y()),
                                ));
                            }
                        }
                        on:pointermove=move |event| {
                            if let Some(on_move) = on_move {
                                on_move.run((
                                    f64::from(event.client_x()),
                                    f64::from(event.client_y()),
                                ));
                            }
                        }
                        on:pointerup=move |event| {
                            event.stop_propagation();
                            if let Some(on_release) = on_release {
                                on_release.run((
                                    f64::from(event.client_x()),
                                    f64::from(event.client_y()),
                                ));
                            }
                        }
                        on:pointercancel=move |_| {
                            if let Some(on_cancel) = on_cancel {
                                on_cancel.run(());
                            }
                        }
                        on:click=move |event| {
                            if swiped.get_untracked() {
                                if let Some(on_swipe_consumed) = on_swipe_consumed {
                                    on_swipe_consumed.run(());
                                }
                                event.stop_propagation();
                            }
                        }
                    />
                </div>

                <Show when=move || many.get()>
                    <button
                        type="button"
                        class="btn btn-circle btn-sm absolute top-1/2 left-2 -translate-y-1/2 cursor-pointer"
                        aria-label="Previous image"
                        on:click=move |event| {
                            event.stop_propagation();
                            if let Some(on_previous) = on_previous {
                                on_previous.run(());
                            }
                        }
                    >
                        "‹"
                    </button>
                    <button
                        type="button"
                        class="btn btn-circle btn-sm absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer"
                        aria-label="Next image"
                        on:click=move |event| {
                            event.stop_propagation();
                            if let Some(on_next) = on_next {
                                on_next.run(());
                            }
                        }
                    >
                        "›"
                    </button>
                    <p class="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-box bg-base-300/70 px-2 py-0.5 text-xs">
                        {move || position.get()}
                    </p>
                </Show>

                <Show when=move || !alt.get().is_empty()>
                    <p class="absolute top-3 left-1/2 max-w-[90vw] -translate-x-1/2 rounded-box bg-base-300/70 px-2 py-1 text-center text-xs text-balance">
                        {move || alt.get()}
                    </p>
                </Show>
            </div>
        </Show>
    }
}

#[cfg(test)]
mod tests;
