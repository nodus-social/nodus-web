#![recursion_limit = "512"]

//! The pieces a page composes: pure markup, no I/O.
//!
//! Everything here compiles for `wasm32` and for the server. Pages live in
//! `nodus-pages`; routing and the runtime live in `nodus-route`.

pub mod blurhash;
pub mod boost_group;
pub mod capabilities;
pub mod components;
mod drag;
pub mod emoji;
pub mod focus;
pub mod html;
pub mod links;
pub mod mfm;
pub mod picture;
pub mod script;
pub mod scroll_anchor;
pub mod sensitive;
pub mod session_style;
pub mod translation;

#[cfg(test)]
mod a11y_guard;
#[cfg(test)]
mod button_guard;
#[cfg(test)]
mod typography_guard;

pub use session_style::*;

pub use capabilities::{Capabilities, Feature, Surface, UnsupportedSurface};
pub use picture::{
    AccountAvatar, AccountAvatarProps, AccountIdentity, AccountIdentityProps, AvatarDecorations,
    AvatarDecorationsProps, AvatarFace, AvatarFaceProps, AvatarSize, CatEars, CatEarsProps,
    OnlineBadge, OnlineBadgeProps, OnlineIndicator, OnlineIndicatorProps,
};

pub use components::account_roles::{RoleChips, validated_hex_color};
pub use components::anchor::{Anchor, Relative};
pub use components::chrome;
pub use components::chrome::tab_list::{Tab, TabList, TabListProps};
pub use components::chrome::{AccountRowSkeletonList, AppFooter, Note, StatusCardSkeletonList};
pub use components::composer_card::*;
pub use components::dialog::Dialog;
pub use components::emoji_text::EmojiText;
pub use components::field_box::FieldBox;
pub use components::format::{
    describe_notification, display_handle, display_name, relative_age, unix_millis, unix_seconds,
};
pub use components::frame::*;
pub use components::icons;
pub use components::language_picker::LanguagePicker;
pub use components::lists;
pub use components::media::grid as media_grid;
pub use components::media::lightbox::Lightbox;
pub use components::media::rules as media;
pub use components::notification_card::*;
pub use components::page_header::*;
pub use components::popover::Popover;
pub use components::profile_banners::*;
pub use components::rail::*;
pub use components::screen::*;
pub use components::shell::*;
pub use components::status::body as status_body;
pub use components::status::card as status_card;
pub use components::status::footer as status_footer;
pub use components::status::header as status_header;
pub use components::status::menu as status_menu;
pub use components::status::preview as status_preview;
pub use components::status::quote as status_quote;
pub use components::status::share_button as status_share;
pub use components::timeline_tabs::*;
