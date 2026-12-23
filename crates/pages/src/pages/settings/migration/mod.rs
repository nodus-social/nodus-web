//! Account migration: the aliases that permit a move, and the move itself.
//!
//! A move is a redirect, not a delete. The old profile keeps answering, now pointing at the
//! new account, and the target only accepts a mover it already lists as an alias. This card
//! therefore shows two things that belong together: the list of accounts allowed to move
//! *here*, and the one account this profile may move *to*.
//!
//! The card owns its draft fields but no requests. Every value arrives as a signal and every
//! write leaves as a callback, so the server-side paint can draw the same tree with the
//! controls disabled rather than hiding them.

use leptos::prelude::*;
use nodus_client_core::model::MovedAccount;

use crate::components::panel::Panel;

mod forms;

use self::forms::{AddAliasForm, MoveForm};

/// One account on the signed-in profile's alias list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasItem {
    /// The account id, or its actor URI when this instance has no profile row for it.
    pub id: String,
    /// What the row says: `@user@host`, or the actor URI when nothing resolved.
    pub label: String,
    /// Whether this instance could resolve the alias to a profile.
    pub unresolved: bool,
}

/// The account a moved profile points at, reduced to a label and a destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedTarget {
    /// What the notice calls the target, e.g. `@heir@example.social`.
    pub label: String,
    /// Where the notice links, when the target names an account this client can route to.
    pub href: Option<String>,
}

impl MovedTarget {
    /// Reads a target from the redirect the account document carries.
    ///
    /// The profile path is preferred over the target's `url`: it keeps the reader inside
    /// this app, which can fetch the remote account, instead of navigating away to another
    /// server. A target with no handle falls back to its published URL, and one with
    /// neither is drawn as text only.
    #[must_use]
    pub fn of(moved: &MovedAccount) -> Self {
        let acct = if !moved.acct.is_empty() {
            moved.acct.clone()
        } else if !moved.username.is_empty() && !moved.domain.is_empty() {
            format!("{}@{}", moved.username, moved.domain)
        } else {
            String::new()
        };
        let label = if acct.is_empty() {
            moved.url.clone()
        } else {
            format!("@{acct}")
        };
        let href = if acct.is_empty() {
            nodus_ui::html::safe_url(&moved.url).then(|| moved.url.clone())
        } else {
            Some(nodus_web::shared::handles::profile_path_for(&acct, None))
        };
        Self { label, href }
    }
}

/// The migration card: aliases this profile accepts, and the account it may move to.
///
/// The card is painted for every signed-in reader. A server that does not serve the
/// endpoints answers with a sentence the client places in `error`; the controls stay on
/// screen, because a failed read is not the same fact as an instance that said it has no
/// migration surface.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one card carries the alias states and the move states together"
)]
pub fn MigrationCard(
    #[prop(into)] signed_in: Signal<bool>,
    #[prop(into)] aliases: Signal<Vec<AliasItem>>,
    #[prop(into)] moved_to: Signal<Option<MovedTarget>>,
    #[prop(into)] busy: Signal<bool>,
    #[prop(into)] loaded: Signal<bool>,
    #[prop(into)] error: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_add_alias: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_remove_alias: Option<Callback<String>>,
    #[prop(optional_no_strip)] on_move: Option<Callback<String>>,
    /// Counts the alias additions the caller saw succeed, so the alias draft clears only
    /// when the instance accepted it.
    #[prop(optional, into)]
    alias_added: Option<Signal<u32>>,
) -> impl IntoView {
    let alias_added = alias_added.unwrap_or_else(|| Signal::derive(|| 0_u32));
    view! {
        <Panel
            title="Account migration"
            description="An alias lets another account move into this one. Moving redirects this profile to the new account, and followers choose whether to follow it."
        >
            <Show when=move || !signed_in.get()>
                <p class="text-sm opacity-70" data-migration-signed-out="">
                    "Sign in to manage account migration."
                </p>
            </Show>
            <Show when=move || signed_in.get()>
                <Show when=move || moved_to.get().is_some()>
                    <div
                        class="rounded-box border border-warning/40 bg-warning/10 p-3 text-sm"
                        data-migration-moved=""
                    >
                        <p>
                            "This account has moved to "
                            {move || {
                                moved_to
                                    .get()
                                    .map(|target| match target.href {
                                        Some(href) => {
                                            view! { <a class="link" href=href>{target.label}</a> }
                                                .into_any()
                                        }
                                        None => view! { <span>{target.label}</span> }.into_any(),
                                    })
                            }}
                            "."
                        </p>
                        <p class="mt-1 text-xs opacity-70">
                            "A profile can move once. This card can still edit aliases, but the move is not offered again."
                        </p>
                    </div>
                </Show>

                <div class="flex flex-col gap-1">
                    <h3 class="text-sm font-medium">"Aliases"</h3>
                    <p class="text-xs opacity-60">
                        "Only an account listed here may move into this one. Removing an alias revokes a move that has not happened yet."
                    </p>
                </div>
                {move || {
                    if !loaded.get() {
                        view! {
                            <p class="text-sm opacity-60" data-migration-loading="">
                                "Reading aliases…"
                            </p>
                        }
                            .into_any()
                    } else if aliases.get().is_empty() {
                        // A failed read must not be painted as an empty list: the error
                        // below is the explanation, and claiming "none" would be a fact
                        // this card does not have.
                        if error.get().is_some() {
                            ().into_any()
                        } else {
                            view! {
                                <p class="text-sm opacity-60" data-migration-empty="">
                                    "No aliases yet. Add the account that may move here."
                                </p>
                            }
                                .into_any()
                        }
                    } else {
                        view! {
                            <ul class="flex flex-col gap-2" data-migration-alias-list="">
                                {aliases
                                    .get()
                                    .into_iter()
                                    .map(|alias| {
                                        let id = alias.id.clone();
                                        view! {
                                            <li
                                                class="flex items-center justify-between gap-3 rounded-box bg-base-200 px-3 py-2"
                                                attr:data-migration-alias=alias.id.clone()
                                            >
                                                <div class="flex min-w-0 flex-col">
                                                    <span class="truncate text-sm font-medium">
                                                        {alias.label}
                                                    </span>
                                                    {alias
                                                        .unresolved
                                                        .then(|| {
                                                            view! {
                                                                <span class="truncate text-xs opacity-60">
                                                                    "This instance has no profile for this alias yet."
                                                                </span>
                                                            }
                                                        })}
                                                </div>
                                                <button
                                                    class="btn btn-ghost btn-sm"
                                                    type="button"
                                                    disabled=move || busy.get() || on_remove_alias.is_none()
                                                    on:click=move |_| {
                                                        if let Some(on_remove_alias) = on_remove_alias {
                                                            on_remove_alias.run(id.clone());
                                                        }
                                                    }
                                                >
                                                    "Remove"
                                                </button>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                            .into_any()
                    }
                }}

                <AddAliasForm busy=busy on_add=on_add_alias alias_added=alias_added />

                <Show when=move || moved_to.get().is_none()>
                    <MoveForm busy=busy on_move=on_move />
                </Show>

                <Show when=move || error.get().is_some()>
                    <p class="text-sm text-error" role="alert" data-migration-error="">
                        {move || error.get().unwrap_or_default()}
                    </p>
                </Show>
            </Show>
        </Panel>
    }
}

#[cfg(test)]
mod tests;
