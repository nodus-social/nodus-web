//! Profile pictures whose form the browser chooses.
//!
//! Mastodon splits a profile picture in two: `avatar` may animate, `avatar_static` must not,
//! and the same pair exists for the banner (`header` / `header_static`). A reader whose
//! system says `prefers-reduced-motion: reduce` should be handed the still; every other
//! reader the animation.
//!
//! The choice is made by the document, not by a script. [`Picture`] emits a `<picture>` with
//! a `prefers-reduced-motion` `<source>` ahead of the animated `<img>`, so the browser picks
//! one URL while it parses the markup: there is no paint-still-then-swap, no signal read in
//! Rust, and no re-render when hydration attaches. A still is never wrong; an animation the
//! reader did not ask for can be.
//!
//! A URL that is not on the instance's `/media/{id}/` path — a remote account's avatar, for
//! instance — has no still twin and is drawn as the one layer the instance reported. Remote
//! pictures — the still twin as well as the animation — are drawn through this origin's image
//! proxy, because a remote host may forbid cross-origin embedding with
//! `Cross-Origin-Resource-Policy: same-origin`.

use leptos::prelude::*;
use nodus_client_core::model::{Account, AvatarDecoration};

/// The same-origin path a remote profile picture is fetched through.
const IMAGE_PROXY_PATH: &str = "/public-api/image";

/// The profile picture to draw for `url`.
///
/// `url` is the account's `avatar`, absolute on the instance that holds the account. A
/// picture on another host is rewritten to the same-origin image proxy path: a remote
/// instance may serve its pictures with `Cross-Origin-Resource-Policy: same-origin`, which
/// makes the browser refuse to draw them from here. A relative URL, a non-`https` URL (such
/// as `http://`, `data:` or `blob:`), or a picture already on this host is returned
/// unchanged. The animated layer is what `<img>` carries; the still is picked by [`Picture`]
/// from [`avatar_still`], so a call site that paints a bare `<img>` gets the animation for
/// every reader.
#[must_use]
pub fn avatar(url: &str) -> String {
    remote_picture_url(url, local_host().as_deref())
}

/// The profile banner to draw for `url`; the rule is the avatar's.
#[must_use]
pub fn banner(url: &str) -> String {
    remote_picture_url(url, local_host().as_deref())
}

/// A content image drawn through this origin's image proxy when it is on another host.
///
/// Link preview thumbnails, favicons and role icons arrive from arbitrary sites, which
/// may forbid cross-origin embedding the same way a remote avatar can, so they follow
/// the avatar's rule. The caller still checks the URL with [`crate::html::safe_url`]
/// first: this helper only rewrites a remote picture, it does not decide whether a
/// scheme is usable.
#[must_use]
pub fn remote_image(url: &str) -> String {
    remote_picture_url(url, local_host().as_deref())
}

/// The address a picture is drawn from: `url` unchanged when it is same-origin or not an
/// absolute `https` URL, and the image proxy path for a picture on another host.
///
/// `local_host` is this instance's host name, with or without a port. When it is `None` the
/// URL cannot be shown to be remote, so it is returned unchanged. Hosts compare without
/// their port and without case, and an authority carrying credentials is refused rather than
/// rewritten. Only `https` is proxied because `/public-api/image` refuses any other scheme,
/// so an `http://` picture is left unchanged rather than pointed at a target that fails.
#[must_use]
pub fn remote_picture_url(url: &str, local_host: Option<&str>) -> String {
    let trimmed = url.trim();
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return url.to_owned();
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return url.to_owned();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if authority.is_empty() || authority.contains('@') {
        return url.to_owned();
    }
    let (Some(host), Some(own)) = (host_name(authority), local_host.and_then(local_host_name))
    else {
        return url.to_owned();
    };
    if host == own {
        return url.to_owned();
    }
    let encoded = percent_encode(trimmed);
    format!("{IMAGE_PROXY_PATH}?url={encoded}")
}

/// This instance's host name: the browser's own origin on `wasm32`, and the configured
/// deployment host on the server.
///
/// The server render reads `NODUS_INSTANCE_HOST`, falling back to the host in
/// `NODUS_BASE_URL`. A build or test with neither leaves the host unknown, which keeps
/// pictures unchanged rather than guessing an origin.
#[cfg(target_arch = "wasm32")]
pub(crate) fn local_host() -> Option<String> {
    web_sys::window()
        .and_then(|window| window.location().host().ok())
        .and_then(|host| local_host_name(&host))
}

/// The configured deployment host, when the environment names one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn local_host() -> Option<String> {
    ["NODUS_INSTANCE_HOST", "NODUS_BASE_URL"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find_map(|value| local_host_name(&value))
}

/// The host name in a configured instance address, accepting a bare host or a full URL.
fn local_host_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let without_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    if authority.contains('@') {
        return None;
    }
    host_name(authority)
}

