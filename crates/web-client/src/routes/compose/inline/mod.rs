//! The composer that sits above the home timeline.
//!
//! Always open, never toggled: writing is the reason the home timeline exists, and a
//! button that expands a form is one decision more than a box that is simply there. It
//! is deliberately the *short* path — text, media, visibility, and a link to the full
//! composer for anything else (scheduling, a content warning, a reply's thread context).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{MediaAttachment, Status, Visibility};
use nodus_pages::pages::compose::has_content;
use nodus_pages::pages::compose::inline::Posted;
use nodus_pages::pages::compose::inline::live::{ComposerRuntime, LiveComposer};
use wasm_bindgen::JsCast as _;

use crate::router::{self, Route};
use crate::routes::compose::attachments::{self, Attachments};
use crate::state::alive::Alive;
use crate::state::bridge::{actions, limits, timeline};

mod bar;
pub(crate) mod emoji;
mod emoji_toggle;
mod place_event;
mod poll;
mod schedule;

use bar::Notice;
use poll::PollEditor;

type Unload = wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>;

thread_local! {
    /// The composer that is currently mounted, and the unload listener that saves its text.
    ///
    /// A route change disposes the composer but not a forgotten window listener. Keeping the
    /// one live listener here lets its cleanup remove the exact closure, so a reload cannot
    /// run a draft read against an owner that is gone.
    static UNLOAD: RefCell<Option<(u64, Unload)>> = const { RefCell::new(None) };
    static UNLOAD_NEXT: Cell<u64> = const { Cell::new(0) };
}

/// How long a post may be. Mastodon's default; an instance may configure another, and the
/// counter says "the instance refuses" rather than pretending this number is a law.
pub(super) const LIMIT: usize = 500;

/// A `datetime-local` value as an RFC-3339 instant, or `None` when it is empty or not a
/// date the browser understands — the caller then tells the reader to pick one instead of
/// posting at a guessed time.
fn custom_time(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        return None;
    }
    let parsed = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(value));
    let millis = parsed.get_time();
    if millis.is_nan() {
        return None;
    }
    Some(parsed.to_iso_string().into())
}

