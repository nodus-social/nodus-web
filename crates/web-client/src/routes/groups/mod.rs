//! The groups screens, wired to the instance.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{
    GroupChannel, GroupChannelMessage, GroupDraft, GroupDto, GroupMember, GroupRole,
    GroupVisibility, Status, Visibility,
};
use nodus_pages::pages::groups::{
    GroupChannelsState, GroupCreateForm, GroupDetailPage, GroupMembersState, GroupPostState,
    GroupsPage,
};

use crate::state::alive::Alive;
use crate::state::bridge::{actions, groups as groups_api};

/// The groups directory: the create form and the groups this account can see.
#[component]
pub fn GroupsScreen() -> impl IntoView {
    let alive = Alive::new();
    let (groups, set_groups) = signal(Vec::<GroupDto>::new());
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(None::<String>);
    let (name, set_name) = signal(String::new());
    let (description, set_description) = signal(String::new());
    let (visibility, set_visibility) = signal(GroupVisibility::Public);
    let (channel, set_channel) = signal(String::new());
    let (busy, set_busy) = signal(false);

    let load = Callback::new(move |()| {
        spawn_local(async move {
            let outcome = groups_api::list().await;
            alive.if_alive(|| {
                match outcome {
                    Ok(found) => set_groups.set(found),
                    Err(message) => set_error.set(Some(message)),
                }
                set_loading.set(false);
            });
        });
    });
    Effect::new(move |_| load.run(()));

    let on_create = Callback::new(move |()| {
        if busy.get_untracked() {
            return;
        }
        let group_name = name.get_untracked().trim().to_owned();
        if group_name.is_empty() {
            return;
        }
        let channel_name = channel.get_untracked().trim().to_owned();
        let draft = GroupDraft {
            name: group_name,
            description: description.get_untracked(),
            visibility: visibility.get_untracked(),
            channel: (!channel_name.is_empty()).then_some(channel_name),
        };
        set_busy.set(true);
        set_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::create(&draft).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(_) => {
                        set_name.set(String::new());
                        set_description.set(String::new());
                        set_channel.set(String::new());
                        load.run(());
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_busy.set(false);
            });
        });
    });

    let form = GroupCreateForm {
        name: name.into(),
        description: description.into(),
        visibility: visibility.into(),
        channel: channel.into(),
        busy: busy.into(),
        on_name: Callback::new(move |value| set_name.set(value)),
        on_description: Callback::new(move |value| set_description.set(value)),
        on_visibility: Callback::new(move |value| set_visibility.set(value)),
        on_channel: Callback::new(move |value| set_channel.set(value)),
        on_create,
    };

    view! {
        <GroupsPage
            groups=Signal::from(groups)
            loading=Signal::from(loading)
            error=Signal::from(error)
            form=form
        />
    }
}

