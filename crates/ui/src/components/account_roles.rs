//! Role and tag chips an account carries.
//!
//! The backend publishes both remote Misskey roles and local profile tags in one
//! `roles` array. Names and descriptions are plain text, never markup, so every chip
//! escapes them; a colour is drawn only when it is a CSS hex colour, and an icon only
//! when it is a safe URL through this origin's image proxy. Every chip keeps its
//! description in its `title` and accessible name, and a compact row that has to cap
//! its chips says how many are hidden instead of silently dropping them.

use leptos::prelude::*;
use nodus_client_core::model::AccountRole;

/// Whether `color` is a CSS hex colour in one of the four accepted lengths.
///
/// The backend already sanitises this field, but a chip is painted from data an
/// instance sent us, so the renderer validates it again before putting it in an
/// inline style: anything that is not `#` plus 3, 4, 6 or 8 hex digits is refused.
#[must_use]
pub fn validated_hex_color(color: &str) -> Option<String> {
    let raw = color.trim();
    let digits = raw.strip_prefix('#')?;
    (matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| raw.to_owned())
}

/// The inline style for a role colour, when the colour is a safe hex value.
///
/// Only the validated value reaches the style attribute; no other CSS is accepted. The
/// colour paints the border and a low-opacity background tint, while the chip's text keeps
/// the theme's `text-base-content` colour so a light or dark role colour cannot hide the
/// label.
#[must_use]
pub fn role_color_style(color: &str) -> Option<String> {
    let hex = validated_hex_color(color)?;
    Some(format!(
        "--role-color: {hex}; border-color: {hex}; background-color: color-mix(in srgb, {hex} 15%, transparent)"
    ))
}

/// The same-origin source for a role icon, when it is safe to load.
fn role_icon_src(icon_url: &str) -> Option<String> {
    let trimmed = icon_url.trim();
    (crate::html::safe_url(trimmed)).then(|| crate::picture::remote_image(trimmed))
}

/// Whether a badge is one of the age-gate names compact rows must never hide.
fn is_age_gate_badge(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "18+" | "crossed-18"
    )
}

/// The roles a compact row shows and the roles its overflow chip names.
///
/// When a profile carries more badges than a compact row has room for, the age-gate
/// badges (Misskey's `18+` and `crossed-18`) move to the front so a row that shows
/// only a few chips still says who is behind the gate. Everything else keeps its
/// order, and the hidden entries stay reachable through the overflow chip's title.
fn visible_roles(
    roles: Vec<AccountRole>,
    badges_only: bool,
    limit: usize,
) -> (Vec<AccountRole>, Vec<AccountRole>) {
    let filtered: Vec<AccountRole> = roles
        .into_iter()
        .filter(|role| {
            let name = role.name.trim();
            !name.is_empty() && (!badges_only || role.badge)
        })
        .collect();
    if filtered.len() <= limit {
        return (filtered, Vec::new());
    }
    // Keep the age-gate badges ahead of the rest, in their published order.
    let mut prioritized = Vec::with_capacity(filtered.len());
    for role in &filtered {
        if is_age_gate_badge(&role.name) {
            prioritized.push(role.clone());
        }
    }
    for role in filtered {
        if !is_age_gate_badge(&role.name) {
            prioritized.push(role);
        }
    }
    let hidden = prioritized.split_off(limit);
    (prioritized, hidden)
}