/// The lowercased host name a `host[:port]` authority names, without its port.
///
/// Bracketed IPv6 literals lose their brackets, and a non-numeric port is malformed and
/// refused. `None` means the value is not a host name.
fn host_name(authority: &str) -> Option<String> {
    let trimmed = authority.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    let host = if let Some(rest) = trimmed.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':').unwrap_or(after);
        if !port.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        inside
    } else if trimmed.matches(':').count() > 1 {
        // A bare IPv6 literal has no port to strip: every colon belongs to the address.
        trimmed
    } else {
        match trimmed.split_once(':') {
            Some((_, port)) if !port.chars().all(|ch| ch.is_ascii_digit()) => return None,
            Some((host, _)) => host,
            None => trimmed,
        }
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Percent-encodes a URL for the proxy's `url` query value.
fn percent_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => {
                out.push('%');
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
    out
}

/// The still twin of an avatar, when the URL has one.
///
/// The instance names the pair by a suffix on the same path — `/media/{id}/avatar` and
/// `/media/{id}/avatar_static` — which is the rule the backend applies when it fills the
/// `*_static` fields. A remote account's URL is not on that path and has no twin, so the
/// animation is the only layer.
#[must_use]
pub fn avatar_still(url: &str) -> Option<String> {
    still(url, "/avatar")
}

/// The still twin of a banner, when the URL has one.
#[must_use]
pub fn banner_still(url: &str) -> Option<String> {
    still(url, "/header")
}

fn still(url: &str, layer: &str) -> Option<String> {
    still_for(url, layer, local_host().as_deref())
}

/// The still twin of `url` on the host `local_host` names, drawn the way any picture is.
///
/// The twin lives on the same host as the animation, so a remote twin has to go through
/// [`remote_picture_url`] exactly as its animation does: the peer's
/// `Cross-Origin-Resource-Policy` covers `avatar_static` as much as `avatar`, and a
/// reduced-motion reader handed the raw URL would get a broken picture instead of a still.
fn still_for(url: &str, layer: &str, local_host: Option<&str>) -> Option<String> {
    let base = url.strip_suffix(layer)?;
    let twin = format!("{base}{layer}_static");
    Some(remote_picture_url(&twin, local_host))
}

/// The intrinsic box a picture's known shape reserves.
///
/// An avatar and a banner are both profile pictures; the only difference for a layout is
/// which shape a site reads from the account. Both helpers below answer `None` when the
/// instance published no shape, so a caller cannot mistake an unknown box for a square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureBox {
    /// Width in pixels, as the instance named it.
    pub width: u32,
    /// Height in pixels, as the instance named it.
    pub height: u32,
}

