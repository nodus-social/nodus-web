//! The rail cards, and the tray a reader builds them from.
//!
//! A card is a small read of the instance — what is trending, what arrived while the reader
//! was away, what the recommender suggests. They are drawn from data the caller hands over,
//! so the same component paints a server render (with whatever the page already knew) and a
//! hydrated one (with what the browser fetched), and neither has to know where it came from.
//!
//! While the editor is open every card grows a handle and a button that puts it back in the
//! tray, and the tray in the middle of the page lists every card with the rail it sits in.
//! That is the whole build loop: one list, two rails, one Save.

use leptos::prelude::*;
use nodus_client_core::model::CustomEmoji;

use crate::drag::start_drag;
use crate::session_style::{
    BannerRegionKind, LibraryPicture, ModuleKind, ModuleRail, NavLayout, NavPlacement,
    PlacedModule, StyleEditor, UploadRequest,
};

/// One line inside a card: a tag, a person, a post, a notification.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SidebarItem {
    /// The row's text, already plain (never HTML from a remote author).
    pub label: String,
    /// Custom emoji the label's author declared; the label itself stays plain text.
    #[serde(default)]
    pub emojis: Vec<CustomEmoji>,
    /// A short qualifier: use counts, a handle, a timestamp, an author.
    pub meta: String,
    /// Where the row goes when clicked.
    pub href: String,
    /// A picture, for rows that have one.
    pub avatar_url: Option<String>,
}

impl SidebarItem {
    /// A text row.
    #[must_use]
    pub fn new(label: impl Into<String>, meta: impl Into<String>, href: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            emojis: Vec::new(),
            meta: meta.into(),
            href: href.into(),
            avatar_url: None,
        }
    }

    /// The same row, with the author's custom emoji.
    #[must_use]
    pub fn with_emojis(mut self, emojis: Vec<CustomEmoji>) -> Self {
        self.emojis = emojis;
        self
    }

    /// The same row, with a picture.
    #[must_use]
    pub fn with_picture(mut self, avatar_url: impl Into<String>) -> Self {
        let avatar_url = avatar_url.into();
        self.avatar_url = (!avatar_url.is_empty()).then_some(avatar_url);
        self
    }
}

/// Everything the cards can show, keyed by the card that shows it.
///
/// Empty is a legitimate answer and each card says so in its own words: an instance with
/// nothing trending, a reader with no notifications, or a browser that has not fetched yet
/// are three different silences, and the caption is what tells them apart.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SidebarData {
    /// The public timeline.
    pub live_feed: Vec<SidebarItem>,
    /// The reader's own notifications, newest first.
    pub notifications: Vec<SidebarItem>,
    /// Tags in use on this instance.
    pub trending_tags: Vec<SidebarItem>,
    /// Accounts the instance points at.
    pub trending_users: Vec<SidebarItem>,
    /// Posts the instance is promoting.
    pub trending_posts: Vec<SidebarItem>,
    /// Links lifted from those posts.
    pub trending_links: Vec<SidebarItem>,
    /// Accounts the recommender suggests.
    pub recommended_accounts: Vec<SidebarItem>,
    /// Posts the recommender picked.
    pub recommended_posts: Vec<SidebarItem>,
}

impl SidebarData {
    /// The rows for one card.
    #[must_use]
    pub fn items(&self, kind: ModuleKind) -> &[SidebarItem] {
        match kind {
            ModuleKind::LiveFeed => &self.live_feed,
            ModuleKind::Notifications => &self.notifications,
            ModuleKind::TrendingTags => &self.trending_tags,
            ModuleKind::TrendingUsers => &self.trending_users,
            ModuleKind::TrendingPosts => &self.trending_posts,
            ModuleKind::TrendingLinks => &self.trending_links,
            ModuleKind::RecommendedAccounts => &self.recommended_accounts,
            ModuleKind::RecommendedPosts => &self.recommended_posts,
        }
    }

