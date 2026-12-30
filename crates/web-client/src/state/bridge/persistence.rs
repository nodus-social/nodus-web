//! Schema-versioned browser cache backing [`nodus_client_sdk::Sdk`].
//!
//! Stores serialized SDK cache blobs in `localStorage` under an isolated prefix
//! (`nodus-sdk-cache:v1:`) so clearing or quota recovery never touches auth or
//! session records. Falls back to an in-memory map when `localStorage` is
//! unavailable (SSR, private windows, or denied storage).

use std::cell::RefCell;
use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nodus_client_sdk::{CacheKey, Persistence, PersistenceError, VersionedPersistence};

const PREFIX: &str = "nodus-sdk-cache:v1:";
/// Bumped to 2 to drop cached timelines written before accounts carried a remote
/// avatar fallback (their statuses could hold `/media/default-avatar.png`).
/// `VersionedPersistence` evicts an older envelope on first read; the key prefix stays
/// stable so cache clearing and quota recovery keep one namespace.
const SCHEMA_VERSION: u16 = 2;
const DEFAULT_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// Browser `localStorage` adapter with an in-memory fallback and isolated key prefix.
#[derive(Debug, Default)]
pub struct BrowserPersistence {
    fallback: RefCell<HashMap<String, Vec<u8>>>,
}

impl BrowserPersistence {
    /// Creates a new browser persistence adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn prefixed(key: &CacheKey) -> String {
        format!("{PREFIX}{}", key.as_str())
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    /// Removes only keys written by this cache adapter (never auth/session keys).
    fn clear_prefixed(storage: &web_sys::Storage) {
        let Ok(len) = storage.length() else {
            return;
        };
        let mut doomed = Vec::new();
        for idx in 0..len {
            if let Ok(Some(name)) = storage.key(idx) {
                if name.starts_with(PREFIX) {
                    doomed.push(name);
                }
            }
        }
        for name in doomed {
            let _ = storage.remove_item(&name);
        }
    }
}

impl Persistence for BrowserPersistence {
    async fn load(&self, key: &CacheKey) -> Result<Option<Vec<u8>>, PersistenceError> {
        let full_key = Self::prefixed(key);
        if let Some(storage) = Self::storage() {
            if let Ok(Some(encoded)) = storage.get_item(&full_key) {
                if let Ok(bytes) = STANDARD.decode(encoded.as_bytes()) {
                    return Ok(Some(bytes));
                }
                let _ = storage.remove_item(&full_key);
                return Ok(None);
            }
        }
        Ok(self.fallback.borrow().get(&full_key).cloned())
    }

    async fn store(&self, key: &CacheKey, value: Vec<u8>) -> Result<(), PersistenceError> {
        let full_key = Self::prefixed(key);
        let encoded = STANDARD.encode(&value);
        if let Some(storage) = Self::storage() {
            if storage.set_item(&full_key, &encoded).is_ok() {
                self.fallback.borrow_mut().remove(&full_key);
                return Ok(());
            }
            // Quota likely exceeded: evict only our cache namespace and retry once.
            Self::clear_prefixed(&storage);
            if storage.set_item(&full_key, &encoded).is_ok() {
                self.fallback.borrow_mut().remove(&full_key);
                return Ok(());
            }
        }
        self.fallback.borrow_mut().insert(full_key, value);
        Ok(())
    }

    async fn remove(&self, key: &CacheKey) -> Result<(), PersistenceError> {
        let full_key = Self::prefixed(key);
        if let Some(storage) = Self::storage() {
            let _ = storage.remove_item(&full_key);
        }
        self.fallback.borrow_mut().remove(&full_key);
        Ok(())
    }

    async fn clear(&self) -> Result<(), PersistenceError> {
        if let Some(storage) = Self::storage() {
            Self::clear_prefixed(&storage);
        }
        self.fallback.borrow_mut().clear();
        Ok(())
    }
}

/// Versioned, TTL-aware persistence alias used by [`super::WebSdk`].
pub type WebPersistence = VersionedPersistence<BrowserPersistence>;

/// Builds the default schema-versioned browser cache.
#[must_use]
pub fn web_persistence() -> WebPersistence {
    VersionedPersistence::new(
        BrowserPersistence::new(),
        SCHEMA_VERSION,
        Some(DEFAULT_TTL_MS),
        crate::platform::clock::now_ms,
    )
}

#[cfg(test)]
mod tests {
    use core::future::Future;
    use core::pin::pin;
    use core::task::{Context, Poll, Waker};

    use nodus_client_sdk::{CacheEnvelope, CacheKey};

    use super::*;

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let mut context = Context::from_waker(Waker::noop());
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => output,
            Poll::Pending => panic!("the browser cache adapter never pends"),
        }
    }

    #[test]
    fn schema_version_two_ignores_old_entries_and_writes_new_ones() {
        let key = CacheKey::Drafts {
            host: "persistence-test.invalid".to_owned(),
            account_id: "acct-1".to_owned(),
        };
        let old_entry = CacheEnvelope {
            schema_version: SCHEMA_VERSION - 1,
            stored_at_ms: crate::platform::clock::now_ms(),
            ttl_ms: Some(DEFAULT_TTL_MS),
            payload: b"stale".to_vec(),
        };
        let old_bytes = serde_json::to_vec(&old_entry).expect("old envelope serialises");
        let cache = web_persistence();
        block_on(async {
            cache
                .inner()
                .store(&key, old_bytes)
                .await
                .expect("old envelope stores");
            assert_eq!(
                cache.load(&key).await.expect("load succeeds"),
                None,
                "a cache entry from the previous schema must be ignored"
            );
            cache
                .store(&key, b"fresh".to_vec())
                .await
                .expect("new entry stores");
            assert_eq!(
                cache.load(&key).await.expect("load succeeds"),
                Some(b"fresh".to_vec()),
                "new entries use the current schema and round-trip"
            );
            cache.remove(&key).await.expect("cleanup succeeds");
        });
    }
}
