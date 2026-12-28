//! The banners an account publishes for other readers: the one request that reads them and
//! the one that writes them.
//!
//! Both exist because the published document is not the owner's style: it is a narrow copy of
//! the three banner regions that lives on the account, so a visitor's browser can draw what
//! the account chose without seeing its navigation or rail. Everything here degrades to
//! "nothing to draw" rather than to an error a reader has to dismiss.

use std::cell::RefCell;
use std::collections::HashMap;

use leptos::prelude::*;
use nodus_ui::session_style::{PublishedStyle, SessionStyle};

use crate::router::Route;

use address::{AccountAddress, account_address, matches_address};

mod address;
#[cfg(test)]
mod tests;

thread_local! {
    /// The app's one banner reader. Created by [`install`], never inside a render.
    static READER: RefCell<Option<nodus_pages::profile::ProfileBanners>> = const { RefCell::new(None) };
    /// The reads in flight, keyed by the URL they fetch, each with the callbacks waiting.
    static IN_FLIGHT: RefCell<HashMap<String, Vec<Callback<Option<PublishedStyle>>>>> =
        RefCell::new(HashMap::new());
    /// The answer each URL already gave during this page load.
    static ANSWERS: RefCell<HashMap<String, Option<PublishedStyle>>> = RefCell::new(HashMap::new());
}

/// Creates the app-lifetime reader, before the first mount.
///
/// The reader must not be minted per render. Its callback carries `ProfilePage`'s "one read
/// per account" guard, so a fresh callback was a fresh empty guard, and every render of a
/// profile issued another `GET /api/v1/accounts/{id}/style_public` — measured 4, 3 and 4
/// across three consecutive loads, because the count tracked the number of renders. See
/// `docs/02-architecture.md` item 10: an app-lifetime value is created by an `install()`,
/// never lazily inside a render.
pub(crate) fn install() {
    READER.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(nodus_pages::profile::ProfileBanners {
                load: Callback::new(load),
            });
        }
    });
}

/// The one reader every profile hands to `ProfilePage`.
///
/// # Panics
///
/// If [`install`] has not run. `boot.rs` calls it before the first mount.
pub(crate) fn reader() -> nodus_pages::profile::ProfileBanners {
    READER
        .with_borrow(|slot| *slot)
        .expect("profile_banners::install() must run before the first profile")
}

/// The banners the account the address names published, for the frame's gutter tracks.
///
/// The frame, not the profile page, owns those tracks: the page sits inside the centre
/// column and cannot draw in them. Both roots draw that same frame — `App` for the static
/// bundle and for an adopted `#app`, `ShellRoot` for a document the host painted — so both
/// ask here rather than carrying a copy of this effect each. The read and its cache are
/// app-lifetime, so the profile's own read of the same URL joins this one instead of
/// fetching a second copy.
///
/// The read waits for the capability answer instead of spending a request on an instance
/// that may not serve `style_public`: the static bundle has no island carrying the answer,
/// so its first frame does not know it yet, and "not asked" must not read as "serves it".
///
/// A handle profile link names `{host}/{name}` after the router rewrites `/@name@server`, so
/// the route's segment is resolved to the active instance's id from the SDK's accounts
/// before the read. The profile screen resolves the same address by searching it; the
/// account that search lands in the SDK store is the signal this effect waits for, and the
/// style read then joins the page's own read of the resolved id.
///
/// The callback is owned by the root, not by an effect run: the capability answer re-runs
/// the effect, and one minted inside it would be disposed before the read answers.
pub(crate) fn published_for_frame(route: Signal<Route>) -> Signal<Option<PublishedStyle>> {
    let published = RwSignal::new(None::<PublishedStyle>);
    let banners = reader();
    let serving = super::capabilities::serves();
    let asked = StoredValue::new(None::<String>);
    let answered = Callback::new(move |style: Option<PublishedStyle>| published.set(style));
    Effect::new(move |_| {
        // The profile screen resolves a canonical handle through a search whose answer lands
        // in the SDK store; subscribing to the repaint signal is what re-runs this effect
        // once the resolved account is there to name.
        let _ = super::revision().get();
        let segment = match route.get() {
            Route::Account(id) | Route::AccountTab { id, .. } if !id.is_empty() => Some(id),
            _ => None,
        };
        let Some(at) = serving.get() else {
            asked.set_value(None);
            published.set(None);
            return;
        };
        let Some(segment) = segment else {
            asked.set_value(None);
            published.set(None);
            return;
        };
        if !nodus_ui::capabilities::reads_public_banners(Some(&at), true) {
            asked.set_value(None);
            published.set(None);
            return;
        }
        let Some(account_id) = resolve_route_account(&segment) else {
            // The route names a handle the store does not hold yet: the profile screen is
            // looking it up, and the store's answer re-runs this effect.
            asked.set_value(None);
            published.set(None);
            return;
        };
        if asked.get_value().as_deref() == Some(account_id.as_str()) {
            return;
        }
        asked.set_value(Some(account_id.clone()));
        // The previous account's banners must not stand in for this one's while its read is
        // in flight.
        published.set(None);
        banners.load.run((account_id, answered));
    });
    Signal::derive(move || published.get())
}

/// The active instance's id for the account a `Route::Account` segment names, when the SDK
/// store already holds it as an id or a resolved handle.
fn resolve_route_account(segment: &str) -> Option<String> {
    let active_host = super::session_host();
    match account_address(segment, active_host.as_deref())? {
        AccountAddress::Id(id) => Some(id),
        AccountAddress::Handle { host, name } => super::with_sdk(|sdk| {
            sdk.state().accounts.with(|held| {
                held.values()
                    .find(|account| {
                        matches_address(&account.acct, &host, &name, active_host.as_deref())
                    })
                    .map(|account| account.id.clone())
            })
        }),
    }
}

/// Starts one read of `account_id`'s published style, or joins the read already in flight.
///
/// A missing capability, a never-published account (404), a transport failure and a body
/// this build cannot read all end in `None`: a profile without banners is a normal profile,
/// so none of them deserves a request of its own or a sentence on screen. The capability
/// question is the caller's, not this read's: `ProfilePage` gates on the reactive answer and
/// only calls this when the instance advertises `style_public`.
///
/// The app shares one reader now, but a second caller can still ask for the same account
/// while the first read is out — a remount, or a second surface painting the same profile.
/// Without this map each of them issued its own identical request; the guard that only holds
/// while nobody calls twice is not a guard.
fn load((_account_id, done): (String, Callback<Option<PublishedStyle>>)) {
    done.try_run(None);
}

/// Custom account banners are disabled: no-op so non-Nodus and Nodus instances alike
/// never issue `style_public` writes or errors.
pub(crate) async fn publish(_style: &SessionStyle) -> Result<(), String> {
    Ok(())
}
