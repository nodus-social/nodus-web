//! The sync card never claims it is still asking after the read already failed.

use leptos::prelude::*;

use super::SyncRows;

fn render(state: Option<bool>, result: Option<String>, load_error: Option<String>) -> String {
    Owner::new().with(|| {
        view! {
            <SyncRows
                state=Signal::stored(state)
                busy=Signal::stored(false)
                result=Signal::stored(result)
                load_error=load_error.map(|error| Signal::stored(Some(error)))
            />
        }
        .to_html()
    })
}

#[test]
fn a_failed_load_shows_the_error_instead_of_asking() {
    let html = render(
        None,
        None,
        Some(String::from(
            "Could not read your background sync setting: HTTP 500",
        )),
    );
    assert!(!html.contains("Asking the server what it holds"), "{html}");
    assert!(
        html.contains("Could not read your background sync setting"),
        "{html}"
    );
    assert!(
        html.contains("disabled"),
        "the button stays disabled: {html}"
    );
}

/// A caller that reports the read failure through the shared result signal is handled the
/// same way, so the card cannot keep asking because it was handed the error on the other
/// channel.
#[test]
fn a_failed_result_while_the_state_is_unknown_stops_asking() {
    let html = render(
        None,
        Some(String::from(
            "Could not read your background sync setting: HTTP 500",
        )),
        None,
    );
    assert!(!html.contains("Asking the server what it holds"), "{html}");
    assert!(
        html.contains("Could not read your background sync setting"),
        "{html}"
    );
}

#[test]
fn a_loaded_consent_keeps_the_success_copy_and_its_result() {
    let html = render(
        Some(true),
        Some(String::from("Background sync is off.")),
        None,
    );
    assert!(
        html.contains("This account is synced by the server."),
        "{html}"
    );
    assert!(html.contains("Background sync is off."), "{html}");
    assert!(!html.contains("Asking the server what it holds"), "{html}");
}

#[test]
fn an_unknown_consent_without_a_failure_still_asks() {
    let html = render(None, None, None);
    assert!(html.contains("Asking the server what it holds"), "{html}");
}
