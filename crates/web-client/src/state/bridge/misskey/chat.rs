//! Direct conversations, read from Misskey's chat history.
//!
//! `/api/chat/history` answers the newest message in each 1:1 chat, one message per
//! counterparty and newest first. That is the same unit the Messages screen draws: a row per
//! thread with the other account and its latest message. The mapping is therefore a list of
//! conversations rather than pretending that a chat message is a note reply — the newest
//! message feeds `last_status` only because the row's preview and age come from it, and the
//! SDK's own note conversion keeps MFM escaping in one place.
//!
//! The endpoint takes only `limit` and `room`, with no older-than cursor, so a live Misskey
//! instance offers one bounded page of chats. The conversation id is the other account's id,
//! which is also the id `chat/messages/user-timeline` takes to mark the thread read; the SDK
//! client has no `conversations` implementation yet, so this module owns both calls.

use nodus_client_core::model::{Conversation, Page, PageParams};
use nodus_client_core::rest::{HttpRequest, HttpResponse, Method, Transport};
use nodus_client_core::{Error, Result};
use nodus_misskey::convert;
use serde_json::{Value, json};
use url::Url;

use super::MisskeyBridge;

/// Where Misskey answers the newest message in each 1:1 conversation.
const HISTORY_PATH: &str = "/api/chat/history";

/// Where Misskey marks one 1:1 conversation read, as a side effect of loading its timeline.
const USER_TIMELINE_PATH: &str = "/api/chat/messages/user-timeline";

/// The account document used to tell the viewer's side of a chat from the other side.
const SELF_PATH: &str = "/api/i";

/// Misskey's default when the caller names no page size.
const DEFAULT_HISTORY_LIMIT: u16 = 10;

/// The largest page `chat/history` validates; a larger limit is a `400`.
const MAX_HISTORY_LIMIT: u16 = 100;

impl<T: Transport> MisskeyBridge<T> {
    /// The account's direct chats, newest first, in the shared conversation shape.
    ///
    /// Misskey returns at most one newest message per counterparty; the first request
    /// includes the room flag as `false` because rooms are group chat, not Mastodon's
    /// direct conversations. There is no cursor to continue from, so a request naming an
    /// older message is answered empty rather than repeating the first page.
    pub async fn conversations(&self, params: PageParams) -> Result<Page<Conversation>> {
        if params.max_id.is_some() {
            return Ok(Page::new(Vec::new()));
        }
        let viewer_id = self.viewer_id().await?;
        let limit = params
            .limit
            .unwrap_or(DEFAULT_HISTORY_LIMIT)
            .clamp(1, MAX_HISTORY_LIMIT);
        let history = self
            .post_json(HISTORY_PATH, json!({ "limit": limit, "room": false }))
            .await?;
        let items = history.as_array().map_or_else(Vec::new, |messages| {
            messages
                .iter()
                .filter_map(|message| conversation_of(message, &viewer_id))
                .collect()
        });
        Ok(Page::new(items))
    }

    /// Marks the 1:1 conversation with `id` read.
    ///
    /// Misskey has no standalone read verb for a user conversation; loading the first page
    /// of `chat/messages/user-timeline` is the endpoint that clears the unread marker, so
    /// one message is enough and its body is not drawn here.
    pub async fn mark_conversation_read(&self, id: &str) -> Result<()> {
        self.post_json(USER_TIMELINE_PATH, json!({ "userId": id, "limit": 1 }))
            .await
            .map(|_| ())
    }