/// A box above the timeline: write, attach, post.
#[component]
pub fn InlineComposer(
    /// The timeline to refresh after a post, so the new status is visible at once.
    #[prop(optional_no_strip)]
    which: Option<StoredValue<nodus_client_sdk::Timeline>>,
    /// Bumped to ask the timeline to reload.
    #[prop(optional_no_strip)]
    set_reload: Option<WriteSignal<u32>>,
    /// The status this box answers, when it is a reply.
    #[prop(optional_no_strip)]
    reply_to: Option<String>,
    /// The thread as the instance took it, so a reply page can append it.
    #[prop(optional_no_strip)]
    on_posted: Option<Callback<Vec<Status>>>,
    /// The line above the box; empty means "New post".
    #[prop(optional, into)]
    heading: String,
    /// Starting visibility, e.g. a direct parent when replying to a DM.
    #[prop(optional_no_strip)]
    initial_visibility: Option<Visibility>,
    /// Starting draft text, e.g. pre-filled `@acct` mentions when replying to a DM.
    #[prop(optional_no_strip)]
    initial_text: Option<String>,
) -> impl IntoView {
    let alive = Alive::new();
    let visibility_touched = RwSignal::new(false);
    let reply_parent = reply_to.clone();
    let initial_visibility_known = initial_visibility.is_some();
    let draft = Draft::new(
        which,
        set_reload,
        reply_to,
        on_posted,
        initial_visibility.unwrap_or(Visibility::Public),
        initial_text.unwrap_or_default(),
        alive,
    );
    // When replying to a post whose details were not yet in the store on mount, inherit
    // its visibility (and DM participant mentions while the draft is still empty) as soon
    // as the parent arrives — without ever overriding a visibility the user picked.
    if let Some(parent_id) = reply_parent.filter(|_| !initial_visibility_known) {
        let revision = crate::state::bridge::revision();
        let visibility = draft.visibility;
        let text = draft.text;
        Effect::new(move |_| {
            revision.get();
            if visibility_touched.get_untracked() {
                return;
            }
            let parent = crate::state::bridge::with_sdk(|sdk| sdk.read_status(&parent_id))
                .or_else(|| crate::state::bridge::seed::painted_status(&parent_id))
                .or_else(|| crate::state::runtime::find_public_status(&parent_id));
            if let Some(parent) = parent {
                visibility.set(parent.visibility);
                if text.get_untracked().is_empty() {
                    let viewer = actions::viewer_id();
                    if let Some(prefix) = crate::routes::status::reply::direct_reply_prefix(
                        &parent,
                        viewer.as_deref(),
                    ) {
                        text.set(prefix);
                    }
                }
                visibility_touched.set(true);
            }
        });
    }
    {
        let alive = draft.alive;
        let limit = draft.limit;
        spawn_local(async move {
            let value = limits::max_characters().await;
            alive.if_alive(|| limit.set(value));
        });
    }
    // One catalogue for both controls — the suggestions popup and the picker ask the
    // instance once, not once per keystroke and once per open.
    let emoji_catalogue = emoji::catalogue();
    let (picking, set_picking) = signal(false);
    // `Draft` is not `Copy` (it owns nothing but holds the SDK handle), so the submit
    // handler gets its own copy of the `Copy` half and the rest of the view keeps `draft`.
    let submit = draft.snapshot_of_signals();
    // The completion replaces the shortcode being typed; the picker appends because no
    // token is in progress. One callback for both, so a picked emoji and a completed one
    // leave the text in the same shape.
    let text_field = draft.text;
    let emoji_insert = Callback::new(move |label: String| {
        let text = text_field.get_untracked();
        let next = emoji::pending(&text).map_or_else(
            || format!("{text}{label} "),
            |(colon, _)| emoji::complete(&text, colon, &label),
        );
        text_field.set(next);
        set_picking.set(false);
        focus_composer();
    });

    // `:draft` and the kept-text lifecycle, in one place: this component was already at the
    // line limit, and the resume path is a feature of its own.
    let (_, resume) = draft_controls(&draft);

    // The card, its heading and the three confirmation lines are the view's. What is not:
    // the writer itself, the two popups that sit above it, and the bar under it — the editor
    // owns the contenteditable, the emoji picker owns a document listener, and the bar's
    // panels read the clock. Those arrive as the two slots the card leaves open.
    // The schedule panel's visibility is the bar's (the caret toggles it), so it is one
    // signal the runtime and the slot share.
    let schedule_open = RwSignal::new(false);

    let editor: ChildrenFn = {
        let text = draft.text;
        let query = draft.emoji_query;
        Arc::new(move || {
            view! {
                <nodus_ui::Relative>
                    <nodus_editor::RichEditor
                        text=text.read_only()
                        set_text=text.write_only()
                        emoji=emoji_catalogue
                        placeholder="What’s on your mind?"
                        on_submit=Callback::new(move |()| submit.submit())
                        query=query
                    />
                    <EmojiHints query=query.read_only()/>
                </nodus_ui::Relative>
            }
            .into_any()
        })
    };

    let language: ChildrenFn = {
        let chosen = draft.language;
        Arc::new(move || {
            view! {
                <crate::ui::language::LanguagePicker
                    language=chosen.read_only()
                    set_language=chosen.write_only()
                />
            }
            .into_any()
        })
    };

    let emoji_picker: ChildrenFn = {
        let busy = draft.busy;
        Arc::new(move || {
            view! { <emoji_toggle::EmojiToggle open=picking set_open=set_picking busy=busy.read_only()/> }
                .into_any()
        })
    };

    let schedule_panel: ChildrenFn = {
        let at = draft.custom;
        Arc::new(move || {
            view! {
                <schedule::SchedulePanel at=at.read_only() set_at=at.write_only() open=schedule_open/>
            }
            .into_any()
        })
    };

    let poll_panel: ChildrenFn = {
        Arc::new(move || {
            view! {
                <PollEditor
                    open=draft.poll_open
                    options=draft.options
                    expires_in=draft.expires_in
                    multiple=draft.multiple
                    hide_totals=draft.hide_totals
                    on_add=Some(Callback::new(super::inline::poll::focus_option))
                />
            }
            .into_any()
        })
    };

    let place_event_panel: ChildrenFn = {
        let open = draft.place_event_open;
        let name = draft.place_name;
        let latitude = draft.place_latitude;
        let longitude = draft.place_longitude;
        let start = draft.event_start;
        let end = draft.event_end;
        Arc::new(move || {
            view! {
                <place_event::PlaceEventPanel
                    open=open
                    name=name
                    latitude=latitude
                    longitude=longitude
                    start=start
                    end=end
                />
            }
            .into_any()
        })
    };

    let attachment_strip: ChildrenFn = {
        let media = draft.media;
        let error = draft.error;
        Arc::new(move || {
            view! { <Attachments media=media set_error=error.write_only() show_button=false/> }
                .into_any()
        })
    };

    // The confirmation reads as the pickers do: the visibility's own word, and the language
    // the instance would have named, not the code that was sent.
    let done = Signal::derive(move || {
        draft.done.get().map(|(visibility, language)| Posted {
            visibility: visibility.as_str().to_owned(),
            language: if language.is_empty() {
                "instance default".to_owned()
            } else {
                crate::ui::language::name_of(&language)
            },
        })
    });

    // The `:draft` popup's rows are read from `localStorage` here: the store and the clock
    // the age column needs are this crate's, and the shared panel only draws them.
    let drafts_text = draft.text;
    let drafts = Signal::derive(move || {
        // The list is only shown while a token is being typed, so the text is the read that
        // makes this refresh when the popup would appear.
        let _ = drafts_text.get();
        crate::ui::drafts::all()
            .into_iter()
            .map(
                |saved| nodus_pages::pages::compose::inline::drafts_panel::Draft {
                    label: crate::ui::drafts::summary(&saved.text),
                    visibility: saved.visibility,
                    language: if saved.language.is_empty() {
                        "instance default".to_owned()
                    } else {
                        saved.language
                    },
                    age: crate::routes::format::relative_time(&String::from(
                        js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(saved.at))
                            .to_iso_string(),
                    )),
                },
            )
            .collect()
    });

    let runtime: Arc<dyn ComposerRuntime> = Arc::new(LiveRuntime {
        text: draft.text,
        visibility: draft.visibility,
        busy: draft.busy,
        limit: draft.limit,
        at: draft.custom,
        schedule_open: schedule_open.read_only(),
        place_event_open: draft.place_event_open.read_only(),
        poll_ready: Signal::derive(move || {
            draft.poll_open.get() && poll::ready(&draft.options.get())
        }),
        media_ready: Signal::derive(move || !draft.media.get().is_empty()),
        catalogue: Signal::derive(move || emoji_catalogue.get()),
        drafts,
        error: draft.error.into(),
        notice: draft.notice.into(),
        done,
        actions: Actions {
            visibility: Callback::new(move |chosen: Visibility| {
                visibility_touched.set(true);
                draft.visibility.set(chosen);
            }),
            add_media: Callback::new(move |()| attachments::request_pick()),
            add_poll: Callback::new(move |()| {
                draft.poll_open.update(|open| *open = !*open);
            }),
            toggle_schedule: Callback::new(move |()| {
                schedule_open.update(|shown| *shown = !*shown);
            }),
            toggle_place_event: Callback::new(move |()| {
                draft.place_event_open.update(|open| *open = !*open);
            }),
            thread: Callback::new(move |()| {
                crate::routes::compose::handoff::put(
                    draft.text.get_untracked(),
                    draft.reply_to.map(|id| id.get_value()),
                    draft.media.get_untracked(),
                );
                router::navigate(Route::Compose);
            }),
            submit: Callback::new(move |()| submit.submit()),
            resume,
            insert_emoji: emoji_insert,
        },
    });

    view! {
        <LiveComposer
            runtime=runtime
            editor=editor
            heading=heading
            language=Some(language)
            emoji_picker=Some(emoji_picker)
            schedule=Some(schedule_panel)
            poll=Some(poll_panel)
            place_event=Some(place_event_panel)
            attachments=Some(attachment_strip)
        />
    }
}

