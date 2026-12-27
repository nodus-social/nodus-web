//! The one capability answer the shared screens gate on.
//!
//! `/api/v1/meta` is the only capability list any server publishes; the SDK probes it once
//! per instance and answers the other two protocols from its probed baseline. This module
//! turns that into the value the views ask, so the gate itself lives in `nodus-ui` and reads
//! the same answer on both paints.
//!
//! One correction is made here and only here: `load_capabilities` falls back to the Mastodon
//! baseline when no meta document answers, which is the compatibility floor, but a Misskey
//! session is not that floor — reading it as Mastodon would hide what that instance really
//! serves.
//!
//! ## The server already answered
//!
//! A page the server painted carries the same answer in `#nodus-page`, under
//! `capabilities`. Reading it before the probe means the first client render gates on the
//! answer the first paint already used, and the one read of `/api/v1/meta` is skipped
//! rather than repeated. A page without the island (a static deploy, a client-side route,
//! an answer that failed server-side) still negotiates, which is the fallback.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use leptos::prelude::*;
use nodus_client_sdk::protocol::Protocol;
use nodus_ui::capabilities::{Capabilities, Surface};

use super::{WebSdk, provider};

thread_local! {
    /// The island's answer, read once. `Some(None)` records that this document had none,
    /// so a static page does not re-parse the DOM on every read.
    static SEEDED: RefCell<Option<Option<Capabilities>>> = const { RefCell::new(None) };
    /// The host whose session the island described, as it was when the island was read.
    ///
    /// The server paints the answer for the account that asked for the document, so it is
    /// that account's instance's answer and not the browser's: see [`belongs_to_session`].
    static SEED_HOST: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The SDKs whose question is in flight.
    ///
    /// A set rather than one slot because one SDK can be asked by two paths at once (the
    /// build that installed it and a sign-in that replaced the session under it), and a
    /// switch can install the next account's SDK while the previous one is still asking:
    /// the second ask for the same SDK must not send another request, and a completion
    /// must release only its own SDK's claim.
    static ASKING: RefCell<Vec<Weak<WebSdk>>> = const { RefCell::new(Vec::new()) };
    /// Whether the negotiation this document started has landed. Created by
    /// [`install`] before the first mount, for the same reason the other counters are:
    /// a signal minted mid-render belongs to that render and is disposed with it.
    static NEGOTIATED: RefCell<Option<RwSignal<bool>>> = const { RefCell::new(None) };
}

/// Creates the signal [`serves`] watches for the negotiated answer.
pub(crate) fn install() {
    NEGOTIATED.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(RwSignal::new(false));
        }
    });
}

fn negotiated() -> RwSignal<bool> {
    NEGOTIATED
        .with_borrow(|slot| *slot)
        .expect("install_reactive_root() must run before the capability question")
}

/// Records that the negotiation answered, so the first frame that had no answer can say so.
pub(crate) fn note_negotiated() {
    negotiated().set(true);
}

/// Asks the account's instance what it serves, once per SDK at a time.
///
/// The answer is the SDK's own, which is what lets a screen read it for whichever account
/// is on screen: [`seeded`] only ever speaks for the host the document was painted for.
pub(super) fn negotiate(sdk: &Rc<WebSdk>) {
    let asking = ASKING.with_borrow_mut(|asking| {
        asking.retain(|held| held.strong_count() > 0);
        if asking
            .iter()
            .any(|held| held.upgrade().is_some_and(|held| Rc::ptr_eq(&held, sdk)))
        {
            return true;
        }
        asking.push(Rc::downgrade(sdk));
        false
    });
    if asking {
        return;
    }
    let sdk = Rc::clone(sdk);
    let fallback = match super::provider::protocol().get_untracked() {
        nodus_client_sdk::protocol::Protocol::Misskey => Capabilities::misskey(),
        _ => Capabilities::mastodon(),
    };
    wasm_bindgen_futures::spawn_local(async move {
        sdk.load_capabilities_with_fallback(fallback).await;
        ASKING.with_borrow_mut(|asking| {
            asking.retain(|held| held.upgrade().is_some_and(|held| !Rc::ptr_eq(&held, &sdk)));
        });
        note_negotiated();
    });
}

/// Settles the capability answer for a session a sign-in has just put on screen.
///
/// A sign-in replaces the session the document was painted for, and the island answered
/// for that account's host: the SDK built for the account arriving took an answer that
/// describes another instance (or was never asked at all), so it asks its own.
pub(super) fn settle_session(sdk: &Rc<WebSdk>) {
    if seeded().is_some() || !island_answered() {
        return;
    }
    negotiate(sdk);
}

/// Whether the document's island carried an answer, whatever host it described.
fn island_answered() -> bool {
    SEEDED.with_borrow(|slot| matches!(slot, Some(Some(_))))
}

/// Drops the island's capability answer, for the session that painted it ending.
///
/// `Some(None)` rather than `None`: the island is still in the document, and a lazy re-read
/// would resurrect the previous account's answer.
pub(super) fn forget() {
    SEEDED.with_borrow_mut(|slot| *slot = Some(None));
    SEED_HOST.with_borrow_mut(|host| *host = None);
}

