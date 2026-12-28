//! The administration sections and the sidebar that switches between them.
//!
//! Fourteen sections is past the five a view switcher can carry, so this is a sidebar list
//! of links rather than a tab strip (HIG `patterns/nav/view-switchers.html` and
//! `patterns/nav/tabs.html`). A list of links is not a composite widget: Tab and the
//! browser's own link order are the keyboard model, and no arrow-key handler is needed. The
//! current link carries `aria-current="page"`; there is no `role="tab"` and no selected
//! state to keep in step. Wide screens get the grouped list as a column beside the section;
//! below the breakpoint the same list collapses into a `<details>` disclosure, the way the
//! settings sidebar and the rail do on the same widths.

use leptos::prelude::*;

use super::Section;

/// A named group of sections in the administration sidebar.
///
/// The grouping follows what an operator is trying to find, not the order the sections
/// arrived in: what the instance is doing (`Operations`), who it talks to (`Federation`),
/// how it reads and answers content (`Content and conduct`), and what it accepts or carries
/// between instances (`Instance configuration`). The groups are data so the narrow and wide
/// paints draw the same order; a group with no served section is skipped rather than left
/// as a bare heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminGroup {
    /// Status and interface: counts, recorded actions, processes, and the API served.
    Operations,
    /// The peers this instance allows, forwards to, and still owes deliveries.
    Federation,
    /// How posts are read and judged, and what the instance publishes about both.
    Content,
    /// What sign-up refuses, and how this instance's policy travels.
    Configuration,
}

impl AdminGroup {
    pub const ALL: [Self; 4] = [
        Self::Operations,
        Self::Federation,
        Self::Content,
        Self::Configuration,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Operations => "Operations",
            Self::Federation => "Federation",
            Self::Content => "Content and conduct",
            Self::Configuration => "Instance configuration",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Operations => "operations",
            Self::Federation => "federation",
            Self::Content => "content",
            Self::Configuration => "configuration",
        }
    }
}

impl Section {
    /// The group this section is listed under.
    ///
    /// Overview, audit, system and protocol are what the instance did and what it serves, so
    /// they are read together. Allowed domains, relays and deliveries are one conversation
    /// with other servers. Scanners, replies, escalation, announcements and rules are how
    /// content is read, judged and answered. Mail domains and settings transfer are the two
    /// configuration levers that do not fit those stories.
    pub const fn group(self) -> AdminGroup {
        match self {
            Self::Overview | Self::Audit | Self::Topology | Self::Protocol => {
                AdminGroup::Operations
            }
            Self::Domains | Self::Relays | Self::Federation => AdminGroup::Federation,
            Self::Scanners
            | Self::Replies
            | Self::Escalation
            | Self::Announcements
            | Self::Rules => AdminGroup::Content,
            Self::Email | Self::SettingsTransfer => AdminGroup::Configuration,
        }
    }
}

