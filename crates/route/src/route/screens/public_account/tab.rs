//! The visitor profile's tab vocabulary.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Posts,
    Followers,
    Following,
}

impl Tab {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Posts => "Posts",
            Self::Followers => "Followers",
            Self::Following => "Following",
        }
    }

    pub(super) fn of(label: &str) -> Self {
        match label {
            "Followers" => Self::Followers,
            "Following" => Self::Following,
            _ => Self::Posts,
        }
    }
}
