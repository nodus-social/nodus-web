//! Who may join, and who is waiting to be let in.
//!
//! The screen owns three reads and their writes: the registration policy, the invitation
//! list, and the approval queue. The cards themselves are markup in `nodus-pages`; this
//! module holds the signals and sends the requests the page's callbacks describe.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{AdminAccount, Invite, RegistrationPolicy};
use nodus_pages::pages::moderation::registrations::{InviteDraft, RegistrationsPage};

use crate::state::alive::Alive;
use crate::state::bridge::admin;
use crate::state::clipboard;

/// The registration policy, invitations and approval queue.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one screen owns the policy, invitation form and approval queue reads together"
)]
pub fn Registrations() -> impl IntoView {
    let alive = Alive::new();
    let (items, set_items) = signal(Vec::<AdminAccount>::new());
    let (busy, set_busy) = signal(true);
    let (error, set_error) = signal(None::<String>);
    let (notice, set_notice) = signal(None::<String>);
    let (policy, set_policy) = signal(None::<RegistrationPolicy>);
    let (policy_busy, set_policy_busy) = signal(true);
    let (invites, set_invites) = signal(Vec::<Invite>::new());
    let (invites_busy, set_invites_busy) = signal(true);
    let (invite_draft, set_invite_draft) = signal(InviteDraft::default());

    let reload_queue = Callback::new(move |()| {
        set_busy.set(true);
        spawn_local(async move {
            let outcome = admin::pending_accounts().await;
            alive.if_alive(|| {
                match outcome {
                    Ok(list) => {
                        set_error.set(None);
                        set_items.set(list);
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_busy.set(false);
            });
        });
    });

    let reload_policy = Callback::new(move |()| {
        set_policy_busy.set(true);
        spawn_local(async move {
            let outcome = admin::registration_policy().await;
            alive.if_alive(|| {
                match outcome {
                    Ok(answer) => {
                        set_error.set(None);
                        set_policy.set(Some(answer));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_policy_busy.set(false);
            });
        });
    });

    let reload_invites = Callback::new(move |()| {
        set_invites_busy.set(true);
        spawn_local(async move {
            let outcome = admin::invites().await;
            alive.if_alive(|| {
                match outcome {
                    Ok(list) => {
                        set_error.set(None);
                        set_invites.set(list);
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_invites_busy.set(false);
            });
        });
    });

    Effect::new(move |_| {
        reload_queue.run(());
        reload_policy.run(());
        reload_invites.run(());
    });

    let decide = Callback::new(move |(id, allow): (String, bool)| {
        spawn_local(async move {
            let outcome = if allow {
                admin::approve_account(&id).await
            } else {
                admin::reject_account(&id).await
            };
            alive.if_alive(|| match outcome {
                Ok(_) => reload_queue.run(()),
                Err(message) => set_error.set(Some(message)),
            });
        });
    });

    let save_policy = Callback::new(move |draft: RegistrationPolicy| {
        set_policy_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let outcome = admin::save_registration_policy(&draft).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(answer) => {
                        set_policy.set(Some(answer));
                        set_notice.set(Some("Registration policy saved.".to_owned()));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_policy_busy.set(false);
            });
        });
    });

    let create_invite = Callback::new(move |()| {
        let draft = invite_draft.get_untracked();
        let (max_uses, expires_in_hours) = match draft.parsed() {
            Ok(parsed) => parsed,
            Err(message) => {
                set_error.set(Some(message));
                return;
            }
        };
        let note = draft.note.trim().to_owned();
        set_invites_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let outcome = admin::create_invite(max_uses, expires_in_hours, &note).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(invite) => {
                        set_invite_draft.set(InviteDraft::default());
                        set_invites.update(|held| {
                            held.retain(|existing| existing.id != invite.id);
                            held.insert(0, invite);
                        });
                        set_notice.set(Some("Invitation created.".to_owned()));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_invites_busy.set(false);
            });
        });
    });

    let revoke_invite = Callback::new(move |id: String| {
        set_invites_busy.set(true);
        set_error.set(None);
        set_notice.set(None);
        spawn_local(async move {
            let outcome = admin::revoke_invite(&id).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(()) => {
                        set_invites.update(|held| held.retain(|invite| invite.id != id));
                        set_notice.set(Some("Invitation revoked.".to_owned()));
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_invites_busy.set(false);
            });
        });
    });

    let copy_invite = Callback::new(move |url: String| {
        if url.trim().is_empty() {
            set_error.set(Some("This invitation has no shareable URL.".to_owned()));
            return;
        }
        set_error.set(None);
        spawn_local(async move {
            let outcome = clipboard::write_text(&url).await;
            alive.if_alive(|| match outcome {
                Ok(()) => set_notice.set(Some("Invitation link copied.".to_owned())),
                Err(message) => set_error.set(Some(message)),
            });
        });
    });

    view! {
        <RegistrationsPage
            items=items
            busy=busy
            error=error
            notice=Some(notice.into())
            policy=policy
            policy_busy=Some(policy_busy.into())
            invites=invites
            invites_busy=Some(invites_busy.into())
            invite_draft=Some(invite_draft.into())
            write=Some(admin::may_write())
            administrator=Some(admin::may_administer())
            on_refresh=reload_queue
            on_decide=decide
            on_save_policy=save_policy
            on_invite_draft=Callback::new(move |draft: InviteDraft| set_invite_draft.set(draft))
            on_create_invite=create_invite
            on_copy_invite=copy_invite
            on_revoke_invite=revoke_invite
        />
    }
}
