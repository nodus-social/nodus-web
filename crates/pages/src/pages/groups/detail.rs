//! One group: its header, posts, members and channels.

use leptos::prelude::*;
use nodus_client_core::model::{
    GroupChannel, GroupChannelMessage, GroupDto, GroupMember, GroupRole, GroupVisibility, Status,
};

use super::{ROLES, role_from_wire, role_label, stop_submit, visibility_label};
use crate::{PageHeader, Screen, display_handle, display_name};

/// The group post composer and the line under it.
#[derive(Clone)]
pub struct GroupPostState {
    pub body: Signal<String>,
    pub busy: Signal<bool>,
    pub error: Signal<Option<String>>,
    pub on_body: Callback<String>,
    pub on_post: Callback<()>,
}

/// The members roster and its manager controls.
#[derive(Clone)]
pub struct GroupMembersState {
    pub members: Signal<Vec<GroupMember>>,
    pub busy: Signal<bool>,
    pub error: Signal<Option<String>>,
    pub query: Signal<String>,
    pub role: Signal<GroupRole>,
    pub on_query: Callback<String>,
    pub on_role: Callback<GroupRole>,
    pub on_add: Callback<()>,
    pub on_update_role: Callback<(String, GroupRole)>,
    pub on_remove: Callback<String>,
    pub on_membership: Callback<bool>,
}

impl std::fmt::Debug for GroupPostState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupPostState").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for GroupMembersState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupMembersState").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for GroupChannelsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupChannelsState").finish_non_exhaustive()
    }
}

/// The channels, the message thread of the selected channel, and its composer.
#[derive(Clone)]
pub struct GroupChannelsState {
    pub channels: Signal<Vec<GroupChannel>>,
    pub active: Signal<Option<String>>,
    pub messages: Signal<Vec<GroupChannelMessage>>,
    pub name: Signal<String>,
    pub description: Signal<String>,
    pub message: Signal<String>,
    pub busy: Signal<bool>,
    pub error: Signal<Option<String>>,
    pub on_name: Callback<String>,
    pub on_description: Callback<String>,
    pub on_message: Callback<String>,
    pub on_select: Callback<String>,
    pub on_create: Callback<()>,
    pub on_delete: Callback<String>,
    pub on_send: Callback<()>,
}

/// One group, open.
#[component]
#[expect(
    clippy::too_many_arguments,
    reason = "one detail screen keeps its three panels' state together"
)]
pub fn GroupDetailPage(
    group: Signal<Option<GroupDto>>,
    loading: Signal<bool>,
    error: Signal<Option<String>>,
    statuses: Signal<Vec<Status>>,
    statuses_more: Signal<bool>,
    status_card: Callback<Status, AnyView>,
    on_more_statuses: Callback<()>,
    post: GroupPostState,
    members: GroupMembersState,
    channels: GroupChannelsState,
) -> impl IntoView {
    let can_manage = Signal::derive(move || {
        group
            .get()
            .and_then(|group| group.viewer_role)
            .is_some_and(|role| matches!(role, GroupRole::Owner | GroupRole::Admin))
    });

    view! {
        <Screen>
            {move || {
                error.get().map(|message| {
                    view! {
                        <div class="alert alert-error py-2 text-sm" role="alert"><span>{message}</span></div>
                    }
                })
            }}
            {move || {
                if let Some(group) = group.get() {
                    let visibility = group.visibility;
                    let viewer_role = group.viewer_role;
                    let name = group.name.clone();
                    let slug = group.slug.clone();
                    let description = group.description.clone();
                    let member_count = group.member_count;
                    view! {
                        <GroupHeader
                            name=name
                            slug=slug
                            description=description
                            visibility=visibility
                            member_count=member_count
                            viewer_role=viewer_role
                            on_membership=members.on_membership
                        />
                        <GroupPostsPanel
                            statuses=statuses
                            more=statuses_more
                            card=status_card
                            on_more=on_more_statuses
                            post=post.clone()
                        />
                        <GroupMembersPanel can_manage=can_manage members=members.clone()/>
                        <GroupChannelsPanel can_manage=can_manage channels=channels.clone()/>
                    }
                    .into_any()
                } else {
                    let note = if loading.get() {
                        "Opening this group"
                    } else {
                        "This group is not available"
                    };
                    view! { <PageHeader title="Group" description=note/> }.into_any()
                }
            }}
        </Screen>
    }
}

