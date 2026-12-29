//! The states a profile screen paints while it cannot paint the profile itself.
//!
//! Loading and failure are separate from the profile page: a header with zero posts is
//! also what a genuinely empty profile looks like, so painting either before the first
//! posts read settles would report an incomplete account as a fact.

use leptos::prelude::*;

/// A lightweight placeholder `Account` so a profile header and tabs paint immediately
/// while the full profile document and posts stream in.
pub(super) fn rough_account(
    id: String,
    acct: String,
    display_name: String,
) -> nodus_client_core::model::Account {
    nodus_client_core::model::Account {
        id,
        acct,
        display_name,
        note: String::new(),
        avatar: String::new(),
        header: String::new(),
        avatar_meta: None,
        created_at: None,
        language: None,
        location: None,
        birthday: None,
        avatar_blurhash: None,
        banner_blurhash: None,
        header_meta: None,
        bot: false,
        locked: false,
        followers_count: 0,
        following_count: 0,
        statuses_count: 0,
        last_status_at: None,
        discoverable: None,
        indexable: None,
        noindex: None,
        moved_to: None,
        also_known_as: Vec::new(),
        fields: Vec::new(),
        emojis: Vec::new(),
        roles: Vec::new(),
        avatar_decorations: Vec::new(),
        is_cat: false,
        online_status: None,
        followers_visibility: None,
        following_visibility: None,
    }
}

/// A profile read that failed, with a retry when the caller can ask again.
pub(super) fn failure(message: String, retry: Option<Callback<()>>) -> AnyView {
    view! {
        <crate::Screen>
            <h1 class="text-lg font-semibold">"Profile"</h1>
            <div class="alert alert-soft alert-error text-sm" role="alert">
                <span>{nodus_ui::capabilities::explain(Some(message))}</span>
                {retry.map(|retry| {
                    view! {
                        <button class="btn btn-sm" on:click=move |_| retry.run(())>"Retry"</button>
                    }
                })}
            </div>
        </crate::Screen>
    }
    .into_any()
}
