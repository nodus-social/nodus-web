//! Buffer-local deduplication of boosts of the same post.
//!
//! A home timeline buffer can contain several boost wrappers pointing at one original post.
//! Rather than painting the same post once per booster, the buffer is collapsed to the
//! newest boost wrapper and the other boosters are carried beside it as group metadata so
//! the card can show "Boosted by N people" and expand to the list.

use std::collections::HashMap;
use std::sync::Arc;

use nodus_client_core::model::{Account, Status};

/// One account's boost of a post, as seen in the timeline buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct Booster {
    pub account: Account,
    pub status_id: String,
    pub created_at: String,
}

/// The boosters of one original post inside the current buffer, newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoostGroup {
    pub members: Vec<Booster>,
}

impl BoostGroup {
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    #[must_use]
    pub fn is_multi(&self) -> bool {
        self.members.len() > 1
    }
}

/// Group metadata for the statuses in one rendered buffer, keyed by original status id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoostGroups(Arc<HashMap<String, BoostGroup>>);

impl BoostGroups {
    #[must_use]
    pub fn get(&self, original_id: &str) -> Option<&BoostGroup> {
        self.0.get(original_id)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A rendered buffer: the statuses to paint plus the boost groups their cards can read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BufferedStatuses {
    pub items: Vec<Status>,
    pub groups: BoostGroups,
}

fn original_id(status: &Status) -> &str {
    status
        .reblog
        .as_deref()
        .map_or(status.id.as_str(), |original| original.id.as_str())
}

fn status_key(status: &Status) -> (i64, &str) {
    (
        crate::unix_millis(&status.created_at).unwrap_or(0),
        status.id.as_str(),
    )
}

fn newest_first(left: &Status, right: &Status) -> std::cmp::Ordering {
    status_key(right).cmp(&status_key(left))
}

/// Collapses boost wrappers of the same original within a buffer.
///
/// The newest boost wrapper is kept (its timestamp is the card's boost time), duplicate
/// wrappers and a separately fetched original are dropped, and groups with more than one
/// distinct booster carry their member list for the expandable attribution line.
#[must_use]
pub fn dedupe_boosted_statuses(items: &[Status]) -> BufferedStatuses {
    let mut by_original: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, status) in items.iter().enumerate() {
        by_original
            .entry(original_id(status).to_owned())
            .or_default()
            .push(index);
    }

    let mut emitted = vec![false; items.len()];
    let mut output = Vec::new();
    let mut groups: HashMap<String, BoostGroup> = HashMap::new();

    for index in 0..items.len() {
        if emitted[index] {
            continue;
        }
        let key = original_id(&items[index]).to_owned();
        let indices = &by_original[&key];
        for &deeper in indices {
            emitted[deeper] = true;
        }
        if indices.len() == 1 {
            output.push(items[index].clone());
            continue;
        }

        let mut boosts: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&entry| items[entry].reblog.is_some())
            .collect();
        boosts.sort_by(|&left, &right| newest_first(&items[left], &items[right]));

        let representative = if let Some(&latest) = boosts.first() {
            latest
        } else {
            let mut all = indices.clone();
            all.sort_by(|&left, &right| newest_first(&items[left], &items[right]));
            all[0]
        };
        emitted[representative] = true;

        let mut members_by_account: HashMap<String, Booster> = HashMap::new();
        for &boost_index in &boosts {
            let status = &items[boost_index];
            let booster = Booster {
                account: status.account.clone(),
                status_id: status.id.clone(),
                created_at: status.created_at.clone(),
            };
            members_by_account
                .entry(status.account.id.clone())
                .and_modify(|held| {
                    if (booster.created_at.as_str(), booster.status_id.as_str())
                        > (held.created_at.as_str(), held.status_id.as_str())
                    {
                        *held = booster.clone();
                    }
                })
                .or_insert(booster);
        }
        let mut members: Vec<Booster> = members_by_account.into_values().collect();
        members.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.status_id.cmp(&left.status_id))
        });
        if !members.is_empty() {
            groups.insert(key, BoostGroup { members });
        }
        output.push(items[representative].clone());
    }

    // The server returns timelines newest-first. Re-establish that order after collapsing
    // groups so choosing the newest wrapper for a group can never move an older post above
    // a newer one (or leave a direct post out of order when boosts surround it).
    output.sort_by(newest_first);

    BufferedStatuses {
        items: output,
        groups: BoostGroups(Arc::new(groups)),
    }
}

