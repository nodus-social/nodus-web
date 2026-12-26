//! Pieces of the account screen that are not the screen's layout.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::{ProfileField as SdkField, Relationship};
use nodus_pages::pages::settings::form::ProfileField;

use crate::route::{Action, ActionResult, Runtime};

/// The rows an account carries, in the shape the profile page draws them.
pub(crate) fn profile_rows(fields: &[SdkField]) -> Vec<ProfileField> {
    fields
        .iter()
        .map(|field| ProfileField {
            name: field.name.clone(),
            value: field.value.clone(),
            verified_at: field.verified_at.clone(),
        })
        .collect()
}

/// Runs one relationship action, writing the instance's answer back into the header.
pub(super) fn toggle(
    runtime: &Arc<dyn Runtime>,
    action: Action,
    relationship: RwSignal<Option<Relationship>>,
    busy: RwSignal<bool>,
    error: RwSignal<Option<String>>,
    alive: crate::Alive,
) {
    if busy.get_untracked() || relationship.get_untracked().is_none() {
        return;
    }
    busy.set(true);
    error.set(None);
    let done = Callback::new(move |result: Result<ActionResult, String>| {
        alive.if_alive(|| {
            match result {
                Ok(ActionResult::Relationship(found)) => relationship.set(Some(found)),
                Ok(_) => {}
                Err(message) => error.set(Some(message)),
            }
            busy.set(false);
        });
    });
    runtime.action(action, done);
}
