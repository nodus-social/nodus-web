//! The profile tab strip shared by signed-in, public, and resolving profiles.

use leptos::prelude::*;

/// The four profile sections, using the router's canonical tab vocabulary.
pub(super) use nodus_web::shared::router::ProfileTab as Tab;

/// All profile tabs in display order.
pub(super) const ALL: [Tab; 4] = [Tab::Posts, Tab::Media, Tab::Followers, Tab::Following];

/// Human label for one profile tab.
pub(super) const fn label(tab: Tab) -> &'static str {
    match tab {
        Tab::Posts => "Posts",
        Tab::Media => "Media",
        Tab::Followers => "Followers",
        Tab::Following => "Following",
    }
}

/// Whether the tab shows the post list (and therefore the filter bar).
pub(super) const fn shows_posts(tab: Tab) -> bool {
    matches!(tab, Tab::Posts | Tab::Media)
}

/// One profile tab strip, with an optional filter row beneath it.
#[component]
pub(super) fn ProfileTabs(
    /// The active tab, reading reactively so filter/tab synchronization stays in sync.
    #[prop(into)]
    tab: Signal<Tab>,
    /// The profile base path; each tab appends its own suffix.
    #[prop(into)]
    base_href: Signal<String>,
    /// Called when a tab is pressed inside the app. Absent leaves the anchor navigation.
    #[prop(optional_no_strip)]
    on_select: Option<Callback<Tab>>,
    /// The filter bar or height-reserving placeholder under the strip.
    #[prop(optional_no_strip)]
    below: Option<ChildrenFn>,
) -> impl IntoView {
    let below = StoredValue::new(below);
    view! {
        <nav
            class="tabs tabs-box flex flex-wrap gap-1 bg-base-200 p-1"
            role="tablist"
            aria-label="Profile sections"
        >
            {ALL.into_iter().map(|which| {
                let href = move || format!("{}{}", base_href.get(), which.suffix());
                let is_active = move || tab.get() == which;
                view! {
                    <a
                        href=href
                        role="tab"
                        class="tab min-h-10 rounded-lg px-3 text-sm font-medium transition-colors"
                        class:tab-active=is_active
                        aria-selected=move || is_active().to_string()
                        on:click=move |ev| {
                            if ev.button() == 0
                                && !ev.meta_key()
                                && !ev.ctrl_key()
                                && !ev.shift_key()
                                && !ev.alt_key()
                                && let Some(on_select) = on_select
                            {
                                on_select.run(which);
                            }
                        }
                    >
                        {label(which)}
                    </a>
                }
            }).collect_view()}
        </nav>
        {below.with_value(|below| below.as_ref().map(|below| below()))}
    }
}
