//! The full reaction picker under a status, reusing the composer's emoji picker.
//!
//! The server paint keeps the small palette fallback because it cannot mount a scripted
//! picker; the browser slots this component into the row instead.

use leptos::prelude::*;
use nodus_client_core::model::{CustomEmoji, Status};
use nodus_ui::icons::Icon;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

/// The picker catalogue: instance emoji plus the status's and author's declared emoji,
/// with every shortcode qualified by the server that hosts it.
pub(super) fn catalogue_for(
    status: &Status,
    instance: &[CustomEmoji],
    instance_host: &str,
) -> Vec<CustomEmoji> {
    let status_host = status
        .account
        .acct
        .rsplit_once('@')
        .map(|(_, host)| host.trim().to_owned())
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| instance_host.to_owned());
    let instance = nodus_ui::emoji::qualified_catalogue(instance, instance_host);
    let declared: Vec<CustomEmoji> = status
        .account
        .emojis
        .iter()
        .chain(status.emojis.iter())
        .cloned()
        .collect();
    let declared = nodus_ui::emoji::qualified_catalogue(&declared, &status_host);
    nodus_ui::emoji::merge_catalogues(&instance, &declared)
}

type PointerListener = Closure<dyn FnMut(web_sys::Event)>;
type KeyListener = Closure<dyn FnMut(web_sys::KeyboardEvent)>;

/// The disclosure around the full picker.
///
/// Rendered as the row's dropdown area by `ReactionRow`: its summary is the `+` control,
/// and the native `<details>` open state drives whether the picker is mounted. Pressing
/// `Escape` or clicking anywhere outside closes the picker cleanly.
#[component]
pub(super) fn ReactionPicker(
    /// The custom emoji the picker offers beside its standard set.
    #[prop(into)]
    catalogue: Signal<Vec<CustomEmoji>>,
    /// Receives the picked Unicode emoji or `:shortcode:`.
    on_pick: Callback<String>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let details = NodeRef::<leptos::html::Details>::new();
    let pointer_listener = StoredValue::new_local(None::<PointerListener>);
    let key_listener = StoredValue::new_local(None::<KeyListener>);

    let detach = move || {
        let Some(window) = web_sys::window() else {
            return;
        };
        let _ = pointer_listener.try_update_value(|slot| {
            if let Some(listener) = slot.take() {
                let _ = window.remove_event_listener_with_callback_and_bool(
                    "pointerdown",
                    listener.as_ref().unchecked_ref(),
                    true,
                );
            }
        });
        let _ = key_listener.try_update_value(|slot| {
            if let Some(listener) = slot.take() {
                let _ = window.remove_event_listener_with_callback(
                    "keydown",
                    listener.as_ref().unchecked_ref(),
                );
            }
        });
    };

    let close_picker = move |refocus: bool| {
        open.set(false);
        if let Some(node) = details.get_untracked() {
            let element: web_sys::Element = node.unchecked_into();
            if let Ok(details_el) = element.dyn_into::<web_sys::HtmlDetailsElement>() {
                details_el.set_open(false);
                if refocus
                    && let Ok(Some(summary)) = details_el.query_selector("summary")
                    && let Ok(html) = summary.dyn_into::<web_sys::HtmlElement>()
                {
                    let _ = html.focus();
                }
            }
        }
    };

    Effect::new(move |_| {
        if !open.get() {
            detach();
            return;
        }
        let Some(window) = web_sys::window() else {
            return;
        };
        let already_pointer = pointer_listener.with_value(Option::is_some);
        if !already_pointer {
            let listener =
                Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                    let Some(target) = event
                        .target()
                        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    else {
                        return;
                    };
                    let inside = details.get_untracked().is_some_and(|node| {
                        let root: web_sys::Element = node.unchecked_into();
                        root.contains(Some(&target))
                    });
                    if !inside {
                        close_picker(false);
                    }
                });
            let _ = window.add_event_listener_with_callback_and_bool(
                "pointerdown",
                listener.as_ref().unchecked_ref(),
                true,
            );
            pointer_listener.set_value(Some(listener));
        }
        let already_key = key_listener.with_value(Option::is_some);
        if !already_key {
            let listener = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
                move |event: web_sys::KeyboardEvent| {
                    if event.key() == "Escape" {
                        event.prevent_default();
                        event.stop_propagation();
                        close_picker(true);
                    }
                },
            );
            let _ = window
                .add_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref());
            key_listener.set_value(Some(listener));
        }
    });

    on_cleanup(detach);

    let picked = Callback::new(move |key: String| {
        close_picker(false);
        on_pick.run(key);
    });

    view! {
        <details
            class="dropdown"
            node_ref=details
            on:toggle=move |event: leptos::ev::Event| {
                let Some(target) = event.target() else {
                    return;
                };
                if let Ok(details) = target.dyn_into::<web_sys::HtmlDetailsElement>() {
                    open.set(details.open());
                }
            }
        >
            <summary
                class="btn btn-ghost btn-sm h-8 min-h-8 px-2 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                aria-label="Add a reaction"
            >
                <Icon icon=Icon::Plus/>
            </summary>
            <nodus_editor::EmojiPicker open=open catalogue=catalogue on_pick=picked/>
        </details>
    }
}
