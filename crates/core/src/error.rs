use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidUrl,
    UnsupportedUrl,
    SourceUnsupported,
    VideoNotFound,
    AccessDenied,
    AuthRequired,
    AuthExpired,
    InvalidCookie,
    SignatureFailed,
    RiskControl,
    RateLimited,
    StreamExpired,
    NoAudioTrack,
    ApiChanged,
    NetworkError,
    ProxyError,
    StorageError,
    CredentialStoreError,
    PlaybackError,
    RangeNotSatisfiable,
    PlatformError,
    InvalidInput,
    PlaylistNotFound,
    InternalError,
}

impl ErrorCode {
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidUrl => "请输入包含 BV 号的 Bilibili 视频链接",
            Self::UnsupportedUrl => "请使用包含 BV 号的完整链接",
            Self::SourceUnsupported => "当前内容来源不支持该功能",
            Self::VideoNotFound => "视频不存在或链接有误",
            Self::AccessDenied => "无权访问该内容，请确认账号权限",
            Self::AuthRequired => "该内容需要登录，请导入 Cookie",
            Self::AuthExpired => "登录已失效，请重新导入 Cookie",
            Self::InvalidCookie => "Cookie 格式不正确",
            Self::SignatureFailed => "请求校验失败，请稍后重试",
            Self::RiskControl => "请求被风控拦截，请稍后重试",
            Self::RateLimited => "请求过于频繁，请稍后重试",
            Self::StreamExpired => "音频流已过期，请重试",
            Self::NoAudioTrack => "没有可播放的音频轨道",
            Self::ApiChanged => "接口结构变化，请稍后重试或更新应用",
            Self::NetworkError => "网络异常，请检查连接后重试",
            Self::ProxyError => "本地播放服务不可用",
            Self::StorageError => "本地数据读取失败",
            Self::CredentialStoreError => "系统凭据库不可用",
            Self::PlaybackError => "播放失败，请重试",
            Self::RangeNotSatisfiable => "音频范围请求失败，请重试",
            Self::PlatformError => "B 站返回未识别错误",
            Self::InvalidInput => "输入内容不合法",
            Self::PlaylistNotFound => "歌单不存在",
            Self::InternalError => "发生内部错误",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
    pub retry_after_ms: Option<u64>,
    pub trace_id: String,
}

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        Self {
            code,
            message: code.message().to_string(),
            retryable: false,
            retry_after_ms: None,
            trace_id: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }

    pub fn retry_after(mut self, ms: u64) -> Self {
        self.retryable = true;
        self.retry_after_ms = Some(ms);
        self
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.trace_id)
    }
}

impl std::error::Error for AppError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_code_has_a_message() {
        let codes = [
            ErrorCode::InvalidUrl,
            ErrorCode::UnsupportedUrl,
            ErrorCode::SourceUnsupported,
            ErrorCode::VideoNotFound,
            ErrorCode::AccessDenied,
            ErrorCode::AuthRequired,
            ErrorCode::AuthExpired,
            ErrorCode::InvalidCookie,
            ErrorCode::SignatureFailed,
            ErrorCode::RiskControl,
            ErrorCode::RateLimited,
            ErrorCode::StreamExpired,
            ErrorCode::NoAudioTrack,
            ErrorCode::ApiChanged,
            ErrorCode::NetworkError,
            ErrorCode::ProxyError,
            ErrorCode::StorageError,
            ErrorCode::CredentialStoreError,
            ErrorCode::PlaybackError,
            ErrorCode::RangeNotSatisfiable,
            ErrorCode::PlatformError,
            ErrorCode::InvalidInput,
            ErrorCode::PlaylistNotFound,
            ErrorCode::InternalError,
        ];

        for code in codes {
            assert!(!code.message().is_empty(), "{code:?}");
        }
        assert_eq!(
            ErrorCode::InvalidUrl.message(),
            "请输入包含 BV 号的 Bilibili 视频链接"
        );
    }

    #[test]
    fn app_error_builders_and_display_are_consistent() {
        let error = AppError::new(ErrorCode::NetworkError);
        assert!(!error.retryable);
        assert_eq!(error.retry_after_ms, None);
        assert!(!error.trace_id.is_empty());

        let error = error.retryable();
        assert!(error.retryable);

        let error = error.retry_after(1500);
        assert!(error.retryable);
        assert_eq!(error.retry_after_ms, Some(1500));

        let error = error.with_message("自定义错误");
        assert_eq!(error.message, "自定义错误");
        assert_eq!(
            error.to_string(),
            format!("自定义错误 ({})", error.trace_id)
        );
    }
}
