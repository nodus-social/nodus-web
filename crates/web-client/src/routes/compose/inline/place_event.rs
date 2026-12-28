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
    let end_time =
        if end.is_empty() {
            None
        } else {
            Some(to_iso(end).ok_or_else(|| {
                "That event end time is not one this browser can read.".to_owned()
            })?)
        };
    Ok(Some(EventDraft {
        start_time,
        end_time,
    }))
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
        assert!(place_from_fields("Rust Camp", "north", "").is_err());
        assert!(place_from_fields("Rust Camp", "91", "").is_err());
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
    }
}
