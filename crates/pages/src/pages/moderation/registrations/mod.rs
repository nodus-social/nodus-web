//! Who may join, and who is waiting to be let in.
//!
//! Three decisions arrive on one screen: the instance's registration policy, the
//! invitations a moderator can mint and revoke, and the approval queue for accounts waiting
//! for a decision. The markup lives here so both paints draw the same controls; the caller
//! owns every request.

use leptos::prelude::*;
use nodus_client_core::model::{AdminAccount, Invite, RegistrationPolicy};

use crate::Note;
use crate::props::{ADMIN_ONLY, NO_WRITE, refusal, writable};

/// The invitation being composed before it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteDraft {
    /// How many people may use the invitation; one by default.
    pub max_uses: String,
    /// Optional lifetime in hours; empty means no expiry.
    pub expires_in_hours: String,
    /// A note for the moderator's own list.
    pub note: String,
}

impl Default for InviteDraft {
    fn default() -> Self {
        Self {
            max_uses: "1".to_owned(),
            expires_in_hours: String::new(),
            note: String::new(),
        }
    }
}

impl InviteDraft {
    /// The request values this draft names, or the sentence explaining what is wrong.
    pub fn parsed(&self) -> Result<(i32, Option<i64>), String> {
        let max_uses = self
            .max_uses
            .trim()
            .parse::<i32>()
            .map_err(|_| "Max uses must be a whole number of at least 1.".to_owned())?;
        if max_uses < 1 {
            return Err("Max uses must be a whole number of at least 1.".to_owned());
        }
        let expires_in_hours = if self.expires_in_hours.trim().is_empty() {
            None
        } else {
            let hours = self
                .expires_in_hours
                .trim()
                .parse::<i64>()
                .map_err(|_| "Expiry hours must be a whole number of at least 1.".to_owned())?;
            if hours < 1 {
                return Err("Expiry hours must be a whole number of at least 1.".to_owned());
            }
            Some(hours)
        };
        Ok((max_uses, expires_in_hours))
    }
}

