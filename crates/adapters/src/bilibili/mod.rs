pub mod api;
mod auth;
mod feed;
mod md5;
mod report;
mod resolve;
mod url;
mod wbi;

/// 供命令层复用的 bvid 校验：单一实现，避免各处再写一遍前缀 + 长度判断。
pub fn is_valid_bvid(value: &str) -> bool {
    url::is_bvid(value)
}

/// 供命令层复用的封面地址归一化：只接受 https 的 hdslb 图床地址。
pub fn normalize_cover_url(value: &str) -> Option<String> {
    url::normalize_image_url(value)
}

use std::sync::Arc;

use ::url::Url;
use async_trait::async_trait;
use chaptune_core::{
    AccountProfile, AppError, AuthCheck, CookieProvider, ErrorCode, FavoriteFolder, FeedPage,
    FollowingPage, QrLoginSession, QrLoginStatus, ResolvedVideo, SecretCookie, Track,
};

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

/// 扫码轮询结果。`cookie` 只在 `confirmed` 时存在，且永远不会序列化给前端。
pub struct QrLoginPollResult {
    pub status: QrLoginStatus,
    pub cookie: Option<SecretCookie>,
}

impl std::fmt::Debug for QrLoginPollResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QrLoginPollResult")
            .field("status", &self.status)
            .field("cookie", &self.cookie.as_ref().map(|_| "<redacted>"))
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

    /// 个人中心的账号档案；默认不可用，非 Bilibili 来源无需实现。
    async fn account_profile(&self) -> Result<AccountProfile, AppError> {
        Err(unsupported())
    }

    /// 申请扫码登录二维码；默认来源不支持。
    async fn login_qrcode(&self) -> Result<QrLoginSession, AppError> {
        Err(unsupported())
    }

    /// 轮询扫码状态；默认来源不支持。
    async fn poll_login_qrcode(&self, _qrcode_key: &str) -> Result<QrLoginPollResult, AppError> {
        Err(unsupported())
    }

    /// Cookie 变更后由上层调用，丢弃账号会话缓存。
    fn invalidate_session(&self) {}

    // 账号态列表默认不可用：非 Bilibili 来源或测试替身无需实现。
    async fn favorite_folders(&self) -> Result<Vec<FavoriteFolder>, AppError> {
        Err(unsupported())
    }

    async fn favorite_items(&self, _media_id: i64, _page: u32) -> Result<FeedPage, AppError> {
        Err(unsupported())
    }

    async fn followings(&self, _page: u32) -> Result<FollowingPage, AppError> {
        Err(unsupported())
    }

    async fn space_videos(&self, _mid: i64, _page: u32) -> Result<FeedPage, AppError> {
        Err(unsupported())
    }

    async fn watch_later(&self) -> Result<FeedPage, AppError> {
        Err(unsupported())
    }

    async fn history(&self, _cursor: Option<&str>) -> Result<FeedPage, AppError> {
        Err(unsupported())
    }

    /// 把观看进度写回 B 站历史；默认来源不支持。
    async fn report_history_progress(
        &self,
        _aid: i64,
        _cid: i64,
        _progress_secs: i64,
    ) -> Result<(), AppError> {
        Err(unsupported())
    }

    /// bvid → aid；默认来源不支持。
    async fn video_aid(&self, _bvid: &str) -> Result<i64, AppError> {
        Err(unsupported())
    }
}

fn unsupported() -> AppError {
    AppError::new(ErrorCode::SourceUnsupported)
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

    async fn account_profile(&self) -> Result<AccountProfile, AppError> {
        auth::account_profile(&self.api).await
    }

    async fn login_qrcode(&self) -> Result<QrLoginSession, AppError> {
        auth::login_qrcode(&self.api).await
    }

    async fn poll_login_qrcode(&self, qrcode_key: &str) -> Result<QrLoginPollResult, AppError> {
        auth::poll_login_qrcode(&self.api, qrcode_key).await
    }

    fn invalidate_session(&self) {
        self.api.invalidate_session();
    }

    async fn favorite_folders(&self) -> Result<Vec<FavoriteFolder>, AppError> {
        feed::favorite_folders(&self.api).await
    }

    async fn favorite_items(&self, media_id: i64, page: u32) -> Result<FeedPage, AppError> {
        feed::favorite_items(&self.api, media_id, page).await
    }

    async fn followings(&self, page: u32) -> Result<FollowingPage, AppError> {
        feed::followings(&self.api, page).await
    }

    async fn space_videos(&self, mid: i64, page: u32) -> Result<FeedPage, AppError> {
        feed::space_videos(&self.api, mid, page).await
    }

    async fn watch_later(&self) -> Result<FeedPage, AppError> {
        feed::watch_later(&self.api).await
    }

    async fn history(&self, cursor: Option<&str>) -> Result<FeedPage, AppError> {
        feed::history(&self.api, cursor).await
    }

    async fn report_history_progress(
        &self,
        aid: i64,
        cid: i64,
        progress_secs: i64,
    ) -> Result<(), AppError> {
        report::report_history_progress(&self.api, aid, cid, progress_secs).await
    }

    async fn video_aid(&self, bvid: &str) -> Result<i64, AppError> {
        report::video_aid(&self.api, bvid).await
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