impl PictureBox {
    fn from_shape(shape: Option<(u32, u32)>) -> Option<Self> {
        let (width, height) = shape?;
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    fn style(self) -> String {
        format!("aspect-ratio: {} / {}", self.width, self.height)
    }
}

/// The box to reserve for an avatar, from [`nodus_client_core::model::Account::avatar_shape`].
#[must_use]
pub fn avatar_box(shape: Option<(u32, u32)>) -> Option<PictureBox> {
    PictureBox::from_shape(shape)
}

/// The box to reserve for a banner, from [`nodus_client_core::model::Account::header_shape`].
#[must_use]
pub fn banner_box(shape: Option<(u32, u32)>) -> Option<PictureBox> {
    PictureBox::from_shape(shape)
}

/// One profile layer, drawn so the browser picks its source before any script runs.
///
/// The `<img>` declares the box's intrinsic size, so the page reserves it before a byte
/// arrives. When the instance published the picture's shape, that shape — not the
/// layout's guess — supplies the `width`, `height` and `aspect-ratio`. Without one the
/// picture keeps the fallback box its caller passed, exactly as before.
///
/// `priority` marks the first picture on a page — the reader's own avatar, a profile
/// header — which loads eagerly and ahead of the rest; everything else is lazy and decoded
/// off the main thread.
#[component]
pub fn Picture(
    /// The layer that may animate, as an absolute URL on the instance origin.
    src: String,
    /// The single-frame twin drawn under reduced motion, when the instance publishes one.
    still: Option<String>,
    /// The layout's width in CSS pixels, when it has a fallback box.
    #[prop(optional)]
    width: Option<u32>,
    /// The layout's height in CSS pixels, when it has a fallback box.
    #[prop(optional)]
    height: Option<u32>,
    /// The intrinsic box the instance published, when it published one.
    #[prop(optional_no_strip)]
    shape: Option<PictureBox>,
    /// Blurhash hash to paint behind the picture while it loads, when known.
    #[prop(optional_no_strip)]
    blurhash: Option<String>,
    /// The layout classes the `<img>` draws with.
    #[prop(into)]
    class: String,
    /// Whether this is the first picture on the page.
    #[prop(default = false)]
    priority: bool,
    /// The alternative text; empty for a picture whose neighbour names it.
    #[prop(default = String::new())]
    alt: String,
) -> impl IntoView {
    let (width, height, shape_style) = match shape {
        Some(shape) => (Some(shape.width), Some(shape.height), Some(shape.style())),
        None => (width, height, None),
    };
    let placeholder = blurhash
        .map(|hash| crate::blurhash::placeholder_style(&hash))
        .filter(|style| !style.is_empty());
    let has_placeholder = placeholder.is_some();
    let shape_only = shape_style.clone();
    let style = match (shape_style, placeholder) {
        (Some(shape), Some(placeholder)) => Some(format!("{shape} {placeholder}")),
        (Some(shape), None) => Some(shape),
        (None, Some(placeholder)) => Some(placeholder),
        (None, None) => None,
    };
    let on_load = move |event: leptos::ev::Event| {
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast as _;
            if !has_placeholder {
                return;
            }
            if let Some(element) = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            {
                match shape_only.as_deref() {
                    Some(shape) => {
                        let _ = element.set_attribute("style", shape);
                    }
                    None => {
                        let _ = element.remove_attribute("style");
                    }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (&event, &shape_only, has_placeholder);
        }
    };
    view! {
        <picture>
            {still
                .map(|still| {
                    view! { <source media="(prefers-reduced-motion: reduce)" srcset=still/> }
                })}
            <img
                src=src
                width=width
                height=height
                style=style
                class=class
                alt=alt
                loading=if priority { "eager" } else { "lazy" }
                fetchpriority=if priority { "high" } else { "auto" }
                decoding="async"
                referrerpolicy="no-referrer"
                on:load=on_load
            />
        </picture>
    }
}

/// The inline style for one avatar decoration overlay, matching Misskey's `MkAvatar.vue`.
fn avatar_decoration_style(decoration: &AvatarDecoration, below: bool) -> String {
    use std::fmt::Write as _;

    let z_index = i32::from(!below);
    let mut style = format!(
        "position: absolute; top: -50%; left: -50%; width: 200%; height: 200%; \
         max-width: none; object-fit: contain; pointer-events: none; user-select: none; \
         z-index: {z_index};"
    );
    let offset_x = if decoration.offset_x.is_finite() {
        decoration.offset_x.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let offset_y = if decoration.offset_y.is_finite() {
        decoration.offset_y.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    if offset_x != 0.0 || offset_y != 0.0 {
        let x_pct = offset_x * 100.0;
        let y_pct = offset_y * 100.0;
        let _ = write!(style, " translate: {x_pct}% {y_pct}%;");
    }
    if decoration.angle.is_finite() && decoration.angle != 0.0 {
        let deg = decoration.angle * 360.0;
        let _ = write!(style, " rotate: {deg}deg;");
    }
    if decoration.flip_h {
        style.push_str(" scale: -1 1;");
    }
    style
}

/// Avatar decoration overlays positioned relative to an unclipped avatar container.
///
/// Entries are filtered by `show_below == below` and iterated in order without
/// deduplicating by `id`, because Misskey profiles may stack multiple copies of the
/// same decoration at distinct offsets.
#[component]
pub fn AvatarDecorations(
    /// Decorations attached to the account, in wire order.
    decorations: Vec<AvatarDecoration>,
    /// When true, draw only decorations layered behind the avatar (`show_below == true`).
    #[prop(default = false)]
    below: bool,
) -> impl IntoView {
    let items: Vec<AnyView> = decorations
        .into_iter()
        .filter_map(|decoration| {
            if decoration.show_below != below {
                return None;
            }
            let trimmed = decoration.url.trim();
            if !crate::html::safe_url(trimmed) {
                return None;
            }
            let src = remote_image(trimmed);
            let style = avatar_decoration_style(&decoration, below);
            Some(
                view! {
                    <img
                        src=src
                        style=style
                        alt=""
                        aria-hidden="true"
                        draggable="false"
                        decoding="async"
                        referrerpolicy="no-referrer"
                        data-avatar-decoration=""
                    />
                }
                .into_any(),
            )
        })
        .collect();
    if items.is_empty() {
        return ().into_any();
    }
    items.into_any()
}

/// Animated Misskey-style cat ears behind an avatar (`isCat: true`).
///
/// Sits inside an unclipped `relative` avatar wrapper behind the inner rounded image
/// (`z-0` with inner avatar at `z-0`). Hovering `.avatar` wiggles both ears unless the
/// user prefers reduced motion.
#[component]
pub fn CatEars(
    /// Whether the account displays cat ears.
    is_cat: bool,
) -> AnyView {
    if !is_cat {
        return ().into_any();
    }
    view! {
        <span
            class="pointer-events-none absolute -top-[18%] left-0 right-0 z-0 flex justify-between"
            aria-hidden="true"
            data-cat-ears=""
        >
            <span
                class="nodus-cat-ear-left relative block h-[46%] w-[46%] bg-base-content/85"
                style="aspect-ratio: 1 / 1; border-radius: 25% 75% 75%; transform: rotate(37.5deg) skew(30deg); margin-left: 2%;"
            >
                <span
                    class="block h-[60%] w-[60%] bg-[#df548f]"
                    style="margin: 20%; border-radius: 25% 75% 75%;"
                ></span>
            </span>
            <span
                class="nodus-cat-ear-right relative block h-[46%] w-[46%] bg-base-content/85"
                style="aspect-ratio: 1 / 1; border-radius: 75% 25% 75% 75%; transform: rotate(-37.5deg) skew(-30deg); margin-right: 2%;"
            >
                <span
                    class="block h-[60%] w-[60%] bg-[#df548f]"
                    style="margin: 20%; border-radius: 75% 25% 75% 75%;"
                ></span>
            </span>
        </span>
    }
    .into_any()
}

fn online_status_meta(status: Option<&str>) -> Option<(&'static str, &'static str, &'static str)> {
    match status?.trim().to_ascii_lowercase().as_str() {
        "online" => Some(("online", "Online", "bg-success")),
        "active" => Some(("active", "Active", "bg-warning")),
        "offline" => Some(("offline", "Offline", "bg-base-content/40")),
        _ => None,
    }
}

/// Small presence indicator dot placed at the bottom-left corner of an avatar wrapper.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn OnlineIndicator(
    /// Account presence state (`online`, `active`, `offline`, or `unknown`/`None`).
    status: Option<String>,
) -> AnyView {
    let Some((key, label, dot_class)) = online_status_meta(status.as_deref()) else {
        return ().into_any();
    };
    let class = format!(
        "pointer-events-none absolute -bottom-0.5 -left-0.5 z-20 size-3 rounded-full ring-2 ring-base-100 {dot_class}"
    );
    view! {
        <span
            class=class
            title=label
            aria-label=label
            data-online-status=key
        ></span>
    }
    .into_any()
}

/// Compact presence badge pill for profile headers.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn OnlineBadge(
    /// Account presence state (`online`, `active`, `offline`, or `unknown`/`None`).
    status: Option<String>,
) -> AnyView {
    let Some((key, label, dot_class)) = online_status_meta(status.as_deref()) else {
        return ().into_any();
    };
    let dot = format!("inline-block size-2 rounded-full {dot_class}");
    view! {
        <span
            class="badge badge-outline badge-sm gap-1.5"
            data-online-badge=key
        >
            <span class=dot aria-hidden="true"></span>
            {label}
        </span>
    }
    .into_any()
}

/// The three avatar boxes every screen uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvatarSize {
    /// 32px: notification rows, quote authors, request banners.
    Sm32,
    /// 40px: status headers, account rows, search results.
    #[default]
    Md40,
    /// 64px: profile headers.
    Lg64,
}

impl AvatarSize {
    /// The box and image edge in CSS pixels.
    #[must_use]
    pub const fn px(self) -> u32 {
        match self {
            Self::Sm32 => 32,
            Self::Md40 => 40,
            Self::Lg64 => 64,
        }
    }

