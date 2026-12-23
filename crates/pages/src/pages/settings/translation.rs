//! The browser-local translation preference: whether posts translate themselves.
//!
//! The card reports a value and never reads or writes a browser; the caller owns the
//! switch and its storage. The per-post `Show original` choice is remembered in the same
//! browser, beside this switch.

use leptos::prelude::*;

use crate::components::panel::Panel;

/// Automatic post translation, with the per-post undo explained.
#[component]
pub fn TranslationCard(
    #[prop(into)] automatic: Signal<bool>,
    #[prop(optional_no_strip)] on_toggle: Option<Callback<bool>>,
) -> impl IntoView {
    view! {
        <Panel title="Translation">
            <label class="flex cursor-pointer items-center justify-between gap-4">
                <span class="text-sm">
                    "Automatically translate posts"
                    <span class="block text-xs opacity-60">
                        "Posts written in another language use this instance’s translation service. Choosing Show original on a post is remembered in this browser."
                    </span>
                </span>
                <input
                    type="checkbox"
                    class="toggle toggle-sm"
                    prop:checked=move || automatic.get()
                    disabled=on_toggle.is_none()
                    on:change=move |event| {
                        if let Some(on_toggle) = on_toggle {
                            on_toggle.run(event_target_checked(&event));
                        }
                    }
                />
            </label>
        </Panel>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::*;

    use super::{TranslationCard, TranslationCardProps};

    fn painted(on_toggle: Option<Callback<bool>>) -> String {
        Owner::new().with(|| {
            TranslationCard(TranslationCardProps {
                automatic: Signal::stored(false),
                on_toggle,
            })
            .to_html()
        })
    }

    #[test]
    fn the_card_names_the_switch_its_service_and_the_remembered_original() {
        let html = painted(None);
        assert!(html.contains("Automatically translate posts"), "{html}");
        assert!(
            html.contains("this instance’s translation service"),
            "{html}"
        );
        assert!(
            html.contains("Choosing Show original on a post is remembered"),
            "{html}"
        );
        assert!(html.contains("type=\"checkbox\""), "{html}");
    }

    #[test]
    fn the_switch_is_disabled_without_a_caller_that_can_store_it() {
        assert!(painted(None).contains("disabled"));
        let live = painted(Some(Callback::new(|_| {})));
        assert!(!live.contains("disabled"), "{live}");
    }
}
