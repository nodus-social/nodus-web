//! Optional place and event metadata for the inline composer.
//!
//! The panel owns no state: the composer's draft holds the field signals so they survive
//! the panel closing, and this module only renders the fields and translates them into
//! the wire drafts the bridge sends.

use leptos::prelude::*;
use nodus_client_core::model::{EventDraft, Place};

/// Builds the place draft from the composer's fields, or `None` when all are blank.
pub(super) fn place_from_fields(
    name: &str,
    latitude: &str,
    longitude: &str,
) -> Result<Option<Place>, String> {
    let name = name.trim();
    let latitude = latitude.trim();
    let longitude = longitude.trim();
    if name.is_empty() && latitude.is_empty() && longitude.is_empty() {
        return Ok(None);
    }
    if name.is_empty() {
        return Err("A place needs a name.".to_owned());
    }
    if latitude.is_empty() != longitude.is_empty() {
        return Err("Enter both latitude and longitude, or leave both blank.".to_owned());
    }
    Ok(Some(Place {
        name: name.to_owned(),
        latitude: parse_coordinate(latitude, "Latitude", -90.0, 90.0)?,
        longitude: parse_coordinate(longitude, "Longitude", -180.0, 180.0)?,
        url: None,
    }))
}

fn parse_coordinate(value: &str, label: &str, min: f64, max: f64) -> Result<Option<f64>, String> {
    if value.is_empty() {
        return Ok(None);
    }
    let parsed: f64 = value
        .parse()
        .map_err(|_| format!("{label} must be a number."))?;
    if !parsed.is_finite() || parsed < min || parsed > max {
        return Err(format!("{label} is out of range."));
    }
    Ok(Some(parsed))
}

/// Builds the event draft from the composer's `datetime-local` fields.
pub(super) fn event_from_fields(
    start: &str,
    end: &str,
    to_iso: impl Fn(&str) -> Option<String>,
) -> Result<Option<EventDraft>, String> {
    let start = start.trim();
    let end = end.trim();
    if start.is_empty() && end.is_empty() {
        return Ok(None);
    }
    if start.is_empty() {
        return Err("An event needs a start time.".to_owned());
    }
    let start_time = to_iso(start)
        .ok_or_else(|| "That event start time is not one this browser can read.".to_owned())?;
    let end_time = if end.is_empty() {
        None
    } else {
        let parsed_end = to_iso(end)
            .ok_or_else(|| "That event end time is not one this browser can read.".to_owned())?;
        if let (Some(start_epoch), Some(end_epoch)) = (
            rfc3339_epoch_millis(&start_time),
            rfc3339_epoch_millis(&parsed_end),
        ) {
            if end_epoch < start_epoch {
                return Err("Event end time cannot be before start time.".to_owned());
            }
        } else if parsed_end < start_time {
            return Err("Event end time cannot be before start time.".to_owned());
        }
        Some(parsed_end)
    };
    Ok(Some(EventDraft {
        start_time,
        end_time,
    }))
}

/// Parses an RFC 3339 timestamp into Unix epoch milliseconds for ordering comparisons.
fn rfc3339_epoch_millis(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let (date, rest) = trimmed.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let (clock, offset_ms) =
        if let Some(clock) = rest.strip_suffix('Z').or_else(|| rest.strip_suffix('z')) {
            (clock, 0_i64)
        } else {
            let idx = rest.rfind(['+', '-'])?;
            let sign = if rest.as_bytes()[idx] == b'-' {
                -1_i64
            } else {
                1_i64
            };
            let offset = rest.get(idx + 1..)?;
            let (oh, om) = offset.split_once(':')?;
            let oh: i64 = oh.parse().ok()?;
            let om: i64 = om.parse().ok()?;
            (rest.get(..idx)?, sign * (oh * 3600 + om * 60) * 1000)
        };

    let (hms, frac) = clock.split_once('.').unwrap_or((clock, ""));
    let mut hms_parts = hms.split(':');
    let hour: i64 = hms_parts.next()?.parse().ok()?;
    let minute: i64 = hms_parts.next()?.parse().ok()?;
    let second: i64 = hms_parts.next().unwrap_or("0").parse().ok()?;
    let mut millis = 0_i64;
    for (power, ch) in [100_i64, 10, 1].into_iter().zip(frac.bytes()) {
        if !ch.is_ascii_digit() {
            break;
        }
        millis += i64::from(ch - b'0') * power;
    }

    // Howard Hinnant's civil-from-days inverse (days since 1970-01-01).
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + millis - offset_ms)
}

