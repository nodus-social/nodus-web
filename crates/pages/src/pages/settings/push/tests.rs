use super::*;

/// The state the card is painted in. A named case rather than four positional booleans: the
/// flags are not interchangeable, and a swapped pair would paint a state no test names.
#[derive(Clone, Copy)]
enum Case {
    /// This browser has no `PushManager` or no service worker.
    Unsupported,
    /// The browser could subscribe but the instance published no push key.
    Keyless,
    /// Ready to subscribe, and not yet subscribed.
    Off,
    /// Subscribed, with the four kinds to choose from.
    On,
    /// The stored token lacks `push`, so the card offers the upgrade action.
    NeedsUpgrade,
}

impl Case {
    /// The `(supported, keyed, subscribed, upgrade_needed)` the card is given.
    fn signals(self) -> (bool, bool, bool, bool) {
        match self {
            Self::Unsupported => (false, false, false, false),
            Self::Keyless => (true, false, false, false),
            Self::Off => (true, true, false, false),
            Self::On => (true, true, true, false),
            Self::NeedsUpgrade => (true, true, false, true),
        }
    }
}

/// A `<For>` inside the card needs a reactive owner, and a test that builds the view
/// outside one panics in `for_loop` with "no reactive owner" — the same rule the shell
/// documents: a reactive value needs something that outlives it.
fn painted(case: Case, error: Option<&str>) -> String {
    let (supported, keyed, subscribed, upgrade_needed) = case.signals();
    let owner = Owner::new();
    owner.with(|| {
        view! {
            <BrowserPushCard
                supported=Signal::stored(supported)
                keyed=Signal::stored(keyed)
                subscribed=Signal::stored(subscribed)
                upgrade_needed=Signal::stored(upgrade_needed)
                working=Signal::stored(false)
                alerts=Signal::stored(
                    PushKind::ALL.iter().map(|kind| (*kind, true)).collect::<Vec<_>>(),
                )
                error=Signal::stored(error.map(str::to_owned))
                on_toggle=Some(Callback::new(|_| {}))
                on_alert_change=Some(Callback::new(|_| {}))
                on_upgrade=Some(Callback::new(|()| {}))
            />
        }
        .to_html()
    })
}

#[test]
fn a_browser_without_push_is_told_so_in_one_sentence() {
    let html = painted(Case::Unsupported, None);
    assert!(html.contains("cannot receive push notifications"), "{html}");
    assert!(!html.contains("Notify me about"), "{html}");
}

#[test]
fn a_supported_browser_is_offered_the_toggle() {
    let html = painted(Case::Off, None);
    assert!(
        !html.contains("cannot receive push notifications"),
        "{html}"
    );
    assert!(
        html.contains("Push notifications in this browser"),
        "{html}"
    );
    assert!(!html.contains("Notify me about"), "{html}");
}

#[test]
fn a_client_with_no_push_key_is_told_so_and_offered_no_toggle() {
    let html = painted(Case::Keyless, None);
    assert!(html.contains("did not publish a push key"), "{html}");
    assert!(
        !html.contains("Push notifications in this browser"),
        "{html}"
    );
    assert!(!html.contains("Notify me about"), "{html}");
}

#[test]
fn a_subscription_offers_the_four_kinds() {
    let html = painted(Case::On, None);
    assert!(html.contains("Notify me about"), "{html}");
    assert!(html.contains("Mentions"), "{html}");
    assert!(html.contains("Favourites"), "{html}");
    assert!(html.contains("Boosts"), "{html}");
    assert!(html.contains("Follows"), "{html}");
}

#[test]
fn a_refusal_is_printed_where_the_card_is() {
    let html = painted(Case::Off, Some("permission was denied"));
    assert!(html.contains("permission was denied"), "{html}");
}

#[test]
fn a_session_without_push_scope_is_offered_the_upgrade_action() {
    let html = painted(Case::NeedsUpgrade, None);
    assert!(html.contains(UPGRADE_REQUIRED), "{html}");
    assert!(html.contains(UPGRADE_ACTION), "{html}");
    assert!(html.contains("current session stays active"), "{html}");
    assert!(!html.contains("Notify me about"), "{html}");
    assert!(!html.contains("Turning on"), "{html}");
}

#[test]
fn an_upgrade_refusal_keeps_the_action_and_its_reason() {
    let html = painted(
        Case::NeedsUpgrade,
        Some("Push notifications are still off: access_denied"),
    );
    assert!(html.contains("still off: access_denied"), "{html}");
    assert!(html.contains(UPGRADE_ACTION), "{html}");
}

#[test]
fn wire_names_are_the_ones_the_sender_filters_on() {
    assert_eq!(PushKind::Mention.wire(), "mention");
    assert_eq!(PushKind::Favourite.wire(), "favourite");
    assert_eq!(PushKind::Reblog.wire(), "reblog");
    assert_eq!(PushKind::Follow.wire(), "follow");
}

#[test]
fn loading_label_matches_the_target_state() {
    let render_working = |subscribed: bool| {
        Owner::new().with(|| {
            view! {
                <BrowserPushCard
                    supported=Signal::stored(true)
                    keyed=Signal::stored(true)
                    subscribed=Signal::stored(subscribed)
                    upgrade_needed=Signal::stored(false)
                    working=Signal::stored(true)
                    alerts=Signal::stored(Vec::new())
                    error=Signal::stored(None::<String>)
                />
            }
            .to_html()
        })
    };
    let turning_on = render_working(true);
    assert!(turning_on.contains("Turning on…"), "{turning_on}");
    assert!(!turning_on.contains("Turning off…"), "{turning_on}");

    let turning_off = render_working(false);
    assert!(turning_off.contains("Turning off…"), "{turning_off}");
    assert!(!turning_off.contains("Turning on…"), "{turning_off}");
}
