use leptos::prelude::*;

use super::{SignInPage, SignInPageWithRegistration};

fn page() -> impl IntoView {
    view! {
        <SignInPage
            host=Signal::stored(String::new())
            token=Signal::stored(String::new())
            authorizing=Signal::stored(false)
            pasting=Signal::stored(false)
            authorize_error=Signal::stored(None::<String>)
            token_error=Signal::stored(None::<String>)
            startup_error=Signal::stored(None::<String>)
            local_host=Some("instance.test".to_owned())
        />
    }
}

fn wrapped(create_account: Option<bool>) -> impl IntoView {
    view! {
        <SignInPageWithRegistration
            host=Signal::stored(String::new())
            token=Signal::stored(String::new())
            authorizing=Signal::stored(false)
            pasting=Signal::stored(false)
            authorize_error=Signal::stored(None::<String>)
            token_error=Signal::stored(None::<String>)
            startup_error=Signal::stored(None::<String>)
            local_host=Some("instance.test".to_owned())
            create_account=create_account.map(Signal::stored)
        />
    }
}

#[test]
fn the_bare_sign_in_page_hides_registration_without_an_answer() {
    let html = Owner::new().with(|| page().to_html());

    assert!(!html.contains("Create account"), "{html}");
    assert!(!html.contains("/auth/register"), "{html}");
    assert!(html.contains("Forgot password?"), "{html}");
}

#[test]
fn the_wrapper_shows_create_account_only_when_registrations_are_open() {
    let open = Owner::new().with(|| wrapped(Some(true)).to_html());
    assert!(open.contains("Create account"), "{open}");
    assert!(
        open.contains("href=\"/auth/register?return_to=/sign-in\""),
        "{open}"
    );

    let closed = Owner::new().with(|| wrapped(Some(false)).to_html());
    assert!(!closed.contains("Create account"), "{closed}");
    assert!(closed.contains("Forgot password?"), "{closed}");

    let unanswered = Owner::new().with(|| wrapped(None).to_html());
    assert!(!unanswered.contains("Create account"), "{unanswered}");
}
