//! Groups: the list, the create form, and one group's posts, members and channels.
//!
//! The page bodies are handed everything they draw: the reads are the caller's, and the
//! verbs arrive as callbacks so the same tree paints on the server (inert) and in the
//! browser (live).

pub mod detail;
pub mod list;

pub use detail::{GroupChannelsState, GroupDetailPage, GroupMembersState, GroupPostState};
pub use list::{GroupCreateForm, GroupsPage};

use nodus_client_core::model::{GroupRole, GroupVisibility};

/// The human label for a group's visibility.
#[must_use]
pub const fn visibility_label(visibility: GroupVisibility) -> &'static str {
    match visibility {
        GroupVisibility::Public => "Public",
        GroupVisibility::Private => "Private",
    }
}

/// The human label for a member role.
#[must_use]
pub const fn role_label(role: GroupRole) -> &'static str {
    match role {
        GroupRole::Owner => "Owner",
        GroupRole::Admin => "Admin",
        GroupRole::Member => "Member",
    }
}

/// Roles an owner may assign (ownership is never granted via the role picker).
pub const ASSIGNABLE_ROLES: [GroupRole; 2] = [GroupRole::Member, GroupRole::Admin];

/// Parses a role select's value, defaulting to the least privileged role.
#[must_use]
pub fn role_from_wire(value: &str) -> GroupRole {
    GroupRole::from_wire(value).unwrap_or(GroupRole::Member)
}

/// Keeps a submit from reloading the page, on the target that has a page to reload.
pub(super) fn stop_submit(event: &leptos::ev::SubmitEvent) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = event;
    #[cfg(target_arch = "wasm32")]
    event.prevent_default();
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn labels_spell_the_wire_values_the_contract_names() {
        assert_eq!(visibility_label(GroupVisibility::Public), "Public");
        assert_eq!(visibility_label(GroupVisibility::Private), "Private");
        assert_eq!(role_label(GroupRole::Owner), "Owner");
        assert_eq!(role_label(GroupRole::Admin), "Admin");
        assert_eq!(role_label(GroupRole::Member), "Member");
        assert_eq!(role_from_wire("admin"), GroupRole::Admin);
        assert_eq!(role_from_wire("unknown"), GroupRole::Member);
        assert!(!ASSIGNABLE_ROLES.contains(&GroupRole::Owner));
        assert_eq!(ASSIGNABLE_ROLES, [GroupRole::Member, GroupRole::Admin]);
    }
}
