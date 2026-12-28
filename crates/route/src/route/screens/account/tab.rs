//! Which list the profile header is showing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Posts,
    Media,
    Followers,
    Following,
}

impl Tab {
    pub(super) const ALL: [Self; 4] = [Self::Posts, Self::Media, Self::Followers, Self::Following];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Posts => "Posts",
            Self::Media => "Media",
            Self::Followers => "Followers",
            Self::Following => "Following",
        }
    }

    pub(super) fn from_profile_tab(tab: nodus_web::shared::router::ProfileTab) -> Self {
        match tab {
            nodus_web::shared::router::ProfileTab::Posts => Self::Posts,
            nodus_web::shared::router::ProfileTab::Media => Self::Media,
            nodus_web::shared::router::ProfileTab::Followers => Self::Followers,
            nodus_web::shared::router::ProfileTab::Following => Self::Following,
        }
    }

    pub(super) fn suffix(self) -> &'static str {
        match self {
            Self::Posts => "",
            Self::Media => "/media",
            Self::Followers => "/followers",
            Self::Following => "/following",
        }
    }
}