    /// Whether any card has something to show.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        ModuleKind::ALL
            .into_iter()
            .all(|kind| self.items(kind).is_empty())
    }
}

/// What a card says when it has nothing.
#[must_use]
pub fn empty_caption(kind: ModuleKind) -> &'static str {
    match kind {
        ModuleKind::LiveFeed => "Nothing has arrived yet. It will, as soon as anyone posts.",
        ModuleKind::Notifications => "Nothing new. Mentions and replies land here.",
        ModuleKind::TrendingTags => "Nothing is trending here yet.",
        ModuleKind::TrendingUsers => "No accounts to suggest right now.",
        ModuleKind::TrendingPosts => "Nothing is getting attention here yet.",
        ModuleKind::TrendingLinks => "No links shared yet.",
        ModuleKind::RecommendedAccounts => {
            "Follow a few people and the recommender will have something to suggest."
        }
        ModuleKind::RecommendedPosts => {
            "Reading a little is how the recommender learns what to pick."
        }
    }
}

/// One card in the rail.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one rail card: header, rows and empty caption are one component"
)]
pub fn SidebarModule(
    kind: ModuleKind,
    #[prop(into)] items: Signal<Vec<SidebarItem>>,
    #[prop(optional_no_strip)] editor: Option<StyleEditor>,
) -> impl IntoView {
    let editing = Memo::new(move |_| editor.is_some_and(StyleEditor::is_active));
    let rows = Memo::new(move |_| items.get());
    let id = kind.id();
    view! {
        <section
            class="rounded-box border border-base-300 bg-base-100 p-2 shadow-sm"
            data-rail-module=id
            draggable=move || editing.get().to_string()
            on:dragstart=move |event| {
                if let Some(edit) = editor && edit.is_active() {
                    start_drag(&event, kind.label());
                    edit.drag_module(kind);
                }
            }
            on:dragend=move |_| {
                if let Some(edit) = editor && edit.is_active() {
                    edit.drag_end();
                }
            }
            on:dragover=move |event| {
                if editing.get_untracked() {
                    event.prevent_default();
                }
            }
            on:drop=move |event| {
                if let Some(edit) = editor && edit.is_active() {
                    event.prevent_default();
                    edit.drop_on_module(kind);
                }
            }
        >
            <header class="mb-1 flex items-center gap-1">
                <Show when=move || editing.get()>
                    <span class="cursor-grab text-xs opacity-50" title="Drag to reorder">"⣿"</span>
                </Show>
                <h2 class="flex-1 truncate text-xs font-semibold tracking-wide opacity-60">
                    {kind.label()}
                </h2>
                <Show when=move || editing.get()>
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm"
                        title="Take this card off the rail"
                        on:click=move |_| {
                            if let Some(edit) = editor && edit.is_active() {
                                edit.remove_module(kind);
                            }
                        }
                    >
                        "✕"
                    </button>
                </Show>
            </header>
            <ul class="flex flex-col gap-1">
                <For
                    each=move || rows.get()
                    key=|item| (item.href.clone(), item.label.clone())
                    children=move |item| {
                        let picture = item.avatar_url.as_deref().map(crate::picture::avatar);
                        let still = item.avatar_url.as_deref().and_then(crate::picture::avatar_still);
                        let label = item.label.clone();
                        let emojis = item.emojis.clone();
                        let meta = item.meta.clone();
                        let has_meta = !item.meta.is_empty();
                        view! {
                            <li>
                                <a
                                    class="flex items-center gap-2 rounded-box p-1 text-sm transition hover:bg-base-300"
                                    href=item.href
                                    title=item.label
                                >
                                    {picture.map(|url| {
                                        view! {
                                            <crate::picture::Picture
                                                src=url
                                                still=still
                                                width=24
                                                height=24
                                                class="size-6 shrink-0 rounded-full object-cover"
                                                alt=label.clone()
                                            />
                                        }
                                    })}
                                    <span class="min-w-0 flex-1">
                                        <span class="block truncate">
                                            <crate::EmojiText text=label.clone() emojis=emojis/>
                                        </span>
                                        <Show when=move || has_meta>
                                            <span class="block truncate text-xs opacity-60">
                                                {meta.clone()}
                                            </span>
                                        </Show>
                                    </span>
                                </a>
                            </li>
                        }
                    }
                />
            </ul>
            <Show when=move || rows.get().is_empty()>
                <p class="px-1 py-2 text-xs opacity-60">{empty_caption(kind)}</p>
            </Show>
        </section>
    }
}

