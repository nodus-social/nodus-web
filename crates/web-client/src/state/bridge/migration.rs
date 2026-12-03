//! Account migration over the session's REST transport.
//!
//! The SDK owns the endpoints and the refusal vocabulary; this module only turns its errors
//! into sentences the card can print. A `MigrationRefused` carries the server's own reason —
//! an unagreed target, an alias list already full — so it is shown as-is rather than wrapped
//! in a status line. A `404` or `501` on the whole surface is the instance saying it does not
//! serve migration at all, which is a different fact from a request that failed.

use nodus_client_core::actions::MigrationActions;
use nodus_client_core::model::{Account, AccountAlias};

use super::instance_transport;

/// Why a migration read or write did not land, in words the card can show.
///
/// The refusal is the server's sentence; the status is only used when the server did not
/// explain itself, so a reader never sees `422` where the instance named the problem.
fn explain(error: nodus_client_core::Error) -> String {
    match error {
        nodus_client_core::Error::MigrationRefused(refusal) => refusal.to_string(),
        nodus_client_core::Error::Status {
            status: 404 | 501, ..
        } => "This instance does not serve account migration.".to_owned(),
        error => error.to_string(),
    }
}

/// The aliases the signed-in profile publishes.
pub async fn aliases() -> Result<Vec<AccountAlias>, String> {
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    transport.aliases().await.map_err(explain)
}

/// Adds one account to the signed-in profile's alias list.
pub async fn add_alias(acct: &str) -> Result<AccountAlias, String> {
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    transport.add_alias(acct).await.map_err(explain)
}

/// Removes one alias by account id, or by actor URI for an unresolved alias.
pub async fn remove_alias(id: &str) -> Result<(), String> {
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    transport.remove_alias(id).await.map_err(explain)
}

/// Points the signed-in profile at `acct`, answering the account as the instance stored it.
pub async fn move_account(acct: &str) -> Result<Account, String> {
    let transport = instance_transport().ok_or_else(|| "Not signed in.".to_owned())?;
    transport.move_account(acct).await.map_err(explain)
}
