//! The phone's destinations that do not fit under the thumb.

use leptos::prelude::*;
use nodus_web::shared::router::{Route, SECTION_DEFAULT, SHELF_DEFAULT};

use crate::capabilities::{Capabilities, Surface, admits, serves};
use crate::components::icons::Icon;
use crate::components::shell::{BarTab, MorePage, SheetGroup};

fn groups(at: Option<&Capabilities>) -> Vec<SheetGroup> {
    let mut sections = vec![
        SheetGroup {
            title: "Browse".to_owned(),
            items: vec![
                BarTab::new("People", Icon::Users, Route::Directory.path()),
                BarTab::new(
                    "Saved",
                    Icon::Bookmark,
                    Route::Saved(SHELF_DEFAULT.to_owned()).path(),
                ),
                BarTab::new("Scheduled", Icon::Clock, Route::Scheduled.path()),
                BarTab::new("Lists", Icon::List, Route::Lists.path()),
                BarTab::new("Groups", Icon::Users, Route::Groups.path()),
            ],
        },
        SheetGroup {
            title: "Account".to_owned(),
            items: vec![
                BarTab::new("Compose", Icon::Pen, Route::Compose.path()),
                BarTab::new(
                    "Settings",
                    Icon::Settings,
                    Route::Settings(SECTION_DEFAULT.to_owned()).path(),
                ),
            ],
        },
    ];
    for section in &mut sections {
        section
            .items
            .retain(|item| Surface::of_path(&item.path).is_none_or(|surface| admits(at, surface)));
    }
    sections.retain(|section| !section.items.is_empty());
    sections
}

/// The destinations beyond the bar, with the section last opened kept visible.
#[component]
pub fn MoreScreen(
    path: String,
    #[prop(optional_no_strip)] on_navigate: Option<Callback<String>>,
) -> impl IntoView {
    let current = Signal::derive(move || path.clone());
    let at = serves();
    view! {
        {move || {
            let groups = groups(at.get().as_ref());
            view! { <MorePage current=current groups=groups on_navigate=on_navigate/> }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::provide_serves;

    #[test]
    fn groups_is_hidden_when_the_instance_does_not_serve_it() {
        let mastodon = Owner::new().with(|| {
            provide_serves(Signal::stored(Some(Capabilities::mastodon())));
            view! { <MoreScreen path="/more".to_owned()/> }.to_html()
        });
        assert!(!mastodon.contains("href=\"/groups\""), "{mastodon}");

        let nodus = Owner::new().with(|| {
            provide_serves(Signal::stored(Some(Capabilities::from_parts(
                "0.1.0",
                &["groups".to_owned()],
            ))));
            view! { <MoreScreen path="/more".to_owned()/> }.to_html()
        });
        assert!(nodus.contains("href=\"/groups\""), "{nodus}");
    }
}
