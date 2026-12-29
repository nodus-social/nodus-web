//! The groups screens, wired to the instance.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::{
    GroupChannel, GroupChannelMessage, GroupDraft, GroupDto, GroupMember, GroupRole, Status,
    Visibility,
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
    let (visibility, set_visibility) = signal(nodus_client_core::model::GroupVisibility::Public);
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
        let draft = GroupDraft {
            name: group_name,
            description: description.get_untracked(),
            visibility: visibility.get_untracked(),
        };
        let channel_name = channel.get_untracked().trim().to_owned();
        set_busy.set(true);
        set_error.set(None);
        spawn_local(async move {
            let outcome = match groups_api::create(&draft).await {
                Ok(group) => {
                    let channel_outcome = if channel_name.is_empty() {
                        Ok(())
                    } else {
                        groups_api::create_channel(&group.id, &channel_name, "")
                            .await
                            .map(|_| ())
                    };
                    channel_outcome.map_err(|message| {
                        format!("The group was created, but its first channel failed: {message}")
                    })
                }
                Err(message) => Err(message),
            };
            alive.if_alive(|| {
                match outcome {
                    Ok(()) => {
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
pub fn GroupScreen(id: String) -> impl IntoView {
    let alive = Alive::new();
    let group_id = StoredValue::new(id);
    let (group, set_group) = signal(None::<GroupDto>);
    let (loading, set_loading) = signal(true);
    let (error, set_error) = signal(None::<String>);

    let (statuses, set_statuses) = signal(Vec::<Status>::new());
    let (statuses_more, set_statuses_more) = signal(false);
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
    let (channel_name, set_channel_name) = signal(String::new());
    let (channel_description, set_channel_description) = signal(String::new());
    let (message_text, set_message_text) = signal(String::new());
    let (channels_busy, set_channels_busy) = signal(false);
    let (channels_error, set_channels_error) = signal(None::<String>);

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
        spawn_local(async move {
            let outcome = groups_api::statuses(&id, after.clone()).await;
            alive.if_alive(|| match outcome {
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
            });
        });
    });

    let load_messages = Callback::new(move |(channel_id, after): (String, Option<String>)| {
        let id = group_id.get_value();
        spawn_local(async move {
            let outcome = groups_api::messages(&id, &channel_id, after.clone()).await;
            alive.if_alive(|| match outcome {
                Ok((items, _cursor)) => {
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
                }
                Err(message) => set_channels_error.set(Some(message)),
            });
        });
    });

    let select_channel = Callback::new(move |channel_id: String| {
        set_active_channel.set(Some(channel_id.clone()));
        set_messages.set(Vec::new());
        load_messages.run((channel_id, None));
    });

    let load_channels = Callback::new(move |()| {
        let id = group_id.get_value();
        spawn_local(async move {
            let outcome = groups_api::channels(&id).await;
            alive.if_alive(|| match outcome {
                Ok(found) => {
                    let first = found.first().map(|channel| channel.id.clone());
                    set_channels.set(found);
                    if active_channel.get_untracked().is_none()
                        && let Some(first) = first
                    {
                        select_channel.run(first);
                    }
                }
                Err(message) => set_channels_error.set(Some(message)),
            });
        });
    });

    Effect::new(move |_| {
        load_group.run(());
        load_members.run(());
        load_statuses.run(None);
        load_channels.run(());
    });

    let on_more_statuses = Callback::new(move |()| {
        if let Some(cursor) = statuses_cursor.get_value() {
            load_statuses.run(Some(cursor));
        }
    });

    let on_post = Callback::new(move |()| {
        if post_busy.get_untracked() {
            return;
        }
        let body = post_body.get_untracked().trim().to_owned();
        if body.is_empty() {
            return;
        }
        let id = group_id.get_value();
        set_post_busy.set(true);
        set_post_error.set(None);
        spawn_local(async move {
            let mut status = actions::NewStatus::text(body, Visibility::Private);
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
        let role = member_role.get_untracked();
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::add_member(&id, &account_id, Some(role)).await;
            alive.if_alive(|| match outcome {
                Ok(_) => {
                    set_member_query.set(String::new());
                    load_members.run(());
                }
                Err(message) => {
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_update_member_role = Callback::new(move |(account_id, role): (String, GroupRole)| {
        let id = group_id.get_value();
        set_members_busy.set(true);
        set_members_error.set(None);
        spawn_local(async move {
            let outcome = groups_api::update_member(&id, &account_id, role).await;
            alive.if_alive(|| match outcome {
                Ok(_) => load_members.run(()),
                Err(message) => {
                    set_members_error.set(Some(message));
                    set_members_busy.set(false);
                }
            });
        });
    });

    let on_remove_member = Callback::new(move |account_id: String| {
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
                        load_channels.run(());
                        select_channel.run(channel.id);
                    }
                    Err(message) => set_channels_error.set(Some(message)),
                }
                set_channels_busy.set(false);
            });
        });
    });

    let on_delete_channel = Callback::new(move |channel_id: String| {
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
                            set_messages.set(Vec::new());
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
        if channels_busy.get_untracked() {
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
                        load_messages.run((channel_id, None));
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
        on_membership,
    };
    let channels_state = GroupChannelsState {
        channels: channels.into(),
        active: active_channel.into(),
        messages: messages.into(),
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
    };

    view! {
        <GroupDetailPage
            group=group.into()
            loading=loading.into()
            error=error.into()
            statuses=statuses.into()
            statuses_more=statuses_more.into()
            status_card=card
            on_more_statuses=on_more_statuses
            post=post
            members=members_state
            channels=channels_state
        />
    }
}
