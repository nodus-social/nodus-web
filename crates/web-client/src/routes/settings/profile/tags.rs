//! The profile tags card: local account tags edited as chips.
//!
//! The tags arrive on the account document as `badge: true` roles. The card seeds its
//! chips once from the account the store holds (fetching it when this screen is the
//! first reader), then owns the draft until Save writes the whole list through the
//! bridge's `ProfileUpdate::new().tags(...)` action. A remote account gets the
//! read-only explanation and no editor: its badges belong to its own server.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_pages::pages::settings::form::{
    ProfileTags, add_profile_tags, is_local_account, tags_from_roles, validate_profile_tags,
};

use crate::state::alive::Alive;
use crate::state::bridge::{actions, profile, revision, with_sdk};

/// The profile tags card in Settings → Profile.
#[component]
pub(crate) fn ProfileTagsCard() -> impl IntoView {
    let revision = revision();
    let alive = Alive::new();

    let account = move || {
        revision.get();
        with_sdk(|sdk| {
            sdk.state()
                .session
                .get()
                .and_then(|session| sdk.read_account(&session.account_id))
        })
    };
    let (fetched_acct, set_fetched_acct) = signal(None::<String>);
    let local = Signal::derive(move || {
        if let Some(current) = account() {
            is_local_account(&current.acct)
        } else if let Some(acct) = fetched_acct.get() {
            is_local_account(&acct)
        } else {
            with_sdk(|sdk| {
                sdk.state()
                    .session
                    .get()
                    .is_some_and(|session| is_local_account(&session.acct))
            })
        }
    });

    let (tags, set_tags) = signal(Vec::<String>::new());
    let (draft, set_draft) = signal(String::new());
    let (message, set_message) = signal(None::<String>);
    let (failed, set_failed) = signal(false);
    let (busy, set_busy) = signal(false);
    let (seeded, set_seeded) = signal(false);
    let (fetching, set_fetching) = signal(false);

    Effect::new(move |_| {
        if seeded.get() {
            return;
        }
        if let Some(current) = account() {
            set_tags.set(tags_from_roles(&current.roles));
            set_seeded.set(true);
            return;
        }
        if fetching.get_untracked() {
            return;
        }
        let Some(id) = with_sdk(|sdk| sdk.state().session.get().map(|session| session.account_id))
        else {
            return;
        };
        set_fetching.set(true);
        spawn_local(async move {
            let answer = actions::account(&id).await;
            alive.if_alive(|| {
                set_fetching.set(false);
                if let Ok(current) = answer {
                    set_fetched_acct.set(Some(current.acct.clone()));
                    set_tags.set(tags_from_roles(&current.roles));
                    set_seeded.set(true);
                }
            });
        });
    });

    let on_draft = Callback::new(move |value: String| {
        set_draft.set(value);
        set_failed.set(false);
        set_message.set(None);
    });
    let on_add = Callback::new(move |raw: String| {
        set_failed.set(false);
        set_message.set(None);
        match add_profile_tags(&tags.get_untracked(), &raw) {
            Ok(next) => {
                set_tags.set(next);
                set_draft.set(String::new());
            }
            Err(problem) => {
                set_failed.set(true);
                set_message.set(Some(problem));
            }
        }
    });
    let on_remove = Callback::new(move |index: usize| {
        set_tags.update(|held| {
            if index < held.len() {
                held.remove(index);
            }
        });
        set_failed.set(false);
        set_message.set(None);
    });
    let on_save = Callback::new(move |()| {
        if busy.get_untracked() {
            return;
        }
        set_failed.set(false);
        set_message.set(None);
        match validate_profile_tags(&tags.get_untracked()) {
            Ok(clean) => {
                set_tags.set(clean.clone());
                set_busy.set(true);
                spawn_local(async move {
                    let answer = profile::save_tags(clean).await;
                    alive.if_alive(|| {
                        set_busy.set(false);
                        match answer {
                            Ok(stored) => {
                                set_tags.set(stored);
                                set_message.set(Some("Saved.".to_owned()));
                            }
                            Err(problem) => {
                                set_failed.set(true);
                                set_message.set(Some(problem));
                            }
                        }
                    });
                });
            }
            Err(problem) => {
                set_failed.set(true);
                set_message.set(Some(problem));
            }
        }
    });

    view! {
        <nodus_ui::components::panel::Panel title="Profile tags">
            <ProfileTags
                tags=Signal::derive(move || tags.get())
                draft=Signal::derive(move || draft.get())
                local=local
                busy=Signal::derive(move || busy.get())
                message=Signal::derive(move || message.get())
                failed=Signal::derive(move || failed.get())
                on_draft=Some(on_draft)
                on_add=Some(on_add)
                on_remove=Some(on_remove)
                on_save=Some(on_save)
            />
        </nodus_ui::components::panel::Panel>
    }
}
