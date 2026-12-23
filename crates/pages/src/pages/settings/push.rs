//! The browser push card: whether this browser is subscribed, and what it is told about.
//!
//! Two facts decide what the card can offer, and both come from outside it: whether the
//! browser has a `PushManager` and a service worker at all, and whether the instance
//! advertises `push`. A browser that cannot subscribe is told so in one sentence instead of
//! being shown a toggle that would fail; when the instance does not advertise push the card
//! is not painted (the route decides that), because a missing capability name is the
//! instance's answer, not a browser the reader can fix.
//!
//! Only the four kinds the sender filters on are offered. An alert kind the card cannot name
//! is a switch whose label nobody can check against what arrives. When the stored token does
//! not include the `push` scope, the card offers one upgrade action instead of a toggle that
//! would fail.

use leptos::prelude::*;

use crate::components::panel::Panel;

/// The sentence a browser without push support is shown.
pub const UNSUPPORTED: &str =
    "This browser cannot receive push notifications: it has no PushManager or no service worker.";

/// The sentence a client the instance gave no push key is shown. Without a key the browser
/// cannot subscribe, so the card offers no toggle. Spelled the same in
/// `web_client::state::bridge::push::NO_KEY`, which is what a subscribe that raced the card
/// answers with — one sentence reaches the reader either way.
pub const NO_KEY: &str =
    "This instance did not publish a push key to this client, so this browser cannot subscribe.";

/// The action that asks the instance for the `push` scope without signing out.
pub const UPGRADE_ACTION: &str = "Allow push notifications";

/// The sentence shown when this session's token has no `push` scope. Spelled once here and
/// reused by the bridge's error sentence, so the promise (the current session stays active)
/// and the action cannot drift apart.
pub const UPGRADE_REQUIRED: &str = "Push notifications are not enabled for this browser yet. \
     Choose “Allow push notifications” to grant them; your current session stays active.";

/// The kinds of push notification this instance delivers, in the order the card lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushKind {
    Mention,
    Favourite,
    Reblog,
    Follow,
}

impl PushKind {
    /// Every kind, in the order the card lists them.
    pub const ALL: [Self; 4] = [Self::Mention, Self::Favourite, Self::Reblog, Self::Follow];

    /// What the row calls this kind.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mention => "Mentions",
            Self::Favourite => "Favourites",
            Self::Reblog => "Boosts",
            Self::Follow => "Follows",
        }
    }

    /// The name the wire uses, which is also the name the card's checkbox carries.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Mention => "mention",
            Self::Favourite => "favourite",
            Self::Reblog => "reblog",
            Self::Follow => "follow",
        }
    }
}

/// The push card.
#[component]
pub fn BrowserPushCard(
    /// Whether this browser has a `PushManager` and a service worker.
    #[prop(into)]
    supported: Signal<bool>,
    /// Whether the instance gave this client a push key at all.
    #[prop(into)]
    keyed: Signal<bool>,
    /// Whether the browser currently holds a subscription.
    #[prop(into)]
    subscribed: Signal<bool>,
    /// Whether the stored token lacks `push` and needs the upgrade action.
    #[prop(into)]
    upgrade_needed: Signal<bool>,
    /// Whether a subscribe, unsubscribe, alert update or upgrade is in flight.
    #[prop(into)]
    working: Signal<bool>,
    /// The alert flags, one per kind, in [`PushKind::ALL`] order.
    #[prop(into)]
    alerts: Signal<Vec<(PushKind, bool)>>,
    /// The last refusal, printed in place: a permission the reader denied, or the server's
    /// own sentence when it refused the subscription.
    #[prop(into)]
    error: Signal<Option<String>>,
    /// Called with the new subscribed state when the toggle changes.
    #[prop(optional_no_strip)]
    on_toggle: Option<Callback<bool>>,
    /// Called with the kind and its new value when a checkbox changes.
    #[prop(optional_no_strip)]
    on_alert_change: Option<Callback<(PushKind, bool)>>,
    /// Called when the reader chooses the upgrade action.
    #[prop(optional_no_strip)]
    on_upgrade: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <Panel
            title="Notifications in this browser"
            description="Receive notifications for new activity even when this tab is not open"
        >
            <Show when=move || !supported.get()>
                <p class="text-sm opacity-70">{UNSUPPORTED}</p>
            </Show>

            <Show when=move || supported.get() && !keyed.get()>
                <p class="text-sm opacity-70">{NO_KEY}</p>
            </Show>

            <Show when=move || supported.get() && keyed.get() && upgrade_needed.get()>
                <div class="flex flex-col gap-3">
                    <p class="text-sm">{UPGRADE_REQUIRED}</p>
                    <button
                        type="button"
                        class="btn btn-primary btn-sm self-start"
                        disabled=move || working.get()
                        on:click=move |_| {
                            if let Some(on_upgrade) = on_upgrade {
                                on_upgrade.run(());
                            }
                        }
                    >
                        {move || if working.get() {
                            "Opening your instance…"
                        } else {
                            UPGRADE_ACTION
                        }}
                    </button>
                    <Show when=move || error.get().is_some()>
                        <p class="text-sm text-error" role="alert">
                            {move || error.get().unwrap_or_default()}
                        </p>
                    </Show>
                </div>
            </Show>

            // Nothing at all when either fact is missing: a disabled toggle invites a click
            // that cannot do anything, and the sentence above already said why.
            <Show when=move || supported.get() && keyed.get() && !upgrade_needed.get()>
            <div class="flex flex-col gap-4">
                <div class="flex items-center justify-between">
                    <span class="text-sm font-medium">"Push notifications in this browser"</span>
                    <input
                        type="checkbox"
                        class="toggle"
                        aria-label="Push notifications in this browser"
                        // A PROPERTY, not an attribute: a refusal puts the value back, and an
                        // attribute write does not move the DOM property the reader sees.
                        prop:checked=move || subscribed.get()
                        disabled=move || working.get()
                        on:change=move |event| {
                            if let Some(on_toggle) = on_toggle {
                                on_toggle.run(event_target_checked(&event));
                            }
                        }
                    />
                </div>

                <Show when=move || working.get()>
                    <p class="text-xs opacity-60" role="status">
                        {move || if subscribed.get() { "Turning off…" } else { "Turning on…" }}
                    </p>
                </Show>

                <Show when=move || error.get().is_some()>
                    <p class="text-sm text-error" role="alert">
                        {move || error.get().unwrap_or_default()}
                    </p>
                </Show>

                <Show when=move || subscribed.get() && !working.get()>
                    <div class="flex flex-col gap-2 rounded-box bg-base-200 p-3">
                        <p class="text-xs font-semibold">"Notify me about"</p>
                        <For
                            each=move || alerts.get()
                            key=|(kind, _)| kind.wire()
                            children=move |(kind, enabled)| {
                                view! {
                                    <label class="flex cursor-pointer items-center gap-2">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-sm"
                                            name=kind.wire()
                                            checked=enabled
                                            on:change=move |event| {
                                                if let Some(on_alert_change) = on_alert_change {
                                                    on_alert_change
                                                        .run((kind, event_target_checked(&event)));
                                                }
                                            }
                                        />
                                        <span class="text-sm">{kind.label()}</span>
                                    </label>
                                }
                            }
                        />
                    </div>
                </Show>
            </div>
            </Show>
        </Panel>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
