use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidUrl,
    UnsupportedUrl,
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
    InternalError,
}

impl ErrorCode {
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidUrl => "请输入包含 BV 号的 Bilibili 视频链接",
            Self::UnsupportedUrl => "请使用包含 BV 号的完整链接",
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