/// The registration policy, the invitation list, and the approval queue.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one registration screen: the policy, invite form and approval queue are one tree"
)]
pub fn RegistrationsPage(
    /// The accounts waiting for approval, as the caller last read them.
    #[prop(into)]
    items: Signal<Vec<AdminAccount>>,
    /// Whether an approval-queue read is already on its way.
    #[prop(into)]
    busy: Signal<bool>,
    /// The last read's or write's refusal, when it had one.
    #[prop(into)]
    error: Signal<Option<String>>,
    /// What the last write did, said above the cards.
    #[prop(optional_no_strip)]
    notice: Option<Signal<Option<String>>>,
    /// The registration policy as the instance last answered it.
    #[prop(into)]
    policy: Signal<Option<RegistrationPolicy>>,
    /// Whether a policy read or write is already on its way.
    #[prop(optional_no_strip)]
    policy_busy: Option<Signal<bool>>,
    /// The invitations on this instance.
    #[prop(into)]
    invites: Signal<Vec<Invite>>,
    /// Whether an invitation read or write is already on its way.
    #[prop(optional_no_strip)]
    invites_busy: Option<Signal<bool>>,
    /// The invitation form as it stands.
    #[prop(optional_no_strip)]
    invite_draft: Option<Signal<InviteDraft>>,
    /// Whether this browser's grant carries `admin:write`. Absent means "assume yes".
    #[prop(optional_no_strip)]
    write: Option<Signal<bool>>,
    /// Whether the account's staff role is administrator. Absent means "assume yes".
    #[prop(optional_no_strip)]
    administrator: Option<Signal<bool>>,
    /// Asks the instance again for the approval queue. Absent where there is nowhere to ask.
    #[prop(optional)]
    on_refresh: Option<Callback<()>>,
    /// Lets one account in, or refuses it: the id, and which verdict.
    #[prop(optional)]
    on_decide: Option<Callback<(String, bool)>>,
    /// Saves the policy as it stands on screen.
    #[prop(optional)]
    on_save_policy: Option<Callback<RegistrationPolicy>>,
    /// Records one field of the invitation form.
    #[prop(optional)]
    on_invite_draft: Option<Callback<InviteDraft>>,
    /// Creates the invitation described by the form.
    #[prop(optional)]
    on_create_invite: Option<Callback<()>>,
    /// Copies one invitation's shareable URL.
    #[prop(optional)]
    on_copy_invite: Option<Callback<String>>,
    /// Revokes one invitation by id.
    #[prop(optional)]
    on_revoke_invite: Option<Callback<String>>,
) -> impl IntoView {
    let write = writable(write);
    let administrator = crate::props::administrator(administrator);
    let may = Signal::derive(move || write.get() && administrator.get());
    let policy_busy = policy_busy.unwrap_or_else(|| Signal::stored(false));
    let invites_busy = invites_busy.unwrap_or_else(|| Signal::stored(false));
    let invite_draft = invite_draft.unwrap_or_else(|| Signal::stored(InviteDraft::default()));

    // The policy draft lives here because it is a form, not an instance answer. Seeding it
    // synchronously from the first answer keeps SSR markup truthful; later answers re-seed
    // only when the stored policy actually changed, so a pending edit is not overwritten.
    let (draft, set_draft) = signal(policy.get_untracked().unwrap_or_default());
    let seeded = StoredValue::new(String::new());
    Effect::new(move |_| {
        if let Some(answer) = policy.get() {
            let signature = format!(
                "{}|{}|{}|{}|{:?}|{:?}",
                answer.registrations_open,
                answer.approval_required,
                answer.require_email_confirmation,
                answer.invites_enabled,
                answer.updated_at,
                answer.updated_by,
            );
            if seeded.get_value() != signature {
                seeded.set_value(signature);
                set_draft.set(answer);
            }
        }
    });
    let save_policy = Callback::new(move |()| {
        if let Some(on_save_policy) = on_save_policy {
            on_save_policy.run(draft.get_untracked());
        }
    });

    let update_invite = move |change: fn(&mut InviteDraft, String), value: String| {
        let mut next = invite_draft.get_untracked();
        change(&mut next, value);
        if let Some(on_invite_draft) = on_invite_draft {
            on_invite_draft.run(next);
        }
    };
    let set_max_uses = Callback::new(move |value: String| {
        update_invite(|draft, value| draft.max_uses = value, value);
    });
    let set_expiry = Callback::new(move |value: String| {
        update_invite(|draft, value| draft.expires_in_hours = value, value);
    });
    let set_note = Callback::new(move |value: String| {
        update_invite(|draft, value| draft.note = value, value);
    });

    view! {
        <div class="flex flex-col gap-4">
            <Show when=move || error.get().is_some()>
                <p class="alert alert-error alert-soft py-1 text-sm" role="alert" data-testid="registrations-error">
                    {move || error.get().unwrap_or_default()}
                </p>
            </Show>
            <Show when=move || notice.and_then(|notice| notice.get()).is_some()>
                <p class="text-sm opacity-70" role="status" data-testid="registrations-notice">
                    {move || notice.and_then(|notice| notice.get()).unwrap_or_default()}
                </p>
            </Show>
            <Show when=move || !administrator.get()>
                <Note class="text-sm text-warning">{ADMIN_ONLY}</Note>
            </Show>
            <Show when=move || !write.get()>
                <Note class="text-sm text-warning">{NO_WRITE}</Note>
            </Show>

            <div class="card border border-base-300 bg-base-100 shadow-sm">
                <div class="card-body gap-3 p-4">
                    <div class="flex flex-wrap items-baseline justify-between gap-2">
                        <h2 class="card-title text-base">"Registration policy"</h2>
                        <Show when=move || policy.get().is_some()>
                            <span class="text-xs opacity-60" data-testid="registration-policy-updated">
                                {move || match policy.get().and_then(|policy| policy.updated_by) {
                                    Some(who) => format!("Last written by {who}."),
                                    None => "Not written since this instance was set up.".to_owned(),
                                }}
                            </span>
                        </Show>
                    </div>

                    <Show when=move || policy_busy.get() && policy.get().is_none()>
                        <p class="text-sm opacity-70">"Reading the registration policy…"</p>
                    </Show>
                    <Show when=move || !policy_busy.get() && policy.get().is_none()>
                        <p class="text-sm opacity-70">
                            "This instance did not answer with a registration policy."
                        </p>
                    </Show>

                    <div class="flex flex-col gap-2">
                        <label class="label cursor-pointer justify-start gap-3" for="registration-policy-open">
                            <input
                                id="registration-policy-open"
                                type="checkbox"
                                class="toggle toggle-sm"
                                data-testid="registration-policy-open"
                                prop:checked=move || draft.get().registrations_open
                                disabled=move || policy_busy.get() || policy.get().is_none() || !may.get()
                                on:change=move |event| {
                                    let checked = event_target_checked(&event);
                                    set_draft.update(|draft| draft.registrations_open = checked);
                                }
                            />
                            <span class="label-text text-sm">"Open registrations"</span>
                        </label>
                        <label class="label cursor-pointer justify-start gap-3" for="registration-policy-approval">
                            <input
                                id="registration-policy-approval"
                                type="checkbox"
                                class="toggle toggle-sm"
                                data-testid="registration-policy-approval"
                                prop:checked=move || draft.get().approval_required
                                disabled=move || policy_busy.get() || policy.get().is_none() || !may.get()
                                on:change=move |event| {
                                    let checked = event_target_checked(&event);
                                    set_draft.update(|draft| draft.approval_required = checked);
                                }
                            />
                            <span class="label-text text-sm">"Require administrator approval"</span>
                        </label>
                        <label class="label cursor-pointer justify-start gap-3" for="registration-policy-email">
                            <input
                                id="registration-policy-email"
                                type="checkbox"
                                class="toggle toggle-sm"
                                data-testid="registration-policy-email"
                                prop:checked=move || draft.get().require_email_confirmation
                                disabled=move || policy_busy.get() || policy.get().is_none() || !may.get()
                                on:change=move |event| {
                                    let checked = event_target_checked(&event);
                                    set_draft.update(|draft| draft.require_email_confirmation = checked);
                                }
                            />
                            <span class="label-text text-sm">"Require email confirmation"</span>
                        </label>
                        <label class="label cursor-pointer justify-start gap-3" for="registration-policy-invites">
                            <input
                                id="registration-policy-invites"
                                type="checkbox"
                                class="toggle toggle-sm"
                                data-testid="registration-policy-invites"
                                prop:checked=move || draft.get().invites_enabled
                                disabled=move || policy_busy.get() || policy.get().is_none() || !may.get()
                                on:change=move |event| {
                                    let checked = event_target_checked(&event);
                                    set_draft.update(|draft| draft.invites_enabled = checked);
                                }
                            />
                            <span class="label-text text-sm">"Allow invite links"</span>
                        </label>
                    </div>

                    <div class="flex flex-wrap items-center gap-2">
                        <button
                            type="button"
                            class="btn btn-outline btn-sm"
                            data-testid="registration-policy-save"
                            disabled=move || policy_busy.get() || policy.get().is_none() || !may.get() || on_save_policy.is_none()
                            title=move || refusal(write, administrator)
                            on:click=move |_| save_policy.run(())
                        >
                            "Save policy"
                        </button>
                    </div>
                </div>
            </div>

            <div class="card border border-base-300 bg-base-100 shadow-sm">
                <div class="card-body gap-3 p-4">
                    <h2 class="card-title text-base">"Invitations"</h2>
                    <p class="text-sm opacity-70">
                        "An invitation link lets someone create an account here even when open registrations are off."
                    </p>

                    <form
                        class="flex flex-wrap items-end gap-2"
                        on:submit=move |event| {
                            event.prevent_default();
                            if let Some(on_create_invite) = on_create_invite {
                                on_create_invite.run(());
                            }
                        }
                    >
                        <label class="form-control" for="invite-max-uses">
                            <span class="label-text mb-1 text-xs">"Max uses"</span>
                            <input
                                id="invite-max-uses"
                                type="number"
                                min="1"
                                class="input input-bordered input-sm w-24"
                                data-testid="invite-max-uses"
                                prop:value=move || invite_draft.get().max_uses
                                disabled=move || invites_busy.get() || !may.get()
                                on:input=move |event| set_max_uses.run(event_target_value(&event))
                            />
                        </label>
                        <label class="form-control" for="invite-expires-in">
                            <span class="label-text mb-1 text-xs">"Expires in hours"</span>
                            <input
                                id="invite-expires-in"
                                type="number"
                                min="1"
                                placeholder="Never"
                                class="input input-bordered input-sm w-28"
                                data-testid="invite-expires-in"
                                prop:value=move || invite_draft.get().expires_in_hours
                                disabled=move || invites_busy.get() || !may.get()
                                on:input=move |event| set_expiry.run(event_target_value(&event))
                            />
                        </label>
                        <label class="form-control min-w-40 flex-1" for="invite-note">
                            <span class="label-text mb-1 text-xs">"Note"</span>
                            <input
                                id="invite-note"
                                type="text"
                                placeholder="Who is this for?"
                                class="input input-bordered input-sm w-full"
                                data-testid="invite-note"
                                prop:value=move || invite_draft.get().note
                                disabled=move || invites_busy.get() || !may.get()
                                on:input=move |event| set_note.run(event_target_value(&event))
                            />
                        </label>
                        <button
                            type="submit"
                            class="btn btn-outline btn-sm"
                            data-testid="invite-create"
                            disabled=move || invites_busy.get() || !may.get() || on_create_invite.is_none()
                            title=move || refusal(write, administrator)
                        >
                            "Create invitation"
                        </button>
                    </form>

                    <Show when=move || invites_busy.get() && invites.get().is_empty()>
                        <p class="text-sm opacity-70">"Reading invitations…"</p>
                    </Show>
                    <Show when=move || !invites_busy.get() && invites.get().is_empty()>
                        <p class="text-sm opacity-70">"No invitations yet."</p>
                    </Show>

                    <ul class="flex flex-col gap-2">
                        <For
                            each=move || invites.get()
                            key=|invite| (invite.id.clone(), invite.code.clone())
                            let:invite
                        >
                            {
                                let id = StoredValue::new(invite.id.clone());
                                let url = StoredValue::new(invite.url.clone());
                                let has_url = !invite.url.trim().is_empty();
                                let uses = format!("{} / {} uses", invite.uses, invite.max_uses);
                                let expiry = invite.expires_at.as_deref().map_or_else(
                                    || "No expiry".to_owned(),
                                    |at| format!("Expires {at}"),
                                );
                                let note_text = if invite.note.trim().is_empty() {
                                    String::new()
                                } else {
                                    format!("· {}", invite.note.trim())
                                };
                                let code = invite.code.clone();
                                view! {
                                    <li class="flex flex-wrap items-center justify-between gap-2 rounded-box bg-base-200 p-2" data-invite=invite.id.clone()>
                                        <div class="flex min-w-0 flex-col gap-1">
                                            <code class="block truncate text-xs">{url.get_value()}</code>
                                            <div class="flex flex-wrap items-center gap-2 text-xs opacity-70">
                                                <span class="badge badge-sm">{uses}</span>
                                                <span>{expiry}</span>
                                                <span>"Code" {format!(" {code}")}</span>
                                                {(!note_text.is_empty()).then(|| view! { <span>{note_text}</span> })}
                                            </div>
                                        </div>
                                        <div class="flex shrink-0 gap-2">
                                            <button
                                                type="button"
                                                class="btn btn-ghost btn-sm"
                                                data-testid="invite-copy"
                                                disabled=move || !has_url || !may.get() || on_copy_invite.is_none()
                                                title=move || if has_url { refusal(write, administrator) } else { "This invitation has no shareable URL." }
                                                on:click=move |_| {
                                                    if let Some(on_copy_invite) = on_copy_invite {
                                                        on_copy_invite.run(url.get_value());
                                                    }
                                                }
                                            >
                                                "Copy link"
                                            </button>
                                            <button
                                                type="button"
                                                class="btn btn-ghost btn-sm text-error"
                                                data-testid="invite-revoke"
                                                disabled=move || invites_busy.get() || !may.get() || on_revoke_invite.is_none()
                                                title=move || refusal(write, administrator)
                                                on:click=move |_| {
                                                    if let Some(on_revoke_invite) = on_revoke_invite {
                                                        on_revoke_invite.run(id.get_value());
                                                    }
                                                }
                                            >
                                                "Revoke"
                                            </button>
                                        </div>
                                    </li>
                                }
                            }
                        </For>
                    </ul>
                </div>
            </div>

            <div class="card border border-base-300 bg-base-100 shadow-sm">
                <div class="card-body gap-3 p-4">
                    <div class="flex items-baseline justify-between gap-2">
                        <h2 class="card-title text-base">"Waiting for Approval"</h2>
                        <button
                            class="btn btn-ghost btn-sm"
                            disabled=move || busy.get() || on_refresh.is_none()
                            on:click=move |_| {
                                if let Some(on_refresh) = on_refresh {
                                    on_refresh.run(());
                                }
                            }
                        >
                            "Refresh"
                        </button>
                    </div>

                    <Show when=move || busy.get() && items.get().is_empty()>
                        <p class="text-sm opacity-70">"Asking the instance…"</p>
                    </Show>

                    <Show when=move || !busy.get() && items.get().is_empty()>
                        <p class="text-sm opacity-70">
                            "Nobody is waiting. If this instance does not require approval, this
                            queue stays empty by design."
                        </p>
                    </Show>

                    <ul class="flex flex-col gap-2">
                        <For each=move || items.get() key=|account| account.id.clone() let:account>
                            <ApprovalRow account=account busy=busy decide=on_decide/>
                        </For>
                    </ul>
                </div>
            </div>
        </div>
    }
}

