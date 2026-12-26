//! Which list the profile header is showing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Posts,
    Followers,
    Following,
}

impl Tab {
    pub(super) const ALL: [Self; 3] = [Self::Posts, Self::Followers, Self::Following];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Posts => "Posts",
            Self::Followers => "Followers",
            Self::Following => "Following",
        }
    }

    pub(super) fn of(label: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|which| which.label() == label)
            .unwrap_or(Self::Posts)
    }
}