/// The middle of the editor: every card that exists, with the rail it lives in on one tap.
///
/// It is the dumping ground the editor page needs: the rails are where the cards live, so the
/// largest area of the screen is the best place to see what is not there, pick it up, put it
/// back, and say which side of the page it belongs to. Nothing here is a preview — each row
/// says what it reads and where it is right now.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one catalogue: cards, categories and the doors, each a row of the same list"
)]
pub fn ModuleTray(
    #[prop(into)] layout: Signal<Vec<PlacedModule>>,
    /// The navigation layout: its category cards are movable furniture like the cards are.
    #[prop(into)]
    nav: Signal<NavLayout>,
    /// Which rail currently holds the staff doors.
    #[prop(into)]
    staff_rail: Signal<ModuleRail>,
    /// Whether this reader has staff doors at all; a reader without them is not offered a
    /// way to move them.
    #[prop(default = false)]
    has_staff: bool,
    /// Present in the browser, where there is a draft to write into. A server render has
    /// none, so it paints the catalogue with the buttons disabled — the same tree either way.
    #[prop(optional_no_strip)]
    editor: Option<StyleEditor>,
) -> impl IntoView {
    // The list is the catalogue, not the placement: a row whose placement changed is the
    // same row, so `For` keeps it and the buttons below read the placement reactively.
    // Keying on the placement instead would rebuild the row — and its captured state would
    // then be a snapshot of the placement at the moment it was drawn.
    let placed = move |kind: ModuleKind| {
        layout
            .get()
            .iter()
            .find(|held| held.kind == kind)
            .map(|held| held.rail)
    };
    let editable = Signal::derive(move || editor.is_some_and(StyleEditor::is_active));
    view! {
        <section class="flex flex-col gap-4" data-module-tray="">
            <header class="flex flex-col gap-1">
                <h1 class="text-lg font-semibold">"This Page"</h1>
                <p class="text-sm opacity-70">
                    "Everything here is furniture you can move: drag a card or a category onto either rail, or use the two rail buttons. Nothing changes for anyone else until you Save."
                </p>
            </header>

            <h2 class="text-sm font-semibold tracking-wide opacity-70">"Cards"</h2>
            <ul class="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
                <For
                    each=move || ModuleKind::ALL
                    key=|kind| *kind
                    children=move |kind| {
                        let chosen = Signal::derive(move || placed(kind));
                        let (over, set_over) = signal(false);
                        let editable_card = editable;
                        view! {
                            <li
                                class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3 shadow-sm"
                                data-module-option=kind.id()
                                draggable=move || editable_card.get().to_string()
                                on:dragstart=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        start_drag(&event, kind.label());
                                        edit.drag_module(kind);
                                    }
                                }
                                on:dragend=move |_| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        edit.drag_end();
                                    }
                                }
                                on:dragover=move |event| {
                                    if editable_card.get_untracked() {
                                        event.prevent_default();
                                        set_over.set(true);
                                    }
                                }
                                on:dragleave=move |_| {
                                    if editable_card.get_untracked() {
                                        set_over.set(false);
                                    }
                                }
                                on:drop=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        event.prevent_default();
                                        set_over.set(false);
                                        edit.drop_on_module(kind);
                                    }
                                }
                            >
                                <div class="min-w-0">
                                    <h3 class="truncate text-sm font-semibold">{kind.label()}</h3>
                                    <p class="text-xs opacity-70">{kind.hint()}</p>
                                </div>
                                <Show when=move || over.get() && editable_card.get()>
                                    <p class="rounded-box bg-primary/15 px-2 py-1 text-xs" data-drop-says="">
                                        "Place in this card’s rail"
                                    </p>
                                </Show>
                                <div class="mt-auto flex flex-wrap items-center gap-2">
                                    <button
                                        type="button"
                                        class=move || {
                                            if chosen.get().is_some() {
                                                "btn btn-ghost btn-sm"
                                            } else {
                                                "btn btn-primary btn-sm"
                                            }
                                        }
                                        disabled=move || !editable.get()
                                        on:click=move |_| {
                                            if let Some(editor) = editor && editor.is_active() {
                                                editor.toggle_module(kind);
                                            }
                                        }
                                    >
                                        {move || if chosen.get().is_some() { "Take off" } else { "Add" }}
                                    </button>
                                    <Show when=move || chosen.get().is_some()>
                                        <span class="ml-auto flex items-center gap-1" data-module-rail-picker="">
                                            <RailButton kind=kind rail=ModuleRail::Left chosen=chosen editor=editor/>
                                            <RailButton kind=kind rail=ModuleRail::Right chosen=chosen editor=editor/>
                                        </span>
                                    </Show>
                                </div>
                            </li>
                        }
                    }
                />
            </ul>

            <h2 class="text-sm font-semibold tracking-wide opacity-70">"Navigation"</h2>
            <ul class="flex flex-col gap-2" data-tray-rails="">
                <For
                    each=move || nav.get().rails
                    key=|rail| rail.id.clone()
                    children=move |rail| {
                        let id = Signal::derive({
                            let id = rail.id.clone();
                            move || id.clone()
                        });
                        let label = Signal::derive({
                            let label = rail.label.clone();
                            move || label.clone()
                        });
                        let side = Signal::derive({
                            let side = rail.rail;
                            move || side
                        });
                        let entries = Signal::derive({
                            let id = rail.id.clone();
                            move || nav.get().items_of_rail(&id).len()
                        });
                        let (over, set_over) = signal(false);
                        view! {
                            <li
                                class="flex flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2 shadow-sm"
                                data-tray-rail=move || id.get()
                                draggable=move || editable.get().to_string()
                                on:dragstart=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        start_drag(&event, &label.get_untracked());
                                        edit.drag_rail(&id.get_untracked(), side.get_untracked());
                                    }
                                }
                                on:dragend=move |_| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        edit.drag_end();
                                    }
                                }
                                on:dragover=move |event| {
                                    if editable.get_untracked() {
                                        event.prevent_default();
                                        set_over.set(true);
                                    }
                                }
                                on:dragleave=move |_| {
                                    if editable.get_untracked() {
                                        set_over.set(false);
                                    }
                                }
                                on:drop=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        event.prevent_default();
                                        set_over.set(false);
                                        edit.drop_in_category(&id.get_untracked());
                                    }
                                }
                            >
                                <span class="cursor-grab select-none opacity-60" title="Drag this category to a rail">
                                    "\u{28FF}"
                                </span>
                                <span class="min-w-0 flex-1 truncate text-sm font-semibold">{move || label.get()}</span>
                                <span class="text-xs opacity-60">{move || format!("{} links", entries.get())}</span>
                                <Show when=move || over.get() && editable.get()>
                                    <span class="rounded-box bg-primary/15 px-2 py-1 text-xs" data-drop-says="">
                                        "Move to this category"
                                    </span>
                                </Show>
                                <span class="flex items-center gap-1">
                                    <RailSideButton
                                        side=ModuleRail::Left
                                        chosen=side
                                        label="left rail"
                                        editor=editor
                                        rail_id=id
                                    />
                                    <RailSideButton
                                        side=ModuleRail::Right
                                        chosen=side
                                        label="right rail"
                                        editor=editor
                                        rail_id=id
                                    />
                                </span>
                            </li>
                        }
                    }
                />
            </ul>

            <Show when=move || has_staff>
                <h2 class="text-sm font-semibold tracking-wide opacity-70">"Staff"</h2>
                <div
                    class="flex flex-wrap items-center gap-2 rounded-box border border-base-300 bg-base-100 p-2 shadow-sm"
                    data-tray-staff=""
                    draggable=move || editable.get().to_string()
                    on:dragstart=move |event| {
                        if let Some(edit) = editor && edit.is_active() {
                            start_drag(&event, "Staff");
                            edit.drag_staff();
                        }
                    }
                    on:dragend=move |_| {
                        if let Some(edit) = editor && edit.is_active() {
                            edit.drag_end();
                        }
                    }
                >
                    <span class="cursor-grab select-none opacity-60">"\u{28FF}"</span>
                    <span class="min-w-0 flex-1 truncate text-sm font-semibold">"Moderation and administration"</span>
                    <span class="flex items-center gap-1">
                        <StaffSideButton side=ModuleRail::Left chosen=staff_rail editor=editor/>
                        <StaffSideButton side=ModuleRail::Right chosen=staff_rail editor=editor/>
                    </span>
                </div>
            </Show>

            <h2 class="text-sm font-semibold tracking-wide opacity-70">"Hidden"</h2>
            <ul
                class="flex flex-col gap-1 rounded-box border border-dashed border-base-300 p-2"
                data-tray-hidden=""
                on:dragover=move |event| {
                    if editable.get_untracked() {
                        event.prevent_default();
                    }
                }
                on:drop=move |event| {
                    if let Some(edit) = editor && edit.is_active() {
                        event.prevent_default();
                        edit.drop_to_hidden();
                    }
                }
            >
                <For
                    each=move || {
                        nav.get()
                            .items_in(NavPlacement::Hidden)
                            .into_iter()
                            .cloned()
                            .collect::<Vec<_>>()
                    }
                    key=|item| item.id.clone()
                    children=move |item| {
                        let id = item.id.clone();
                        let name = item.label.clone();
                        view! {
                            <li
                                class="flex items-center gap-2 text-sm"
                                data-tray-hidden-item=id.clone()
                                draggable=move || editable.get().to_string()
                                on:dragstart=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        start_drag(&event, &name);
                                        edit.drag_nav_item(&id, None);
                                    }
                                }
                                on:dragend=move |_| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        edit.drag_end();
                                    }
                                }
                            >
                                <span class="cursor-grab select-none opacity-60">"\u{28FF}"</span>
                                <span class="min-w-0 flex-1 truncate">{item.label.clone()}</span>
                            </li>
                        }
                    }
                />
                <Show when=move || nav.get().items_in(NavPlacement::Hidden).is_empty()>
                    <li class="px-1 py-2 text-xs opacity-60">"Drop a link here to take it off the rail."</li>
                </Show>
            </ul>

            <p class="text-xs opacity-60">
                "Cards that read the instance work as soon as you add them. The two that ask the recommender need a minute of reading before they have anything to say. Settings stays on a rail: it is how you come back."
            </p>
        </section>
    }
}

