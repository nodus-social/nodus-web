//! Session persistence and re-login cleanup regressions.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::{Session, Sessions};
use crate::protocol::Protocol;

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nodus-web-sessions-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn session(host: &str, account_id: &str, token: &str) -> Session {
    Session {
        host: host.to_owned(),
        token: token.to_owned(),
        account_id: account_id.to_owned(),
        acct: format!("user{account_id}@{host}"),
        protocol: Protocol::Mastodon,
        display_name: String::new(),
        avatar: String::new(),
        admin: Some(false),
        style: None,
    }
}

fn stored(path: &std::path::Path) -> HashMap<String, Session> {
    serde_json::from_slice(&std::fs::read(path).expect("read sessions"))
        .expect("sessions file is valid JSON")
}

#[cfg(unix)]
fn mode_of(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

#[test]
fn sessions_file_is_private_and_replaced_atomically() {
    let dir = temp_dir();
    let path = dir.join("sessions.json");
    std::fs::write(&path, b"{}").expect("seed file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))
            .expect("seed permissive mode");
    }

    let sessions = Sessions::load(Some(path.clone()));
    #[cfg(unix)]
    assert_eq!(
        mode_of(&path),
        0o600,
        "loading an existing file must tighten a pre-upgrade 0644 file"
    );
    let id = sessions.insert(session("mastodon.test", "1", "secret-token"));

    #[cfg(unix)]
    assert_eq!(
        mode_of(&path),
        0o600,
        "the OAuth token file must stay private"
    );
    let stored = stored(&path);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored.get(&id).expect("new session").token, "secret-token");
    let entries = std::fs::read_dir(&dir).expect("read temp dir").count();
    assert_eq!(entries, 1, "atomic replacement leaves no temp file behind");
    std::fs::remove_dir_all(&dir).expect("clean temp dir");
}

#[test]
fn concurrent_session_updates_leave_a_readable_file() {
    let dir = temp_dir();
    let path = dir.join("sessions.json");
    let sessions = Arc::new(Sessions::load(Some(path.clone())));
    let mut handles = Vec::new();
    for worker in 0..4 {
        let sessions = Arc::clone(&sessions);
        handles.push(std::thread::spawn(move || {
            for index in 0..5 {
                let account_id = format!("{worker}-{index}");
                sessions.insert(session("mastodon.test", &account_id, "token"));
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker thread");
    }
    assert_eq!(stored(&path).len(), 20);
    std::fs::remove_dir_all(&dir).expect("clean temp dir");
}

#[test]
fn re_login_replaces_the_previous_session_without_leaking_entries() {
    let dir = temp_dir();
    let path = dir.join("sessions.json");
    let sessions = Sessions::load(Some(path.clone()));
    let old = sessions.insert(session("mastodon.test", "1", "old-token"));
    let new = sessions.replace(Some(&old), session("mastodon.test", "1", "new-token"));

    assert!(
        sessions.get(&old).is_none(),
        "the prior cookie must stop resolving"
    );
    assert_eq!(sessions.get(&new).expect("new session").token, "new-token");
    let stored = stored(&path);
    assert_eq!(
        stored.len(),
        1,
        "re-login must not keep the old token on disk"
    );
    assert!(stored.contains_key(&new));
    std::fs::remove_dir_all(&dir).expect("clean temp dir");
}

#[test]
fn a_re_login_without_a_cookie_still_replaces_the_accounts_old_session() {
    let sessions = Sessions::load(None);
    let old = sessions.insert(session("mastodon.test", "1", "old-token"));
    let new = sessions.replace(None, session("mastodon.test", "1", "new-token"));

    assert!(sessions.get(&old).is_none());
    assert!(sessions.get(&new).is_some());
}

#[test]
fn a_re_login_removes_the_presented_cookie_even_for_another_account() {
    let sessions = Sessions::load(None);
    let other = sessions.insert(session("mastodon.test", "other", "other-token"));
    let old = sessions.insert(session("mastodon.test", "1", "old-token"));
    let new = sessions.replace(Some(&other), session("mastodon.test", "2", "new-token"));

    assert!(sessions.get(&other).is_none());
    assert!(
        sessions.get(&old).is_some(),
        "another account's live session is untouched"
    );
    assert!(sessions.get(&new).is_some());
}

#[test]
fn a_failed_write_still_keeps_the_session_in_memory() {
    let dir = temp_dir();
    let path = dir.join("missing").join("sessions.json");
    let sessions = Sessions::load(Some(path));
    let id = sessions.insert(session("mastodon.test", "1", "token"));

    assert_eq!(sessions.get(&id).expect("in-memory session").token, "token");
    std::fs::remove_dir_all(&dir).expect("clean temp dir");
}