/// The browser's answers to the shared composer: the draft it is editing, and what the
/// controls do. The host answers the same trait with empty signals and no callbacks.
struct LiveRuntime {
    text: RwSignal<String>,
    visibility: RwSignal<Visibility>,
    busy: RwSignal<bool>,
    limit: RwSignal<usize>,
    at: RwSignal<String>,
    schedule_open: ReadSignal<bool>,
    place_event_open: ReadSignal<bool>,
    poll_ready: Signal<bool>,
    media_ready: Signal<bool>,
    catalogue: Signal<Vec<nodus_client_core::model::CustomEmoji>>,
    drafts: Signal<Vec<nodus_pages::pages::compose::inline::drafts_panel::Draft>>,
    error: Signal<Option<String>>,
    notice: Signal<Option<String>>,
    done: Signal<Option<Posted>>,
    actions: Actions,
}

/// The callbacks the shared composer runs.
#[derive(Clone)]
struct Actions {
    visibility: Callback<Visibility>,
    add_media: Callback<()>,
    add_poll: Callback<()>,
    toggle_schedule: Callback<()>,
    toggle_place_event: Callback<()>,
    thread: Callback<()>,
    submit: Callback<()>,
    resume: Callback<usize>,
    insert_emoji: Callback<String>,
}

impl ComposerRuntime for LiveRuntime {
    fn text(&self) -> ReadSignal<String> {
        self.text.read_only()
    }
    fn visibility(&self) -> ReadSignal<Visibility> {
        self.visibility.read_only()
    }
    fn busy(&self) -> ReadSignal<bool> {
        self.busy.read_only()
    }
    fn limit(&self) -> ReadSignal<usize> {
        self.limit.read_only()
    }
    fn at(&self) -> ReadSignal<String> {
        self.at.read_only()
    }
    fn schedule_open(&self) -> ReadSignal<bool> {
        self.schedule_open
    }
    fn place_event_open(&self) -> Option<Signal<bool>> {
        Some(self.place_event_open.into())
    }
    fn poll_ready(&self) -> Signal<bool> {
        self.poll_ready
    }
    fn media_ready(&self) -> Signal<bool> {
        self.media_ready
    }
    fn catalogue(&self) -> Signal<Vec<nodus_client_core::model::CustomEmoji>> {
        self.catalogue
    }
    fn drafts(&self) -> Signal<Vec<nodus_pages::pages::compose::inline::drafts_panel::Draft>> {
        self.drafts
    }
    fn error(&self) -> Signal<Option<String>> {
        self.error
    }
    fn notice(&self) -> Signal<Option<String>> {
        self.notice
    }
    fn done(&self) -> Signal<Option<Posted>> {
        self.done
    }
    fn on_visibility(&self) -> Option<Callback<Visibility>> {
        Some(self.actions.visibility)
    }
    fn on_add_media(&self) -> Option<Callback<()>> {
        Some(self.actions.add_media)
    }
    fn on_add_poll(&self) -> Option<Callback<()>> {
        Some(self.actions.add_poll)
    }
    fn on_toggle_schedule(&self) -> Option<Callback<()>> {
        Some(self.actions.toggle_schedule)
    }
    fn on_toggle_place_event(&self) -> Option<Callback<()>> {
        Some(self.actions.toggle_place_event)
    }
    fn on_thread(&self) -> Option<Callback<()>> {
        Some(self.actions.thread)
    }
    fn on_submit(&self) -> Option<Callback<()>> {
        Some(self.actions.submit)
    }
    fn on_resume(&self) -> Option<Callback<usize>> {
        Some(self.actions.resume)
    }
    fn on_insert_emoji(&self) -> Option<Callback<String>> {
        Some(self.actions.insert_emoji)
    }
}