/// A row of role/tag chips, optionally restricted to badges and capped for compact
/// contexts.
///
/// The profile header passes no cap so every badge is drawn; status headers, account
/// rows and notification lines cap the row and let the `+N` chip carry the rest. A
/// chip's description is its tooltip and the accessible context for the visible name.
#[component]
pub fn RoleChips(
    /// The account's roles, in the order the instance published them.
    roles: Vec<AccountRole>,
    /// Draw only roles the account marks as badges; false includes descriptive roles.
    #[prop(default = false)]
    badges_only: bool,
    /// The most chips to draw before folding the rest into `+N`.
    #[prop(default = usize::MAX)]
    limit: usize,
    /// The dataset classes each chip carries.
    #[prop(default = "badge badge-outline badge-sm gap-1")]
    chip_class: &'static str,
) -> impl IntoView {
    let (shown, hidden) = visible_roles(roles, badges_only, limit);
    if shown.is_empty() {
        return ().into_any();
    }
    let overflow = hidden.len();
    let hidden_names = hidden
        .iter()
        .map(|role| role.name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let overflow_label = format!("{overflow} more: {hidden_names}");
    let chips = shown
        .iter()
        .map(|role| role_chip(role, chip_class))
        .collect_view();
    let overflow_class = format!("{chip_class} max-w-full min-w-0");
    let overflow_view = (overflow > 0).then(|| {
        view! {
            <span
                class=overflow_class
                title=overflow_label.clone()
                aria-label=overflow_label
                data-role-overflow=""
            >
                {format!("+{overflow}")}
            </span>
        }
    });
    view! {
        <span class="inline-flex max-w-full min-w-0 flex-wrap items-center gap-1" data-role-chips="">
            {chips}
            {overflow_view}
        </span>
    }
    .into_any()
}

/// One chip: optional safe icon, escaped name, description in the tooltip/name.
fn role_chip(role: &AccountRole, chip_class: &'static str) -> AnyView {
    let name = role.name.trim().to_owned();
    if name.is_empty() {
        return ().into_any();
    }
    let description = role.description.trim().to_owned();
    let label = if description.is_empty() {
        name.clone()
    } else {
        format!("{name}: {description}")
    };
    let tooltip = if description.is_empty() {
        name.clone()
    } else {
        description
    };
    let style = role.color.as_deref().and_then(role_color_style);
    let icon = role.icon_url.as_deref().and_then(role_icon_src);
    let icon_blurhash_style = role
        .icon_blurhash
        .as_deref()
        .map(crate::blurhash::placeholder_style)
        .filter(|style| !style.is_empty());
    let has_icon_blurhash = icon_blurhash_style.is_some();
    let icon_style = icon_blurhash_style.or_else(|| {
        role.color
            .as_deref()
            .and_then(validated_hex_color)
            .map(|hex| format!("background-color: color-mix(in srgb, {hex} 18%, transparent);"))
    });
    let text = view! { <span class="min-w-0 truncate">{name}</span> }.into_any();
    let class = format!("{chip_class} max-w-full min-w-0 text-base-content");
    let picture = icon.map(|src| {
        let on_load = move |event: leptos::ev::Event| {
            #[cfg(target_arch = "wasm32")]
            {
                use wasm_bindgen::JsCast as _;
                if !has_icon_blurhash {
                    return;
                }
                if let Some(element) = event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                {
                    let _ = element.remove_attribute("style");
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = (&event, has_icon_blurhash);
            }
        };
        view! {
            <img
                src=src
                alt=""
                width="14"
                height="14"
                style=icon_style
                class="size-3.5 shrink-0 rounded-sm object-cover"
                decoding="async"
                referrerpolicy="no-referrer"
                on:load=on_load
            />
        }
    });
    if let Some(style) = style {
        view! {
            <span
                class=class
                style=style
                title=tooltip
                aria-label=label
                data-role-chip=""
            >
                {picture}
                {text}
            </span>
        }
        .into_any()
    } else {
        view! {
            <span
                class=class
                title=tooltip
                aria-label=label
                data-role-chip=""
            >
                {picture}
                {text}
            </span>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_client_core::model::AccountRole;

    use super::{RoleChips, RoleChipsProps, validated_hex_color};

    fn role(name: &str, badge: bool) -> AccountRole {
        AccountRole {
            name: name.to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: String::new(),
            badge,
        }
    }

    fn render(roles: Vec<AccountRole>, badges_only: bool, limit: usize) -> String {
        Owner::new().with(|| {
            RoleChips(RoleChipsProps {
                roles,
                badges_only,
                limit,
                chip_class: "badge badge-outline badge-sm gap-1",
            })
            .to_html()
        })
    }

    #[test]
    fn empty_and_unnamed_roles_are_skipped() {
        let html = render(
            vec![role("", true), role("   ", true), role("Member", true)],
            true,
            usize::MAX,
        );
        assert!(html.contains("Member"), "{html}");
        assert_eq!(html.matches("data-role-chip=\"\"").count(), 1, "{html}");
    }

    #[test]
    fn names_and_descriptions_are_escaped_plain_text() {
        let role = AccountRole {
            name: "<b>18+</b>".to_owned(),
            color: None,
            icon_url: None,
            icon_blurhash: None,
            description: "<script>alert(1)</script>".to_owned(),
            badge: true,
        };
        let html = render(vec![role], true, usize::MAX);
        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("<b>18+</b>"), "{html}");
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(
            html.contains(
                "aria-label=\"&lt;b&gt;18+&lt;/b&gt;: &lt;script&gt;alert(1)&lt;/script&gt;\""
            ),
            "{html}"
        );
    }

    #[test]
    fn colours_must_be_hex_and_never_reach_style_otherwise() {
        assert_eq!(validated_hex_color("#ff0000").as_deref(), Some("#ff0000"));
        assert_eq!(validated_hex_color("#fff").as_deref(), Some("#fff"));
        assert_eq!(validated_hex_color("#f00c").as_deref(), Some("#f00c"));
        assert_eq!(
            validated_hex_color("#aabbccdd").as_deref(),
            Some("#aabbccdd")
        );
        for bad in [
            "red",
            "#12",
            "#12345",
            "#gggggg",
            "#fff; background:url(javascript:alert(1))",
        ] {
            assert_eq!(validated_hex_color(bad), None, "{bad}");
        }

        let mut bad = role("Bad colour", true);
        bad.color = Some("#fff; color: red".to_owned());
        let html = render(vec![bad], true, usize::MAX);
        assert!(!html.contains("style="), "{html}");
        assert!(!html.contains("color: red"), "{html}");

        let mut coloured = role("Coloured", true);
        coloured.color = Some("#ff0000".to_owned());
        let html = render(vec![coloured], true, usize::MAX);
        assert!(html.contains("--role-color: #ff0000"), "{html}");
        assert!(html.contains("border-color: #ff0000"), "{html}");
        assert!(
            html.contains("background-color: color-mix(in srgb, #ff0000"),
            "{html}"
        );
        assert!(!html.contains("; color: #ff0000"), "{html}");
        assert!(html.contains("text-base-content"), "{html}");
    }

    #[test]
    fn icons_require_a_safe_url() {
        let mut unsafe_icon = role("Icon", true);
        unsafe_icon.icon_url = Some("javascript:alert(1)".to_owned());
        let html = render(vec![unsafe_icon], true, usize::MAX);
        assert!(!html.contains("javascript:"), "{html}");
        assert!(!html.contains("<img"), "{html}");

        let mut safe_icon = role("Icon", true);
        safe_icon.icon_url = Some("https://cdn.test/role.png".to_owned());
        let html = render(vec![safe_icon], true, usize::MAX);
        assert!(html.contains("src=\"https://cdn.test/role.png\""), "{html}");
        assert!(html.contains("alt=\"\""), "{html}");
        assert!(!html.contains("loading=\"lazy\""), "{html}");
    }

    #[test]
    fn icons_render_blurhash_or_color_tint_placeholder_eagerly() {
        let mut with_blurhash = role("Blurhash", true);
        with_blurhash.icon_url = Some("https://cdn.test/role.png".to_owned());
        with_blurhash.icon_blurhash = Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj".to_owned());
        with_blurhash.color = Some("#336699".to_owned());
        let html = render(vec![with_blurhash], true, usize::MAX);
        assert!(!html.contains("loading=\"lazy\""), "{html}");
        assert!(html.contains("background-image: url("), "{html}");
        assert!(html.contains("background-size: 100% 100%"), "{html}");

        let mut with_tint = role("Tinted", true);
        with_tint.icon_url = Some("https://cdn.test/role.png".to_owned());
        with_tint.color = Some("#336699".to_owned());
        let html = render(vec![with_tint], true, usize::MAX);
        assert!(!html.contains("loading=\"lazy\""), "{html}");
        assert!(!html.contains("background-image: url("), "{html}");
        assert!(
            html.contains("background-color: color-mix(in srgb, #336699 18%, transparent);"),
            "{html}"
        );
    }

    #[test]
    fn badges_only_filters_descriptive_roles() {
        let html = render(
            vec![role("Member", false), role("18+", true)],
            true,
            usize::MAX,
        );
        assert!(html.contains("18+"), "{html}");
        assert!(!html.contains("Member"), "{html}");
    }

    #[test]
    fn long_names_truncate_inside_the_chip_and_keep_their_full_label() {
        let long = "Longbadge".repeat(6);
        let html = render(vec![role(&long, true)], true, usize::MAX);
        assert!(html.contains("max-w-full min-w-0"), "{html}");
        assert!(html.contains("min-w-0 truncate"), "{html}");
        assert!(html.contains(&format!("aria-label=\"{long}\"")), "{html}");
        assert!(html.contains(&format!("title=\"{long}\"")), "{html}");
    }

    #[test]
    fn compact_rows_cap_and_keep_age_gate_badges_visible() {
        let roles = vec![
            role("Alpha", true),
            role("Beta", true),
            role("Gamma", true),
            role("18+", true),
            role("crossed-18", true),
        ];
        let html = render(roles, true, 3);
        assert!(html.contains("18+</span>"), "{html}");
        assert!(html.contains("crossed-18"), "{html}");
        assert!(html.contains("+2"), "{html}");
        assert!(html.contains("Beta, Gamma"), "{html}");
    }
}
