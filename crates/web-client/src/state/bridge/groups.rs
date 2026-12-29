//! Groups over the browser transport.
//!
//! Every verb goes through the SDK's `GroupActions` implementation, so the JSON bodies and
//! URL segments are spelled once in the SDK and the screens never build a request by hand.

use core::future::Future;

use nodus_client_core::model::{
    ChannelDraft, GroupChannel, GroupChannelMessage, GroupDraft, GroupDto, GroupMember, GroupPatch,
    GroupRole, PageParams, Status,
};
use nodus_protocol::BrowserInstance;
use nodus_protocol::actions::GroupActions;

/// The page size the group lists request, matching the app's other paged screens.
const PAGE: u16 = 10;

fn transport() -> Result<BrowserInstance, String> {
    super::instance_transport().ok_or_else(|| "Not signed in.".to_owned())
}

async fn call<T>(
    future: impl Future<Output = Result<T, nodus_client_core::Error>>,
) -> Result<T, String> {
    future.await.map_err(|error| error.to_string())
}

fn page_params(cursor: Option<String>) -> PageParams {
    match cursor {
        Some(max_id) => PageParams::after(max_id, PAGE),
        None => PageParams::first(PAGE),
    }
}

/// The groups this account can see.
pub async fn list() -> Result<Vec<GroupDto>, String> {
    call(transport()?.groups()).await
}

/// One group by id.
pub async fn get(id: &str) -> Result<GroupDto, String> {
    call(transport()?.group(id)).await
}

/// Creates a group.
pub async fn create(draft: &GroupDraft) -> Result<GroupDto, String> {
    call(transport()?.create_group(draft)).await
}

/// Updates a group's name, description or visibility.
#[expect(dead_code, reason = "the group edit form is not drawn yet")]
pub async fn update(id: &str, patch: &GroupPatch) -> Result<GroupDto, String> {
    call(transport()?.update_group(id, patch)).await
}

/// Deletes a group.
#[expect(
    dead_code,
    reason = "deleting a group is not offered on the screen yet"
)]
pub async fn remove(id: &str) -> Result<(), String> {
    call(transport()?.delete_group(id)).await
}

/// The members of a group.
pub async fn members(id: &str) -> Result<Vec<GroupMember>, String> {
    call(transport()?.group_members(id)).await
}

/// Adds an account to a group.
pub async fn add_member(
    group_id: &str,
    account_id: &str,
    role: Option<GroupRole>,
) -> Result<GroupMember, String> {
    call(transport()?.add_group_member(group_id, account_id, role)).await
}

/// Changes one member's role.
pub async fn update_member(
    group_id: &str,
    account_id: &str,
    role: GroupRole,
) -> Result<GroupMember, String> {
    call(transport()?.update_group_member(group_id, account_id, role)).await
}

/// Removes an account from a group.
pub async fn remove_member(group_id: &str, account_id: &str) -> Result<(), String> {
    call(transport()?.remove_group_member(group_id, account_id)).await
}

/// A page of the group's statuses.
pub async fn statuses(
    id: &str,
    cursor: Option<String>,
) -> Result<(Vec<Status>, Option<String>), String> {
    let page = call(transport()?.group_statuses(id, page_params(cursor))).await?;
    Ok((page.items, page.next_max_id))
}

/// The group's channels.
pub async fn channels(id: &str) -> Result<Vec<GroupChannel>, String> {
    call(transport()?.group_channels(id)).await
}

/// Creates a channel inside a group.
pub async fn create_channel(
    group_id: &str,
    name: &str,
    description: &str,
) -> Result<GroupChannel, String> {
    let draft = ChannelDraft {
        name: name.to_owned(),
        description: description.to_owned(),
    };
    call(transport()?.create_group_channel(group_id, &draft)).await
}

/// Deletes a group channel.
pub async fn remove_channel(group_id: &str, channel_id: &str) -> Result<(), String> {
    call(transport()?.delete_group_channel(group_id, channel_id)).await
}

/// A page of messages in one channel.
pub async fn messages(
    group_id: &str,
    channel_id: &str,
    cursor: Option<String>,
) -> Result<(Vec<GroupChannelMessage>, Option<String>), String> {
    let page = call(transport()?.group_channel_messages(group_id, channel_id, page_params(cursor)))
        .await?;
    Ok((page.items, page.next_max_id))
}

/// Posts a message into one channel.
pub async fn send_message(
    group_id: &str,
    channel_id: &str,
    content: &str,
) -> Result<GroupChannelMessage, String> {
    call(transport()?.post_group_channel_message(group_id, channel_id, content)).await
}