/// True for a body that is only the `:draft` token, which is a command rather than writing.
fn is_command(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case(":draft")
}

/// The `:draft` popup's two halves: when it is open, and what choosing a row does.
///
/// Registers the "keep unsent text" cleanup on the current owner, so it must run inside a
/// component body — which is where it is called from.
fn draft_controls(draft: &Draft) -> (Signal<bool>, Callback<usize>) {
    // A token is open exactly while the draft ends in one, which is how an emoji code is
    // detected too.
    let text = draft.text;
    let open = Signal::derive(move || {
        emoji::pending(&text.get()).is_some_and(|(_, code)| code.eq_ignore_ascii_case("draft"))
    });

    // Leaving with unsent text keeps it: a reload, a route change, a closed tab. A reload
    // tears the module down without running `on_cleanup`, so the document's own unload
    // event is what saves the text there — that is the case a draft exists for.
    let kept_text = draft.text;
    let kept_visibility = draft.visibility;
    let kept_language = draft.language;
    let epoch_at_mount = crate::state::epoch::get();
    let live = StoredValue::new((String::new(), Visibility::Public, String::new()));
    Effect::new(move |_| {
        let (Some(text), Some(visibility), Some(language)) = (
            kept_text.try_get(),
            kept_visibility.try_get(),
            kept_language.try_get(),
        ) else {
            return;
        };
        if live.try_get_value().is_some() {
            live.set_value((text, visibility, language));
        }
    });
    let on_unload = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |_event: web_sys::Event| {
            let Some((text, visibility, language)) = live.try_get_value() else {
                return;
            };
            // The `:draft` token is a command, not writing: keeping it would fill the list with
            // the very word that opens it.
            if !is_command(&text) {
                crate::ui::drafts::keep(&text, visibility, &language);
            }
        },
    );
    let listener_id = UNLOAD_NEXT.with(|next| {
        let id = next.get() + 1;
        next.set(id);
        id
    });
    if let Some(window) = web_sys::window() {
        UNLOAD.with(|slot| {
            if let Some((_, previous)) = slot.borrow_mut().take() {
                let _ = window.remove_event_listener_with_callback(
                    "beforeunload",
                    previous.as_ref().unchecked_ref(),
                );
            }
        });
        let _ = window
            .add_event_listener_with_callback("beforeunload", on_unload.as_ref().unchecked_ref());
        UNLOAD.with(|slot| *slot.borrow_mut() = Some((listener_id, on_unload)));
    }
    on_cleanup(move || {
        if let Some(window) = web_sys::window() {
            UNLOAD.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot
                    .as_ref()
                    .is_some_and(|(owner, _)| *owner == listener_id)
                {
                    if let Some((_, listener)) = slot.take() {
                        let _ = window.remove_event_listener_with_callback(
                            "beforeunload",
                            listener.as_ref().unchecked_ref(),
                        );
                    }
                }
            });
        }
        // A rebuild of this view is not leaving: only a navigation keeps the text.
        if crate::state::epoch::get() == epoch_at_mount {
            return;
        }
        let Some(text) = kept_text.try_get_untracked() else {
            return;
        };
        if !is_command(&text) {
            crate::ui::drafts::keep(
                &text,
                kept_visibility.get_untracked(),
                &kept_language.get_untracked(),
            );
        }
    });

    // Resuming fills the body, takes the pickers with it, and drops the row so it cannot be
    // sent twice.
    let resume_text = draft.text;
    let resume_visibility = draft.visibility;
    let resume_language = draft.language;
    let resume_done = draft.done;
    let resume = Callback::new(move |index: usize| {
        let Some(saved) = crate::ui::drafts::take(index) else {
            return;
        };
        resume_text.set(saved.text);
        resume_visibility.set(crate::ui::drafts::visibility(&saved.visibility));
        resume_language.set(saved.language);
        resume_done.set(None);
        focus_composer();
    });

    (open, resume)
}