    /// The signed-in account's id, read from `/api/i` once per bridge.
    async fn viewer_id(&self) -> Result<String> {
        if let Some(known) = self.viewer.borrow().as_deref() {
            return Ok(known.to_owned());
        }
        let me = self.post_json(SELF_PATH, json!({})).await?;
        let id = me
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Error::Decode("i is not an account".to_owned()))?;
        *self.viewer.borrow_mut() = Some(id.clone());
        Ok(id)
    }

    /// One Misskey JSON `POST` with the token in the body, as that API expects.
    async fn post_json(&self, path: &str, mut body: Value) -> Result<Value> {
        if !self.token.is_empty() {
            if let Value::Object(ref mut fields) = body {
                fields.insert("i".to_owned(), Value::String(self.token.clone()));
            }
        }
        let joined = format!("{}{path}", self.base.as_str().trim_end_matches('/'));
        let url =
            Url::parse(&joined).map_err(|error| Error::Transport(format!("{joined}: {error}")))?;
        let request = HttpRequest {
            method: Method::Post,
            url,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: Some(body.to_string().into_bytes()),
        };
        let response = self.transport.send(request).await?;
        finish(response)
    }
}

/// One `ChatMessage` as the shared conversation row.
///
/// The viewer's side is left out of `accounts`, matching the participants list the
/// Messages row draws; the other account and the newest message are all a row needs. The
/// message is shaped as a note for `convert::status`, which keeps the MFM escaping used by
/// every other status in the model in one place.
fn conversation_of(message: &Value, viewer_id: &str) -> Option<Conversation> {
    let from_id = message.get("fromUserId")?.as_str()?;
    let from_user = message.get("fromUser")?;
    let (other_id, other_user) = if from_id == viewer_id {
        (message.get("toUserId")?.as_str()?, message.get("toUser")?)
    } else {
        (from_id, from_user)
    };
    let account = convert::account(other_user)?;
    let note = json!({
        "id": message.get("id")?,
        "createdAt": message.get("createdAt")?,
        "text": message.get("text").and_then(Value::as_str).unwrap_or_default(),
        "user": from_user,
    });
    let last_status = convert::status(note)?;
    Some(Conversation {
        id: other_id.to_owned(),
        unread: is_unread(message),
        accounts: vec![account],
        last_status: Some(last_status),
    })
}

/// Whether a thread still has an unread message.
///
/// `chat/history` computes `isRead` per thread: `false` when a newer unread message exists
/// for that partner. An answer that omits the field is treated as read; only an explicit
/// `false` is evidence of an unread thread.
fn is_unread(message: &Value) -> bool {
    message.get("isRead").and_then(Value::as_bool) == Some(false)
}

/// Maps a Misskey response to the SDK's error vocabulary, mirroring its own client.
fn finish(response: HttpResponse) -> Result<Value> {
    match response.status {
        200..=299 if response.status == 204 || response.body.is_empty() => Ok(Value::Null),
        200..=299 => {
            serde_json::from_slice(&response.body).map_err(|error| Error::Decode(error.to_string()))
        }
        401 | 403 => Err(Error::Unauthorized),
        429 => Err(Error::RateLimited {
            retry_after_s: response.retry_after_s.unwrap_or(300),
        }),
        status => {
            let raw = String::from_utf8_lossy(&response.body);
            let message = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|value| {
                    value
                        .pointer("/error/message")
                        .or_else(|| value.get("message"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| raw.chars().take(200).collect());
            Err(Error::Status { status, message })
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_chat_message_maps_to_the_other_account_and_its_unread_state() {
        let message = json!({
            "id": "m1",
            "createdAt": "2026-01-01T00:00:00Z",
            "fromUserId": "me",
            "fromUser": { "id": "me", "username": "ada" },
            "toUserId": "u2",
            "toUser": { "id": "u2", "username": "bob" },
            "text": "hello",
            "isRead": false
        });
        let conversation = conversation_of(&message, "me").expect("the message maps");
        assert_eq!(conversation.id, "u2");
        assert!(conversation.unread);
        assert_eq!(conversation.accounts.len(), 1);
        assert_eq!(conversation.accounts[0].id, "u2");
        let status = conversation
            .last_status
            .expect("the newest message previews");
        assert_eq!(status.account.id, "me");
        assert!(status.content.contains("hello"), "{}", status.content);
    }

    #[test]
    fn a_missing_read_flag_is_not_an_unread_thread() {
        assert!(!is_unread(&json!({})));
        assert!(!is_unread(&json!({ "isRead": true })));
        assert!(is_unread(&json!({ "isRead": false })));
    }
}