#[component]
pub(super) fn PlaceEventPanel(
    open: RwSignal<bool>,
    name: RwSignal<String>,
    latitude: RwSignal<String>,
    longitude: RwSignal<String>,
    start: RwSignal<String>,
    end: RwSignal<String>,
) -> impl IntoView {
    move || {
        if !open.get() {
            return ().into_any();
        }
        view! {
            <div class="mt-2 flex flex-col gap-2 rounded-box border border-base-300 p-3">
                <div class="flex flex-wrap items-center gap-2">
                    <span class="text-xs font-semibold opacity-60">"Place"</span>
                    <input
                        aria-label="Place name"
                        class="input input-bordered input-sm w-48"
                        placeholder="Place name"
                        prop:value=move || name.get()
                        on:input=move |event| name.set(event_target_value(&event))
                    />
                    <input
                        aria-label="Latitude"
                        class="input input-bordered input-sm w-28"
                        placeholder="Latitude"
                        prop:value=move || latitude.get()
                        on:input=move |event| latitude.set(event_target_value(&event))
                    />
                    <input
                        aria-label="Longitude"
                        class="input input-bordered input-sm w-28"
                        placeholder="Longitude"
                        prop:value=move || longitude.get()
                        on:input=move |event| longitude.set(event_target_value(&event))
                    />
                </div>
                <div class="flex flex-wrap items-center gap-2">
                    <span class="text-xs font-semibold opacity-60">"Event"</span>
                    <label class="flex items-center gap-1 text-xs">
                        "Starts"
                        <input
                            aria-label="Event start"
                            class="input input-bordered input-sm"
                            type="datetime-local"
                            prop:value=move || start.get()
                            on:input=move |event| start.set(event_target_value(&event))
                        />
                    </label>
                    <label class="flex items-center gap-1 text-xs">
                        "Ends"
                        <input
                            aria-label="Event end"
                            class="input input-bordered input-sm"
                            type="datetime-local"
                            prop:value=move || end.get()
                            on:input=move |event| end.set(event_target_value(&event))
                        />
                    </label>
                </div>
            </div>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    use super::{event_from_fields, place_from_fields};

    #[test]
    fn blank_place_fields_make_no_place() {
        assert_eq!(place_from_fields("", "", "").expect("blank is fine"), None);
    }

    #[test]
    fn a_place_name_carries_parsed_coordinates() {
        let place = place_from_fields("Rust Camp", "59.91", "10.75")
            .expect("valid place")
            .expect("place present");
        assert_eq!(place.name, "Rust Camp");
        assert_eq!(place.latitude, Some(59.91));
        assert_eq!(place.longitude, Some(10.75));
        assert_eq!(place.url, None);
    }

    #[test]
    fn a_place_without_a_name_or_with_an_invalid_coordinate_is_refused() {
        assert!(place_from_fields("", "59.91", "10.75").is_err());
        assert!(place_from_fields("Rust Camp", "59.91", "").is_err());
        assert!(place_from_fields("Rust Camp", "", "10.75").is_err());
        assert!(place_from_fields("Rust Camp", "north", "10.75").is_err());
        assert!(place_from_fields("Rust Camp", "91", "10.75").is_err());
    }

    #[test]
    fn an_event_needs_a_start_and_maps_optional_end() {
        let fixed = |value: &str| Some(format!("{value}:00Z"));
        assert_eq!(
            event_from_fields("", "", fixed).expect("blank is fine"),
            None
        );
        assert!(event_from_fields("", "2026-12-01T21:00", fixed).is_err());

        let event = event_from_fields("2026-12-01T18:00", "", fixed)
            .expect("valid event")
            .expect("event present");
        assert_eq!(event.start_time, "2026-12-01T18:00:00Z");
        assert_eq!(event.end_time, None);

        let with_end = event_from_fields("2026-12-01T18:00", "2026-12-01T21:00", fixed)
            .expect("valid event range")
            .expect("event present");
        assert_eq!(with_end.end_time.as_deref(), Some("2026-12-01T21:00:00Z"));

        let same_end = event_from_fields("2026-12-01T18:00", "2026-12-01T18:00", fixed)
            .expect("equal start and end allowed")
            .expect("event present");
        assert_eq!(same_end.end_time.as_deref(), Some("2026-12-01T18:00:00Z"));

        assert!(event_from_fields("2026-12-01T21:00", "2026-12-01T18:00", fixed).is_err());

        // Offset-aware comparison: 19:00+02:00 == 17:00Z < 18:00Z.
        let identity = |value: &str| Some(value.to_owned());
        assert!(
            event_from_fields(
                "2026-12-01T18:00:00Z",
                "2026-12-01T19:00:00+02:00",
                identity
            )
            .is_err()
        );
        assert!(
            event_from_fields(
                "2026-12-01T18:00:00Z",
                "2026-12-01T21:00:00+02:00",
                identity
            )
            .is_ok()
        );
    }
}
