//! The settings sections and the sidebar that switches between them.
//!
//! The list mirrors Mastodon's own settings, and every section but the shell's own forms
//! names the capability it needs. A link is a promise that the page behind it works; drawing
//! one for a name the server never published is how a settings page fills with blank panels.
//!
//! Sixteen sections is past the five a view switcher can carry, so this is a sidebar list of
//! links rather than a tab strip (HIG `patterns/nav/view-switchers.html` and
//! `patterns/nav/tabs.html`). A list of links is not a composite widget: Tab and the
//! browser's own link order are the keyboard model, and no arrow-key handler is needed. The
//! current link carries `aria-current="page"`; there is no `role="tab"` and no selected
//! state to keep in step. Wide screens get the grouped list as a column beside the cards;
//! below the breakpoint the same list collapses into a `<details>` disclosure, the way the
//! rail becomes a menu on the same widths.

use leptos::prelude::*;

use crate::capabilities::{Capabilities, Feature};

/// One section of Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Account,
    Profile,
    Appearance,
    Notifications,
    Preferences,
    Filters,
    Muted,
    Blocked,
    DomainBlocks,
    Lists,
    FeaturedTags,
    Sessions,
    TwoFactor,
    Export,
    Media,
    Instance,
}

impl SettingsSection {
    pub const ALL: [Self; 16] = [
        Self::Account,
        Self::Profile,
        Self::Appearance,
        Self::Notifications,
        Self::Preferences,
        Self::Filters,
        Self::Muted,
        Self::Blocked,
        Self::DomainBlocks,
        Self::Lists,
        Self::FeaturedTags,
        Self::Sessions,
        Self::TwoFactor,
        Self::Export,
        Self::Media,
        Self::Instance,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Profile => "profile",
            Self::Appearance => "appearance",
            Self::Notifications => "notifications",
            Self::Preferences => "preferences",
            Self::Filters => "filters",
            Self::Muted => "muted",
            Self::Blocked => "blocked",
            Self::DomainBlocks => "domain-blocks",
            Self::Lists => "lists",
            Self::FeaturedTags => "featured-tags",
            Self::Sessions => "sessions",
            Self::TwoFactor => "two-factor",
            Self::Export => "export",
            Self::Media => "media",
            Self::Instance => "instance",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Profile => "Profile",
            Self::Appearance => "Appearance",
            Self::Notifications => "Notifications",
            Self::Preferences => "Preferences",
            Self::Filters => "Filters",
            Self::Muted => "Muted",
            Self::Blocked => "Blocked",
            Self::DomainBlocks => "Domain blocks",
            Self::Lists => "Lists",
            Self::FeaturedTags => "Featured tags",
            Self::Sessions => "Sessions",
            Self::TwoFactor => "Two-factor",
            Self::Export => "Export",
            Self::Media => "Media",
            Self::Instance => "Instance",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Account => "Who you are signed in as, and the other accounts this browser holds.",
            Self::Profile => "Your display name, bio, clock and media choices.",
            Self::Appearance => "Browser-local appearance preferences.",
            Self::Notifications => "Which events this instance should tell you about.",
            Self::Preferences => "Defaults for what you post and what you read.",
            Self::Filters => "Phrases that hide a post or put it behind a warning.",
            Self::Muted => "Accounts whose posts you never see.",
            Self::Blocked => "Accounts that cannot follow you or see your posts.",
            Self::DomainBlocks => "Servers whose accounts you do not see.",
            Self::Lists => "Curated timelines of accounts you follow.",
            Self::FeaturedTags => "Tags pinned to your profile.",
            Self::Sessions => "Browsers and apps signed in to your account.",
            Self::TwoFactor => "A second proof when you sign in.",
            Self::Export => "A copy of what this instance holds about you.",
            Self::Media => "Every picture you uploaded, and what still holds each one.",
            Self::Instance => "What this server says about itself, and this app’s settings.",
        }
    }

    /// The capability this section needs, or `None` for a form the shell itself provides.
    ///
    /// A `None` section claims no server surface at all: Account and Profile are the shell's
    /// own forms, Appearance holds browser-local preferences rather than per-account ones,
    /// and Instance is the public instance document every protocol serves. Those tabs are
    /// drawn on every server because hiding them would remove working forms. A `Some` gate
    /// is the name the server must publish; see [`Self::drawn`] for what a missing name means.
    #[must_use]
    pub const fn gate(self) -> Option<Feature> {
        match self {
            // Account, Profile, Appearance and Instance are the shell's own forms.
            // TODO(owner: backend): the published `tags` name means follow/unfollow of a
            // tag, not the featured-tags list; `featured_tags` is not published yet, so
            // FeaturedTags stays ungated too.
            Self::Account
            | Self::Profile
            | Self::Appearance
            | Self::Instance
            | Self::FeaturedTags => None,
            // The policy endpoint is published as `notification_settings`; a server that
            // omits the name gets the page's explanation instead of controls that cannot
            // save.
            Self::Notifications => Some(Feature::NotificationSettings),
            Self::Preferences => Some(Feature::Preferences),
            Self::Filters => Some(Feature::Filters),
            Self::Muted => Some(Feature::Mutes),
            Self::Blocked => Some(Feature::Blocks),
            Self::DomainBlocks => Some(Feature::DomainBlocks),
            Self::Lists => Some(Feature::Lists),
            Self::Sessions => Some(Feature::Sessions),
            Self::TwoFactor => Some(Feature::TwoFactor),
            Self::Export => Some(Feature::Exports),
            // The media library is a Nodus extension: it asks `GET|DELETE
            // /api/v1/media/library`, which Nodus publishes as `media_library`. Mastodon
            // and Misskey publish no such name, so the tab is drawn only where the
            // handshake names it.
            Self::Media => Some(Feature::MediaLibrary),
        }
    }

    /// Whether the strip offers this section as a tab.
    ///
    /// Every section but the Media library is offered: each one either names its gate or
    /// is a form this shell owns, and [`Self::drawn`] is the only filter left — a known
    /// answer that omits the name withholds the tab while the section keeps its address.
    /// The Media library stays reachable by direct address but is withdrawn from the strip.
    #[must_use]
    pub const fn offered(self) -> bool {
        !matches!(self, Self::Media)
    }

    /// Whether a paint with this answer should draw the section.
    ///
    /// The rule is the one every other door uses: no answer yet draws it, and an answer that
    /// omits the gate hides it. Hiding is the right failure for a settings tab — the page
    /// behind it would make a request this server has said it cannot answer.
    #[must_use]
    pub fn drawn(self, at: Option<&Capabilities>) -> bool {
        self.offered() && crate::capabilities::admits_feature(at, self.gate())
    }

    /// What a direct visit says when the server does not serve this section.
    ///
    /// The address is still real, so it gets the same sentence a missing page gets rather
    /// than a 404 or a blank tab.
    #[must_use]
    pub const fn absent(self) -> &'static str {
        match self {
            Self::Account | Self::Profile | Self::Appearance | Self::Instance => {
                "This instance does not serve this settings page."
            }
            Self::Notifications => "This instance does not publish notification settings.",
            Self::Preferences => "This instance does not serve posting preferences.",
            Self::Filters => "This instance does not serve filters.",
            Self::Muted => "This instance does not serve the mute list.",
            Self::Blocked => "This instance does not serve the block list.",
            Self::DomainBlocks => "This instance does not serve domain blocks.",
            Self::Lists => "This instance does not serve lists.",
            Self::FeaturedTags => "This instance does not serve featured tags.",
            Self::Sessions => "This instance does not serve a list of signed-in sessions.",
            Self::TwoFactor => "This instance does not serve two-factor authentication.",
            Self::Export => "This instance does not export account data.",
            Self::Media => "This instance does not serve a media library.",
        }
    }

    pub fn of(slug: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|section| section.slug() == slug)
            .unwrap_or(Self::Account)
    }
}