/// Everything the composer holds, so submitting is one call rather than a closure that
/// owns the whole form.
///
/// A struct rather than a dozen captured variables: `InlineComposer` was longer than the
/// lint allows, and the honest fix is to name the state the submit path needs instead of
/// carving the markup into pieces that each take nine props.
struct Draft {
    text: RwSignal<String>,
    visibility: RwSignal<Visibility>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    custom: RwSignal<String>,
    media: RwSignal<Vec<MediaAttachment>>,
    poll_open: RwSignal<bool>,
    options: RwSignal<Vec<String>>,
    expires_in: RwSignal<u32>,
    multiple: RwSignal<bool>,
    hide_totals: RwSignal<bool>,
    place_event_open: RwSignal<bool>,
    place_name: RwSignal<String>,
    place_latitude: RwSignal<String>,
    place_longitude: RwSignal<String>,
    event_start: RwSignal<String>,
    event_end: RwSignal<String>,
    /// Empty means "let the instance guess".
    language: RwSignal<String>,
    /// The instance's character limit, loaded after mount.
    limit: RwSignal<usize>,
    /// The `:token` the editor is completing, mirrored here so the hint list is daisyUI's.
    emoji_query: RwSignal<Option<nodus_editor::EmojiQuery>>,
    /// What the last successful post went out as: visibility and language, shown in the
    /// pickers' own style so the confirmation reads as the same choice, not a second claim.
    done: RwSignal<Option<(Visibility, String)>>,
    alive: Alive,
    which: Option<StoredValue<nodus_client_sdk::Timeline>>,
    set_reload: Option<WriteSignal<u32>>,
    reply_to: Option<StoredValue<String>>,
    on_posted: Option<Callback<Vec<Status>>>,
}