/// The group's name, description, visibility, role and join/leave control.
#[component]
fn GroupHeader(
    name: String,
    slug: String,
    description: String,
    visibility: GroupVisibility,
    member_count: u64,
    viewer_role: Option<GroupRole>,
    on_membership: Callback<bool>,
) -> impl IntoView {
    let handle = format!("@{slug}");
    let count = format!("{member_count} members");
    view! {
        <header class="flex flex-col gap-1">
            <div class="flex flex-wrap items-center gap-2">
                <h1 class="text-lg font-semibold">{name}</h1>
                <span class="badge badge-outline">{visibility_label(visibility)}</span>
                {viewer_role.map(|role| view! { <span class="badge badge-ghost">{role_label(role)}</span> })}
            </div>
            <p class="text-xs opacity-60">{format!("{handle} · {count}")}</p>
            <p class="text-sm">{description}</p>
            <div class="flex flex-wrap gap-2">
                {match viewer_role {
                    None => view! {
                        <button
                            type="button"
                            class="btn btn-secondary btn-sm"
                            on:click=move |_| on_membership.run(true)
                        >
                            "Join group"
                        </button>
                    }
                    .into_any(),
                    Some(GroupRole::Owner) => ().into_any(),
                    Some(_) => view! {
                        <button
                            type="button"
                            class="btn btn-ghost btn-sm"
                            on:click=move |_| on_membership.run(false)
                        >
                            "Leave group"
                        </button>
                    }
                    .into_any(),
                }}
            </div>
        </header>
    }
}

/// The group's post composer and its timeline.
#[component]
fn GroupPostsPanel(
    statuses: Signal<Vec<Status>>,
    more: Signal<bool>,
    card: Callback<Status, AnyView>,
    on_more: Callback<()>,
    post: GroupPostState,
) -> impl IntoView {
    let GroupPostState {
        body,
        busy,
        error,
        on_body,
        on_post,
    } = post;

    view! {
        <section class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3">
            <h2 class="text-sm font-semibold">"Posts"</h2>
            <p class="text-xs opacity-60">
                "Posts in a group use private visibility: only members can see them."
            </p>
            <form
                class="flex flex-col gap-2"
                on:submit=move |event| {
                    stop_submit(&event);
                    on_post.run(());
                }
            >
                <textarea
                    class="textarea textarea-bordered textarea-sm w-full"
                    aria-label="Write a group post"
                    placeholder="Write a post for this group"
                    prop:value=move || body.get()
                    on:input=move |event| on_body.run(event_target_value(&event))
                ></textarea>
                <button
                    type="submit"
                    class="btn btn-secondary btn-sm w-fit"
                    disabled=move || busy.get() || body.get().trim().is_empty()
                >
                    "Post to group"
                </button>
            </form>
            <Show when=move || error.get().is_some()>
                <p class="text-error text-xs" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>
            <Show when=move || statuses.get().is_empty()>
                <p class="text-sm opacity-60">"No posts in this group yet."</p>
            </Show>
            <ul class="flex flex-col gap-2">
                <For each=move || statuses.get() key=|status| status.id.clone() let:status>
                    {card.run(status)}
                </For>
            </ul>
            <Show when=move || more.get()>
                <button
                    type="button"
                    class="btn btn-ghost btn-sm w-fit"
                    disabled=move || busy.get()
                    on:click=move |_| on_more.run(())
                >
                    "Load older posts"
                </button>
            </Show>
        </section>
    }
}