/// A named group of sections in the settings sidebar.
///
/// Sixteen flat rows are hard to scan, and the rail already answers the same problem with
/// titled cards. The groups are data so the narrow and wide paints draw the same order;
/// a group with no drawn section is skipped rather than left as a bare heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Account,
    Content,
    Security,
    Data,
    Server,
}

impl SettingsGroup {
    pub const ALL: [Self; 5] = [
        Self::Account,
        Self::Content,
        Self::Security,
        Self::Data,
        Self::Server,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Content => "Content",
            Self::Security => "Security",
            Self::Data => "Your data",
            Self::Server => "This server",
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Content => "content",
            Self::Security => "security",
            Self::Data => "data",
            Self::Server => "server",
        }
    }
}

impl SettingsSection {
    /// The group this section is listed under.
    pub const fn group(self) -> SettingsGroup {
        match self {
            Self::Account
            | Self::Profile
            | Self::Appearance
            | Self::Notifications
            | Self::Preferences => SettingsGroup::Account,
            Self::Filters
            | Self::Muted
            | Self::Blocked
            | Self::DomainBlocks
            | Self::Lists
            | Self::FeaturedTags => SettingsGroup::Content,
            Self::Sessions | Self::TwoFactor => SettingsGroup::Security,
            Self::Export | Self::Media => SettingsGroup::Data,
            Self::Instance => SettingsGroup::Server,
        }
    }
}