#[cfg(test)]
mod tests {
    use super::dedupe_boosted_statuses;
    use nodus_client_core::model::{Account, Status, Visibility};

    fn account(id: &str, acct: &str) -> Account {
        Account {
            id: id.to_owned(),
            acct: acct.to_owned(),
            display_name: acct.to_owned(),
            note: String::new(),
            avatar: String::new(),
            avatar_meta: None,
            created_at: None,
            language: None,
            location: None,
            birthday: None,
            avatar_blurhash: None,
            banner_blurhash: None,
            header: String::new(),
            header_meta: None,
            bot: false,
            locked: false,
            followers_count: 0,
            following_count: 0,
            statuses_count: 0,
            last_status_at: None,
            discoverable: None,
            indexable: None,
            noindex: None,
            fields: Vec::new(),
            also_known_as: Vec::new(),
            moved_to: None,
            emojis: Vec::new(),
            roles: Vec::new(),
            avatar_decorations: Vec::new(),
            is_cat: false,
            online_status: None,
            followers_visibility: None,
            following_visibility: None,
        }
    }

    fn status(id: &str, created_at: &str, author: &Account, reblog: Option<Status>) -> Status {
        Status {
            id: id.to_owned(),
            created_at: created_at.to_owned(),
            content: format!("post {id}"),
            visibility: Visibility::Public,
            account: author.clone(),
            favourites_count: 0,
            reblogs_count: 0,
            replies_count: 0,
            favourited: false,
            reblogged: false,
            bookmarked: false,
            reblog: reblog.map(Box::new),
            quote: None,
            in_reply_to_id: None,
            group_id: None,
            emojis: Vec::new(),
            url: None,
            sensitive: false,
            spoiler_text: String::new(),
            language: None,
            content_format: None,
            content_source: None,
            media_attachments: Vec::new(),
            mentions: Vec::new(),
            tags: Vec::new(),
            poll: None,
            edited_at: None,
            pinned: None,
            card: None,
            reactions: Vec::new(),
            viewer_reaction: None,
            place: None,
            event: None,
        }
    }

    fn original(author: &Account) -> Status {
        status("orig", "2026-01-01T10:00:00Z", author, None)
    }

    #[test]
    fn buffer_collapses_multiple_boost_wrappers_to_newest_and_lists_boosters() {
        let orig_author = account("author", "author@remote.test");
        let alice = account("alice", "alice@remote.test");
        let bob = account("bob", "bob@remote.test");
        let original = original(&orig_author);
        let older = status(
            "boost-older",
            "2026-01-01T12:00:00Z",
            &alice,
            Some(original.clone()),
        );
        let newer = status(
            "boost-newer",
            "2026-01-01T13:00:00Z",
            &bob,
            Some(original.clone()),
        );
        let other = status("other", "2026-01-01T11:00:00Z", &alice, None);
        let grouped = dedupe_boosted_statuses(&[newer, other.clone(), older]);
        assert_eq!(
            grouped
                .items
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["boost-newer", "other"],
            "the newest boost wrapper represents the group"
        );
        let group = grouped.groups.get("orig").expect("group metadata");
        assert_eq!(group.len(), 2);
        assert_eq!(group.members[0].account.acct, "bob@remote.test");
        assert_eq!(group.members[1].account.acct, "alice@remote.test");
    }

    #[test]
    fn buffer_keeps_one_member_for_single_boost_and_deduplicates_same_booster() {
        let orig_author = account("author", "author@remote.test");
        let alice = account("alice", "alice@remote.test");
        let original = original(&orig_author);
        let older = status(
            "boost-1",
            "2026-01-01T12:00:00Z",
            &alice,
            Some(original.clone()),
        );
        let newer = status("boost-2", "2026-01-01T13:00:00Z", &alice, Some(original));
        let grouped = dedupe_boosted_statuses(&[newer, older]);
        assert_eq!(grouped.items.len(), 1);
        let group = grouped.groups.get("orig").expect("single group");
        assert_eq!(group.len(), 1);
        assert_eq!(group.members[0].status_id, "boost-2");
    }
}
