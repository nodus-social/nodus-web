use super::super::pending::{Pending, Purpose};
use super::super::{ADMIN_SCOPES, SCOPES, scopes_for};
use super::token_exchange_form;

fn sample_pending(purpose: Purpose) -> Pending {
    Pending {
        host: "mastodon.example".to_owned(),
        client_id: "client-id".to_owned(),
        client_secret: "client-secret".to_owned(),
        verifier: "verifier-value".to_owned(),
        state: "state-value".to_owned(),
        redirect_uri: "https://nodus.example/oauth/callback".to_owned(),
        purpose,
        account_id: if purpose == Purpose::Admin {
            "account-1".to_owned()
        } else {
            String::new()
        },
        return_to: if purpose == Purpose::Admin {
            "/moderation/reports".to_owned()
        } else {
            String::new()
        },
    }
}

#[test]
fn admin_exchange_form_requests_admin_scopes() {
    let pending = sample_pending(Purpose::Admin);
    let form = token_exchange_form(&pending, "auth-code", scopes_for(pending.purpose));
    assert!(form.contains(&("scope", ADMIN_SCOPES)));
}

#[test]
fn sign_in_exchange_form_requests_standard_scopes() {
    let pending = sample_pending(Purpose::SignIn);
    let form = token_exchange_form(&pending, "auth-code", scopes_for(pending.purpose));
    assert!(form.contains(&("scope", SCOPES)));
}

#[test]
fn push_upgrade_exchange_form_requests_standard_scopes_including_push() {
    let pending = sample_pending(Purpose::PushUpgrade);
    let form = token_exchange_form(&pending, "auth-code", scopes_for(pending.purpose));
    assert!(form.contains(&("scope", SCOPES)));
    assert!(SCOPES.split(' ').any(|scope| scope == "push"));
}
