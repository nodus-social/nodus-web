//! The browser-push card and the push-scope upgrade it starts.
//!
//! The card reads the server's row first. A token issued before `push` joined the scopes
//! answers `403`, which the bridge exposes as [`bridge::push::PushError::MissingScope`].
//! That is not an outage: the card starts the instance's own OAuth consent page once for
//! this tab, preserving the active session, and returns to Settings → Notifications. A
//! refusal or a host that still withholds the scope leaves the action in place instead of
//! bouncing the tab back into consent.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::Feature;
use nodus_pages::pages::settings::push::{BrowserPushCard, PushKind};

use crate::state::alive::Alive;
use crate::state::bridge::{self, capabilities};

mod flow;
use self::flow::{apply_error, start_upgrade};

/// The browser-push section of Settings → Notifications.
#[component]
pub(super) fn PushCard() -> impl IntoView {
    let at = capabilities::serves();
    let push_feature = Signal::derive(move || {
        nodus_ui::capabilities::admits_feature(at.get().as_ref(), Some(Feature::Push))
    });
    let alive = Alive::new();

    let (push_supported, set_push_supported) = signal(bridge::push::supported());
    let (push_keyed, set_push_keyed) = signal(true);
    let (push_subscribed, set_push_subscribed) = signal(false);
    let (push_working, set_push_working) = signal(false);
    let (push_upgrade_needed, set_push_upgrade_needed) = signal(false);
    let (push_alerts, set_push_alerts) = signal(
        PushKind::ALL
            .into_iter()
            .map(|kind| (kind, true))
            .collect::<Vec<_>>(),
    );
    let (push_error, set_push_error) = signal(None::<String>);

    Effect::new(move |_| {
        if !push_feature.get() {
            return;
        }
        let supported = bridge::push::supported();
        set_push_supported.set(supported);
        if !supported {
            return;
        }
        spawn_local(async move {
            match bridge::push::state().await {
                Ok(state) => alive.if_alive(move || {
                    bridge::push::clear_upgrade_attempt();
                    set_push_upgrade_needed.set(false);
                    set_push_error.set(None);
                    set_push_keyed.set(state.keyed);
                    set_push_subscribed.set(state.subscription.is_some());
                    if let Some(subscription) = state.subscription {
                        set_push_alerts.set(
                            PushKind::ALL
                                .into_iter()
                                .map(|kind| (kind, subscription.alerts.get(kind.wire())))
                                .collect(),
                        );
                    }
                }),
                Err(bridge::push::PushError::MissingScope) => alive.if_alive(|| {
                    set_push_upgrade_needed.set(true);
                    if let Some(notice) = bridge::push::take_upgrade_notice() {
                        set_push_error.set(Some(notice));
                    } else if !bridge::push::upgrade_attempted() {
                        start_upgrade(
                            alive,
                            push_working,
                            set_push_working,
                            set_push_upgrade_needed,
                            set_push_error,
                        );
                    }
                }),
                Err(error) => alive.if_alive(|| {
                    set_push_error.set(Some(error.sentence().to_owned()));
                }),
            }
        });
    });

    let on_push_toggle = Callback::new(move |enabled: bool| {
        set_push_working.set(true);
        set_push_error.set(None);
        // The checkbox has already moved in the DOM; the signal moving with it is what makes
        // a refusal able to put it back. Without this the browser's own click state and the
        // card's state disagree until the next reload.
        set_push_subscribed.set(enabled);
        spawn_local(async move {
            let outcome = if enabled {
                bridge::push::subscribe(bridge::push::Alerts::default()).await
            } else {
                bridge::push::unsubscribe().await
            };
            match outcome {
                Ok(()) => alive.if_alive(|| {
                    set_push_alerts.set(
                        PushKind::ALL
                            .into_iter()
                            .map(|kind| (kind, enabled))
                            .collect(),
                    );
                    set_push_working.set(false);
                }),
                Err(error) => {
                    alive.if_alive(|| set_push_subscribed.set(!enabled));
                    apply_error(
                        &error,
                        alive,
                        push_working,
                        set_push_working,
                        set_push_upgrade_needed,
                        set_push_error,
                    );
                }
            }
        });
    });

    let on_push_alert_change = Callback::new(move |(kind, enabled): (PushKind, bool)| {
        let mut next = bridge::push::Alerts::default();
        for (other, value) in push_alerts.get_untracked() {
            next.set(other.wire(), value);
        }
        next.set(kind.wire(), enabled);
        set_push_alerts.update(|rows| {
            if let Some(row) = rows.iter_mut().find(|(other, _)| *other == kind) {
                row.1 = enabled;
            }
        });
        spawn_local(async move {
            if let Err(error) = bridge::push::update(next).await {
                let missing = matches!(&error, bridge::push::PushError::MissingScope);
                let sentence = (!missing).then(|| error.sentence().to_owned());
                alive.if_alive(move || {
                    set_push_alerts.update(|rows| {
                        if let Some(row) = rows.iter_mut().find(|(other, _)| *other == kind) {
                            row.1 = !enabled;
                        }
                    });
                    set_push_error.set(sentence);
                });
                if missing {
                    apply_error(
                        &error,
                        alive,
                        push_working,
                        set_push_working,
                        set_push_upgrade_needed,
                        set_push_error,
                    );
                }
            }
        });
    });

    let on_push_upgrade = Callback::new(move |()| {
        start_upgrade(
            alive,
            push_working,
            set_push_working,
            set_push_upgrade_needed,
            set_push_error,
        );
    });

    let push_error_text: Signal<Option<String>> = push_error.into();

    view! {
        <Show when=move || push_feature.get()>
            <BrowserPushCard
                supported=Signal::from(push_supported)
                keyed=Signal::from(push_keyed)
                subscribed=Signal::from(push_subscribed)
                upgrade_needed=Signal::from(push_upgrade_needed)
                working=Signal::from(push_working)
                alerts=Signal::from(push_alerts)
                error=push_error_text
                on_toggle=Some(on_push_toggle)
                on_alert_change=Some(on_push_alert_change)
                on_upgrade=Some(on_push_upgrade)
            />
        </Show>
    }
}