/// The members roster, with role and membership controls for owners and admins.
#[component]
fn GroupMembersPanel(can_manage: Signal<bool>, members: GroupMembersState) -> impl IntoView {
    let GroupMembersState {
        members,
        busy,
        error,
        query,
        role,
        on_query,
        on_role,
        on_add,
        on_update_role,
        on_remove,
        on_membership,
    } = members;
    let _ = on_membership;

    view! {
        <section class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3">
            <h2 class="text-sm font-semibold">"Members"</h2>
            <Show when=move || members.get().is_empty()>
                <p class="text-sm opacity-60">"No members yet."</p>
            </Show>
            <ul class="flex flex-col gap-2">
                <For each=move || members.get() key=|member| member.account.id.clone() let:member>
                    {
                        let account_id = StoredValue::new(member.account.id.clone());
                        let select_id = StoredValue::new(member.account.id.clone());
                        let remove_id = StoredValue::new(member.account.id.clone());
                        let role_now = member.role;
                        let name = display_name(&member.account.display_name, &member.account.acct);
                        let handle = display_handle(&member.account.acct);
                        view! {
                            <li class="flex flex-wrap items-center gap-2 text-sm" data-member-id=move || account_id.get_value()>
                                <span class="min-w-0 flex-1 truncate">
                                    <span class="font-medium">{name}</span>
                                    <span class="ml-1 text-xs opacity-60">{handle}</span>
                                </span>
                                <Show
                                    when=move || can_manage.get()
                                    fallback=move || view! { <span class="badge badge-ghost">{role_label(role_now)}</span> }
                                >
                                    <select
                                        class="select select-bordered select-xs"
                                        aria-label="Member role"
                                        on:change=move |event| {
                                            let next = role_from_wire(&event_target_value(&event));
                                            on_update_role.run((select_id.get_value(), next));
                                        }
                                    >
                                        <For each=|| ROLES key=|option| option.as_str() let:option_role>
                                            <option
                                                value=option_role.as_str()
                                                selected=move || role_now == option_role
                                            >
                                                {role_label(option_role)}
                                            </option>
                                        </For>
                                    </select>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-error btn-xs"
                                        disabled=move || busy.get()
                                        on:click=move |_| on_remove.run(remove_id.get_value())
                                    >
                                        "Remove"
                                    </button>
                                </Show>
                            </li>
                        }
                    }
                </For>
            </ul>
            <Show when=move || error.get().is_some()>
                <p class="text-error text-xs" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>
            <Show when=move || can_manage.get()>
                <form
                    class="flex flex-wrap items-end gap-2"
                    on:submit=move |event| {
                        stop_submit(&event);
                        on_add.run(());
                    }
                >
                    <input
                        class="input input-bordered input-sm min-w-0 flex-1"
                        aria-label="Account id to add"
                        placeholder="Account id"
                        prop:value=move || query.get()
                        on:input=move |event| on_query.run(event_target_value(&event))
                    />
                    <select
                        class="select select-bordered select-sm"
                        aria-label="Role for the new member"
                        on:change=move |event| {
                            on_role.run(role_from_wire(&event_target_value(&event)));
                        }
                    >
                        <For each=|| ROLES key=|option| option.as_str() let:option_role>
                            <option value=option_role.as_str() selected=move || role.get() == option_role>
                                {role_label(option_role)}
                            </option>
                        </For>
                    </select>
                    <button
                        type="submit"
                        class="btn btn-secondary btn-sm"
                        disabled=move || busy.get() || query.get().trim().is_empty()
                    >
                        "Add member"
                    </button>
                </form>
            </Show>
        </section>
    }
}