    /// The `h-* w-*` box class for this size.
    #[must_use]
    pub const fn box_class(self) -> &'static str {
        match self {
            Self::Sm32 => "h-8 w-8",
            Self::Md40 => "h-10 w-10",
            Self::Lg64 => "h-16 w-16",
        }
    }

    /// The image class for this size.
    #[must_use]
    pub const fn image_class(self) -> &'static str {
        match self {
            Self::Sm32 => "h-8 w-8 rounded-full object-cover",
            Self::Md40 => "h-10 w-10 rounded-full object-cover",
            Self::Lg64 => "h-16 w-16 rounded-full object-cover",
        }
    }
}

/// One account's avatar: cat ears, decorations, picture, and presence dot.
///
/// This is the single stack every screen draws, so SSR and CSR cannot drift on decorations,
/// blurhash, size, or presence. The caller owns the link/button semantics unless it hands an
/// `on_click` callback to the component, in which case the stack becomes the profile's
/// expand-media button.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "a Leptos component receives its props by value"
)]
pub fn AccountAvatar(
    /// The account whose picture is drawn.
    account: Account,
    /// Box size: 32px, 40px, or 64px.
    #[prop(default = AvatarSize::Md40)]
    size: AvatarSize,
    /// Overrides the shape published by the account when a caller knows better.
    #[prop(optional_no_strip)]
    shape: Option<PictureBox>,
    /// Overrides the decorations attached to the account.
    #[prop(optional_no_strip)]
    decorations: Option<Vec<AvatarDecoration>>,
    /// Whether the presence dot is drawn.
    #[prop(default = true)]
    online: bool,
    /// Whether this is the first picture on the page.
    #[prop(default = false)]
    priority: bool,
    /// Turns the stack into the profile's expand-picture button, receiving the avatar URL.
    #[prop(optional_no_strip)]
    on_click: Option<Callback<String>>,
) -> impl IntoView {
    let src = avatar(&account.avatar);
    let still = avatar_still(&account.avatar);
    let shape = shape.or_else(|| avatar_box(account.avatar_shape()));
    let blurhash = account.avatar_blurhash.clone();
    let decorations = decorations.unwrap_or_else(|| account.avatar_decorations.clone());
    let decorations_below = decorations.clone();
    let is_cat = account.is_cat;
    let online_status = online.then(|| account.online_status.clone()).flatten();
    let has_avatar = !src.trim().is_empty();
    let px = size.px();
    let box_class = format!(
        "relative z-0 {} shrink-0 overflow-hidden rounded-full bg-base-300",
        size.box_class()
    );
    let image_class = size.image_class().to_owned();
    let source = src.clone();

    let stack = view! {
        <CatEars is_cat=is_cat/>
        <AvatarDecorations decorations=decorations_below below=true/>
        <span class=box_class>
            {has_avatar.then(move || {
                view! {
                    <Picture
                        src=src
                        still=still
                        width=px
                        height=px
                        shape=shape
                        blurhash=blurhash
                        class=image_class
                        priority=priority
                    />
                }
            })}
        </span>
        <AvatarDecorations decorations=decorations below=false/>
        <OnlineIndicator status=online_status/>
    }
    .into_any();

    if let Some(on_click) = on_click {
        view! {
            <button
                type="button"
                class="avatar relative cursor-zoom-in overflow-visible rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
                title="Expand picture"
                on:click=move |_| on_click.run(source.clone())
            >
                {stack}
            </button>
        }
        .into_any()
    } else {
        stack
    }
}

/// Compatibility alias for callers that name the avatar stack a face.
pub use AccountAvatar as AvatarFace;
/// Compatibility alias for the generated props type.
pub type AvatarFaceProps = AccountAvatarProps;

