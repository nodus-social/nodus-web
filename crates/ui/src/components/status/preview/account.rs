//! The compact account card embedded in a `kind = account` preview.
//!
//! The card links through the host-aware account path rather than the remote profile URL,
//! so a reader on a public page stays on this origin and the handle still names the
//! instance that owns the account. Roles are carried on the wire but deliberately not drawn
//! yet, so a fixture with roles renders the same compact card.

use leptos::prelude::*;
use nodus_client_core::model::PreviewCard as CardData;

/// A compact account row: avatar, display name, handle and an optional description.
pub(super) fn account_card(card: &CardData) -> AnyView {
    let Some(account) = card.account.as_ref() else {
        return ().into_any();
    };
    let href = crate::links::account_path(&account.acct);
    let name = crate::display_name(&account.display_name, &account.acct);
    let emojis = account.emojis.clone();
    let handle = if account.acct.contains('@') {
        account.acct.clone()
    } else {
        format!("@{}", account.acct.trim())
    };
    let avatar_src = super::safe_remote_image(&account.avatar);
    let still = avatar_src
        .as_ref()
        .and_then(|_| crate::picture::avatar_still(&account.avatar));
    let shape = crate::picture::avatar_box(account.avatar_shape());
    let avatar = avatar_src.map_or_else(
        || view! { <span class="size-10 shrink-0 rounded-full bg-base-300"></span> }.into_any(),
        |src| {
            view! {
                <crate::picture::Picture
                    src=src
                    still=still
                    width=40
                    height=40
                    shape=shape
                    class="size-10 shrink-0 rounded-full bg-base-300 object-cover"
                    alt=String::new()
                />
            }
            .into_any()
        },
    );
    let description = super::clean(&card.description).map(|description| {
        view! { <p class="line-clamp-2 text-xs break-words opacity-70">{description}</p> }
    });

    view! {
        <aside
            class="mt-2 min-w-0 overflow-hidden rounded-box border border-base-300 bg-base-200/50 p-3 transition-colors hover:border-primary/40"
            data-preview-card=""
            data-card-kind="account"
        >
            <a class="flex min-w-0 items-center gap-2 hover:underline" href=href data-card-account="">
                {avatar}
                <span class="flex min-w-0 flex-1 flex-col">
                    <span class="block truncate text-sm font-semibold">
                        <crate::EmojiText text=name emojis=emojis/>
                    </span>
                    <span class="block truncate text-xs opacity-60">{handle}</span>
                    {description}
                </span>
            </a>
        </aside>
    }
    .into_any()
}