impl Draft {
    fn new(
        which: Option<StoredValue<nodus_client_sdk::Timeline>>,
        set_reload: Option<WriteSignal<u32>>,
        reply_to: Option<String>,
        on_posted: Option<Callback<Vec<Status>>>,
        initial_visibility: Visibility,
        initial_text: String,
        alive: Alive,
    ) -> Self {
        Self {
            text: RwSignal::new(initial_text),
            visibility: RwSignal::new(initial_visibility),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            notice: RwSignal::new(None),
            // `YYYY-MM-DDTHH:mm` as the fields report it, in this browser's zone. Empty
            // means "send it now": scheduling is an exception, not the default path.
            custom: RwSignal::new(String::new()),
            media: RwSignal::new(Vec::new()),
            // A poll is optional and off by default: most posts are not questions.
            poll_open: RwSignal::new(false),
            options: RwSignal::new(vec![String::new(), String::new()]),
            expires_in: RwSignal::new(nodus_pages::pages::compose::inline::poll::DEFAULT_DURATION),
            multiple: RwSignal::new(false),
            hide_totals: RwSignal::new(false),
            place_event_open: RwSignal::new(false),
            place_name: RwSignal::new(String::new()),
            place_latitude: RwSignal::new(String::new()),
            place_longitude: RwSignal::new(String::new()),
            event_start: RwSignal::new(String::new()),
            event_end: RwSignal::new(String::new()),
            language: RwSignal::new(String::new()),
            limit: RwSignal::new(LIMIT),
            emoji_query: RwSignal::new(None),
            done: RwSignal::new(None),
            alive,
            which,
            set_reload,
            reply_to: reply_to.map(StoredValue::new),
            on_posted,
        }
    }

    /// The `Copy` half of the state, so a handler can own it without owning `self`.
    fn snapshot_of_signals(&self) -> Signals {
        Signals {
            text: self.text,
            visibility: self.visibility,
            busy: self.busy,
            error: self.error,
            notice: self.notice,
            custom: self.custom,
            media: self.media,
            poll_open: self.poll_open,
            options: self.options,
            expires_in: self.expires_in,
            multiple: self.multiple,
            hide_totals: self.hide_totals,
            place_event_open: self.place_event_open,
            place_name: self.place_name,
            place_latitude: self.place_latitude,
            place_longitude: self.place_longitude,
            event_start: self.event_start,
            event_end: self.event_end,
            language: self.language,
            limit: self.limit,
            done: self.done,
            alive: self.alive,
            which: self.which,
            set_reload: self.set_reload,
            reply_to: self.reply_to,
            on_posted: self.on_posted,
        }
    }
}

/// The `Copy` signals of a draft, so a handler can be `Copy` too.
#[derive(Clone, Copy)]
struct Signals {
    text: RwSignal<String>,
    visibility: RwSignal<Visibility>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    custom: RwSignal<String>,
    media: RwSignal<Vec<MediaAttachment>>,
    poll_open: RwSignal<bool>,
    options: RwSignal<Vec<String>>,
    expires_in: RwSignal<u32>,
    multiple: RwSignal<bool>,
    hide_totals: RwSignal<bool>,
    place_event_open: RwSignal<bool>,
    place_name: RwSignal<String>,
    place_latitude: RwSignal<String>,
    place_longitude: RwSignal<String>,
    event_start: RwSignal<String>,
    event_end: RwSignal<String>,
    language: RwSignal<String>,
    limit: RwSignal<usize>,
    done: RwSignal<Option<(Visibility, String)>>,
    alive: Alive,
    which: Option<StoredValue<nodus_client_sdk::Timeline>>,
    set_reload: Option<WriteSignal<u32>>,
    reply_to: Option<StoredValue<String>>,
    on_posted: Option<Callback<Vec<Status>>>,
}