/// One of the two rail buttons beside a category card in the tray.
#[component]
fn RailSideButton(
    side: ModuleRail,
    #[prop(into)] chosen: Signal<ModuleRail>,
    label: &'static str,
    #[prop(optional_no_strip)] editor: Option<StyleEditor>,
    #[prop(into)] rail_id: Signal<String>,
) -> impl IntoView {
    let editing = Signal::derive(move || editor.is_some_and(StyleEditor::is_active));
    view! {
        <button
            type="button"
            class=move || {
                if chosen.get() == side {
                    "btn btn-sm btn-active"
                } else {
                    "btn btn-sm btn-ghost"
                }
            }
            data-tray-rail-picker=side.id()
            disabled=move || !editing.get()
            title=format!("Put this category on the {label}")
            on:click=move |_| {
                if let Some(edit) = editor && edit.is_active() {
                    edit.set_nav_rail_side(&rail_id.get_untracked(), side);
                }
            }
        >
            {label}
        </button>
    }
}

/// The same button, for the one card the staff doors are.
#[component]
fn StaffSideButton(
    side: ModuleRail,
    #[prop(into)] chosen: Signal<ModuleRail>,
    #[prop(optional_no_strip)] editor: Option<StyleEditor>,
) -> impl IntoView {
    let editing = Signal::derive(move || editor.is_some_and(StyleEditor::is_active));
    view! {
        <button
            type="button"
            class=move || {
                if chosen.get() == side {
                    "btn btn-sm btn-active"
                } else {
                    "btn btn-sm btn-ghost"
                }
            }
            data-tray-staff-picker=side.id()
            disabled=move || !editing.get()
            title=format!("Put the staff doors on the {}", side.label())
            on:click=move |_| {
                if let Some(edit) = editor && edit.is_active() {
                    edit.set_staff_rail(side);
                }
            }
        >
            {side.label()}
        </button>
    }
}

