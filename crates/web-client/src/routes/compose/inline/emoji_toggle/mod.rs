//! The emoticon button's shell: the button is the view's, the picker under it is not.
//!
//! The document listeners that put the picker away on outside press or `Escape` are
//! `Closure`s, which are neither `Send` nor `Sync`, so they stay here beside the wrapper.

use leptos::prelude::*;
use nodus_pages::pages::compose::inline::emoji_toggle::EmojiToggleButton;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

type PointerListener = Closure<dyn FnMut(web_sys::Event)>;
type KeyListener = Closure<dyn FnMut(web_sys::KeyboardEvent)>;

thread_local! {
    /// Document listeners that dismiss the composer emoji picker on outside pointerdown or Escape.
    static POINTER_LISTENER: std::cell::RefCell<Option<PointerListener>> =
        const { std::cell::RefCell::new(None) };
    static KEY_LISTENER: std::cell::RefCell<Option<KeyListener>> =
        const { std::cell::RefCell::new(None) };
}

fn detach_listeners() {
    let Some(window) = web_sys::window() else {
        return;
    };
    POINTER_LISTENER.with(|slot| {
        if let Some(listener) = slot.borrow_mut().take() {
            let _ = window.remove_event_listener_with_callback_and_bool(
                "pointerdown",
                listener.as_ref().unchecked_ref(),
                true,
            );
        }
    });
    KEY_LISTENER.with(|slot| {
        if let Some(listener) = slot.borrow_mut().take() {
            let _ = window
                .remove_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref());
        }
    });
}

/// Opens the emoji picker, and closes it when the writer presses `Escape` or clicks elsewhere.
#[component]
pub(super) fn EmojiToggle(
    /// Whether the picker is showing.
    open: ReadSignal<bool>,
    /// Toggles it.
    set_open: WriteSignal<bool>,
    /// Disables the button while a post is in flight.
    busy: ReadSignal<bool>,
) -> impl IntoView {
    let host = NodeRef::<leptos::html::Div>::new();

    Effect::new(move |_| {
        let showing = open.get();
        if !showing {
            detach_listeners();
            return;
        }
        let Some(window) = web_sys::window() else {
            return;
        };
        let has_pointer = POINTER_LISTENER.with(|slot| slot.borrow().is_some());
        if !has_pointer {
            let listener =
                Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                    let Some(target) = event
                        .target()
                        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    else {
                        return;
                    };
                    let inside = host.get_untracked().is_some_and(|node| {
                        let root: web_sys::Element = node.unchecked_into();
                        root.contains(Some(&target))
                    });
                    let toggle = target
                        .closest("[data-emoji-toggle]")
                        .ok()
                        .flatten()
                        .is_some();
                    if !inside && !toggle {
                        set_open.set(false);
                    }
                });
            let _ = window.add_event_listener_with_callback_and_bool(
                "pointerdown",
                listener.as_ref().unchecked_ref(),
                true,
            );
            POINTER_LISTENER.with(|slot| *slot.borrow_mut() = Some(listener));
        }
        let has_key = KEY_LISTENER.with(|slot| slot.borrow().is_some());
        if !has_key {
            let listener = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
                move |event: web_sys::KeyboardEvent| {
                    if event.key() == "Escape" {
                        event.prevent_default();
                        event.stop_propagation();
                        set_open.set(false);
                        if let Some(node) = host.get_untracked() {
                            let root: web_sys::Element = node.unchecked_into();
                            if let Ok(Some(btn)) = root.query_selector("[data-emoji-toggle]")
                                && let Ok(html) = btn.dyn_into::<web_sys::HtmlElement>()
                            {
                                let _ = html.focus();
                            }
                        }
                    }
                },
            );
            let _ = window
                .add_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref());
            KEY_LISTENER.with(|slot| *slot.borrow_mut() = Some(listener));
        }
    });

    on_cleanup(detach_listeners);

    view! {
        // The emoticon sits with the counter, not with the compose-your-post row: it edits
        // the body, and the left group is about what kind of post this is.
        <nodus_ui::Anchor host=host>
            <EmojiToggleButton
                open=open
                busy=busy
                on_toggle=Callback::new(move |()| set_open.update(|showing| *showing = !*showing))
            />
            // Absolutely positioned so opening the picker does not push the bar taller and
            // move the button the writer just pressed.
            <nodus_editor::EmojiPanel
                open=open
                catalogue=crate::routes::compose::inline::emoji::catalogue()
            />
        </nodus_ui::Anchor>
    }
}
