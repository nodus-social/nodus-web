//! The part of a status that is content: text, content warning, media, poll.
//!
//! The markup lives in `nodus-view` because the server paints it too. What stays here is
//! what that crate may not know: the viewer the gallery opens, the vote transport, and the
//! reader's saved preference for sensitive media, which is storage.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{Attendance, Status};
use nodus_ui::media_grid::{GalleryMode, Picture};
use nodus_ui::status_body::StatusBody as SharedBody;

use super::sensitive;
use crate::media;
use crate::state::alive::Alive;
use crate::state::bridge::{actions, feature};

/// Content, media and poll of one status.
#[component]
pub fn StatusBody(
    shown: ReadSignal<Status>,
    set_shown: WriteSignal<Status>,
    /// Whether the gallery is the compact grid or the opened thread's full gallery.
    #[prop(default = GalleryMode::Compact)]
    gallery: GalleryMode,
) -> impl IntoView {
    let (error, set_error) = signal(None::<String>);
    let alive = Alive::new();
    // The gallery position is the driver's business, so the shared grid only reports the
    // press; opening the viewer stays here.
    let on_open = Callback::new(move |(pictures, position): (Vec<Picture>, usize)| {
        media::expand(pictures, position);
    });
    let on_open_quote = Callback::new(move |path: String| crate::router::navigate_href(&path));
    let on_vote = Callback::new(move |(poll_id, choices): (String, Vec<usize>)| {
        vote(poll_id, choices, set_shown, set_error, alive);
    });
    let attend_seq = RwSignal::new(0_u64);
    let on_attendance = Callback::new(
        move |(status_id, attendance): (String, Option<Attendance>)| {
            attend(
                status_id, attendance, attend_seq, set_shown, set_error, alive,
            );
        },
    );
    // Whether a veil starts open is a stored preference, so it is read once here and handed
    // to the shared body as its starting state.
    let revealed = sensitive::reveals_automatically();
    // Voting and attendance are Nodus capabilities: an instance whose `/api/v1/meta` features
    // do not name `polls` / `attendance` shows the counts without interactive presses.
    let polls = feature("polls");
    let attendance = feature("attendance");
    let viewer = Memo::new(move |_| {
        crate::state::bridge::revision().get();
        actions::viewer_id()
    });
    let (mounted, set_mounted) = signal(super::is_hydrated());
    Effect::new(move |_| {
        super::mark_hydrated();
        if !mounted.get_untracked() {
            set_mounted.set(true);
        }
    });

    view! {
        // The body reads the whole status, so an answered verb — which replaces the card's
        // copy — repaints the counts behind the veil and the poll's tally.
        {move || {
            let status = shown.get();
            let current_viewer = viewer.get();
            let own = current_viewer.as_deref() == Some(status.account.id.as_str());
            let can_attend = attendance.get() && mounted.get() && current_viewer.is_some();
            view! {
                <SharedBody
                    status=status
                    on_open_media=on_open
                    on_open_quote=on_open_quote
                    on_vote=(polls.get() && !own).then_some(on_vote)
                    on_attendance=can_attend.then_some(on_attendance)
                    revealed_init=revealed
                    gallery=gallery
                />
            }
        }}
        // The poll's own error state covers an empty pick; a refused vote arrives from the
        // transport, which the shared crate cannot reach, so it is drawn here.
        <Show when=move || error.get().is_some()>
            <nodus_ui::Note class="text-error mt-1 text-xs">
                {move || error.get().unwrap_or_default()}
            </nodus_ui::Note>
        </Show>
    }
}

/// Sets or clears the viewer's attendance answer and folds the updated status back into the card.
///
/// A sequence counter drops out-of-order responses so a slower earlier click cannot overwrite
/// the server's answer to a newer one.
fn attend(
    status_id: String,
    attendance: Option<Attendance>,
    attend_seq: RwSignal<u64>,
    set_shown: WriteSignal<Status>,
    set_error: WriteSignal<Option<String>>,
    alive: Alive,
) {
    let seq = attend_seq.get_untracked().wrapping_add(1);
    attend_seq.set(seq);
    set_error.set(None);
    spawn_local(async move {
        match actions::attend(&status_id, attendance).await {
            Ok(updated) => alive.if_alive(|| {
                if attend_seq.get_untracked() == seq {
                    set_shown.set(updated);
                }
            }),
            Err(message) => alive.if_alive(|| {
                if attend_seq.get_untracked() == seq {
                    set_error.set(Some(message));
                }
            }),
        }
    });
}

/// Sends the picked options and folds the updated poll back into the card.
///
/// The vote endpoint returns the updated [`Poll`](nodus_client_core::model::Poll), so the
/// card replaces `status.poll` with the server's answer instead of trusting locally
/// incremented counts. The writes go through [`Alive`] because the answer arrives after
/// the reader may have left the screen.
fn vote(
    poll_id: String,
    choices: Vec<usize>,
    set_shown: WriteSignal<Status>,
    set_error: WriteSignal<Option<String>>,
    alive: Alive,
) {
    set_error.set(None);
    spawn_local(async move {
        match actions::vote(&poll_id, &choices).await {
            Ok(poll) => alive.if_alive(|| {
                set_shown.update(|status| {
                    status.poll = Some(poll);
                });
            }),
            Err(message) => alive.if_alive(|| set_error.set(Some(message))),
        }
    });
}
