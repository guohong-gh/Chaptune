use crate::model::{
    AuthCheck, AuthStatus, CredentialStatus, LibraryVideo, ResolvedVideo, Settings, Track,
    VideoDetail,
};
use crate::AppError;
use secrecy::SecretString;

#[derive(Clone)]
pub struct SecretCookie(SecretString);

impl SecretCookie {
    pub fn new(value: String) -> Self {
        Self(SecretString::from(value))
    }

    pub fn expose(&self) -> &str {
        use secrecy::ExposeSecret;
        self.0.expose_secret()
    }
}

impl std::fmt::Debug for SecretCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretCookie(<redacted>)")
    }
}

pub trait CookieProvider: Send + Sync {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError>;
}

pub trait CredentialStore: CookieProvider {
    fn status(&self) -> Result<CredentialStatus, AppError>;
    fn set_cookie(&self, cookie: SecretCookie) -> Result<(), AppError>;
    fn clear(&self) -> Result<(), AppError>;
}

pub trait MetadataStore: Send + Sync {
    fn upsert_resolved(&self, resolved: &ResolvedVideo) -> Result<(), AppError>;
    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError>;
    fn get_video(&self, video_id: &str) -> Result<Option<VideoDetail>, AppError>;
    fn get_track(&self, track_id: &str) -> Result<Option<Track>, AppError>;
    fn get_settings(&self) -> Result<Settings, AppError>;
    fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError>;
    fn integrity_check(&self) -> Result<(), AppError>;
}

pub trait AuthChecker: Send + Sync {
    fn auth_status(&self) -> Result<AuthStatus, AppError>;
    fn check_auth(&self) -> Result<AuthCheck, AppError>;
}