/// Channels, the selected channel's message thread and its composer.
#[component]
fn GroupChannelsPanel(can_manage: Signal<bool>, channels: GroupChannelsState) -> impl IntoView {
    let GroupChannelsState {
        channels,
        active,
        messages,
        name,
        description,
        message,
        busy,
        error,
        on_name,
        on_description,
        on_message,
        on_select,
        on_create,
        on_delete,
        on_send,
    } = channels;

    let selected = Signal::derive(move || {
        let id = active.get()?;
        channels.get().into_iter().find(|channel| channel.id == id)
    });

    view! {
        <section class="flex flex-col gap-3 rounded-box border border-base-300 bg-base-100 p-3">
            <h2 class="text-sm font-semibold">"Channels"</h2>
            <Show when=move || channels.get().is_empty()>
                <p class="text-sm opacity-60">"No channels yet."</p>
            </Show>
            <ul class="flex flex-wrap gap-2">
                <For each=move || channels.get() key=|channel| channel.id.clone() let:channel>
                    {
                        let select_id = StoredValue::new(channel.id.clone());
                        let delete_id = StoredValue::new(channel.id.clone());
                        let channel_id = StoredValue::new(channel.id.clone());
                        let is_active = move || active.get().as_deref() == Some(channel_id.get_value().as_str());
                        view! {
                            <li class="flex items-center gap-1">
                                <button
                                    type="button"
                                    class="btn btn-ghost btn-sm"
                                    class:btn-active=is_active
                                    on:click=move |_| on_select.run(select_id.get_value())
                                >
                                    {channel.name.clone()}
                                </button>
                                <Show when=move || can_manage.get()>
                                    <button
                                        type="button"
                                        class="btn btn-outline btn-error btn-xs"
                                        on:click=move |_| on_delete.run(delete_id.get_value())
                                    >
                                        "Delete"
                                    </button>
                                </Show>
                            </li>
                        }
                    }
                </For>
            </ul>
            <Show when=move || can_manage.get()>
                <form
                    class="flex flex-wrap items-end gap-2"
                    on:submit=move |event| {
                        stop_submit(&event);
                        on_create.run(());
                    }
                >
                    <input
                        class="input input-bordered input-sm min-w-0 flex-1"
                        aria-label="New channel name"
                        placeholder="Channel name"
                        prop:value=move || name.get()
                        on:input=move |event| on_name.run(event_target_value(&event))
                    />
                    <input
                        class="input input-bordered input-sm min-w-0 flex-1"
                        aria-label="New channel description"
                        placeholder="Description (optional)"
                        prop:value=move || description.get()
                        on:input=move |event| on_description.run(event_target_value(&event))
                    />
                    <button
                        type="submit"
                        class="btn btn-secondary btn-sm"
                        disabled=move || busy.get() || name.get().trim().is_empty()
                    >
                        "Create channel"
                    </button>
                </form>
            </Show>
            <Show when=move || error.get().is_some()>
                <p class="text-error text-xs" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>

            {move || selected.get().map(|channel| {
                let channel_name = channel.name.clone();
                let channel_description = channel.description.clone();
                view! {
                    <div class="flex flex-col gap-2 border-t border-base-300 pt-2" data-channel-thread="">
                        <h3 class="text-sm font-semibold">{channel_name}</h3>
                        <p class="text-xs opacity-60">{channel_description}</p>
                        <Show when=move || messages.get().is_empty()>
                            <p class="text-xs opacity-60">"No messages in this channel yet."</p>
                        </Show>
                        <ul class="flex flex-col gap-2">
                            <For each=move || messages.get() key=|item| item.id.clone() let:item>
                                {
                                    let author = display_name(&item.account.display_name, &item.account.acct);
                                    view! {
                                        <li class="rounded-box bg-base-200 p-2 text-sm">
                                            <p class="text-xs font-semibold">{author}</p>
                                            <p class="whitespace-pre-wrap">{item.content.clone()}</p>
                                        </li>
                                    }
                                }
                            </For>
                        </ul>
                        <form
                            class="flex items-end gap-2"
                            on:submit=move |event| {
                                stop_submit(&event);
                                on_send.run(());
                            }
                        >
                            <input
                                class="input input-bordered input-sm min-w-0 flex-1"
                                aria-label="Channel message"
                                placeholder="Write a message"
                                prop:value=move || message.get()
                                on:input=move |event| on_message.run(event_target_value(&event))
                            />
                            <button
                                type="submit"
                                class="btn btn-secondary btn-sm"
                                disabled=move || busy.get() || message.get().trim().is_empty()
                            >
                                "Send"
                            </button>
                        </form>
                    </div>
                }
            })}
            <Show when=move || selected.get().is_none()>
                <p class="text-xs opacity-60">"Pick a channel to read and send messages."</p>
            </Show>
        </section>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use leptos::prelude::*;
    use nodus_client_core::model::{
        Account, GroupChannel, GroupChannelMessage, GroupDto, GroupMember, GroupRole,
        GroupVisibility, Status, Visibility,
    };

    use super::{
        GroupChannelsState, GroupDetailPage, GroupDetailPageProps, GroupMembersState,
        GroupPostState,
    };

    fn account(id: &str, acct: &str, name: &str) -> Account {
        Account {
            id: id.to_owned(),
            acct: acct.to_owned(),
            display_name: name.to_owned(),
            note: String::new(),
            avatar: String::new(),
            avatar_meta: None,
            created_at: None,
            language: None,
            location: None,
            birthday: None,
            avatar_blurhash: None,
            banner_blurhash: None,
            header: String::new(),
            header_meta: None,
            bot: false,
            locked: false,
            followers_count: 0,
            following_count: 0,
            statuses_count: 0,
            last_status_at: None,
            discoverable: None,
            indexable: None,
            noindex: None,
            fields: Vec::new(),
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: Vec::new(),
        }
    }

    fn status(id: &str) -> Status {
        Status {
            id: id.to_owned(),
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            content: "<p>Group post</p>".to_owned(),
            visibility: Visibility::Private,
            account: account("a1", "alice", "Alice"),
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: None,
            quote: None,
            in_reply_to_id: None,
            group_id: Some("g1".to_owned()),
            emojis: Vec::new(),
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        }
    }

    fn painted(
        group: Option<GroupDto>,
        members: Vec<GroupMember>,
        statuses: Vec<Status>,
    ) -> String {
        let channels = vec![GroupChannel {
            id: "c1".to_owned(),
            group_id: "g1".to_owned(),
            name: "general".to_owned(),
            description: "Chat".to_owned(),
            created_at: String::new(),
        }];
        let messages = vec![GroupChannelMessage {
            id: "m1".to_owned(),
            channel_id: "c1".to_owned(),
            account: account("a2", "bob", "Bob"),
            content: "hello channel".to_owned(),
            created_at: String::new(),
        }];
        let card: Callback<Status, AnyView> = Callback::new(|status: Status| {
            view! { <p class="group-post">{status.content}</p> }.into_any()
        });
        Owner::new().with(|| {
            GroupDetailPage(GroupDetailPageProps {
                group: Signal::stored(group),
                loading: Signal::stored(false),
                error: Signal::stored(None),
                statuses: Signal::stored(statuses),
                statuses_more: Signal::stored(false),
                status_card: card,
                on_more_statuses: Callback::new(|()| {}),
                post: GroupPostState {
                    body: Signal::stored(String::new()),
                    busy: Signal::stored(false),
                    error: Signal::stored(None),
                    on_body: Callback::new(|_| {}),
                    on_post: Callback::new(|()| {}),
                },
                members: GroupMembersState {
                    members: Signal::stored(members),
                    busy: Signal::stored(false),
                    error: Signal::stored(None),
                    query: Signal::stored(String::new()),
                    role: Signal::stored(GroupRole::Member),
                    on_query: Callback::new(|_| {}),
                    on_role: Callback::new(|_| {}),
                    on_add: Callback::new(|()| {}),
                    on_update_role: Callback::new(|_| {}),
                    on_remove: Callback::new(|_| {}),
                    on_membership: Callback::new(|_| {}),
                },
                channels: GroupChannelsState {
                    channels: Signal::stored(channels),
                    active: Signal::stored(Some("c1".to_owned())),
                    messages: Signal::stored(messages),
                    name: Signal::stored(String::new()),
                    description: Signal::stored(String::new()),
                    message: Signal::stored(String::new()),
                    busy: Signal::stored(false),
                    error: Signal::stored(None),
                    on_name: Callback::new(|_| {}),
                    on_description: Callback::new(|_| {}),
                    on_message: Callback::new(|_| {}),
                    on_select: Callback::new(|_| {}),
                    on_create: Callback::new(|()| {}),
                    on_delete: Callback::new(|_| {}),
                    on_send: Callback::new(|()| {}),
                },
            })
            .to_html()
        })
    }

    #[test]
    fn an_owner_sees_group_header_posts_members_roles_and_channels() {
        let group = GroupDto {
            id: "g1".to_owned(),
            name: "Rust".to_owned(),
            slug: "rust".to_owned(),
            description: "Systems people".to_owned(),
            visibility: GroupVisibility::Private,
            owner_id: "a1".to_owned(),
            member_count: 2,
            viewer_role: Some(GroupRole::Owner),
        };
        let members = vec![GroupMember {
            account: account("a2", "bob", "Bob"),
            role: GroupRole::Admin,
            joined_at: String::new(),
        }];
        let html = painted(Some(group), members, vec![status("s1")]);

        assert!(html.contains("Rust"), "{html}");
        assert!(html.contains("Systems people"), "{html}");
        assert!(html.contains("Post to group"), "{html}");
        assert!(html.contains("private visibility"), "{html}");
        assert!(html.contains("Group post"), "{html}");
        assert!(html.contains("Members"), "{html}");
        assert!(html.contains("Add member"), "{html}");
        assert!(html.contains("general"), "{html}");
        assert!(html.contains("hello channel"), "{html}");
        assert!(html.contains("Send"), "{html}");
    }

    #[test]
    fn a_plain_member_has_no_role_or_channel_management_and_can_leave() {
        let group = GroupDto {
            id: "g1".to_owned(),
            name: "Rust".to_owned(),
            slug: "rust".to_owned(),
            description: String::new(),
            visibility: GroupVisibility::Public,
            owner_id: "a1".to_owned(),
            member_count: 2,
            viewer_role: Some(GroupRole::Member),
        };
        let html = painted(Some(group), Vec::new(), Vec::new());
        assert!(html.contains("Leave group"), "{html}");
        assert!(!html.contains("Add member"), "{html}");
        assert!(!html.contains("Create channel"), "{html}");
        assert!(!html.contains("Delete"), "{html}");
    }
}