/// One waiting account, with the two verdicts a moderator can give.
#[component]
fn ApprovalRow(
    account: AdminAccount,
    busy: Signal<bool>,
    #[prop(optional_no_strip)] decide: Option<Callback<(String, bool)>>,
) -> impl IntoView {
    let target = StoredValue::new(account.id.clone());
    let handle = nodus_ui::display_handle(&account.username);
    let joined = account
        .created_at
        .get(..10)
        .unwrap_or(&account.created_at)
        .to_owned();

    view! {
        <li class="flex items-center justify-between gap-3 rounded-box bg-base-200 p-3">
            <div class="min-w-0">
                <p class="truncate text-sm font-medium">{handle}</p>
                <p class="truncate text-xs opacity-60">{format!("registered {joined}")}</p>
            </div>
            <div class="flex shrink-0 gap-2">
                <button
                    type="button"
                    class="btn btn-primary btn-sm"
                    disabled=move || busy.get() || decide.is_none()
                    on:click=move |_| {
                        if let Some(decide) = decide {
                            decide.run((target.get_value(), true));
                        }
                    }
                >
                    "Approve"
                </button>
                <button
                    type="button"
                    class="btn btn-ghost btn-sm text-error"
                    disabled=move || busy.get() || decide.is_none()
                    on:click=move |_| {
                        if let Some(decide) = decide {
                            decide.run((target.get_value(), false));
                        }
                    }
                >
                    "Refuse"
                </button>
            </div>
        </li>
    }
}

#[cfg(test)]
mod tests;
