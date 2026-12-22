//! The signed-in account's data export.
//!
//! `GET /api/v1/accounts/{id}/export` answers one JSON document on the account's own
//! instance and requires `read:accounts`. It is a request rather than a link: an anchor
//! cannot set an `Authorization` header, and a path relative to this page would send a
//! remote account's token to whichever host serves the app. The bytes are handed to the
//! browser as a file once the instance answers.

use nodus_mastodon::BrowserInstance;

use super::{instance_transport, with_sdk};
use crate::platform::download::save_bytes;

/// The name the browser saves the export under.
const FILENAME: &str = "nodus-export.json";

/// The export URL on the account's own instance.
fn export_url(transport: &BrowserInstance, account_id: &str) -> Result<url::Url, String> {
    transport
        .url_segments(&["api", "v1", "accounts", account_id, "export"])
        .map_err(|error| error.to_string())
}

/// Fetches the signed-in account's export and hands it to the browser as a file.
pub async fn download() -> Result<(), String> {
    let transport =
        instance_transport().ok_or_else(|| "Sign in to download your data.".to_owned())?;
    let account_id = with_sdk(|sdk| sdk.state().session.get().map(|session| session.account_id))
        .ok_or_else(|| "Sign in to download your data.".to_owned())?;
    let bytes = transport
        .fetch_bytes(transport.get(export_url(&transport, &account_id)?))
        .await
        .map_err(|error| error.to_string())?;
    save_bytes(&bytes, FILENAME)
}

#[cfg(test)]
mod tests {
    use nodus_mastodon::Instance;

    use super::*;

    fn transport(base: &str) -> BrowserInstance {
        BrowserInstance::new(
            &Instance::parse(base).expect("a valid instance"),
            "secret-token",
        )
    }

    #[test]
    fn the_export_url_is_on_the_accounts_instance() {
        let url = export_url(&transport("https://other.example"), "42")
            .expect("the export endpoint resolves against the account's instance");
        assert_eq!(
            url.as_str(),
            "https://other.example/api/v1/accounts/42/export"
        );
    }

    #[test]
    fn the_export_url_keeps_an_instance_served_under_a_path() {
        let url = export_url(&transport("https://other.example/sub/"), "42")
            .expect("the export endpoint resolves against the account's instance");
        assert_eq!(
            url.as_str(),
            "https://other.example/sub/api/v1/accounts/42/export"
        );
    }
}