/// The settings sidebar: grouped links on wide screens, a disclosure below them.
///
/// The same list is painted twice so each breakpoint gets the element its interaction
/// needs — a `<nav>` column and a `<details>` summary — and only one of them is displayed.
/// Both copies mark the current section with `aria-current="page"`; the hidden one is not
/// exposed, so the duplicate costs a little markup and no confusion.
#[component]
pub fn SettingsNav(
    #[prop(into)] section: Signal<SettingsSection>,
    #[prop(optional_no_strip)] on_navigate: Option<Callback<SettingsSection>>,
) -> impl IntoView {
    let at = crate::capabilities::serves();
    let groups = Memo::new(move |_| {
        let at = at.get();
        SettingsGroup::ALL
            .into_iter()
            .filter_map(|group| {
                let sections = SettingsSection::ALL
                    .into_iter()
                    .filter(|item| {
                        item.group() == group && item.offered() && item.drawn(at.as_ref())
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
            aria-label="Settings"
            class="hidden xl:sticky xl:top-4 xl:block rounded-box border border-base-300 bg-base-100 p-2 shadow-sm"
        >
            <div class="flex flex-col gap-3">{settings_links(groups, section, on_navigate, None)}</div>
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
                <span class="text-sm font-semibold">"Settings sections"</span>
                <span class="badge badge-soft badge-sm ml-auto font-medium">{move || section.get().label()}</span>
            </summary>
            <div class="border-t border-base-200 p-2">
                {settings_links(groups, section, on_navigate, Some(close_mobile))}
            </div>
        </details>
    }
}

/// The grouped links, shared by the wide sidebar and the narrow disclosure.
fn settings_links(
    groups: Memo<Vec<(SettingsGroup, Vec<SettingsSection>)>>,
    section: Signal<SettingsSection>,
    on_navigate: Option<Callback<SettingsSection>>,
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
                                        .map_or_default(|(_, sections)| sections)
                                }
                                key=|item| item.slug()
                                let:item
                            >
                                {
                                    let href = format!("/settings/{}", item.slug());
                                    view! {
                                        <li>
                                            <a
                                                href=href
                                                aria-current=move || {
                                                    (section.get() == item).then_some("page")
                                                }
                                                class="flex min-h-11 items-center rounded-lg px-2.5 py-2 text-sm transition-colors hover:bg-base-200 xl:min-h-9 xl:py-1.5"
                                                class=("bg-primary/12", move || section.get() == item)
                                                class:text-primary=move || section.get() == item
                                                class:font-semibold=move || section.get() == item
                                                title=item.hint()
                                                on:click=move |event| {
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
