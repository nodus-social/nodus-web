//! Settings: the instance this browser holds a session for, the sync consent, and
//! sign-out.
//!
//! Background sync lives in [`sync`]: it is the one card here that talks to the
//! server, and keeping it beside the session card would make this screen the place
//! where two unrelated questions are answered.

use leptos::prelude::*;
use nodus_pages::Note;
use nodus_pages::pages::settings::account::SessionStyleCard;
use nodus_pages::pages::settings::nav::SettingsSection;
use nodus_pages::pages::settings::profile::ProfileBannersCard;
use nodus_pages::pages::settings::two_factor::TwoFactorCard;
use nodus_ui::session_style::BannerRegionKind;

use crate::router::{self, Route};
use crate::routes::settings::notifications::NotificationsCard;
use crate::routes::settings::sync::SyncCard;
use crate::state::bridge::{revision, style as bridge_style, with_sdk};

mod accounts;
mod export;
mod media;
mod migration;
mod people;
mod preferences;
mod refusal;

/// The grant prompt. Moderation shows it in place of its own message when the token lacks
/// the admin scopes, so it lives here rather than being duplicated — but it only exists in a
/// build that carries the moderation screens.
#[cfg(feature = "admin")]
pub(crate) mod admin;
pub(crate) mod clock;
mod feeds;
pub(crate) mod filters;
pub(crate) mod instance;
mod moderation;
mod notifications;
mod profile;
pub(crate) mod sensitive;
mod session;
mod sessions;
pub(crate) mod sync;
pub(crate) mod tags;

use accounts::AccountsCard;
use clock::ClockCard;
use export::ExportCard;
use feeds::FeedsCard;
use filters::FiltersCard;
use instance::InstanceCard;
use media::MediaLibraryScreen;
use migration::MigrationCard;
use moderation::ModerationLinks;
use people::{SettingsPeople, Which};
use preferences::PreferencesCard;
use profile::ProfileCard;
use sensitive::SensitiveCard;
use session::SessionCard;
use sessions::SessionsCard;
use tags::FeaturedTagsCard;

/// One settings section's body.
#[component]
pub fn SettingsBody(section: SettingsSection) -> impl IntoView {
    let revision = revision();
    // The sync card is one Nodus capability: an instance that does not keep the token does
    // not answer for it, and the card is not drawn.
    let sync_token = crate::state::bridge::feature("sync_token");
    // Session styling is ours alone — the editor writes a document this instance stores —
    // so an account on a Mastodon server is not offered the card that opens it.
    let extensions = crate::state::bridge::supports_extensions();

    let host = move || {
        revision.get();
        with_sdk(|sdk| {
            sdk.state()
                .session
                .get()
                .map_or_else(String::new, |session| session.host)
        })
    };
    let acct = move || {
        revision.get();
        with_sdk(|sdk| {
            sdk.state()
                .session
                .get()
                .map_or_else(String::new, |session| session.acct)
        })
    };

    view! {
            <Show when=move || section == SettingsSection::Account>
                <SessionCard host=host acct=acct/>
                <MigrationCard/>
                <AccountsCard/>
                <ModerationLinks/>
            </Show>

            <Show when=move || section == SettingsSection::Profile>
                <ProfileCard/>
                <Show when=move || extensions.get()>
                    <ProfileBannersCard
                        style=bridge_style::active_style_signal()
                        on_edit=Some(Callback::new(move |kind: BannerRegionKind| {
                            bridge_style::focus_region(kind);
                            router::navigate(Route::StyleEditor);
                        }))
                    />
                </Show>
                <ClockCard/>
                <SensitiveCard/>
            </Show>

            <Show when=move || section == SettingsSection::Appearance>
                <Show when=move || extensions.get()>
                    <SessionStyleCard
                        style=bridge_style::active_style_signal()
                        on_edit=Some(Callback::new(move |()| {
                            router::navigate(Route::StyleEditor);
                        }))
                    />
                </Show>
                <Show when=move || !extensions.get()>
                    <Note class="text-sm opacity-70">
                        "This instance does not store a per-account appearance; this app keeps its own style in this browser."
                    </Note>
                </Show>
            </Show>

            <Show when=move || section == SettingsSection::Notifications>
                <NotificationsCard/>
            </Show>

            <Show when=move || section == SettingsSection::Preferences>
                <PreferencesCard/>
            </Show>

            <Show when=move || section == SettingsSection::Filters>
                <FiltersCard/>
            </Show>

            <Show when=move || section == SettingsSection::Muted>
                <SettingsPeople which=Which::Muted/>
            </Show>

            <Show when=move || section == SettingsSection::Blocked>
                <SettingsPeople which=Which::Blocked/>
            </Show>

            <Show when=move || section == SettingsSection::DomainBlocks>
                <Note class="text-sm opacity-70">
                    "This instance serves domain blocks, but this app has no screen for them yet."
                </Note>
            </Show>

            <Show when=move || section == SettingsSection::Lists>
                <Note class="text-sm opacity-70">
                    "Lists are managed on the "<a class="link link-hover" href="/lists">"Lists page"</a>"."
                </Note>
            </Show>

            <Show when=move || section == SettingsSection::FeaturedTags>
                <FeaturedTagsCard/>
            </Show>

            <Show when=move || section == SettingsSection::Sessions>
                <SessionsCard/>
            </Show>

            <Show when=move || section == SettingsSection::TwoFactor>
                <TwoFactorCard/>
            </Show>

            <Show when=move || section == SettingsSection::Export>
                <ExportCard/>
            </Show>

            <Show when=move || section == SettingsSection::Media>
                <MediaLibraryScreen/>
            </Show>

            <Show when=move || section == SettingsSection::Instance>
                <InstanceCard/>
                <Show when=move || sync_token.get()>
                    <SyncCard/>
                </Show>
                <FeedsCard/>
            </Show>
    }
}