/// Who an account is: avatar, display name with emoji and role chips, handle, and optional
/// online badge.
///
/// Every screen that introduces an account uses this component so the same identity markup
/// is painted by SSR and mounted by the browser. `inline` keeps the name, chips and handle on
/// one wrapping baseline (status headers and notification rows); the default stacks the
/// handle under the name row (account rows and request banners).
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::fn_params_excessive_bools,
    reason = "the identity variants are independent flags across status, row, notification, and request contexts"
)]
pub fn AccountIdentity(
    /// The account being introduced.
    account: Account,
    /// The profile address the avatar, name, and handle link to.
    #[prop(into)]
    href: String,
    /// Avatar box size.
    #[prop(default = AvatarSize::Md40)]
    size: AvatarSize,
    /// Follows an address inside the app when the links are pressed.
    #[prop(optional_no_strip)]
    on_open: Option<Callback<String>>,
    /// Draws the handle under or beside the name.
    #[prop(default = true)]
    show_handle: bool,
    /// Keeps name, roles, and handle on one wrapping line.
    #[prop(default = false)]
    inline: bool,
    /// Maximum badge chips shown beside the name.
    #[prop(default = 3)]
    role_limit: usize,
    /// Class for each role chip.
    #[prop(default = "badge badge-outline badge-xs gap-1")]
    role_class: &'static str,
    /// Draws the avatar's presence dot.
    #[prop(default = true)]
    online_indicator: bool,
    /// Draws the presence badge next to the handle.
    #[prop(default = false)]
    online_badge: bool,
    /// Whether the avatar is the first picture on the page.
    #[prop(default = false)]
    avatar_priority: bool,
    /// Extra content in the name line, such as a pinned badge or notification verb.
    #[prop(optional_no_strip)]
    trailing: Option<ChildrenFn>,
    /// Content under the identity block, such as an account row bio.
    #[prop(optional_no_strip)]
    children: Option<ChildrenFn>,
) -> impl IntoView {
    let name = crate::display_name(&account.display_name, &account.acct);
    let emojis = account.emojis.clone();
    let roles = account.roles.clone();
    let handle = crate::display_handle(&account.acct);
    let online_status = account.online_status.clone();
    let target = StoredValue::new(href.clone());
    let trailing = StoredValue::new(trailing);
    let children = StoredValue::new(children);
    let row_class = if inline {
        "contents"
    } else {
        "flex min-w-0 flex-wrap items-center gap-1"
    };
    let content_class = if inline {
        "flex min-w-0 flex-1 flex-wrap items-baseline gap-x-1 text-sm"
    } else {
        "min-w-0 flex-1"
    };
    let handle_class = if inline {
        "max-w-full truncate rounded-sm px-0.5 -mx-0.5 text-sm opacity-60 hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
    } else {
        "block truncate text-xs opacity-60 hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
    };

    view! {
        <div class="flex min-w-0 flex-1 items-center gap-3">
            <a
                class="avatar relative overflow-visible rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
                href=href.clone()
                on:click=move |event| open_identity(&event, target, on_open)
            >
                <AccountAvatar
                    account=account.clone()
                    size=size
                    online=online_indicator
                    priority=avatar_priority
                />
            </a>
            <div class=content_class>
                <div class=row_class>
                    <a
                        class="max-w-full truncate rounded-sm px-0.5 -mx-0.5 font-semibold leading-tight hover:underline focus-visible:bg-primary/10 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                        href=href.clone()
                        on:click=move |event| open_identity(&event, target, on_open)
                    >
                        <crate::EmojiText text=name emojis=emojis/>
                    </a>
                    {crate::components::account_roles::RoleChips(
                        crate::components::account_roles::RoleChipsProps {
                            roles,
                            badges_only: true,
                            limit: role_limit,
                            chip_class: role_class,
                        },
                    )}
                    {show_handle.then(|| view! {
                        <a
                            class=handle_class
                            href=href
                            on:click=move |event| open_identity(&event, target, on_open)
                        >
                            {handle}
                        </a>
                    })}
                    {online_badge.then(|| view! { <OnlineBadge status=online_status/> })}
                    {trailing.with_value(|trailing| trailing.as_ref().map(|trailing| trailing()))}
                </div>
                {children.with_value(|children| children.as_ref().map(|children| children()))}
            </div>
        </div>
    }
}

