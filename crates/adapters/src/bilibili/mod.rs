pub mod api;
mod auth;
mod resolve;
mod url;

use std::sync::Arc;

use ::url::Url;
use async_trait::async_trait;
use chaptune_core::{AppError, AuthCheck, CookieProvider, ResolvedVideo, SecretCookie, Track};

#[derive(Clone)]
pub struct AudioStreamDescriptor {
    pub upstream_url: Url,
    pub fallback_urls: Vec<Url>,
    pub headers: http::HeaderMap,
    pub mime_type: String,
    pub expires_at_ms: Option<i64>,
}

impl std::fmt::Debug for AudioStreamDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioStreamDescriptor")
            .field("upstream_url", &"<redacted>")
            .field("fallback_count", &self.fallback_urls.len())
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("mime_type", &self.mime_type)
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

#[async_trait]
pub trait SourceAdapter: Send + Sync {
    fn id(&self) -> &'static str;
    fn can_handle(&self, input: &str) -> bool;
    async fn resolve_video(&self, input: &str) -> Result<ResolvedVideo, AppError>;
    async fn resolve_audio_stream(&self, track: &Track) -> Result<AudioStreamDescriptor, AppError>;
    fn normalize_credential(&self, input: &str) -> Result<SecretCookie, AppError>;
    async fn check_auth(&self) -> Result<AuthCheck, AppError>;
}

pub struct BilibiliAdapter {
    api: api::BilibiliApi,
}

impl BilibiliAdapter {
    pub fn new(cookie_provider: Arc<dyn CookieProvider>) -> Self {
        Self {
            api: api::BilibiliApi::new(cookie_provider),
        }
    }
}

#[async_trait]
impl SourceAdapter for BilibiliAdapter {
    fn id(&self) -> &'static str {
        "bilibili"
    }

    fn can_handle(&self, input: &str) -> bool {
        url::parse_bvid(input).is_ok()
    }

    async fn resolve_video(&self, input: &str) -> Result<ResolvedVideo, AppError> {
        resolve::resolve_video(&self.api, input).await
    }

    async fn resolve_audio_stream(&self, track: &Track) -> Result<AudioStreamDescriptor, AppError> {
        resolve::resolve_audio_stream(&self.api, track).await
    }

    fn normalize_credential(&self, input: &str) -> Result<SecretCookie, AppError> {
        auth::normalize_credential(input)
    }

    async fn check_auth(&self) -> Result<AuthCheck, AppError> {
        auth::check_auth(&self.api).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chaptune_core::{AppError, CookieProvider, SecretCookie};

    use super::*;

    struct NoCookie;

    impl CookieProvider for NoCookie {
        fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
            Ok(None)
        }
    }

    #[test]
    fn adapter_exposes_stable_identity_and_url_boundary() {
        let adapter = BilibiliAdapter::new(Arc::new(NoCookie));
        assert_eq!(adapter.id(), "bilibili");
        assert!(adapter.can_handle("BV1Xdnc6jEbL"));
        assert!(adapter.can_handle("https://www.bilibili.com/video/BV1Xdnc6jEbL"));
        assert!(!adapter.can_handle("https://example.com/video/BV1Xdnc6jEbL"));
        assert!(adapter.normalize_credential("SESSDATA=abc").is_ok());
        assert!(adapter.normalize_credential("foo=bar").is_err());
    }
}