/// Puts the island back to unread, for a test that has to watch the one read.
#[cfg(test)]
pub(super) fn reread_island() {
    SEEDED.with_borrow_mut(|slot| *slot = None);
    SEED_HOST.with_borrow_mut(|host| *host = None);
}

/// The capability answer the server painted into this document, if it painted one for the
/// account on screen.
///
/// Public to the bridge so `build_live` can skip the negotiation the island already
/// answered; the read is lazy because the island is read before the mount replaces the
/// node that holds it.
pub(crate) fn seeded() -> Option<Capabilities> {
    read_seed();
    if !belongs_to_session() {
        return None;
    }
    SEEDED.with_borrow(Clone::clone).flatten()
}

/// Reads the island once, and remembers whose session it described.
fn read_seed() {
    SEEDED.with(|slot| {
        if slot.borrow().is_some() {
            return;
        }
        let answer = read_island();
        let host = super::session_host();
        SEED_HOST.with_borrow_mut(|known| *known = host);
        *slot.borrow_mut() = Some(answer);
    });
}

/// Whether the island's answer describes the account on screen.
///
/// The island is painted for the session that asked for the document, so its answer is
/// about that account's instance and nobody else's: another host would be drawn with the
/// surfaces the previous one advertised, and the SDK for the account arriving was never
/// asked its own answer (the island stood in for it). A switch that stays on the host keeps
/// the answer, because it is a fact about the server rather than about the account.
fn belongs_to_session() -> bool {
    SEED_HOST.with_borrow(|known| *known == super::session_host())
}

/// Reads `#nodus-page`'s `capabilities` value into the typed answer.
fn read_island() -> Option<Capabilities> {
    let document = web_sys::window()?.document()?;
    let text = document.get_element_by_id("nodus-page")?.text_content()?;
    seed_from(&serde_json::from_str(&text).ok()?)
}

/// The answer inside a parsed island, if it carries one.
///
/// The value is the server's own serialized [`Capabilities`], so `provider` and `contract`
/// survive beside the list; a page from an older server has no such key and seeds nothing.
fn seed_from(island: &serde_json::Value) -> Option<Capabilities> {
    serde_json::from_value(island.get("capabilities")?.clone()).ok()
}

/// The island's answer when the page carried one, the negotiated one once it lands.
fn prefer(seed: Option<Capabilities>, negotiated: Option<Capabilities>) -> Option<Capabilities> {
    seed.or(negotiated)
}

/// What this session's server serves, as the screens read it.
///
/// Derived from the store's own revision and the negotiated protocol, so it refreshes when
/// the session changes (a switch rebuilds the SDK and its store) and when the probe lands,
/// without a second read of `/api/v1/meta` anywhere. A capability answer painted into the
/// document is preferred over both: the first paint used it, and the first client render
/// must agree with it.
///
/// `None` until one of them is known. The first client render runs before the negotiation
/// this page started has landed, and `None` is the only answer that matches the server's
/// paint: it means "ask me later", which every gate draws permissively, exactly as the
/// server's `None` did. Answering the floor (`Capabilities::mastodon()`) instead painted a
/// rail without the Nodus shelf the server had just drawn, and hydration died on the
/// difference.
#[must_use]
pub fn serves() -> Signal<Option<Capabilities>> {
    let revision = super::revision();
    let extensions = super::extensions_revision();
    let protocol = provider::protocol();
    let answered = negotiated();
    Signal::derive(move || {
        revision.get();
        extensions.get();
        let seeded = seeded();
        if seeded.is_none() && !answered.get() {
            return None;
        }
        let settled = super::with_sdk(|sdk| sdk.state().capabilities.get());
        // A Nodus answer is authoritative whatever the dialect probe said: it published a
        // list, and only our API publishes one.
        let heard = if settled.knows_extensions() {
            settled
        } else {
            match protocol.get() {
                Protocol::Misskey => Capabilities::misskey(),
                Protocol::Mastodon | Protocol::Nodus => settled,
            }
        };
        prefer(seeded, Some(heard))
    })
}

/// Whether this session's server serves one surface, alone, so a control can be drawn from
/// it without reading the whole answer.
#[must_use]
pub fn served(surface: Surface) -> Signal<bool> {
    let at = serves();
    Signal::derive(move || nodus_ui::capabilities::admits(at.get().as_ref(), surface))
}

/// The one sentence a failed command should show instead of the transport's own text.
#[must_use]
pub fn explained(error: &str) -> String {
    nodus_ui::capabilities::explain(Some(error.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_islands_answer_wins_over_a_probe() {
        let island = serde_json::json!({
            "capabilities": {
                "contract": "0.1.0",
                "provider": "nodus",
                "features": ["admin", "moderation", "lists", "feed_accounts"],
                "unknown": []
            }
        });
        let seed = seed_from(&island).expect("the island names the server's features");
        let probed = Capabilities::mastodon();
        assert!(!probed.supports(nodus_ui::capabilities::Feature::Admin));
        assert!(
            prefer(Some(seed), Some(probed))
                .expect("the island's answer is the one the first paint used")
                .supports(nodus_ui::capabilities::Feature::Admin)
        );
    }

    #[test]
    fn a_page_without_an_answer_keeps_the_probe() {
        let island = serde_json::json!({ "which": "home", "statuses": [] });
        assert!(seed_from(&island).is_none());
    }
}
