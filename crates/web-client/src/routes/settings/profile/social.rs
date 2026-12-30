//! Nodus-native profile customization: cat ears, online status visibility,
//! followers/following visibility, avatar decorations editor, and personal custom emojis.

use leptos::prelude::*;
use leptos::task::spawn_local;
use nodus_client_core::model::AvatarDecoration;
use nodus_ui::picture::{AvatarDecorations, CatEars, Picture};

use crate::state::alive::Alive;
use crate::state::bridge::{revision, social, with_sdk};

/// Renders the Nodus Profile & Presence + Avatar Decorations + Personal Custom Emojis panels.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "self-contained settings card for Nodus presence, privacy, decorations, and personal emojis"
)]
pub(crate) fn SocialProfileCard() -> impl IntoView {
    let alive = Alive::new();
    let rev = revision();

    let is_nodus = Memo::new(move |_| {
        rev.get();
        matches!(
            crate::state::bridge::provider::protocol().get(),
            nodus_client_sdk::Protocol::Nodus
        )
    });
    let avatar_url = Memo::new(move |_| {
        rev.get();
        with_sdk(|sdk| {
            sdk.state()
                .session
                .get()
                .and_then(|s| sdk.read_account(&s.account_id))
                .map(|a| a.avatar)
                .unwrap_or_default()
        })
    });

    let prefs = RwSignal::new(social::SocialPreferences::default());
    let loaded_social = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let social_msg = RwSignal::new(None::<String>);
    let new_deco_url = RwSignal::new(String::new());

    let emojis = RwSignal::new(social::UserEmojiList::default());
    let loaded_emojis = RwSignal::new(false);
    let emoji_shortcode = RwSignal::new(String::new());
    let emoji_url = RwSignal::new(String::new());
    let emoji_msg = RwSignal::new(None::<String>);
    let emoji_busy = RwSignal::new(false);

    Effect::new(move |_| {
        if !is_nodus.get() {
            return;
        }
        if !loaded_social.get_untracked() {
            loaded_social.set(true);
            spawn_local(async move {
                let res = social::fetch_social().await;
                alive.if_alive(|| match res {
                    Ok(found) => prefs.set(found),
                    Err(err) => social_msg.set(Some(err)),
                });
            });
        }
        if !loaded_emojis.get_untracked() {
            loaded_emojis.set(true);
            spawn_local(async move {
                let res = social::fetch_user_emojis().await;
                alive.if_alive(|| match res {
                    Ok(found) => emojis.set(found),
                    Err(err) => emoji_msg.set(Some(err)),
                });
            });
        }
    });

    let save = move |_| {
        if saving.get_untracked() {
            return;
        }
        let snapshot = prefs.get_untracked();
        saving.set(true);
        social_msg.set(None);
        spawn_local(async move {
            let res = social::save_social(&snapshot).await;
            alive.if_alive(|| {
                saving.set(false);
                match res {
                    Ok(saved) => {
                        prefs.set(saved);
                        social_msg.set(Some(String::from("Saved.")));
                    }
                    Err(err) => social_msg.set(Some(err)),
                }
            });
        });
    };

    let add_deco = move |_| {
        let url = new_deco_url.get_untracked().trim().to_owned();
        if url.is_empty() {
            return;
        }
        prefs.update(|p| {
            if p.avatar_decorations.len() < 16 {
                p.avatar_decorations.push(AvatarDecoration {
                    id: format!("custom-{}", p.avatar_decorations.len()),
                    url,
                    angle: 0.0,
                    flip_h: false,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    show_below: false,
                });
            }
        });
        new_deco_url.set(String::new());
    };

    let submit_emoji = move |_| {
        if emoji_busy.get_untracked() {
            return;
        }
        let code = emoji_shortcode.get_untracked();
        let url = emoji_url.get_untracked();
        if code.trim().is_empty() || url.trim().is_empty() {
            return;
        }
        emoji_busy.set(true);
        emoji_msg.set(None);
        spawn_local(async move {
            let res = social::add_user_emoji(&code, &url).await;
            alive.if_alive(|| {
                emoji_busy.set(false);
                match res {
                    Ok(added) => {
                        emojis.update(|list| {
                            list.emojis.push(added);
                            list.used = list.emojis.len();
                        });
                        emoji_shortcode.set(String::new());
                        emoji_url.set(String::new());
                        emoji_msg.set(Some(String::from("Emoji added.")));
                    }
                    Err(err) => emoji_msg.set(Some(err)),
                }
            });
        });
    };

    let visibility_options = |value: String, on_change: Callback<String>| {
        view! {
            <select
                class="select select-bordered select-sm w-full"
                prop:value=value
                on:change=move |ev| on_change.run(event_target_value(&ev))
            >
                <option value="public">"Public"</option>
                <option value="followers">"Followers only"</option>
                <option value="private">"Hidden"</option>
            </select>
        }
    };

    view! {
        <Show when=move || is_nodus.get()>
            <nodus_ui::components::panel::Panel title="Presence, privacy & decorations">
                <div class="flex flex-col gap-3">
                    <label class="label cursor-pointer justify-start gap-3">
                        <input
                            type="checkbox"
                            class="checkbox checkbox-sm"
                            prop:checked=move || prefs.with(|p| p.is_cat)
                            on:change=move |ev| {
                                let checked = event_target_checked(&ev);
                                prefs.update(|p| p.is_cat = checked);
                            }
                        />
                        <span class="label-text">"Display animated cat ears on my avatar"</span>
                    </label>

                    <div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
                        <label class="form-control w-full">
                            <span class="label-text text-xs">"Online status"</span>
                            {move || {
                                visibility_options(
                                    prefs.with(|p| p.online_status_visibility.clone()),
                                    Callback::new(move |val| {
                                        prefs.update(|p| p.online_status_visibility = val);
                                    }),
                                )
                            }}
                        </label>
                        <label class="form-control w-full">
                            <span class="label-text text-xs">"Followers list"</span>
                            {move || {
                                visibility_options(
                                    prefs.with(|p| p.followers_visibility.clone()),
                                    Callback::new(move |val| {
                                        prefs.update(|p| p.followers_visibility = val);
                                    }),
                                )
                            }}
                        </label>
                        <label class="form-control w-full">
                            <span class="label-text text-xs">"Following list"</span>
                            {move || {
                                visibility_options(
                                    prefs.with(|p| p.following_visibility.clone()),
                                    Callback::new(move |val| {
                                        prefs.update(|p| p.following_visibility = val);
                                    }),
                                )
                            }}
                        </label>
                    </div>

                    <div class="divider my-1 text-xs opacity-60">"Avatar decorations"</div>

                    <div class="flex items-center gap-4">
                        <div class="avatar relative overflow-visible">
                            {move || {
                                let is_cat = prefs.with(|p| p.is_cat);
                                let decos = prefs.with(|p| p.avatar_decorations.clone());
                                let decos_above = decos.clone();
                                let src = nodus_ui::picture::avatar(&avatar_url.get());
                                view! {
                                    <CatEars is_cat=is_cat/>
                                    <AvatarDecorations decorations=decos below=true/>
                                    <div class="relative z-0 h-16 w-16 shrink-0 overflow-hidden rounded-full bg-base-300">
                                        {(!src.is_empty()).then(|| view! {
                                            <Picture
                                                src=src
                                                still=None
                                                width=64
                                                height=64
                                                class="h-16 w-16 rounded-full object-cover"
                                            />
                                        })}
                                    </div>
                                    <AvatarDecorations decorations=decos_above below=false/>
                                }
                            }}
                        </div>
                        <div class="flex flex-1 gap-2">
                            <input
                                type="url"
                                class="input input-bordered input-sm flex-1"
                                aria-label="Avatar decoration image URL"
                                placeholder="https://… decoration PNG/WebP URL"
                                prop:value=move || new_deco_url.get()
                                on:input=move |ev| new_deco_url.set(event_target_value(&ev))
                            />
                            <button
                                type="button"
                                class="btn btn-outline btn-sm"
                                on:click=add_deco
                            >
                                "Add"
                            </button>
                        </div>
                    </div>

                    <ul class="flex flex-col gap-2">
                        {move || {
                            let len = prefs.with(|p| p.avatar_decorations.len());
                            (0..len).map(|idx| {
                                let deco = prefs.with(|p| p.avatar_decorations[idx].clone());
                                view! {
                                    <li class="flex flex-wrap items-center gap-2 rounded-box border border-base-300 p-2 text-xs">
                                        <span class="max-w-40 truncate opacity-70">{deco.url}</span>
                                        <label class="flex items-center gap-1">
                                            "X"
                                            <input
                                                type="number"
                                                step="0.05"
                                                min="-1"
                                                max="1"
                                                class="input input-bordered input-xs w-16"
                                                prop:value=format!("{:.2}", deco.offset_x)
                                                on:change=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                                                        prefs.update(|p| {
                                                            if let Some(d) = p.avatar_decorations.get_mut(idx) {
                                                                d.offset_x = v.clamp(-1.0, 1.0);
                                                            }
                                                        });
                                                    }
                                                }
                                            />
                                        </label>
                                        <label class="flex items-center gap-1">
                                            "Y"
                                            <input
                                                type="number"
                                                step="0.05"
                                                min="-1"
                                                max="1"
                                                class="input input-bordered input-xs w-16"
                                                prop:value=format!("{:.2}", deco.offset_y)
                                                on:change=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                                                        prefs.update(|p| {
                                                            if let Some(d) = p.avatar_decorations.get_mut(idx) {
                                                                d.offset_y = v.clamp(-1.0, 1.0);
                                                            }
                                                        });
                                                    }
                                                }
                                            />
                                        </label>
                                        <label class="flex items-center gap-1">
                                            "Angle"
                                            <input
                                                type="number"
                                                step="0.05"
                                                class="input input-bordered input-xs w-16"
                                                prop:value=format!("{:.2}", deco.angle)
                                                on:change=move |ev| {
                                                    if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                                                        prefs.update(|p| {
                                                            if let Some(d) = p.avatar_decorations.get_mut(idx) {
                                                                d.angle = v;
                                                            }
                                                        });
                                                    }
                                                }
                                            />
                                        </label>
                                        <label class="flex items-center gap-1">
                                            <input
                                                type="checkbox"
                                                class="checkbox checkbox-xs"
                                                prop:checked=deco.flip_h
                                                on:change=move |ev| {
                                                    let checked = event_target_checked(&ev);
                                                    prefs.update(|p| {
                                                        if let Some(d) = p.avatar_decorations.get_mut(idx) {
                                                            d.flip_h = checked;
                                                        }
                                                    });
                                                }
                                            />
                                            "Flip"
                                        </label>
                                        <label class="flex items-center gap-1">
                                            <input
                                                type="checkbox"
                                                class="checkbox checkbox-xs"
                                                prop:checked=deco.show_below
                                                on:change=move |ev| {
                                                    let checked = event_target_checked(&ev);
                                                    prefs.update(|p| {
                                                        if let Some(d) = p.avatar_decorations.get_mut(idx) {
                                                            d.show_below = checked;
                                                        }
                                                    });
                                                }
                                            />
                                            "Below"
                                        </label>
                                        <button
                                            type="button"
                                            class="btn btn-ghost btn-xs ml-auto"
                                            on:click=move |_| {
                                                prefs.update(|p| {
                                                    if idx < p.avatar_decorations.len() {
                                                        p.avatar_decorations.remove(idx);
                                                    }
                                                });
                                            }
                                        >
                                            "Remove"
                                        </button>
                                    </li>
                                }
                            }).collect_view()
                        }}
                    </ul>

                    <div class="flex items-center gap-3">
                        <button
                            type="button"
                            class="btn btn-primary btn-sm"
                            disabled=move || saving.get()
                            on:click=save
                        >
                            {move || if saving.get() { "Saving…" } else { "Save settings" }}
                        </button>
                        {move || social_msg.get().map(|m| view! { <span class="text-xs opacity-75">{m}</span> })}
                    </div>
                </div>
            </nodus_ui::components::panel::Panel>

            <nodus_ui::components::panel::Panel title="Personal custom emojis">
                <div class="flex flex-col gap-3">
                    <p class="text-xs opacity-70">
                        {move || emojis.with(|e| format!("{} / {} personal emojis used", e.used, e.limit))}
                    </p>
                    <div class="flex flex-wrap gap-2">
                        <input
                            type="text"
                            class="input input-bordered input-sm w-40"
                            aria-label="Personal emoji shortcode"
                            placeholder="shortcode"
                            prop:value=move || emoji_shortcode.get()
                            on:input=move |ev| emoji_shortcode.set(event_target_value(&ev))
                        />
                        <input
                            type="url"
                            class="input input-bordered input-sm flex-1"
                            aria-label="Personal emoji image URL"
                            placeholder="https://… emoji image URL"
                            prop:value=move || emoji_url.get()
                            on:input=move |ev| emoji_url.set(event_target_value(&ev))
                        />
                        <button
                            type="button"
                            class="btn btn-outline btn-sm"
                            disabled=move || {
                                emoji_busy.get()
                                    || emojis.with(|e| e.limit > 0 && e.used as i64 >= e.limit)
                            }
                            on:click=submit_emoji
                        >
                            "Add emoji"
                        </button>
                    </div>
                    {move || emoji_msg.get().map(|m| view! { <span class="text-xs opacity-75">{m}</span> })}
                    <ul class="flex flex-wrap gap-2">
                        {move || {
                            emojis.with(|e| e.emojis.clone()).into_iter().map(|item| {
                                let code = item.shortcode.clone();
                                let del_code = code.clone();
                                let src = nodus_ui::picture::remote_image(&item.url);
                                view! {
                                    <li class="flex items-center gap-1.5 rounded-box border border-base-300 px-2 py-1 text-xs">
                                        <img
                                            src=src
                                            alt=code.clone()
                                            class="h-5 w-5 object-contain"
                                            referrerpolicy="no-referrer"
                                        />
                                        <span>{format!(":{code}:")}</span>
                                        <button
                                            type="button"
                                            class="btn btn-ghost btn-xs px-1"
                                            aria-label=format!("Delete :{code}:")
                                            on:click=move |_| {
                                                let target = del_code.clone();
                                                spawn_local(async move {
                                                    if social::delete_user_emoji(&target).await.is_ok() {
                                                        alive.if_alive(|| {
                                                            emojis.update(|list| {
                                                                list.emojis.retain(|e| e.shortcode != target);
                                                                list.used = list.emojis.len();
                                                            });
                                                        });
                                                    }
                                                });
                                            }
                                        >
                                            "×"
                                        </button>
                                    </li>
                                }
                            }).collect_view()
                        }}
                    </ul>
                </div>
            </nodus_ui::components::panel::Panel>
        </Show>
    }
}
