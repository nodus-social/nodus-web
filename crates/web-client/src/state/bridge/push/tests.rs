use super::*;

#[test]
fn base64url_decodes_the_url_safe_alphabet() {
    assert_eq!(decode_base64url("SGVsbG8").as_deref(), Some(&b"Hello"[..]));
    assert_eq!(
        decode_base64url("SGVsbG8h").as_deref(),
        Some(&b"Hello!"[..])
    );
    assert_eq!(decode_base64url("_-8").as_deref(), Some(&[255, 239][..]));
    assert_eq!(decode_base64url("SGVsbG8=").as_deref(), Some(&b"Hello"[..]));
}

#[test]
fn base64url_refuses_what_is_not_base64() {
    assert_eq!(decode_base64url(""), None);
    assert_eq!(decode_base64url("S"), None);
    assert_eq!(decode_base64url("not base64!"), None);
}

#[test]
fn alerts_round_trip_by_wire_name() {
    let mut alerts = Alerts::default();
    assert!(alerts.get("reblog"));
    alerts.set("reblog", false);
    assert!(!alerts.get("reblog"));
    assert!(alerts.get("mention"));
    alerts.set("poll", true);
    assert!(!alerts.get("poll"));
}

#[test]
fn alerts_keep_the_default_for_a_kind_a_row_omits() {
    let parsed: Result<Alerts, _> = serde_json::from_str(r#"{"favourite": false}"#);
    let alerts = parsed.unwrap_or_default();
    assert!(!alerts.favourite);
    assert!(alerts.mention);
    assert!(alerts.reblog);
    assert!(alerts.follow);
}

#[test]
fn alerts_serialize_as_the_four_names_the_sender_filters_on() {
    let value = serde_json::to_value(Alerts::default()).unwrap_or_default();
    assert_eq!(value["mention"], true);
    assert_eq!(value["favourite"], true);
    assert_eq!(value["reblog"], true);
    assert_eq!(value["follow"], true);
    assert_eq!(value.as_object().map(serde_json::Map::len), Some(4));
}

#[test]
fn a_token_without_the_push_scope_maps_to_the_upgrade_action() {
    let error = refusal(&nodus_mastodon::Error::Unauthorized);
    assert_eq!(error, PushError::MissingScope);
    let sentence = error.sentence();
    assert_eq!(sentence, SCOPE_REFUSED);
    assert_eq!(sentence, UPGRADE_REQUIRED);
    assert!(!sentence.contains("sign out"), "{sentence}");
    assert!(!sentence.contains("sign in again"), "{sentence}");
    assert!(sentence.contains(UPGRADE_ACTION), "{sentence}");
}

#[test]
fn a_server_refusal_keeps_its_own_sentence() {
    let error = nodus_mastodon::Error::Status {
        status: 422,
        message: "still used by a post".to_owned(),
    };
    assert_eq!(
        refusal(&error),
        PushError::Message("still used by a post".to_owned())
    );
    assert_eq!(refusal(&error).sentence(), "still used by a post");
}

#[test]
fn an_upgrade_failure_names_the_reason_and_the_action() {
    let sentence = upgrade_failure("The instance did not authorize the app: access_denied");
    assert!(sentence.contains("access_denied"), "{sentence}");
    assert!(sentence.contains(UPGRADE_ACTION), "{sentence}");
    assert!(
        sentence.contains("current session stays active"),
        "{sentence}"
    );
    assert!(!sentence.contains("sign out"), "{sentence}");
    assert!(!sentence.contains("sign in again"), "{sentence}");
}
