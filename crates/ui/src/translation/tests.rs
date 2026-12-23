//! Pure reads and writes of the translation preference record.

use super::{
    MAX_DISMISSED, Preferences, parse_auto, parse_dismissed, remember_id, serialize_auto,
    serialize_dismissed, target_from_tag, trim_dismissed,
};

#[test]
fn the_defaults_never_translate_and_name_the_fallback_language() {
    let defaults = Preferences::default();
    assert!(!defaults.auto);
    assert_eq!(defaults.target, None);
    assert_eq!(defaults.dismissed, Vec::<String>::new());
    assert_eq!(target_from_tag(None), "en");
}

#[test]
fn the_switch_remembers_only_explicit_on_values() {
    for value in ["true", "1", "on", "yes", " TRUE "] {
        assert!(parse_auto(value), "{value}");
    }
    for value in ["", "false", "FALSE", "0", "off", "no", "maybe"] {
        assert!(!parse_auto(value), "{value}");
    }
    assert_eq!(serialize_auto(true), "true");
    assert_eq!(serialize_auto(false), "false");
}

#[test]
fn the_target_is_the_primary_subtag_when_it_is_a_language_code() {
    assert_eq!(target_from_tag(Some("de-AT")), "de");
    assert_eq!(target_from_tag(Some("pt_BR")), "pt");
    assert_eq!(target_from_tag(Some("EN-us")), "en");
    assert_eq!(target_from_tag(Some("frm")), "frm");
    for invalid in ["", " ", "x", "123", "e1", "english"] {
        assert_eq!(target_from_tag(Some(invalid)), "en", "{invalid}");
    }
}

#[test]
fn a_dismissed_record_round_trips_with_newest_last() {
    let ids = vec!["1".to_owned(), "2".to_owned(), "3".to_owned()];
    let raw = serialize_dismissed(&ids);
    assert_eq!(raw, "1\n2\n3");
    assert_eq!(parse_dismissed(&raw), ids);
}

#[test]
fn a_dismissed_record_drops_blanks_and_moves_a_repeated_id_to_the_end() {
    let parsed = parse_dismissed("\n 1 \n2\n1\n\n3\n");
    assert_eq!(parsed, vec!["2".to_owned(), "1".to_owned(), "3".to_owned()]);
    assert_eq!(parse_dismissed(""), Vec::<String>::new());
}

#[test]
fn a_dismissed_record_keeps_only_the_newest_five_hundred() {
    let ids: Vec<String> = (0..=MAX_DISMISSED).map(|id| id.to_string()).collect();
    let parsed = parse_dismissed(&ids.join("\n"));
    assert_eq!(parsed.len(), MAX_DISMISSED);
    assert_eq!(parsed.first().map(String::as_str), Some("1"));
    let newest = MAX_DISMISSED.to_string();
    assert_eq!(parsed.last().map(String::as_str), Some(newest.as_str()));
}

#[test]
fn a_dismissed_record_stops_reading_at_the_newest_entries() {
    // A record twice the cap, closed by a repeated id: the repeat holds no place of its
    // own, so an id older than the newest entries must not come back by reading further.
    let numbers = MAX_DISMISSED * 2;
    let mut lines: Vec<String> = (0..numbers).map(|id| id.to_string()).collect();
    lines.push("newest".to_owned());
    lines.push("newest".to_owned());
    let parsed = parse_dismissed(&lines.join("\n"));
    assert_eq!(parsed.len(), MAX_DISMISSED);
    assert_eq!(parsed.last().map(String::as_str), Some("newest"));
    let oldest_kept = (numbers - (MAX_DISMISSED - 1)).to_string();
    assert_eq!(
        parsed.first().map(String::as_str),
        Some(oldest_kept.as_str())
    );
    assert_eq!(
        parsed.iter().filter(|id| *id == "newest").count(),
        1,
        "{parsed:?}"
    );
}

#[test]
fn remembering_moves_an_existing_id_to_the_newest_end() {
    let mut ids = vec!["1".to_owned(), "2".to_owned()];
    remember_id(&mut ids, "1");
    assert_eq!(ids, vec!["2".to_owned(), "1".to_owned()]);
}

#[test]
fn trimming_keeps_the_newest_entries() {
    let mut ids: Vec<String> = (0..MAX_DISMISSED + 2).map(|id| id.to_string()).collect();
    trim_dismissed(&mut ids);
    assert_eq!(ids.len(), MAX_DISMISSED);
    assert_eq!(ids.first().map(String::as_str), Some("2"));
}
