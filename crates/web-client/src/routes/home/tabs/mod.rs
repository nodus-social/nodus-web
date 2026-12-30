//! The timelines this reader can read, under the composer.
//!
//! The strip itself is shared (`nodus_ui::components::timeline_tabs`) so the server
//! paints the same links the client offers; what stays here is that a click is a
//! client-side navigation.

use leptos::prelude::*;
use nodus_ui::components::timeline_tabs::{TimelineLink, TimelineTabs};

use crate::router::{self, Route};

/// The timeline strip.
#[component]
pub fn PrimaryTabs() -> impl IntoView {
    let route = router::route();
    let links = Signal::derive(|| {
        vec![
            link(Route::Home, "Home"),
            link(Route::Local, "Local"),
            link(Route::Federated, "Federated"),
        ]
    });

    view! {
        <TimelineTabs
            active=Signal::derive(move || route.get().path())
            links=links
            on_navigate=Callback::new(|path: String| router::navigate(Route::from_path(&path)))
        />
    }
}

/// One timeline as the shared strip wants it.
fn link(route: Route, label: &str) -> TimelineLink {
    TimelineLink {
        label: label.to_owned(),
        href: route.path(),
    }
}
