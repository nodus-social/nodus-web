//! The whole status card, shared by the server paint and the client mount.
//!
//! A boost is unwrapped here rather than at the call site, because the wrapper carries an
//! empty body: the line above the card names who boosted and when, and everything below it
//! is the boosted status read from `reblog`.
//!
//! The card is one box of four parts — the header, the body, the action row and whatever the
//! client adds under it — so a paint cannot assemble three of them and forget the fourth.
//! The body stays selectable text: a press on a non-interactive area opens the post only
//! when nothing is selected and no control owns the press, while links, buttons, media and
//! the header timestamp keep their own destinations and keyboard access.

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::boost_group::BoostGroups;
use crate::icons::Icon;
use crate::media_grid::{GalleryMode, Picture};
use crate::status_body::{StatusBody, StatusBodyProps};
use crate::status_footer::{ReactionTally, StatusFooter, StatusFooterProps};
use crate::status_header::{StatusHeader, StatusHeaderProps};

impl StatusCardProps {
    /// Props for a read-only card: same layout and boxes, with every callback absent.
    ///
    /// Used by search, list timelines, notification rows, profile defaults, and the public
    /// status page so all read-only status cards share one props shape and one `<li>` tree.
    #[must_use]
    pub fn read_only(
        status: Status,
        age: String,
        boosted_age: Option<String>,
        gallery: GalleryMode,
    ) -> Self {
        Self::read_only_with_open(status, age, boosted_age, gallery, None)
    }

    /// Read-only props that still open the thread when the caller has a callback.
    #[must_use]
    pub fn read_only_with_open(
        status: Status,
        age: String,
        boosted_age: Option<String>,
        gallery: GalleryMode,
        on_open: Option<Callback<String>>,
    ) -> Self {
        let inner = status.reblog.as_deref().unwrap_or(&status);
        let author_path = crate::links::account_path(&inner.account.acct);
        let thread_path =
            crate::links::status_path(&inner.account.acct, &inner.id, inner.url.as_deref());
        Self {
            status,
            age,
            boosted_age,
            author_path,
            thread_path,
            on_navigate: None,
            on_open,
            on_boost: None,
            on_favourite: None,
            on_bookmark: None,
            on_reply: None,
            before_verbs: None,
            after_verbs: None,
            on_open_media: None,
            on_vote: None,
            interactive: false,
            revealed_init: false,
            body: None,
            extra: None,
            reactions: None,
            on_react: None,
            on_unreact: None,
            reactions_note: None,
            picker: None,
            gallery,
            is_thread_focal: false,
        }
    }
}

#[cfg(test)]
mod tests;

