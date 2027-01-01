//! Groups a flat replies page into the conversation branches under a focal post.

use std::collections::{HashMap, HashSet};

use nodus_client_core::model::Status;

/// One reply and the replies below it in the same branch.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplyBranch {
    pub status: Status,
    pub children: Vec<ReplyBranch>,
    /// Every descendant in this branch, not counting the branch's own status.
    pub descendants: usize,
}

/// Builds the reply forest for `replies`, rooted at `focal_id`.
///
/// Siblings keep the order the server returned. A reply whose parent is not in this page
/// (for example because the parent is on an older page) stays a top-level branch instead
/// of disappearing. Cycles are broken defensively.
#[must_use]
pub fn reply_forest(replies: &[Status], focal_id: &str) -> Vec<ReplyBranch> {
    if replies.is_empty() {
        return Vec::new();
    }
    let index: HashMap<&str, usize> = replies
        .iter()
        .enumerate()
        .map(|(position, status)| (status.id.as_str(), position))
        .collect();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (position, status) in replies.iter().enumerate() {
        match status.in_reply_to_id.as_deref() {
            Some(parent) if parent != focal_id => match index.get(parent).copied() {
                Some(parent_position) if parent_position != position => {
                    children.entry(parent_position).or_default().push(position);
                }
                _ => roots.push(position),
            },
            _ => roots.push(position),
        }
    }
    let mut visiting = HashSet::new();
    roots
        .into_iter()
        .map(|position| build(replies, &children, position, &mut visiting))
        .collect()
}

fn build(
    replies: &[Status],
    children: &HashMap<usize, Vec<usize>>,
    position: usize,
    visiting: &mut HashSet<usize>,
) -> ReplyBranch {
    if !visiting.insert(position) {
        return ReplyBranch {
            status: replies[position].clone(),
            children: Vec::new(),
            descendants: 0,
        };
    }
    let mut branches = Vec::new();
    let mut descendants = 0usize;
    if let Some(nested) = children.get(&position) {
        for &child in nested {
            if visiting.contains(&child) {
                continue;
            }
            let branch = build(replies, children, child, visiting);
            descendants = descendants
                .saturating_add(1)
                .saturating_add(branch.descendants);
            branches.push(branch);
        }
    }
    visiting.remove(&position);
    ReplyBranch {
        status: replies[position].clone(),
        children: branches,
        descendants,
    }
}

/// Counts every status in a forest.
#[must_use]
pub fn forest_len(forest: &[ReplyBranch]) -> usize {
    forest
        .iter()
        .map(|branch| 1usize.saturating_add(branch.descendants))
        .sum()
}

/// Flattens a forest in display order for scroll-anchor comparisons.
#[must_use]
pub fn flatten_forest(forest: &[ReplyBranch]) -> Vec<Status> {
    fn push(branch: &ReplyBranch, out: &mut Vec<Status>) {
        out.push(branch.status.clone());
        for child in &branch.children {
            push(child, out);
        }
    }
    let mut out = Vec::new();
    for branch in forest {
        push(branch, &mut out);
    }
    out
}
