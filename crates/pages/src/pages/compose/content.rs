//! Whether a draft has anything the instance will publish.
//!
//! A status may carry only media or only a poll: the instance accepts an empty body then,
//! so a composer that checked the text alone blocked a picture-only post.

/// Whether these draft texts and attachments make a post.
///
/// `texts` are the body and any thread pages as typed; `has_media` says at least one
/// upload or drive attachment is on the draft; `has_poll` says the poll editor holds
/// choices the instance accepts.
#[must_use]
pub fn has_content<S: AsRef<str>>(texts: &[S], has_media: bool, has_poll: bool) -> bool {
    has_media || has_poll || texts.iter().any(|text| !text.as_ref().trim().is_empty())
}

#[cfg(test)]
mod tests;
