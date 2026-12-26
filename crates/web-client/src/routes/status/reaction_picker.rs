//! The full reaction picker under a status, reusing the composer's emoji picker.
//!
//! The server paint keeps the small palette fallback because it cannot mount a scripted
//! picker; the browser slots this component into the row instead.

use leptos::prelude::*;
use nodus_client_core::model::{CustomEmoji, Status};
use nodus_ui::icons::Icon;
use wasm_bindgen::JsCast as _;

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

/// The disclosure around the full picker.
///
/// Rendered as the row's dropdown area by `ReactionRow`: its summary is the `+` control,
/// and the native `<details>` open state drives whether the picker is mounted.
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
    let picked = Callback::new(move |key: String| {
        open.set(false);
        if let Some(node) = details.get_untracked() {
            let element: web_sys::Element = node.unchecked_into();
            if let Ok(details) = element.dyn_into::<web_sys::HtmlDetailsElement>() {
                details.set_open(false);
            }
        }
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
            <summary class="btn btn-ghost btn-sm h-8 min-h-8 px-2" aria-label="Add a reaction">
                <Icon icon=Icon::Plus/>
            </summary>
            <nodus_editor::EmojiPicker open=open catalogue=catalogue on_pick=picked/>
        </details>
    }
}
