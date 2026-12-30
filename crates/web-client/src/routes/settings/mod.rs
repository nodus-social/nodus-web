//! Settings: the instance this browser holds a session for, and sign-out.

use leptos::prelude::*;
use nodus_pages::Note;
use nodus_pages::pages::settings::appearance::LayoutEditorCard;
use nodus_pages::pages::settings::nav::SettingsSection;
use nodus_pages::pages::settings::two_factor::TwoFactorCard;

use crate::routes::settings::notifications::NotificationsCard;
use crate::state::bridge::{revision, with_sdk};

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
pub(crate) mod filters;
pub(crate) mod instance;
mod moderation;
mod notifications;
mod profile;
mod remote_timeline;
pub(crate) mod sensitive;
mod session;
mod sessions;
pub(crate) mod tags;
mod translation;

use accounts::AccountsCard;
use clock::ClockCard;
use export::ExportCard;
use filters::FiltersCard;
use instance::InstanceCard;
use media::MediaLibraryScreen;
use migration::MigrationCard;
use moderation::ModerationLinks;
use people::{SettingsPeople, Which};
use preferences::PreferencesCard;
use profile::{ProfileCard, SocialProfileCard};
use remote_timeline::RemoteTimelinesCard;
use sensitive::SensitiveCard;
use session::SessionCard;
use sessions::SessionsCard;
use tags::FeaturedTagsCard;
use translation::TranslationCard;

/// One settings section's body.
#[component]
pub fn SettingsBody(section: SettingsSection) -> impl IntoView {
    let revision = revision();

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
                <SocialProfileCard/>
                <ClockCard/>
                <SensitiveCard/>
            </Show>

            <Show when=move || section == SettingsSection::Appearance>
                <Note class="text-sm opacity-70">
                    "Appearance preferences here stay in this browser; they are not saved to your account."
                </Note>
                <LayoutEditorCard/>
                <RemoteTimelinesCard/>
                <TranslationCard/>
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
            </Show>
    }
}