/// One group: header, posts, members and channels.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one screen wires the group header, posts, members and channel threads together"
)]
pub fn GroupScreen(id: String) -> impl IntoView {
    let alive = Alive::new();
    let group_id = StoredValue::new(id);
    let (group, set_group) = signal(None::<GroupDto>);
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(None::<String>);

    let (statuses, set_statuses) = signal(Vec::<Status>::new());
    let (statuses_more, set_statuses_more) = signal(false);
    let (statuses_busy, set_statuses_busy) = signal(false);
    let statuses_cursor = StoredValue::new(None::<String>);

    let (post_body, set_post_body) = signal(String::new());
    let (post_busy, set_post_busy) = signal(false);
    let (post_error, set_post_error) = signal(None::<String>);

    let (members, set_members) = signal(Vec::<GroupMember>::new());
    let (members_busy, set_members_busy) = signal(false);
    let (members_error, set_members_error) = signal(None::<String>);
    let (member_query, set_member_query) = signal(String::new());
    let (member_role, set_member_role) = signal(GroupRole::Member);

    let (channels, set_channels) = signal(Vec::<GroupChannel>::new());
    let (active_channel, set_active_channel) = signal(None::<String>);
    let (messages, set_messages) = signal(Vec::<GroupChannelMessage>::new());
    let (messages_more, set_messages_more) = signal(false);
    let (messages_busy, set_messages_busy) = signal(false);
    let messages_cursor = StoredValue::new(None::<String>);
    let messages_seq = RwSignal::new(0u64);
    let last_loaded_channel = StoredValue::new(None::<String>);
    let (channel_name, set_channel_name) = signal(String::new());
    let (channel_description, set_channel_description) = signal(String::new());
    let (message_text, set_message_text) = signal(String::new());
    let (channels_busy, set_channels_busy) = signal(false);
    let (channels_error, set_channels_error) = signal(None::<String>);

    let viewer_is_member = Memo::new(move |_| group.get().and_then(|g| g.viewer_role).is_some());

    let load_group = Callback::new(move |()| {
        let id = group_id.get_value();
        spawn_local(async move {
            let outcome = groups_api::get(&id).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(found) => set_group.set(Some(found)),
                    Err(message) => set_error.set(Some(message)),
                }
                set_loading.set(false);
            });
        });
    });

    let load_members = Callback::new(move |()| {
        let id = group_id.get_value();
        set_members_busy.set(true);
        spawn_local(async move {
            let outcome = groups_api::members(&id).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(found) => set_members.set(found),
                    Err(message) => set_members_error.set(Some(message)),
                }
                set_members_busy.set(false);
            });
        });
    });

    let load_statuses = Callback::new(move |after: Option<String>| {
        let id = group_id.get_value();
        set_statuses_busy.set(true);
        spawn_local(async move {
            let outcome = groups_api::statuses(&id, after.clone()).await;
            alive.if_alive(|| {
                match outcome {
                    Ok((items, cursor)) => {
                        if after.is_some() {
                            set_statuses.update(|held| {
                                for item in items {
                                    if !held.iter().any(|known| known.id == item.id) {
                                        held.push(item);
                                    }
                                }
                            });
                        } else {
                            set_statuses.set(items);
                        }
                        statuses_cursor.set_value(cursor.clone());
                        set_statuses_more.set(cursor.is_some());
                    }
                    Err(message) => set_error.set(Some(message)),
                }
                set_statuses_busy.set(false);
            });
        });
    });

    let load_messages = Callback::new(move |(channel_id, after): (String, Option<String>)| {
        let id = group_id.get_value();
        let seq = messages_seq.get_untracked().wrapping_add(1);
        messages_seq.set(seq);
        set_messages_busy.set(true);
        set_channels_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::messages(&id, &channel_id, after.clone()).await;
            alive.if_alive(|| {
                if messages_seq.get_untracked() != seq
                    || active_channel.get_untracked().as_deref() != Some(channel_id.as_str())
                {
                    return;
                }
                match outcome {
                    Ok((items, cursor)) => {
                        if after.is_some() {
                            set_messages.update(|held| {
                                for item in items {
                                    if !held.iter().any(|known| known.id == item.id) {
                                        held.push(item);
                                    }
                                }
                            });
                        } else {
                            set_messages.set(items);
                        }
                        messages_cursor.set_value(cursor.clone());
                        set_messages_more.set(cursor.is_some());
                    }
                    Err(message) => set_channels_error.set(Some(message)),
                }
                set_messages_busy.set(false);
            });
        });
    });

    let select_channel = Callback::new(move |channel_id: String| {
        set_active_channel.set(Some(channel_id));
    });

    let load_channels = Callback::new(move |()| {
        let id = group_id.get_value();
        spawn_local(async move {
            let outcome = groups_api::channels(&id).await;
            alive.if_alive(|| match outcome {
                Ok(found) => {
                    let first = found.first().map(|channel| channel.id.clone());
                    set_channels.set(found);
                    if active_channel.get_untracked().is_none() {
                        if let Some(first) = first {
                            set_active_channel.set(Some(first));
                        }
                    }
                }
                Err(message) => set_channels_error.set(Some(message)),
            });
        });
    });

    // Only auto-load channel messages once we know the viewer is a member, regardless of
    // whether `channels` or `group` finishes loading first.
    Effect::new(move |_| {
        let is_member = viewer_is_member.get();
        let current = active_channel.get();
        if !is_member {
            last_loaded_channel.set_value(None);
            set_messages.set(Vec::new());
            messages_cursor.set_value(None);
            set_messages_more.set(false);
            set_messages_busy.set(false);
            messages_seq.update(|seq| *seq = seq.wrapping_add(1));
            return;
        }
        if let Some(channel_id) = current {
            if last_loaded_channel.get_value().as_deref() != Some(channel_id.as_str()) {
                last_loaded_channel.set_value(Some(channel_id.clone()));
                set_messages.set(Vec::new());
                messages_cursor.set_value(None);
                set_messages_more.set(false);
                load_messages.run((channel_id, None));
            }
        } else {
            last_loaded_channel.set_value(None);
        }
    });

    Effect::new(move |_| {
        load_group.run(());
        load_members.run(());
        load_statuses.run(None);
        load_channels.run(());
    });

    let on_more_statuses = Callback::new(move |()| {
        if statuses_busy.get_untracked() {
            return;
        }
        if let Some(cursor) = statuses_cursor.get_value() {
            load_statuses.run(Some(cursor));
        }
    });

    let on_more_messages = Callback::new(move |()| {
        if messages_busy.get_untracked() || !viewer_is_member.get_untracked() {
            return;
        }
        if let Some(channel_id) = active_channel.get_untracked() {
            if let Some(cursor) = messages_cursor.get_value() {
                load_messages.run((channel_id, Some(cursor)));
            }
        }
    });

    let on_post = Callback::new(move |()| {
        if post_busy.get_untracked() || !viewer_is_member.get_untracked() {
            return;
        }
        let body = post_body.get_untracked().trim().to_owned();
        if body.is_empty() {
            return;
        }
        let id = group_id.get_value();
        let visibility = match group.get_untracked().map(|item| item.visibility) {
            Some(GroupVisibility::Private) => Visibility::Private,
            _ => Visibility::Public,
        };
        set_post_busy.set(true);
        set_post_error.set(None);
        spawn_local(async move {
            let mut status = actions::NewStatus::text(body, visibility);
            status.group_id = Some(id);
            let outcome = actions::publish(&status).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(posted) => {
                        set_post_body.set(String::new());
                        set_statuses.update(|held| {
                            if !held.iter().any(|known| known.id == posted.id) {
                                held.insert(0, posted);
                            }
                        });
                    }
                    Err(message) => set_post_error.set(Some(message)),
                }
                set_post_busy.set(false);
            });
        });
    });

    let on_add_member = Callback::new(move |()| {
        if members_busy.get_untracked() {
            return;
        }
        let account_id = member_query.get_untracked().trim().to_owned();
        if account_id.is_empty() {
            return;
        }
        let id = group_id.get_value();
        let role =
            if group.get_untracked().and_then(|item| item.viewer_role) == Some(GroupRole::Owner) {
                member_role.get_untracked()
            } else {
                GroupRole::Member
            };
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::add_member(&id, &account_id, Some(role)).await;
            alive.if_alive(|| match outcome {
                Ok(_) => {
                    set_member_query.set(String::new());
                    load_members.run(());
                    load_group.run(());
                }
                Err(message) => {
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_update_member_role = Callback::new(move |(account_id, role): (String, GroupRole)| {
        if members_busy.get_untracked() {
            return;
        }
        let id = group_id.get_value();
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::update_member(&id, &account_id, role).await;
            alive.if_alive(|| match outcome {
                Ok(_) => load_members.run(()),
                Err(message) => {
                    // Trigger `prop:value` on the role `<select>` to snap back to the stored role.
                    set_members.update(|_| {});
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_remove_member = Callback::new(move |account_id: String| {
        if members_busy.get_untracked() {
            return;
        }
        let id = group_id.get_value();
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::remove_member(&id, &account_id).await;
            alive.if_alive(|| match outcome {
                Ok(()) => {
                    load_members.run(());
                    load_group.run(());
                }
                Err(message) => {
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_membership = Callback::new(move |join: bool| {
        if members_busy.get_untracked() {
            return;
        }
        let Some(viewer) = actions::viewer_id() else {
            set_members_error.set(Some("Not signed in.".to_owned()));
            return;
        };
        let id = group_id.get_value();
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = if join {
                groups_api::add_member(&id, &viewer, None).await.map(|_| ())
            } else {
                groups_api::remove_member(&id, &viewer).await
            };
            alive.if_alive(|| match outcome {
                Ok(()) => {
                    load_members.run(());
                    load_group.run(());
                }
                Err(message) => {
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_create_channel = Callback::new(move |()| {
        if channels_busy.get_untracked() {
            return;
        }
        let name = channel_name.get_untracked().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let description = channel_description.get_untracked();
        let id = group_id.get_value();
        set_channels_busy.set(true);
        set_channels_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::create_channel(&id, &name, &description).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(channel) => {
                        set_channel_name.set(String::new());
                        set_channel_description.set(String::new());
                        select_channel.run(channel.id);
                        load_channels.run(());
                    }
                    Err(message) => set_channels_error.set(Some(message)),
                }
                set_channels_busy.set(false);
            });
        });
    });

    let on_delete_channel = Callback::new(move |channel_id: String| {
        if channels_busy.get_untracked() {
            return;
        }
        let id = group_id.get_value();
        set_channels_busy.set(true);
        set_channels_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::remove_channel(&id, &channel_id).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(()) => {
                        if active_channel.get_untracked().as_deref() == Some(channel_id.as_str()) {
                            set_active_channel.set(None);
                            last_loaded_channel.set_value(None);
                            set_messages.set(Vec::new());
                            messages_cursor.set_value(None);
                            set_messages_more.set(false);
                            set_messages_busy.set(false);
                            messages_seq.update(|seq| *seq = seq.wrapping_add(1));
                        }
                        load_channels.run(());
                    }
                    Err(message) => set_channels_error.set(Some(message)),
                }
                set_channels_busy.set(false);
            });
        });
    });

    let on_send_message = Callback::new(move |()| {
        if channels_busy.get_untracked() || !viewer_is_member.get_untracked() {
            return;
        }
        let content = message_text.get_untracked().trim().to_owned();
        if content.is_empty() {
            return;
        }
        let Some(channel_id) = active_channel.get_untracked() else {
            return;
        };
        let id = group_id.get_value();
        set_channels_busy.set(true);
        set_channels_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::send_message(&id, &channel_id, &content).await;
            alive.if_alive(|| {
                match outcome {
                    Ok(_) => {
                        set_message_text.set(String::new());
                        if active_channel.get_untracked().as_deref() == Some(channel_id.as_str()) {
                            load_messages.run((channel_id, None));
                        }
                    }
                    Err(message) => set_channels_error.set(Some(message)),
                }
                set_channels_busy.set(false);
            });
        });
    });

    let card: Callback<Status, AnyView> = Callback::new(|status: Status| {
        view! { <crate::routes::status::StatusCard status=status/> }.into_any()
    });

    let post = GroupPostState {
        body: post_body.into(),
        busy: post_busy.into(),
        error: post_error.into(),
        on_body: Callback::new(move |value| set_post_body.set(value)),
        on_post,
    };
    let members_state = GroupMembersState {
        members: members.into(),
        busy: members_busy.into(),
        error: members_error.into(),
        query: member_query.into(),
        role: member_role.into(),
        on_query: Callback::new(move |value| set_member_query.set(value)),
        on_role: Callback::new(move |value| set_member_role.set(value)),
        on_add: on_add_member,
        on_update_role: on_update_member_role,
        on_remove: on_remove_member,
    };
    let channels_state = GroupChannelsState {
        channels: channels.into(),
        active: active_channel.into(),
        messages: messages.into(),
        messages_more: messages_more.into(),
        messages_busy: messages_busy.into(),
        name: channel_name.into(),
        description: channel_description.into(),
        message: message_text.into(),
        busy: channels_busy.into(),
        error: channels_error.into(),
        on_name: Callback::new(move |value| set_channel_name.set(value)),
        on_description: Callback::new(move |value| set_channel_description.set(value)),
        on_message: Callback::new(move |value| set_message_text.set(value)),
        on_select: select_channel,
        on_create: on_create_channel,
        on_delete: on_delete_channel,
        on_send: on_send_message,
        on_more_messages,
    };

    view! {
        <GroupDetailPage
            group=group.into()
            loading=loading.into()
            error=error.into()
            statuses=statuses.into()
            statuses_more=statuses_more.into()
            statuses_busy=statuses_busy.into()
            status_card=card
            on_more_statuses=on_more_statuses
            on_membership=on_membership
            post=post
            members=members_state
            channels=channels_state
        />
    }
}
