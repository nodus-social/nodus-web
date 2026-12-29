//! Blurhash placeholders.
//!
//! A status carries a short blurhash string. The `blurhash` crate decodes it to RGBA,
//! `image` encodes a tiny PNG, and the browser scales that PNG behind the real file.
//! Server and browser use the same path, so the placeholder does not change on mount.

use base64::Engine as _;
use image::{ImageBuffer, ImageFormat, RgbaImage};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

const PLACEHOLDER_SIZE: u32 = 12;
const CACHE_CAPACITY: usize = 512;

fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn decode_placeholder(hash: &str) -> Option<String> {
    let pixels = blurhash::decode(hash, PLACEHOLDER_SIZE, PLACEHOLDER_SIZE, 1.0).ok()?;
    let image: RgbaImage = ImageBuffer::from_raw(PLACEHOLDER_SIZE, PLACEHOLDER_SIZE, pixels)?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    Some(format!("url(\"data:image/png;base64,{encoded}\")"))
}

/// A CSS `background-image` value for a blurhash placeholder, or `None` when the
/// string is absent or malformed.
#[must_use]
pub fn placeholder(hash: &str) -> Option<String> {
    if hash.is_empty() {
        return None;
    }
    if let Some(hit) = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(hash)
        .cloned()
    {
        return hit;
    }
    let decoded = decode_placeholder(hash);
    let mut guard = cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.len() >= CACHE_CAPACITY {
        guard.clear();
    }
    guard.insert(hash.to_owned(), decoded.clone());
    decoded
}

/// The inline background declaration for one tile.
#[must_use]
pub fn placeholder_style(hash: &str) -> String {
    placeholder(hash).map_or_else(String::new, |image| {
        format!(
            "background-image: {image}; background-size: 100% 100%; \
             background-repeat: no-repeat; background-position: center;"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_hash_becomes_a_png_data_uri() {
        let style = placeholder_style("LEHV6nWB2yk8pyo0adR*.7kCMdnj");
        assert!(style.starts_with("background-image: url(\"data:image/png;base64,iVBOR"));
        assert!(style.contains("background-size: 100% 100%"));
        assert!(style.contains("background-repeat: no-repeat"));
    }

    #[test]
    fn repeat_lookups_hit_the_cache_and_invalid_hashes_return_none() {
        let hash = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";
        let first = placeholder(hash);
        let second = placeholder(hash);
        assert!(first.is_some());
        assert_eq!(first, second);
        let cached = cache()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(hash)
            .cloned();
        assert_eq!(cached, Some(first));
        assert!(placeholder("!!!!!!").is_none());
        assert!(placeholder("!!!!!!").is_none());
    }

    #[test]
    fn malformed_input_is_none_not_a_panic() {
        assert!(placeholder("").is_none());
        assert!(placeholder("!!!!!!").is_none());
    }
}