/// The administration sidebar: grouped links on wide screens, a disclosure below them.
///
/// The same list is painted twice so each breakpoint gets the element its interaction
/// needs — a `<nav>` column and a `<details>` summary — and only one of them is displayed.
/// Only the wide copy claims `aria-current="page"`: the narrow summary already names the
/// section, and a second claim in the collapsed copy would make the page report two current
/// links to anything counting them.
#[component]
pub fn AdminNav(
    #[prop(into)] section: Signal<Section>,
    /// The section slugs the instance advertises, or `None` for all of them.
    #[prop(optional_no_strip)]
    shown: Option<Signal<Vec<String>>>,
    #[prop(optional_no_strip)] on_navigate: Option<Callback<Section>>,
) -> impl IntoView {
    let groups = Memo::new(move |_| {
        AdminGroup::ALL
            .into_iter()
            .filter_map(|group| {
                let sections = Section::ALL
                    .into_iter()
                    .filter(|item| {
                        item.group() == group
                            && shown.is_none_or(|shown| {
                                shown.get().iter().any(|slug| slug == item.slug())
                            })
                    })
                    .collect::<Vec<_>>();
                (!sections.is_empty()).then_some((group, sections))
            })
            .collect::<Vec<_>>()
    });

    let details_ref = NodeRef::<leptos::html::Details>::new();
    let close_mobile = Callback::new(move |()| {
        #[cfg(target_arch = "wasm32")]
        if let Some(details) = details_ref.get() {
            details.set_open(false);
        }
    });

    view! {
        <nav
            aria-label="Administration"
            class="hidden xl:sticky xl:top-4 xl:block rounded-box border border-base-300 bg-base-100 p-2 shadow-sm"
        >
            <div class="flex flex-col gap-3">{admin_links(groups, section, on_navigate, true, None)}</div>
        </nav>
        <details
            node_ref=details_ref
            class="rounded-box border border-base-300 bg-base-100 shadow-sm xl:hidden"
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                #[cfg(not(target_arch = "wasm32"))]
                let _ = &event;
                #[cfg(target_arch = "wasm32")]
                if event.key() == "Escape"
                    && let Some(details) = details_ref.get()
                    && details.open()
                {
                    event.prevent_default();
                    details.set_open(false);
                }
            }
        >
            <summary class="flex min-h-12 cursor-pointer items-center gap-2 px-3 py-2">
                <span class="text-sm font-semibold">"Administration sections"</span>
                <span class="badge badge-soft badge-sm ml-auto font-medium">{move || section.get().label()}</span>
            </summary>
            <div class="border-t border-base-200 p-2">
                {admin_links(groups, section, on_navigate, false, Some(close_mobile))}
            </div>
        </details>
    }
}

/// The grouped links, shared by the wide sidebar and the narrow disclosure.
///
/// `mark_current` is false for the collapsed copy; see [`AdminNav`] for why exactly one copy
/// owns the `aria-current` claim.
fn admin_links(
    groups: Memo<Vec<(AdminGroup, Vec<Section>)>>,
    section: Signal<Section>,
    on_navigate: Option<Callback<Section>>,
    mark_current: bool,
    on_select: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <For each=move || groups.get() key=|entry| entry.0.slug() let:entry>
            {
                let group = entry.0;
                view! {
                    <section>
                        <h2 class="px-2.5 pt-2 pb-1 text-xs font-semibold tracking-wide opacity-60">
                            {group.label()}
                        </h2>
                        <ul role="list" class="flex flex-col gap-0.5">
                            <For
                                each=move || {
                                    groups
                                        .get()
                                        .into_iter()
                                        .find(|(listed, _)| *listed == group)
                                        .map(|(_, sections)| sections)
                                        .unwrap_or_default()
                                }
                                key=|item| item.slug()
                                let:item
                            >
                                {
                                    let href = format!("/admin/{}", item.slug());
                                    view! {
                                        <li>
                                            <a
                                                href=href
                                                aria-current=move || {
                                                    (mark_current && section.get() == item)
                                                        .then_some("page")
                                                }
                                                class="flex min-h-11 items-center rounded-lg px-2.5 py-2 text-sm transition-colors hover:bg-base-200 xl:min-h-9 xl:py-1.5"
                                                class=("bg-primary/12", move || section.get() == item)
                                                class:text-primary=move || section.get() == item
                                                class:font-semibold=move || section.get() == item
                                                title=item.hint()
                                                on:click=move |event| {
                                                    if event.button() != 0
                                                        || event.meta_key()
                                                        || event.ctrl_key()
                                                        || event.shift_key()
                                                        || event.alt_key()
                                                    {
                                                        return;
                                                    }
                                                    if let Some(on_select) = on_select {
                                                        on_select.run(());
                                                    }
                                                    if let Some(on_navigate) = on_navigate {
                                                        event.prevent_default();
                                                        on_navigate.run(item);
                                                    }
                                                }
                                            >
                                                {item.label()}
                                            </a>
                                        </li>
                                    }
                                }
                            </For>
                        </ul>
                    </section>
                }
            }
        </For>
    }
}

#[cfg(test)]
mod tests;
