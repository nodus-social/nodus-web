//! Who this browser is signed in as, and the way out.

use leptos::prelude::*;
use nodus_pages::pages::settings::account::SessionCard as SharedSessionCard;

use crate::state::bridge::sign_out;

/// The current session, plus the one control that always applies to it.
#[component]
pub(crate) fn SessionCard(
    host: impl Fn() -> String + Copy + Send + Sync + 'static,
    acct: impl Fn() -> String + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let extensions = crate::state::bridge::supports_extensions();
    let manage_account_href = Signal::derive(move || {
        if !extensions.get() {
            return None;
        }
        let host = host();
        let host = host.trim();
        if host.is_empty() {
            return None;
        }
        let acct = acct();
        let local = acct
            .trim()
            .trim_start_matches('@')
            .split('@')
            .next()
            .unwrap_or_default();
        let query = if local.is_empty() {
            String::new()
        } else {
            format!("?account={local}")
        };
        let same_origin = web_sys::window()
            .and_then(|window| window.location().host().ok())
            .is_some_and(|here| here.eq_ignore_ascii_case(host));
        Some(if same_origin {
            format!("/auth/account{query}")
        } else {
            format!("https://{host}/auth/account{query}")
        })
    });
    view! {
        <SharedSessionCard
            host=Signal::derive(host)
            acct=Signal::derive(acct)
            on_sign_out=Some(Callback::new(move |()| sign_out()))
            manage_account_href=Some(manage_account_href)
        />
    }
}