/// A status card: who wrote it, what it says, and what can be done with it.
///
/// The verbs take the status id; the open and reply callbacks take the post's thread
/// path, because the address bar keeps the handle address it was given. On the server all
/// callbacks are absent, so the verbs keep their boxes and drop only their affordance.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "the shared card assembles header, boost/reply attribution, selectable body and footer"
)]
pub fn StatusCard(
    /// The status to draw, boost wrapper or not.
    status: Status,
    /// How old the post is, already formatted.
    age: String,
    /// How old the boost is, already formatted; absent when the card is not a boost or no
    /// clock was lent. Shown on the attribution line above the boosted post.
    #[prop(optional_no_strip)]
    boosted_age: Option<String>,
    /// Where the author's profile lives.
    author_path: String,
    /// Where the thread lives.
    thread_path: String,
    /// Follows an address in the header.
    #[prop(optional)]
    on_navigate: Option<Callback<String>>,
    /// Opens the post from the body, with its thread path; absent when the body is static
    /// and draws plain.
    #[prop(optional_no_strip)]
    on_open: Option<Callback<String>>,
    /// Boosts, or undoes the boost; absent when the instance has no boost verb.
    ///
    /// `optional_no_strip` keeps this an `Option` in the builder, because a client that
    /// knows the provider may pass `None` at run time — a plain `optional` would accept the
    /// callback and wrap it, leaving no way to say "this dialect cannot boost".
    #[prop(optional_no_strip)]
    on_boost: Option<Callback<String>>,
    /// Favourites, or removes the favourite.
    #[prop(optional_no_strip)]
    on_favourite: Option<Callback<String>>,
    /// Bookmarks, or removes the bookmark.
    #[prop(optional_no_strip)]
    on_bookmark: Option<Callback<String>>,
    /// Opens the thread from the action row, with its thread path.
    #[prop(optional_no_strip)]
    on_reply: Option<Callback<String>>,
    /// The client's own controls, drawn where the menu sits.
    #[prop(optional)]
    before_verbs: Option<ChildrenFn>,
    /// The client's own controls, drawn after the verbs.
    #[prop(optional)]
    after_verbs: Option<ChildrenFn>,
    /// Opens the viewer on one picture; absent where nothing can be pressed.
    #[prop(optional)]
    on_open_media: Option<Callback<(Vec<Picture>, usize)>>,
    /// Sends the picked options of a poll; absent where there is nowhere to send them.
    #[prop(optional)]
    on_vote: Option<Callback<(String, Vec<usize>)>>,
    /// Whether media offers a player or a gallery; false for the server paint.
    #[prop(default = true)]
    interactive: bool,
    /// Whether the reader already asked to see sensitive media.
    #[prop(default = false)]
    revealed_init: bool,
    /// The client's body content, rendered inside the selectable body wrapper.
    #[prop(optional)]
    body: Option<ChildrenFn>,
    /// The client's own addition under the action row, such as its transport error.
    #[prop(optional)]
    extra: Option<ChildrenFn>,
    /// The note's reactions, on a server that keeps a tally.
    #[prop(optional_no_strip)]
    reactions: Option<ReactionTally>,
    /// Sets the reader's reaction; absent when the instance cannot take one.
    #[prop(optional_no_strip)]
    on_react: Option<Callback<String>>,
    /// Removes the reader's reaction; absent when the instance cannot take one.
    #[prop(optional_no_strip)]
    on_unreact: Option<Callback<()>>,
    /// Why the reaction row offers no control, when the instance serves none.
    #[prop(optional_no_strip)]
    reactions_note: Option<String>,
    /// The client's full reaction picker, drawn instead of the palette fallback.
    #[prop(optional_no_strip)]
    picker: Option<ChildrenFn>,
    /// Whether the card keeps the compact four-tile media grid or shows its whole gallery.
    #[prop(default = GalleryMode::Compact)]
    gallery: GalleryMode,
    /// Whether this card is the focal post of its own thread, where a reply indicator would
    /// only describe the page the reader is already on.
    #[prop(default = false)]
    is_thread_focal: bool,
) -> impl IntoView {
    // The line and the unwrapping are one decision: a boost shows the boosted status, so the
    // wrapper contributes its author's name and the boost's age, and the header below keeps
    // the boosted post's own age.
    let boost_meta = status.reblog.as_ref().map(|_| {
        let handle = crate::display_handle(&status.account.acct);
        let path = crate::links::account_path(&status.account.acct);
        (handle, path, status.created_at.clone())
    });
    let boost_age_text = boosted_age.unwrap_or_default().trim().to_owned();
    let row_id = status.id.clone();
    let inner = match status.reblog {
        Some(reblog) => *reblog,
        None => status,
    };
    let boost_original_id = inner.id.clone();
    let boost_groups = use_context::<Signal<BoostGroups>>();
    let open_path = StoredValue::new(thread_path.clone());
    let shows_reply_line = inner.in_reply_to_id.is_some() && !is_thread_focal;
    let edited = inner.edited_at.is_some();
    // Stored for the same reason `NotificationCard` stores its slots: the body of the card is
    // built once, and a captured `ChildrenFn` would have to be cloned out of a `Fn` closure.
    let body = StoredValue::new(body);
    let extra = StoredValue::new(extra);
    let picker = StoredValue::new(picker);

    view! {
        <li
            class="card border border-base-300 bg-base-100 shadow-sm [contain:layout_style]"
            data-status-id=row_id
        >
            <div class="card-body gap-3 p-4">
                {move || {
                    let Some((handle, path, created_at)) = boost_meta.clone() else {
                        return ().into_any();
                    };
                    let group = boost_groups.and_then(|groups| {
                        let current = groups.get();
                        current.get(&boost_original_id).cloned()
                    });
                    if let Some(group) = group.filter(crate::boost_group::BoostGroup::is_multi) {
                        let count = group.len();
                        let title = format!("Boosted by {count} people");
                        let summary = if boost_age_text.is_empty() {
                            title.clone()
                        } else {
                            format!("{title} · {boost_age_text}")
                        };
                        let summary_prefix = format!("{title} · ");
                        let members = group.members;
                        return view! {
                            <details class="text-xs opacity-60" data-boost-group="">
                                <summary class="inline-flex w-fit cursor-pointer select-none items-center gap-1 rounded-sm hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary">
                                    <span
                                        data-relative-age=""
                                        data-created-at=created_at
                                        data-age-prefix=summary_prefix
                                    >{summary}</span>
                                </summary>
                                <ul class="mt-1 flex flex-col gap-0.5 border-l-2 border-base-300 pl-2">
                                    {members.into_iter().map(|member| {
                                        let path = crate::links::account_path(&member.account.acct);
                                        let handle = crate::display_handle(&member.account.acct);
                                        view! {
                                            <li data-boost-member=member.status_id>
                                                <a
                                                    class="rounded-sm hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                                                    href=path
                                                >{handle}</a>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            </details>
                        }
                        .into_any();
                    }
                    let age_line = if boost_age_text.is_empty() {
                        " boosted".to_owned()
                    } else {
                        format!(" boosted {boost_age_text}")
                    };
                    view! {
                        <p class="text-xs opacity-60">
                            <a
                                class="rounded-sm hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                                href=path
                            >{handle}</a><span
                                data-relative-age=""
                                data-created-at=created_at
                                data-age-prefix=" boosted "
                            >{age_line}</span>
                        </p>
                    }
                    .into_any()
                }}
                {shows_reply_line.then(|| view! {
                    <a
                        class="inline-flex w-fit items-center gap-1 text-xs leading-none opacity-60 hover:text-base-content hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                        href=thread_path.clone()
                        data-reply-indicator=""
                        aria-label="Replying to a post"
                        title="Replying to a post"
                        on:click=move |event| follow_reply_line(&event, open_path, on_navigate)
                    >
                        <Icon icon=Icon::Reply class="size-3.5 shrink-0"/>
                        <span>"Replying to a post"</span>
                    </a>
                })}
                {StatusHeader(StatusHeaderProps {
                    status: inner.clone(),
                    age,
                    author_path,
                    thread_path: thread_path.clone(),
                    on_navigate,
                })}

                // The body stays selectable: a press on plain text opens the post only when
                // nothing is being selected and no control inside owns the press.
                {body.with_value(|body| {
                    let content = body.as_ref().map_or_else(
                        || {
                            StatusBody(StatusBodyProps {
                                status: inner.clone(),
                                on_open_media,
                                on_open_quote: None,
                                on_vote,
                                on_attendance: None,
                                interactive,
                                revealed_init,
                                target_language: "en".to_owned(),
                                gallery,
                            })
                            .into_any()
                        },
                        |children| children(),
                    );
                    let body_class = if on_open.is_some() {
                        "select-text cursor-pointer"
                    } else {
                        "select-text"
                    };
                    view! {
                        <div
                            class=body_class
                            data-status-body=""
                            on:click=move |event| {
                                follow_body_click(&event, &open_path.get_value(), on_open);
                            }
                        >
                            {content}
                        </div>
                    }
                    .into_any()
                })}

                {StatusFooter(StatusFooterProps {
                    status: inner,
                    edited,
                    thread_path: Some(thread_path),
                    on_reply,
                    on_boost,
                    on_favourite,
                    on_bookmark,
                    before_verbs,
                    after_verbs,
                    reactions,
                    on_react,
                    on_unreact,
                    reactions_note,
                    picker: picker.with_value(std::clone::Clone::clone),
                })}
                {extra.with_value(|extra| extra.as_ref().map(|children| children()))}
            </div>
        </li>
    }
}

/// Follows a link inside the shared card when the app has a navigation callback.
fn follow_reply_line(
    event: &leptos::ev::MouseEvent,
    path: StoredValue<String>,
    on_navigate: Option<Callback<String>>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    let Some(on_navigate) = on_navigate else {
        return;
    };
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
    on_navigate.run(path.get_value());
}

/// Opens the post from a press on its body when nothing else owns the press.
///
/// Links, buttons, media, form controls and editable regions keep their own click; a
/// reader who dragged to select text is not navigated away either.
pub fn follow_body_click(
    event: &leptos::ev::MouseEvent,
    path: &str,
    on_open: Option<Callback<String>>,
) {
    let Some(on_open) = on_open else {
        return;
    };
    if !body_press_opens(event) {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
    on_open.run(path.to_owned());
}

/// Whether a press on the status body is a plain click outside controls and selections.
fn body_press_opens(event: &leptos::ev::MouseEvent) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if event.button() != 0
            || event.meta_key()
            || event.ctrl_key()
            || event.shift_key()
            || event.alt_key()
        {
            return false;
        }
        if has_text_selection() || from_control(event) {
            return false;
        }
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = event;
        true
    }
}

/// Whether a press landed on a control that owns its own click.
#[cfg(target_arch = "wasm32")]
fn from_control(event: &leptos::ev::MouseEvent) -> bool {
    use wasm_bindgen::JsCast as _;

    event
        .target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|element| {
            element
                .closest(
                    "a, button, summary, input, textarea, select, video, img, audio, \
                     [contenteditable]:not([contenteditable='false'])",
                )
                .ok()
                .flatten()
        })
        .is_some()
}

/// Whether the browser currently has a non-empty text selection.
#[cfg(target_arch = "wasm32")]
fn has_text_selection() -> bool {
    web_sys::window()
        .and_then(|window| window.get_selection().ok().flatten())
        .is_some_and(|selection| !selection.is_collapsed())
}