/// One of the two rail buttons on a card: says where the card is, and moves it there.
#[component]
fn RailButton(
    kind: ModuleKind,
    rail: ModuleRail,
    #[prop(into)] chosen: Signal<Option<ModuleRail>>,
    #[prop(optional_no_strip)] editor: Option<StyleEditor>,
) -> impl IntoView {
    let editing = Signal::derive(move || editor.is_some_and(StyleEditor::is_active));
    view! {
        <button
            type="button"
            class=move || {
                if chosen.get() == Some(rail) {
                    "btn btn-sm btn-active"
                } else {
                    "btn btn-sm btn-ghost"
                }
            }
            title=format!("Put this card in the {}", rail.label())
            disabled=move || !editing.get()
            on:click=move |_| {
                if let Some(editor) = editor && editor.is_active() {
                    editor.set_module_rail(kind, rail);
                }
            }
        >
            {rail.label()}
        </button>
    }
}

/// The pictures the account already owns, laid out to drag from.
///
/// The editor used to offer one door — a file dialog — for every picture on the page, which
/// made the page feel like a form. The collection is the shelf the pictures come off: each
/// thumbnail is a [`crate::session_style::Dragged::Library`] payload, and a drop on a banner
/// place or a rail slot resolves it into a permanent address. The upload target at the end
/// keeps the old door open, and now also takes a file dropped straight onto it.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one tray: the promise, its rows and the upload door share one list"
)]
pub fn MediaTray(
    /// The account's own pictures, already thumbnailed by the browser.
    #[prop(into)]
    pictures: Signal<Vec<LibraryPicture>>,
    /// What to say while the collection is being read, or why it is not there.
    #[prop(into)]
    status: Signal<Option<String>>,
    /// The editor, which carries the drag and the placement door.
    #[prop(optional_no_strip)]
    editor: Option<StyleEditor>,
    /// What to do with a file dropped on the upload target.
    #[prop(optional_no_strip)]
    on_upload: Option<Callback<UploadRequest>>,
    /// The keyboard door: a click opens the same file chooser a drop would fill.
    #[prop(optional_no_strip)]
    on_upload_click: Option<Callback<()>>,
) -> impl IntoView {
    let editing = Signal::derive(move || editor.is_some_and(StyleEditor::is_active));
    // The banner a click promises to fill: the one the profile named on the way in, or the
    // top banner for an editor opened any other way.
    let click_region = move || {
        editor
            .and_then(StyleEditor::target_region)
            .map_or("the top banner", BannerRegionKind::target_label)
    };
    view! {
        <section
            class="flex flex-col gap-2"
            data-media-tray=""
            on:dragover=move |event| {
                if editing.get() {
                    event.prevent_default();
                }
            }
            on:drop=move |event| {
                if let Some(edit) = editor && edit.is_active() {
                    event.prevent_default();
                    // A picture dragged off the page lands back on the shelf it came from.
                    edit.drop_on_collection();
                }
            }
        >
            <header class="flex flex-col gap-1">
                <h1 class="text-lg font-semibold">"Your Pictures"</h1>
                <p class="text-sm opacity-70">
                    "Drag a picture onto a banner or a picture slot. A click puts it in "
                    {click_region}
                    ", for when a drag is not how you work. Drop a placed picture back here to take it off the page."
                </p>
            </header>
            <ul class="flex flex-wrap items-stretch gap-2" data-media-tray-items="">
                <For
                    each=move || pictures.get()
                    key=|picture| picture.id.clone()
                    children=move |picture| {
                        let dragged = picture.clone();
                        let clicked = picture.clone();
                        let name = picture.name.clone();
                        let title_name = picture.name.clone();
                        view! {
                            <li
                                class="size-24 overflow-hidden rounded-box border border-base-300 bg-base-200"
                                data-library-picture=picture.id.clone()
                                draggable=move || editing.get().to_string()
                                on:dragstart=move |event| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        start_drag(&event, &name);
                                        edit.drag_library(dragged.clone());
                                    }
                                }
                                on:dragend=move |_| {
                                    if let Some(edit) = editor && edit.is_active() {
                                        edit.drag_end();
                                    }
                                }
                            >
                                <button
                                    type="button"
                                    class="block size-full"
                                    title=move || format!("Place {title_name} in {}", click_region())
                                    disabled=move || !editing.get()
                                    on:click=move |_| {
                                        if let Some(edit) = editor && edit.is_active() {
                                            edit.place_library(clicked.clone());
                                        }
                                    }
                                >
                                    <img
                                        class="size-full object-cover"
                                        src=clicked.thumbnail.clone()
                                        alt=clicked.name.clone()
                                        draggable="false"
                                    />
                                </button>
                            </li>
                        }
                    }
                />
                <li
                    class="flex size-24 flex-col items-center justify-center gap-1 rounded-box border border-dashed border-base-300 p-1 text-center"
                    data-media-upload=""
                    on:dragover=move |event| {
                        if editing.get_untracked() {
                            event.prevent_default();
                        }
                    }
                    on:drop=move |event| {
                        if !editing.get_untracked() {
                            return;
                        }
                        event.prevent_default();
                        event.stop_propagation();
                        #[cfg(target_arch = "wasm32")]
                        if let Some(on_upload) = on_upload
                            && let Some(file) = first_dropped_file(&event)
                        {
                            read_dropped_file(file, on_upload);
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        let _ = on_upload;
                    }
                >
                    <button
                        type="button"
                        class="flex size-full flex-col items-center justify-center gap-1 text-xs"
                        disabled=move || !editing.get() || on_upload_click.is_none()
                        on:click=move |_| {
                            if editing.get_untracked()
                                && let Some(open) = on_upload_click
                            {
                                open.run(());
                            }
                        }
                    >
                        <span>"Upload"</span>
                    </button>
                </li>
            </ul>
            <Show when=move || status.get().is_some()>
                <p class="text-xs opacity-60" data-media-tray-status="">
                    {move || status.get().unwrap_or_default()}
                </p>
            </Show>
        </section>
    }
}

/// The first file in a drop, if the drop carried one.
#[cfg(target_arch = "wasm32")]
fn first_dropped_file(event: &web_sys::DragEvent) -> Option<web_sys::File> {
    event.data_transfer()?.files()?.get(0)
}

/// Read a dropped file and hand its bytes to the caller, which owns the upload.
#[cfg(target_arch = "wasm32")]
fn read_dropped_file(file: web_sys::File, on_upload: Callback<UploadRequest>) {
    use wasm_bindgen_futures::JsFuture;

    let name = file.name();
    let mime = file.type_();
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(buffer) = JsFuture::from(file.array_buffer()).await else {
            return;
        };
        on_upload.run(UploadRequest {
            name,
            mime,
            bytes: js_sys::Uint8Array::new(&buffer).to_vec(),
        });
    });
}

#[cfg(test)]
mod tests;
