//! Two preferences about how posts are shown: the clock and sensitive media.
//!
//! Both are stored by the caller, so the controls here report a choice and never read or
//! write a browser.

use leptos::prelude::*;
use nodus_ui::session_style::{BannerRegion, BannerRegionKind, SessionStyle};

use crate::components::panel::Panel;

/// How a clock time is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockStyle {
    TwentyFour,
    Twelve,
}

/// How this reader writes a clock time.
#[component]
pub fn ClockCard(
    #[prop(into)] selected: Signal<ClockStyle>,
    #[prop(into)] sample: Signal<String>,
    #[prop(optional_no_strip)] on_select: Option<Callback<ClockStyle>>,
) -> impl IntoView {
    let pick = move |style: ClockStyle| {
        if let Some(on_select) = on_select {
            on_select.run(style);
        }
    };

    view! {
        <Panel
            title="Clock"
            description="Times in the composer and the schedule panel follow this. Nothing is sent to the instance either way."
        >
            // A linked toggle group, not two suggested buttons: exactly one half is
            // pressed at a time, and `aria-pressed` plus `btn-active` say which.
            <div class="join" role="group" aria-label="Clock style">
                <button
                    type="button"
                    class="btn btn-sm join-item"
                    class:btn-active=move || selected.get() == ClockStyle::TwentyFour
                    aria-pressed=move || {
                        if selected.get() == ClockStyle::TwentyFour { "true" } else { "false" }
                    }
                    disabled=on_select.is_none()
                    on:click=move |_| pick(ClockStyle::TwentyFour)
                >
                    "24-hour"
                </button>
                <button
                    type="button"
                    class="btn btn-sm join-item"
                    class:btn-active=move || selected.get() == ClockStyle::Twelve
                    aria-pressed=move || {
                        if selected.get() == ClockStyle::Twelve { "true" } else { "false" }
                    }
                    disabled=on_select.is_none()
                    on:click=move |_| pick(ClockStyle::Twelve)
                >
                    "AM / PM"
                </button>
                <span class="ml-auto self-center text-xs opacity-60 tabular-nums">
                    {move || sample.get()}
                </span>
            </div>
        </Panel>
    }
}

/// One switch, applied to every sensitive post from now on.
#[component]
pub fn SensitiveCard(
    #[prop(into)] automatic: Signal<bool>,
    #[prop(optional_no_strip)] on_toggle: Option<Callback<bool>>,
) -> impl IntoView {
    view! {
        <Panel title="Sensitive media">
            <label class="flex cursor-pointer items-center justify-between gap-4">
                <span class="text-sm">
                    "Show sensitive media without asking"
                    <span class="block text-xs opacity-60">
                        "Otherwise every post marked sensitive waits for a click. This preference stays in this browser."
                    </span>
                </span>
                <input
                    type="checkbox"
                    class="toggle toggle-sm"
                    prop:checked=move || automatic.get()
                    disabled=on_toggle.is_none()
                    on:change=move |event| {
                        if let Some(on_toggle) = on_toggle {
                            on_toggle.run(event_target_checked(&event));
                        }
                    }
                />
            </label>
        </Panel>
    }
}

/// What one published region holds, in words Settings can show without loading a picture.
fn published_summary(region: &BannerRegion) -> String {
    if region.hidden || region.slots.is_empty() {
        return "Nothing published".to_owned();
    }
    let count = region.slots.len();
    let spoilers = region.slots.iter().filter(|slot| slot.sensitive).count();
    let pictures = if count == 1 {
        String::from("1 picture")
    } else {
        format!("{count} pictures")
    };
    match spoilers {
        0 => pictures,
        1 => format!("{pictures}, 1 spoilered"),
        n => format!("{pictures}, {n} spoilered"),
    }
}