impl Signals {
    fn submit(self) {
        if self.busy.get_untracked() {
            return;
        }
        let body = self.text.get_untracked();
        // The poll, when one is open, is part of whether this is a post at all: the
        // instance accepts a status whose text is empty as long as it carries a poll.
        let poll = poll::as_draft(
            self.poll_open.get_untracked(),
            &self.options.get_untracked(),
            self.expires_in.get_untracked(),
            self.multiple.get_untracked(),
            self.hide_totals.get_untracked(),
        );
        if self.poll_open.get_untracked() && poll.is_none() {
            self.error.set(Some(
                "The poll needs two to four filled choices, each at most 50 characters.".to_owned(),
            ));
            return;
        }
        let (place, event) = if self.place_event_open.get_untracked() {
            let place = match place_event::place_from_fields(
                &self.place_name.get_untracked(),
                &self.place_latitude.get_untracked(),
                &self.place_longitude.get_untracked(),
            ) {
                Ok(place) => place,
                Err(message) => {
                    self.error.set(Some(message));
                    return;
                }
            };
            let event = match place_event::event_from_fields(
                &self.event_start.get_untracked(),
                &self.event_end.get_untracked(),
                custom_time,
            ) {
                Ok(event) => event,
                Err(message) => {
                    self.error.set(Some(message));
                    return;
                }
            };
            (place, event)
        } else {
            (None, None)
        };
        let media = self.media.get_untracked();
        if !has_content(&[body.as_str()], !media.is_empty(), poll.is_some()) {
            return;
        }
        if body.chars().count() > self.limit.get_untracked() {
            self.error.set(Some(
                "This server allows fewer characters than this. Open the thread editor to split it."
                    .to_owned(),
            ));
            return;
        }
        let mut status = actions::NewStatus::text(body, self.visibility.get_untracked());
        status.reply_to = self.reply_to.map(|id| id.get_value());
        status.media_ids = media.iter().map(|item| item.id.clone()).collect();
        status.poll = poll;
        status.place = place;
        status.event = event;
        status.language = {
            let held = self.language.get_untracked();
            // Empty means the picker is on "instance default", which is the absence of the
            // field — sending `language=` would ask the instance to store a blank code.
            (!held.is_empty()).then_some(held)
        };

        let chosen = self.visibility.get_untracked();
        let language = status.language.clone();
        let parts = vec![status];
        let custom = self.custom.get_untracked();
        let at = custom_time(&custom);
        if !custom.is_empty() && at.is_none() {
            self.error.set(Some(
                "That is not a date and time this browser can read.".to_owned(),
            ));
            return;
        }
        self.busy.set(true);
        self.error.set(None);
        self.notice.set(None);
        let snapshot = Snapshot {
            parts,
            visibility: chosen,
            language,
            custom,
            text: self.text,
            busy: self.busy,
            error: self.error,
            notice: self.notice,
            done: self.done,
            media: self.media,
            custom_at: self.custom,
            poll_open: self.poll_open,
            options: self.options,
            place_event_open: self.place_event_open,
            place_name: self.place_name,
            place_latitude: self.place_latitude,
            place_longitude: self.place_longitude,
            event_start: self.event_start,
            event_end: self.event_end,
            alive: self.alive,
            which: self.which,
            set_reload: self.set_reload,
            on_posted: self.on_posted,
        };
        spawn_local(async move {
            if let Some(at) = at {
                let outcome = actions::schedule(&snapshot.parts[0], &at)
                    .await
                    .map(|()| format!("Scheduled: {}", Notice::of(&snapshot.custom)));
                snapshot.finish_scheduled(outcome).await;
            } else {
                let outcome = actions::publish_thread(&snapshot.parts).await;
                snapshot.finish(outcome).await;
            }
        });
    }
}

