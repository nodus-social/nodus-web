//! The groups directory and its create form.

use leptos::prelude::*;
use nodus_client_core::model::{GroupDto, GroupVisibility};

use super::{role_label, stop_submit, visibility_label};
use crate::{PageHeader, Screen};

/// What a reader typed into the create form, and what submitting it does.
#[derive(Clone, Copy)]
pub struct GroupCreateForm {
    pub name: Signal<String>,
    pub description: Signal<String>,
    pub visibility: Signal<GroupVisibility>,
    pub channel: Signal<String>,
    pub busy: Signal<bool>,
    pub on_name: Callback<String>,
    pub on_description: Callback<String>,
    pub on_visibility: Callback<GroupVisibility>,
    pub on_channel: Callback<String>,
    pub on_create: Callback<()>,
}

impl std::fmt::Debug for GroupCreateForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupCreateForm").finish_non_exhaustive()
    }
}

/// The groups screen: create a group, then open one of them.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "one screen owns its create form, group list and empty state in one column"
)]
pub fn GroupsPage(
    /// The groups this account can see.
    groups: Signal<Vec<GroupDto>>,
    /// Whether the list is still being read.
    loading: Signal<bool>,
    /// The last read's or write's refusal.
    error: Signal<Option<String>>,
    /// The create form's state and submit verb.
    form: GroupCreateForm,
) -> impl IntoView {
    let GroupCreateForm {
        name,
        description,
        visibility,
        channel,
        busy,
        on_name,
        on_description,
        on_visibility,
        on_channel,
        on_create,
    } = form;

    view! {
        <Screen>
            <PageHeader
                title="Groups"
                description="Public and private spaces with their own members, posts and channels"
            />

            <form
                class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3"
                on:submit=move |event| {
                    stop_submit(&event);
                    on_create.run(());
                }
            >
                <h2 class="text-sm font-semibold">"Create a group"</h2>
                <input
                    class="input input-bordered input-sm w-full"
                    aria-label="Group name"
                    placeholder="Group name"
                    prop:value=move || name.get()
                    on:input=move |event| on_name.run(event_target_value(&event))
                />
                <textarea
                    class="textarea textarea-bordered textarea-sm w-full"
                    aria-label="Group description"
                    placeholder="What is this group for?"
                    prop:value=move || description.get()
                    on:input=move |event| on_description.run(event_target_value(&event))
                ></textarea>
                <div class="flex flex-wrap items-end gap-2">
                    <select
                        class="select select-bordered select-sm"
                        aria-label="Group visibility"
                        on:change=move |event| {
                            let value = event_target_value(&event);
                            on_visibility.run(if value == "private" {
                                GroupVisibility::Private
                            } else {
                                GroupVisibility::Public
                            });
                        }
                    >
                        <option value="public" selected=move || visibility.get() == GroupVisibility::Public>
                            "Public"
                        </option>
                        <option value="private" selected=move || visibility.get() == GroupVisibility::Private>
                            "Private"
                        </option>
                    </select>
                    <input
                        class="input input-bordered input-sm min-w-0 flex-1"
                        aria-label="First channel name"
                        placeholder="First channel (optional)"
                        prop:value=move || channel.get()
                        on:input=move |event| on_channel.run(event_target_value(&event))
                    />
                    <button
                        class="btn btn-primary btn-sm"
                        type="submit"
                        disabled=move || busy.get() || name.get().trim().is_empty()
                    >
                        "Create group"
                    </button>
                </div>
            </form>

            <Show when=move || error.get().is_some()>
                <p class="text-error text-xs" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>

            <Show when=move || loading.get() && groups.get().is_empty()>
                <ul class="flex flex-col gap-2" aria-hidden="true" data-skeleton-list="group">
                    {(0..3)
                        .map(|_| {
                            view! {
                                <li
                                    class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3"
                                    aria-hidden="true"
                                    data-skeleton="group"
                                >
                                    <div class="flex items-center gap-2">
                                        <div class="h-4 w-36 animate-pulse rounded bg-base-300/70"></div>
                                        <div class="h-4 w-14 animate-pulse rounded bg-base-300/50"></div>
                                        <div class="ml-auto h-3 w-16 animate-pulse rounded bg-base-300/40"></div>
                                    </div>
                                    <div class="h-3 w-24 animate-pulse rounded bg-base-300/50"></div>
                                    <div class="h-3.5 w-3/4 animate-pulse rounded bg-base-300/60"></div>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </Show>

            <ul class="flex flex-col gap-2">
                <For each=move || groups.get() key=|group| group.id.clone() let:group>
                    {
                        let href = format!("/groups/{}", group.id);
                        let member_count = format!("{} members", group.member_count);
                        let slug = format!("@{}", group.slug);
                        view! {
                            <li
                                class="flex flex-col gap-1 rounded-box border border-base-300 bg-base-100 p-3"
                                data-group-id=group.id.clone()
                            >
                                <div class="flex flex-wrap items-center gap-2">
                                    <a class="link link-hover font-semibold" href=href>
                                        {group.name.clone()}
                                    </a>
                                    <span class="badge badge-outline">{visibility_label(group.visibility)}</span>
                                    {group.viewer_role.map(|role| {
                                        view! { <span class="badge badge-ghost">{role_label(role)}</span> }
                                    })}
                                    <span class="ml-auto text-xs opacity-60">{member_count}</span>
                                </div>
                                <p class="text-xs opacity-60">{slug}</p>
                                <p class="text-sm">{group.description.clone()}</p>
                            </li>
                        }
                    }
                </For>
            </ul>

            <Show when=move || !loading.get() && groups.get().is_empty() && error.get().is_none()>
                <p class="text-sm opacity-60">"No groups yet. Create one to start a space."</p>
            </Show>
        </Screen>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use leptos::prelude::{Callback, Owner, RenderHtml as _, Signal};
    use nodus_client_core::model::{GroupDto, GroupRole, GroupVisibility};

    use super::{GroupCreateForm, GroupsPage, GroupsPageProps};

    fn form() -> GroupCreateForm {
        GroupCreateForm {
            name: Signal::derive(String::new),
            description: Signal::derive(String::new),
            visibility: Signal::derive(|| GroupVisibility::Public),
            channel: Signal::derive(String::new),
            busy: Signal::derive(|| false),
            on_name: Callback::new(|_| {}),
            on_description: Callback::new(|_| {}),
            on_visibility: Callback::new(|_| {}),
            on_channel: Callback::new(|_| {}),
            on_create: Callback::new(|()| {}),
        }
    }

    #[test]
    fn the_screen_renders_the_create_form_and_a_group_row() {
        let groups = vec![GroupDto {
            id: "g1".to_owned(),
            name: "Rust".to_owned(),
            slug: "rust".to_owned(),
            description: "Systems people".to_owned(),
            visibility: GroupVisibility::Private,
            owner_id: "a1".to_owned(),
            member_count: 12,
            viewer_role: Some(GroupRole::Owner),
        }];
        let html = Owner::new().with(|| {
            GroupsPage(GroupsPageProps {
                groups: Signal::stored(groups),
                loading: Signal::stored(false),
                error: Signal::stored(None),
                form: form(),
            })
            .to_html()
        });

        assert!(html.contains(">Groups<"), "{html}");
        assert!(html.contains("Create a group"), "{html}");
        assert!(html.contains("href=\"/groups/g1\""), "{html}");
        assert!(html.contains("Rust"), "{html}");
        assert!(html.contains("12 members"), "{html}");
        assert!(html.contains("Private"), "{html}");
        assert!(html.contains("Owner"), "{html}");
    }

    #[test]
    fn an_empty_screen_says_there_are_no_groups_yet() {
        let html = Owner::new().with(|| {
            GroupsPage(GroupsPageProps {
                groups: Signal::derive(Vec::new),
                loading: Signal::derive(|| false),
                error: Signal::derive(|| None),
                form: form(),
            })
            .to_html()
        });
        assert!(html.contains("No groups yet"), "{html}");
    }

    #[test]
    fn a_loading_screen_renders_skeleton_rows() {
        let html = Owner::new().with(|| {
            GroupsPage(GroupsPageProps {
                groups: Signal::derive(Vec::new),
                loading: Signal::derive(|| true),
                error: Signal::derive(|| None),
                form: form(),
            })
            .to_html()
        });
        assert!(html.contains("data-skeleton-list=\"group\""), "{html}");
        assert!(html.contains("aria-hidden=\"true\""), "{html}");
        assert!(!html.contains("No groups yet"), "{html}");
    }
}