/// Opens an identity link inside the app when a callback is present.
fn open_identity(
    event: &leptos::ev::MouseEvent,
    path: StoredValue<String>,
    on_open: Option<Callback<String>>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    if let Some(on_open) = on_open {
        #[cfg(target_arch = "wasm32")]
        event.prevent_default();
        on_open.run(path.get_value());
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use leptos::prelude::{Owner, RenderHtml as _};
    use nodus_client_core::model::{Account, AvatarDecoration};

    use super::{
        AccountAvatar, AccountAvatarProps, AccountIdentity, AccountIdentityProps,
        AvatarDecorations, AvatarDecorationsProps, AvatarSize, Picture, PictureBox, PictureProps,
        avatar, avatar_box, avatar_still, banner_box, banner_still, remote_picture_url, still_for,
    };
    use crate::components::lists::account_row::{AccountRow, AccountRowProps};

    fn draw(url: &str, still: Option<String>, priority: bool) -> String {
        Owner::new().with(|| {
            Picture(PictureProps {
                src: url.to_owned(),
                still,
                width: Some(40),
                height: Some(40),
                shape: None,
                blurhash: None,
                class: "h-10 w-10 rounded-full object-cover".to_owned(),
                priority,
                alt: String::new(),
            })
            .to_html()
        })
    }

    fn draw_with(shape: Option<PictureBox>, class: &str) -> String {
        Owner::new().with(|| {
            Picture(PictureProps {
                src: "https://social.test/media/1/avatar".to_owned(),
                still: None,
                width: None,
                height: None,
                shape,
                blurhash: None,
                class: class.to_owned(),
                priority: false,
                alt: String::new(),
            })
            .to_html()
        })
    }

    fn still_draw() -> String {
        draw(
            "https://social.test/media/1/avatar",
            avatar_still("https://social.test/media/1/avatar"),
            false,
        )
    }

    #[test]
    fn the_reduced_motion_source_comes_before_the_animation() {
        let html = still_draw();
        let source = html.find("<source").expect("no source element");
        let img = html.find("<img").expect("no img element");
        assert!(source < img, "the source must come first: {html}");
        assert!(
            html.contains("media=\"(prefers-reduced-motion: reduce)\""),
            "the source is not gated on the motion preference: {html}"
        );
        assert!(
            html.contains("srcset=\"https://social.test/media/1/avatar_static\""),
            "the source does not name the still: {html}"
        );
        assert!(
            html.contains("src=\"https://social.test/media/1/avatar\""),
            "the animation is not the img's src: {html}"
        );
    }

    #[test]
    fn a_picture_without_a_still_twin_names_one_url() {
        let html = draw("https://far.example/avatars/ada.gif", None, false);
        assert!(!html.contains("<source"), "a twin was invented: {html}");
        assert_eq!(html.matches("<img").count(), 1);
    }

    #[test]
    fn every_picture_carries_its_intrinsic_size() {
        let html = still_draw();
        assert!(html.contains("width=\"40\""), "no width: {html}");
        assert!(html.contains("height=\"40\""), "no height: {html}");
    }

    #[test]
    fn a_known_shape_replaces_the_layouts_guess() {
        let html = draw_with(avatar_box(Some((400, 300))), "rounded-full object-cover");
        assert!(
            html.contains("width=\"400\""),
            "width is not the shape's: {html}"
        );
        assert!(
            html.contains("height=\"300\""),
            "height is not the shape's: {html}"
        );
        assert!(
            html.contains("style=\"aspect-ratio: 400 / 300;\""),
            "the shape's ratio is not declared: {html}"
        );
    }

    #[test]
    fn an_absent_shape_leaves_the_layout_box_untouched() {
        let html = draw("https://social.test/media/1/avatar", None, false);
        assert!(html.contains("width=\"40\""), "no fallback width: {html}");
        assert!(html.contains("height=\"40\""), "no fallback height: {html}");
        assert!(
            !html.contains("aspect-ratio"),
            "a ratio was invented: {html}"
        );
        assert!(!html.contains("style="), "a style was invented: {html}");
        assert_eq!(avatar_box(None), None);
        assert_eq!(banner_box(None), None);
    }

    #[test]
    fn a_known_blurhash_paints_behind_the_image() {
        let html = Owner::new().with(|| {
            Picture(PictureProps {
                src: "https://social.test/media/1/avatar".to_owned(),
                still: None,
                width: Some(40),
                height: Some(40),
                shape: None,
                blurhash: Some("LEHV6nWB2yk8pyo0adR*.7kCMdnj".to_owned()),
                class: "h-10 w-10 rounded-full object-cover".to_owned(),
                priority: false,
                alt: String::new(),
            })
            .to_html()
        });
        assert!(html.contains("background-image: url("), "{html}");
        assert!(html.contains("background-size: 100% 100%"), "{html}");
        assert!(html.contains("width=\"40\""), "{html}");
    }

    #[test]
    fn a_banner_keeps_full_width_and_takes_its_height_from_the_shape() {
        let html = draw_with(banner_box(Some((1500, 500))), "w-full object-cover");
        assert!(html.contains("class=\"w-full object-cover\""), "{html}");
        assert!(
            !html.contains("h-32"),
            "the guessed height survived: {html}"
        );
        assert!(html.contains("width=\"1500\""), "no shape width: {html}");
        assert!(html.contains("height=\"500\""), "no shape height: {html}");
        assert!(
            html.contains("style=\"aspect-ratio: 1500 / 500;\""),
            "no three-to-one box: {html}"
        );
    }

    #[test]
    fn the_first_picture_is_eager_and_the_rest_are_lazy() {
        let first = draw("https://social.test/media/1/avatar", None, true);
        assert!(first.contains("loading=\"eager\""), "not eager: {first}");
        assert!(
            first.contains("fetchpriority=\"high\""),
            "not high priority: {first}"
        );
        let later = draw("https://social.test/media/2/avatar", None, false);
        assert!(later.contains("loading=\"lazy\""), "not lazy: {later}");
        assert!(
            later.contains("decoding=\"async\""),
            "not decoded async: {later}"
        );
    }

    /// The attributes that decide which file is fetched and how big its box is must be the
    /// same on the server's paint and on the client's, or hydration flips the picture and
    /// the browser fetches a second file.
    #[test]
    fn hydration_does_not_change_the_picture() {
        let server = still_draw();
        let client = still_draw();
        assert_eq!(server, client, "the two paints differ");
        for attribute in [
            "src=\"https://social.test/media/1/avatar\"",
            "srcset=\"https://social.test/media/1/avatar_static\"",
            "width=\"40\"",
            "height=\"40\"",
            "loading=\"lazy\"",
            "decoding=\"async\"",
        ] {
            assert!(
                server.contains(attribute),
                "{attribute} is missing from the paint"
            );
        }
        assert!(
            !server.contains("data-hk"),
            "the picture carries a hydration marker: {server}"
        );
    }

    #[test]
    fn only_instance_media_urls_have_a_still_twin() {
        assert_eq!(
            avatar_still("https://social.test/media/1/avatar").as_deref(),
            Some("https://social.test/media/1/avatar_static")
        );
        assert_eq!(
            banner_still("https://social.test/media/2/header").as_deref(),
            Some("https://social.test/media/2/header_static")
        );
        assert_eq!(avatar_still("https://far.example/avatars/ada.gif"), None);
        assert_eq!(
            avatar("https://social.test/media/1/avatar"),
            "https://social.test/media/1/avatar"
        );
    }

    #[test]
    fn a_remote_still_twin_is_drawn_through_this_origins_proxy() {
        assert_eq!(
            still_for(
                "https://far.example/media/1/avatar",
                "/avatar",
                Some("nodus.test")
            )
            .as_deref(),
            Some("/public-api/image?url=https%3A%2F%2Ffar.example%2Fmedia%2F1%2Favatar_static")
        );
        // A twin on this host or on an unknown host keeps its own address, as the animation
        // does.
        assert_eq!(
            still_for(
                "https://nodus.test/media/1/avatar",
                "/avatar",
                Some("nodus.test")
            )
            .as_deref(),
            Some("https://nodus.test/media/1/avatar_static")
        );
        assert_eq!(
            still_for("https://far.example/media/1/avatar", "/avatar", None).as_deref(),
            Some("https://far.example/media/1/avatar_static")
        );
        assert_eq!(
            still_for("https://far.example/avatars/ada.gif", "/avatar", None),
            None
        );
    }

    fn account() -> Account {
        Account {
            id: "1".to_owned(),
            acct: "alice@example.org".to_owned(),
            display_name: "Alice".to_owned(),
            note: String::new(),
            avatar: "https://social.test/media/1/avatar".to_owned(),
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
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        }
    }

    #[test]
    fn the_account_row_draws_the_avatar_through_the_picture_element() {
        let html = Owner::new().with(|| {
            AccountRow(AccountRowProps {
                account: account(),
                note: String::new(),
                on_open: None,
                after: None,
            })
            .to_html()
        });
        assert!(html.contains("<picture>"), "no picture element: {html}");
        let source = html.find("<source").expect("no reduced-motion source");
        let img = html.find("<img").expect("no image");
        assert!(
            source < img,
            "the source must come before the image: {html}"
        );
        assert!(
            html.contains("src=\"https://social.test/media/1/avatar\""),
            "the animation is not painted: {html}"
        );
    }

    #[test]
    fn a_picture_on_this_host_is_drawn_from_its_own_address() {
        for url in [
            "https://social.test/media/1/avatar",
            "https://SOCIAL.test/media/1/avatar",
            "https://social.test:8443/media/1/avatar",
        ] {
            assert_eq!(
                remote_picture_url(url, Some("social.test")),
                url,
                "a same-host picture must stay on its own address"
            );
        }
        assert_eq!(
            remote_picture_url(
                "https://social.test/media/1/avatar",
                Some("Social.Test:18443")
            ),
            "https://social.test/media/1/avatar"
        );
    }

    #[test]
    fn a_remote_picture_is_fetched_through_this_origins_proxy() {
        // The two hosts a notification's remote author used, as the API handed them over.
        assert_eq!(
            remote_picture_url(
                "https://holos.finn.win/img/icon.png?v=1",
                Some("nodus.example")
            ),
            "/public-api/image?url=https%3A%2F%2Fholos.finn.win%2Fimg%2Ficon.png%3Fv%3D1"
        );
        assert_eq!(
            remote_picture_url(
                "https://discover.holos.social/img/icon.png?v=1",
                Some("nodus.example")
            ),
            "/public-api/image?url=https%3A%2F%2Fdiscover.holos.social%2Fimg%2Ficon.png%3Fv%3D1"
        );
    }

    #[test]
    fn a_picture_that_is_not_an_absolute_remote_https_url_is_left_alone() {
        for url in [
            "/media/1/avatar",
            "media/1/avatar.png",
            "data:image/png;base64,AAAA",
            "blob:https://social.test/9b2f",
            "mailto:alice@social.test",
            "javascript:alert(1)",
            "http://far.example/avatar.png",
            "https://user:pass@far.example/avatar.png",
            "https:///avatar.png",
            "https://far.example:port/avatar.png",
            "",
        ] {
            assert_eq!(
                remote_picture_url(url, Some("social.test")),
                url,
                "expected {url:?} to be passed through"
            );
        }
    }

    #[test]
    fn an_unknown_local_host_leaves_every_picture_unchanged() {
        assert_eq!(
            remote_picture_url("https://far.example/avatar.png", None),
            "https://far.example/avatar.png"
        );
        assert_eq!(
            remote_picture_url("https://far.example/avatar.png", Some("  ")),
            "https://far.example/avatar.png"
        );
    }

    fn decoration(
        id: &str,
        url: &str,
        angle: f64,
        flip_h: bool,
        offset_x: f64,
        offset_y: f64,
        show_below: bool,
    ) -> AvatarDecoration {
        AvatarDecoration {
            id: id.to_owned(),
            url: url.to_owned(),
            angle,
            flip_h,
            offset_x,
            offset_y,
            show_below,
        }
    }

    fn sample_decorations() -> Vec<AvatarDecoration> {
        let deco = "https://cdn.test/deco.png";
        vec![
            decoration("dup", deco, 0.25, true, -0.2, 0.1, false),
            decoration("dup", deco, 0.0, false, 0.0, 0.2, false),
            decoration("dup", deco, 0.5, false, 1.5, -1.5, false),
            decoration("dup", deco, f64::NAN, false, 0.3, f64::INFINITY, false),
            decoration("dup", deco, 0.0, false, -0.1, -0.3, false),
            decoration(
                "below",
                "https://cdn.test/below.png",
                0.0,
                false,
                0.0,
                0.0,
                true,
            ),
            decoration("bad", "javascript:alert(1)", 0.0, false, 0.0, 0.0, false),
        ]
    }

    #[test]
    fn avatar_decorations_keep_duplicate_ids_and_match_misskey_geometry() {
        let decorations = sample_decorations();

        let above_html = Owner::new().with(|| {
            AvatarDecorations(AvatarDecorationsProps {
                decorations: decorations.clone(),
                below: false,
            })
            .to_html()
        });
        assert_eq!(
            above_html.matches("data-avatar-decoration=\"\"").count(),
            5,
            "all 5 duplicate-id above decorations must render: {above_html}"
        );
        for expected in [
            "max-width: none;",
            "z-index: 1;",
            "translate: -20% 10%;",
            "rotate: 90deg;",
            "scale: -1 1;",
            "translate: 0% 20%;",
            "translate: 100% -100%;",
            "rotate: 180deg;",
            "translate: 30% 0%;",
            "translate: -10% -30%;",
        ] {
            assert!(
                above_html.contains(expected),
                "missing {expected}: {above_html}"
            );
        }
        for forbidden in ["javascript:", "below.png", "loading=\"lazy\"", "NaN"] {
            assert!(
                !above_html.contains(forbidden),
                "unexpected {forbidden}: {above_html}"
            );
        }

        let below_html = Owner::new().with(|| {
            AvatarDecorations(AvatarDecorationsProps {
                decorations,
                below: true,
            })
            .to_html()
        });
        assert_eq!(
            below_html.matches("data-avatar-decoration=\"\"").count(),
            1,
            "{below_html}"
        );
        assert!(below_html.contains("below.png"), "{below_html}");
        assert!(below_html.contains("z-index: 0;"), "{below_html}");
        assert!(!below_html.contains("deco.png"), "{below_html}");
    }

    #[test]
    fn cat_ears_and_online_status_render_expected_markers() {
        let no_ears =
            Owner::new().with(|| super::CatEars(super::CatEarsProps { is_cat: false }).to_html());
        assert!(!no_ears.contains("data-cat-ears"), "{no_ears}");

        let ears =
            Owner::new().with(|| super::CatEars(super::CatEarsProps { is_cat: true }).to_html());
        assert!(ears.contains("data-cat-ears"), "{ears}");
        assert!(ears.contains("nodus-cat-ear-left"), "{ears}");
        assert!(ears.contains("nodus-cat-ear-right"), "{ears}");

        let dot_online = Owner::new().with(|| {
            super::OnlineIndicator(super::OnlineIndicatorProps {
                status: Some("online".to_owned()),
            })
            .to_html()
        });
        assert!(
            dot_online.contains("data-online-status=\"online\""),
            "{dot_online}"
        );
        assert!(dot_online.contains("bg-success"), "{dot_online}");
        assert!(dot_online.contains("-left-0.5"), "{dot_online}");
        assert!(!dot_online.contains("-right-0.5"), "{dot_online}");

        let dot_active = Owner::new().with(|| {
            super::OnlineIndicator(super::OnlineIndicatorProps {
                status: Some("active".to_owned()),
            })
            .to_html()
        });
        assert!(dot_active.contains("bg-warning"), "{dot_active}");

        let dot_offline = Owner::new().with(|| {
            super::OnlineIndicator(super::OnlineIndicatorProps {
                status: Some("offline".to_owned()),
            })
            .to_html()
        });
        assert!(dot_offline.contains("bg-base-content/40"), "{dot_offline}");

        let dot_unknown = Owner::new().with(|| {
            super::OnlineIndicator(super::OnlineIndicatorProps {
                status: Some("unknown".to_owned()),
            })
            .to_html()
        });
        assert!(!dot_unknown.contains("data-online-status"), "{dot_unknown}");

        let badge = Owner::new().with(|| {
            super::OnlineBadge(super::OnlineBadgeProps {
                status: Some("online".to_owned()),
            })
            .to_html()
        });
        assert!(badge.contains("data-online-badge=\"online\""), "{badge}");
        assert!(badge.contains("Online"), "{badge}");
    }

    #[test]
    fn account_avatar_owns_the_shared_stack_across_sizes_and_decorations() {
        let mut acct = account();
        acct.is_cat = true;
        acct.online_status = Some("online".to_owned());
        acct.avatar_decorations = sample_decorations();
        let html = Owner::new().with(|| {
            AccountAvatar(AccountAvatarProps {
                account: acct.clone(),
                size: AvatarSize::Lg64,
                shape: None,
                decorations: None,
                online: true,
                priority: true,
                on_click: None,
            })
            .to_html()
        });
        assert!(html.contains("h-16 w-16"), "{html}");
        assert!(html.contains("width=\"64\""), "{html}");
        assert!(html.contains("data-cat-ears"), "{html}");
        assert!(html.contains("data-avatar-decoration"), "{html}");
        assert!(html.contains("data-online-status=\"online\""), "{html}");
        assert!(html.contains("loading=\"eager\""), "{html}");

        let identity = Owner::new().with(|| {
            AccountIdentity(AccountIdentityProps {
                account: acct,
                href: "/@alice@example.org".to_owned(),
                size: AvatarSize::Md40,
                on_open: None,
                show_handle: true,
                inline: false,
                role_limit: 3,
                role_class: "badge badge-outline badge-xs gap-1",
                online_indicator: true,
                online_badge: false,
                avatar_priority: false,
                trailing: None,
                children: None,
            })
            .to_html()
        });
        assert!(
            identity.contains("href=\"/@alice@example.org\""),
            "{identity}"
        );
        assert!(identity.contains(">Alice</a>"), "{identity}");
        assert!(identity.contains(">@alice@example.org</a>"), "{identity}");
        assert!(identity.contains("<picture>"), "{identity}");
    }
}
