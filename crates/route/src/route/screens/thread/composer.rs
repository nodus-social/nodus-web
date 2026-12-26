//! The reply box under an open thread.

use std::sync::Arc;

use leptos::prelude::*;
use nodus_client_core::model::Status;

use crate::pages::reply_card::ReplyCard;

use super::super::super::{Action, ActionResult, Runtime};

#[component]
pub(super) fn ReplyComposer(
    runtime: Arc<dyn Runtime>,
    parent: String,
    replies: RwSignal<Vec<Status>>,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let submit = Callback::new(move |()| {
        let draft = text.get_untracked().trim().to_owned();
        if draft.is_empty() {
            return;
        }
        busy.set(true);
        error.set(None);
        let done = Callback::new(move |result: Result<ActionResult, String>| {
            busy.set(false);
            match result {
                Ok(ActionResult::Status(reply)) => {
                    text.set(String::new());
                    replies.update(|replies| replies.push(reply));
                }
                Ok(_) => {}
                Err(message) => error.set(Some(message)),
            }
        });
        runtime.action(
            Action::Reply {
                parent: parent.clone(),
                text: draft,
            },
            done,
        );
    });

    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if nodus_ui::focus::reply_requested() {
            nodus_ui::focus::reveal_reply();
        }
    });

    view! {
        <div id=nodus_ui::links::REPLY_HASH>
            <ReplyCard
                text=text.get()
                busy=busy.get()
                on_input=Callback::new(move |draft: String| text.set(draft))
                on_submit=submit
            />
            <Show when=move || error.get().is_some()>
                <crate::Note class="text-error text-xs">
                    {move || nodus_ui::capabilities::explain(error.get())}
                </crate::Note>
            </Show>
        </div>
    }
}