/// What a submit needs after the request is in flight.
struct Snapshot {
    parts: Vec<actions::NewStatus>,
    visibility: Visibility,
    language: Option<String>,
    custom: String,
    text: RwSignal<String>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    notice: RwSignal<Option<String>>,
    done: RwSignal<Option<(Visibility, String)>>,
    media: RwSignal<Vec<MediaAttachment>>,
    custom_at: RwSignal<String>,
    poll_open: RwSignal<bool>,
    options: RwSignal<Vec<String>>,
    place_event_open: RwSignal<bool>,
    place_name: RwSignal<String>,
    place_latitude: RwSignal<String>,
    place_longitude: RwSignal<String>,
    event_start: RwSignal<String>,
    event_end: RwSignal<String>,
    alive: Alive,
    which: Option<StoredValue<nodus_client_sdk::Timeline>>,
    set_reload: Option<WriteSignal<u32>>,
    on_posted: Option<Callback<Vec<Status>>>,
}

impl Snapshot {
    async fn finish(self, outcome: actions::ThreadOutcome) {
        if !self.alive.is_alive() {
            return;
        }
        if let Some(on_posted) = self.on_posted {
            if !outcome.statuses.is_empty() {
                on_posted.run(outcome.statuses.clone());
            }
        }
        if outcome.statuses.is_empty() {
            self.error.set(outcome.error);
            self.busy.set(false);
            return;
        }
        self.done.set(Some((
            self.visibility,
            self.language.clone().unwrap_or_default(),
        )));
        crate::ui::drafts::clear();
        self.text.set(String::new());
        self.media.set(Vec::new());
        self.custom_at.set(String::new());
        self.poll_open.set(false);
        self.options.set(vec![String::new(), String::new()]);
        self.place_event_open.set(false);
        self.place_name.set(String::new());
        self.place_latitude.set(String::new());
        self.place_longitude.set(String::new());
        self.event_start.set(String::new());
        self.event_end.set(String::new());
        if let Some(which) = self.which {
            let _ = timeline::refresh(which.get_value(), None).await;
        }
        if self.alive.is_alive() {
            self.error.set(outcome.error);
            self.busy.set(false);
            if let Some(set_reload) = self.set_reload {
                set_reload.update(|generation| *generation += 1);
            }
        }
    }

    async fn finish_scheduled(self, outcome: Result<String, String>) {
        match outcome {
            Ok(scheduled) => {
                if !self.alive.is_alive() {
                    return;
                }
                crate::ui::drafts::clear();
                self.text.set(String::new());
                self.media.set(Vec::new());
                self.custom_at.set(String::new());
                self.poll_open.set(false);
                self.options.set(vec![String::new(), String::new()]);
                self.place_event_open.set(false);
                self.place_name.set(String::new());
                self.place_latitude.set(String::new());
                self.place_longitude.set(String::new());
                self.event_start.set(String::new());
                self.event_end.set(String::new());
                if self.alive.is_alive() {
                    self.notice.set(Some(scheduled));
                    self.busy.set(false);
                    if let Some(set_reload) = self.set_reload {
                        set_reload.update(|generation| *generation += 1);
                    }
                }
            }
            Err(message) => {
                if self.alive.is_alive() {
                    self.error.set(Some(message));
                    self.busy.set(false);
                }
            }
        }
    }
}

/// Returns the caret to the editor after an emoji is inserted or a draft resumed: the
/// control pressed took it, and a writer who has to click back into the text loses the
/// sentence's place.
///
/// The mounted editor owns the contenteditable, so it is asked directly; before the bundle
/// arrives the wrapper (`#nodus-composer-body`) is the field and takes the focus.
pub(crate) fn focus_composer() {
    if nodus_editor::focus_active() {
        return;
    }
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if let Some(field) = document
        .get_element_by_id("nodus-composer-body")
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = field.focus();
    }
}

/// The hints for the token being typed, anchored at the caret by the editor.
///
/// Keyboard handling lives in the editor (Enter and Tab take the first match, Escape
/// dismisses); the list and its rows are shared, because the inline box and the full
/// composer show the same hints.
#[component]
fn EmojiHints(query: ReadSignal<Option<nodus_editor::EmojiQuery>>) -> impl IntoView {
    view! {
        <nodus_pages::pages::compose::inline::hints::EmojiHints
            value=Signal::derive(move || query.get())
            on_accept=Some(Callback::new(move |code: String| {
                let _ = nodus_editor::accept_active(&code);
            }))
        />
    }
}