/// The banners this profile publishes for its readers, and the way into their editor.
///
/// These are not the account's header image. The header is one picture on the account,
/// drawn by every client of the instance and edited under Pictures above; the banners here
/// belong to the profile, drawn by Nodus only, and there are three of them. Keeping the two
/// apart is the point of this card: a header can never stand in for a published banner, and
/// neither surface pretends to edit the other.
#[component]
pub fn ProfileBannersCard(
    #[prop(into)] style: Signal<SessionStyle>,
    #[prop(optional_no_strip)] on_edit: Option<Callback<BannerRegionKind>>,
) -> impl IntoView {
    let edit = move |kind: BannerRegionKind| {
        if let Some(on_edit) = on_edit {
            on_edit.run(kind);
        }
    };

    view! {
        <Panel
            title="Profile banners"
            description="Published by this profile for anyone who opens it: a top banner above the profile, and side banners in the page gutters where there is room for one. The account header image above is a different picture, drawn by every client of this instance."
        >
            <div class="flex flex-col gap-2" data-profile-banners-settings="">
                {[BannerRegionKind::Top, BannerRegionKind::Left, BannerRegionKind::Right]
                    .into_iter()
                    .map(|kind| {
                        let label = match kind {
                            BannerRegionKind::Top => "Top banner",
                            BannerRegionKind::Left => "Left side banner",
                            BannerRegionKind::Right => "Right side banner",
                        };
                        view! {
                            <div
                                class="flex flex-wrap items-center justify-between gap-2 rounded-box bg-base-200 p-3"
                                data-profile-banner-setting=kind.metadata_key()
                            >
                                <div class="flex min-w-0 flex-col">
                                    <span class="text-sm font-medium">{label}</span>
                                    <span class="text-xs opacity-70">
                                        {move || {
                                            let current = style.get();
                                            published_summary(current.region(kind))
                                        }}
                                    </span>
                                </div>
                                <button
                                    type="button"
                                    class="btn btn-sm"
                                    data-edit-profile-banner=kind.metadata_key()
                                    on:click=move |_| edit(kind)
                                >
                                    {format!("Edit {}", kind.target_label())}
                                </button>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
            <p class="text-xs opacity-70">
                "Marking a picture sensitive keeps it covered until a reader asks to see it."
            </p>
        </Panel>
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _, Signal};
    use nodus_ui::session_style::{ImageSlot, SessionStyle};

    use super::{ProfileBannersCard, ProfileBannersCardProps};

    fn slot(sensitive: bool) -> ImageSlot {
        let mut slot = ImageSlot::new("https://social.test/media/1/banner", None, Some("1"))
            .expect("a safe picture");
        slot.sensitive = sensitive;
        slot
    }

    fn render(style: SessionStyle) -> String {
        Owner::new().with(|| {
            ProfileBannersCard(ProfileBannersCardProps {
                style: Signal::derive(move || style.clone()),
                on_edit: None,
            })
            .to_html()
        })
    }

    #[test]
    fn the_card_lists_the_three_published_regions() {
        let html = render(SessionStyle::default());
        for label in [
            "Top banner",
            "Left side banner",
            "Right side banner",
            "Edit top banner",
            "Edit left side banner",
            "Edit right side banner",
        ] {
            assert!(html.contains(label), "{label} missing: {html}");
        }
        assert_eq!(
            html.matches("data-profile-banner-setting=").count(),
            3,
            "{html}"
        );
        assert!(html.contains("data-profile-banners-settings"), "{html}");
    }

    #[test]
    fn an_empty_region_says_so_and_a_sensitive_one_is_named() {
        let mut style = SessionStyle::default();
        style.left.slots.push(slot(true));
        style.right.slots.push(slot(false));
        style.right.slots.push(slot(true));
        let html = render(style);
        assert!(html.contains("Nothing published"), "{html}");
        assert!(html.contains("1 picture, 1 spoilered"), "{html}");
        assert!(html.contains("2 pictures, 1 spoilered"), "{html}");
    }

    #[test]
    fn the_card_says_the_banners_are_not_the_account_header() {
        let html = render(SessionStyle::default());
        assert!(html.contains("account header image"), "{html}");
    }
}
