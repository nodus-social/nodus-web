//! Place and event metadata on a status.
//!
//! Both are display plus one verb: a place names where and links out to a map, and an
//! event shows when and lets a signed-in reader answer attendance. The callbacks arrive
//! from the caller for the same reason the poll's vote does: this crate owns markup, not
//! the transport.

use leptos::prelude::*;
use nodus_client_core::model::{Attendance, Place, StatusEvent};

use crate::icons::Icon;

/// A place attached to a status: its name, coordinates and a link to a map.
#[component]
pub(super) fn PlaceBlock(
    /// The place to draw.
    place: Place,
) -> impl IntoView {
    let coordinates = place.latitude.zip(place.longitude);
    let coordinates_text =
        coordinates.map(|(latitude, longitude)| format!("{latitude:.4}, {longitude:.4}"));
    let map_url = place
        .url
        .as_deref()
        .filter(|url| crate::html::safe_url(url))
        .map(str::to_owned)
        .or_else(|| {
            coordinates.map(|(latitude, longitude)| {
                format!(
                    "https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=16/{latitude}/{longitude}"
                )
            })
        });

    view! {
        <div class="rounded-box border border-base-300 p-3 text-sm">
            <div class="flex flex-wrap items-center gap-2">
                <span class="font-medium">{place.name}</span>
                {coordinates_text.map(|text| view! { <span class="text-xs opacity-70">{text}</span> })}
                {map_url.map(|href| view! {
                    <a
                        class="link link-hover ml-auto inline-flex items-center gap-1 text-xs"
                        href=href
                        target="_blank"
                        rel="nofollow noopener noreferrer"
                    >
                        <Icon icon=Icon::Link class="size-3"/>
                        "Map"
                    </a>
                })}
            </div>
        </div>
    }
}

/// Formats an RFC 3339 event timestamp into a readable label while keeping raw fallback.
pub(super) fn format_event_time(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((date, time_and_tz)) = trimmed.split_once('T') else {
        return raw.to_owned();
    };
    let date_bytes = date.as_bytes();
    let date_ok = date_bytes.len() == 10
        && date_bytes[4] == b'-'
        && date_bytes[7] == b'-'
        && date_bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !date_ok {
        return raw.to_owned();
    }
    let Some(hh_mm) = time_and_tz.get(..5) else {
        return raw.to_owned();
    };
    let hh_mm_bytes = hh_mm.as_bytes();
    let hh_mm_ok = hh_mm_bytes[2] == b':'
        && hh_mm_bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 2 || b.is_ascii_digit());
    if !hh_mm_ok {
        return raw.to_owned();
    }
    let tz = time_and_tz
        .get(5..)
        .and_then(|rest| {
            rest.find(['Z', 'z', '+', '-'])
                .and_then(|idx| rest.get(idx..))
        })
        .unwrap_or("");
    if tz.eq_ignore_ascii_case("Z") || tz == "+00:00" || tz == "-00:00" {
        format!("{date} {hh_mm} UTC")
    } else if tz.is_empty() {
        format!("{date} {hh_mm}")
    } else {
        format!("{date} {hh_mm} ({tz})")
    }
}

/// An event attached to a status: when it runs and the attendance answers.
#[component]
pub(super) fn EventBlock(
    /// The status whose event this is.
    status_id: String,
    /// The event to draw.
    event: StatusEvent,
    /// Sends the picked attendance answer (`None` clears it); absent where there is nowhere to send it.
    #[prop(optional)]
    on_attendance: Option<Callback<(String, Option<Attendance>)>>,
) -> impl IntoView {
    let locked = on_attendance.is_none();
    let id = StoredValue::new(status_id);
    let pick = Callback::new(move |(attendance, already_selected): (Attendance, bool)| {
        if let Some(on_attendance) = on_attendance {
            let next = if already_selected {
                None
            } else {
                Some(attendance)
            };
            on_attendance.run((id.get_value(), next));
        }
    });
    let StatusEvent {
        start_time,
        end_time,
        will_attend,
        might_attend,
        will_not_attend,
        viewer_attendance: viewer,
    } = event;
    let start_label = format_event_time(&start_time);

    view! {
        <div class="rounded-box border border-base-300 p-3 text-sm">
            <div class="flex flex-wrap items-center gap-2">
                <Icon icon=Icon::Clock class="size-4 opacity-70"/>
                <time datetime=start_time.clone()>{start_label}</time>
                {end_time.map(|end| {
                    let end_label = format_event_time(&end);
                    view! {
                        <span class="opacity-60">"–"</span>
                        <time datetime=end.clone()>{end_label}</time>
                    }
                })}
            </div>
            <div class="mt-2 flex flex-wrap items-center gap-2">
                {AttendanceButton(AttendanceButtonProps {
                    attendance: Attendance::WillAttend,
                    label: "Will attend",
                    count: will_attend,
                    selected: viewer == Some(Attendance::WillAttend),
                    locked,
                    on_pick: pick,
                })}
                {AttendanceButton(AttendanceButtonProps {
                    attendance: Attendance::MightAttend,
                    label: "Might attend",
                    count: might_attend,
                    selected: viewer == Some(Attendance::MightAttend),
                    locked,
                    on_pick: pick,
                })}
                {AttendanceButton(AttendanceButtonProps {
                    attendance: Attendance::WillNotAttend,
                    label: "Can’t attend",
                    count: will_not_attend,
                    selected: viewer == Some(Attendance::WillNotAttend),
                    locked,
                    on_pick: pick,
                })}
            </div>
        </div>
    }
}

/// One attendance answer button, with its count and the viewer's own state.
#[component]
fn AttendanceButton(
    attendance: Attendance,
    label: &'static str,
    count: u64,
    selected: bool,
    locked: bool,
    on_pick: Callback<(Attendance, bool)>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="btn btn-sm gap-1"
            class:btn-primary=selected
            disabled=locked
            aria-pressed=selected.to_string()
            on:click=move |_| on_pick.run((attendance, selected))
        >
            <span>{label}</span>
            <span class="badge badge-sm">{count}</span>
        </button>
    }
}
