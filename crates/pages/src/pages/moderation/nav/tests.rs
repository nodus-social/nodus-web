//! The sidebar's rules: one group per section, one current link per page.

use super::*;

fn render(section: Section, shown: Option<Signal<Vec<String>>>) -> String {
    Owner::new().with(|| {
        ModerationNav(ModerationNavProps {
            section: Signal::derive(move || section),
            shown,
            on_navigate: None,
        })
        .to_html()
    })
}

/// The sidebar paints groups in `ModerationGroup::ALL` order, so every section must belong
/// to exactly one of them: a missing group drops a working page from every server, and a
/// duplicate lists it twice.
#[test]
fn every_section_is_listed_under_exactly_one_group() {
    let mut grouped = Vec::new();
    for group in ModerationGroup::ALL {
        for section in Section::ALL
            .into_iter()
            .filter(|section| section.group() == group)
        {
            assert!(!grouped.contains(&section), "{section:?} is in two groups");
            grouped.push(section);
        }
    }
    assert_eq!(grouped.len(), Section::ALL.len());
    assert!(Section::ALL.iter().all(|section| grouped.contains(section)));
}

/// The old strip order is kept inside each group; only a group boundary moves a section.
#[test]
fn each_group_keeps_the_sections_in_their_old_order() {
    let listed = ModerationGroup::ALL
        .into_iter()
        .flat_map(|group| {
            Section::ALL
                .into_iter()
                .filter(move |section| section.group() == group)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        vec![
            Section::Reports,
            Section::Appeals,
            Section::Scans,
            Section::Media,
            Section::Rules,
            Section::Accounts,
            Section::Registrations,
            Section::Federation,
        ]
    );
}

#[test]
fn every_section_has_a_slug_that_round_trips() {
    for section in Section::ALL {
        assert_eq!(Section::of(section.slug()), section);
    }
    assert_eq!(Section::of("nodus"), Section::Reports);
}

/// The current page is claimed once, by the wide list. The disclosure names the same section
/// in its summary instead of carrying a second `aria-current`.
#[test]
fn every_moderation_page_marks_exactly_one_current_link() {
    for section in Section::ALL {
        let html = render(section, None);
        assert_eq!(
            html.matches("aria-current=\"page\"").count(),
            1,
            "{section:?} claims a current link more or less than once: {html}"
        );
        assert!(
            html.contains(&format!("href=\"/moderation/{}\"", section.slug())),
            "{section:?} is not linked: {html}"
        );
        assert!(
            html.contains(&format!("title=\"{}\"", section.hint())),
            "{section:?} lost its hint: {html}"
        );
    }
}

/// A section the instance does not advertise is not drawn, but the pages it does serve keep
/// their place: the group is a filter over `Section::ALL`, not a rewrite of it.
#[test]
fn a_section_missing_from_the_answer_is_not_linked() {
    let shown = Signal::derive(|| vec!["reports".to_owned(), "appeals".to_owned()]);
    let html = render(Section::Reports, Some(shown));
    assert!(html.contains("href=\"/moderation/reports\""));
    assert!(html.contains("href=\"/moderation/appeals\""));
    assert!(!html.contains("href=\"/moderation/scans\""));
    assert!(!html.contains("href=\"/moderation/accounts\""));
    assert_eq!(html.matches("aria-current=\"page\"").count(), 1);
}

/// Below the `xl` breakpoint the sidebar is hidden and the disclosure is the visible
/// control; the current section is in the summary so the reader does not have to open it.
#[test]
fn the_disclosure_names_the_current_section() {
    let html = render(Section::Scans, None);
    assert!(html.contains("Moderation sections"));
    assert!(html.contains(">Scans</span>"));
    assert!(html.contains("xl:hidden"));
    assert!(html.contains("hidden xl:sticky xl:top-4 xl:block"));
}
