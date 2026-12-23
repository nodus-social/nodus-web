//! The editor handles are visible and usable only while customization mode is on.

use leptos::prelude::*;

use crate::session_style::{
    LibraryPicture, ModuleKind, ModuleRail, NavLayout, PlacedModule, SessionStyle, StyleEditor,
};

fn editor(active: bool) -> StyleEditor {
    StyleEditor::new(
        RwSignal::new(SessionStyle::default()),
        RwSignal::new(active),
    )
}

fn sidebar_module(active: bool) -> String {
    Owner::new().with(|| {
        view! {
            <super::SidebarModule
                kind=ModuleKind::LiveFeed
                items=Signal::stored(Vec::<super::SidebarItem>::new())
                editor=Some(editor(active))
            />
        }
        .to_html()
    })
}

fn module_tray(active: bool) -> String {
    Owner::new().with(|| {
        view! {
            <super::ModuleTray
                layout=Signal::stored(Vec::<PlacedModule>::new())
                nav=Signal::stored(NavLayout::default())
                staff_rail=Signal::stored(ModuleRail::Left)
                has_staff=false
                editor=Some(editor(active))
            />
        }
        .to_html()
    })
}

fn media_tray(active: bool) -> String {
    Owner::new().with(|| {
        view! {
            <super::MediaTray
                pictures=Signal::stored(vec![LibraryPicture {
                    id: String::from("1"),
                    media_url: None,
                    name: String::from("cat.png"),
                    thumbnail: String::from("blob:cat"),
                }])
                status=Signal::stored(None::<String>)
                editor=Some(editor(active))
            />
        }
        .to_html()
    })
}

#[test]
fn a_rail_card_is_draggable_only_while_editing() {
    let reading = sidebar_module(false);
    assert!(!reading.contains("draggable=\"true\""), "{reading}");

    let editing = sidebar_module(true);
    assert!(editing.contains("draggable=\"true\""), "{editing}");
}

#[test]
fn the_module_tray_is_inert_without_an_active_editor() {
    let reading = module_tray(false);
    assert!(!reading.contains("draggable=\"true\""), "{reading}");
    assert!(
        reading.contains("disabled"),
        "the tray's verbs must stay disabled while editing is off: {reading}"
    );

    let editing = module_tray(true);
    assert!(editing.contains("draggable=\"true\""), "{editing}");
}

#[test]
fn media_tray_pictures_are_draggable_only_while_editing() {
    let reading = media_tray(false);
    assert!(!reading.contains("draggable=\"true\""), "{reading}");

    let editing = media_tray(true);
    assert!(editing.contains("draggable=\"true\""), "{editing}");
}
