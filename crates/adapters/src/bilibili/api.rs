use std::sync::Arc;
use std::time::Duration;

use chaptune_core::{AppError, CookieProvider, ErrorCode};
use reqwest::redirect::Policy;
use reqwest::StatusCode;
use serde::Deserialize;
use tokio::sync::Semaphore;

const API_BASE: &str = "https://api.bilibili.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Chaptune/0.1.0";
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct Envelope {
    code: i64,
    #[serde(default)]
    data: Option<serde_json::Value>,
}

pub struct BilibiliApi {
    client: reqwest::Client,
    base_url: String,
    cookie_provider: Arc<dyn CookieProvider>,
    semaphore: Arc<Semaphore>,
}

impl BilibiliApi {
    pub fn new(cookie_provider: Arc<dyn CookieProvider>) -> Self {
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .https_only(true)
            .no_proxy()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(2)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            base_url: API_BASE.to_string(),
            cookie_provider,
            semaphore: Arc::new(Semaphore::new(2)),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        base_url: impl Into<String>,
        cookie_provider: Arc<dyn CookieProvider>,
    ) -> Self {
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("test client");
        Self {
            client,
            base_url: base_url.into(),
            cookie_provider,
            semaphore: Arc::new(Semaphore::new(2)),
        }
    }
    pub async fn get_json(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<serde_json::Value, AppError> {
        let cookie = self.cookie_provider.cookie()?;
        let cookie_present = cookie.is_some();
        let cookie_header = cookie
            .map(|value| value.expose().to_string())
            .map(|value| reqwest::header::HeaderValue::from_str(&value))
            .transpose()
            .map_err(|_| AppError::new(ErrorCode::InvalidCookie))?;

        let mut attempt = 0;
        loop {
            let result = self
                .request_once(path, query, cookie_header.as_ref(), cookie_present)
                .await;
            match result {
                Ok(value) => return Ok(value),
                Err(error) if error.code == ErrorCode::NetworkError && attempt == 0 => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
                Err(error) => return Err(error),
            }
        }
    }

    async fn request_once(
        &self,
        path: &str,
        query: &[(&str, String)],
        cookie: Option<&reqwest::header::HeaderValue>,
        cookie_present: bool,
    ) -> Result<serde_json::Value, AppError> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?;
        let diagnostics = diagnostics_enabled();
        let diagnostic_host = self
            .base_url
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("-");
        if diagnostics {
            tracing::info!(
                event = "diag_api_request",
                host = %diagnostic_host,
                path = %path,
                cookie_present
            );
        }
        let url = format!("{}{path}", self.base_url);
        let mut request = self
            .client
            .get(url)
            .query(query)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::REFERER, "https://www.bilibili.com/")
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(cookie) = cookie {
            request = request.header(reqwest::header::COOKIE, cookie.clone());
        }
        let response = request
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
        let status = response.status();
        if diagnostics {
            tracing::info!(
                event = "diag_api_response",
                host = %diagnostic_host,
                path = %path,
                http_status = status.as_u16(),
                cookie_present
            );
        }
        if status == StatusCode::FORBIDDEN {
            return Err(AppError::new(ErrorCode::AccessDenied));
        }
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Err(AppError::new(ErrorCode::VideoNotFound));
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            let retry = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(2);
            return Err(AppError::new(ErrorCode::RateLimited).retry_after(retry * 1000));
        }
        if status.is_server_error() {
            return Err(AppError::new(ErrorCode::NetworkError).retryable());
        }
        if !status.is_success() {
            return Err(AppError::new(ErrorCode::PlatformError));
        }
        let body = response
            .bytes()
            .await
            .map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
        if body.len() > MAX_BODY_BYTES {
            return Err(AppError::new(ErrorCode::ApiChanged));
        }
        let envelope: Envelope =
            serde_json::from_slice(&body).map_err(|_| AppError::new(ErrorCode::ApiChanged))?;
        if diagnostics {
            let is_login = (path == "/x/web-interface/nav").then(|| {
                envelope
                    .data
                    .as_ref()
                    .and_then(|data| data.get("isLogin"))
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false)
            });
            tracing::info!(
                event = "diag_api_result",
                host = %diagnostic_host,
                path = %path,
                http_status = status.as_u16(),
                api_code = envelope.code,
                cookie_present,
                is_login = ?is_login
            );
        }
        if envelope.code == 0 {
            return Ok(envelope.data.unwrap_or(serde_json::Value::Null));
        }
        Err(map_api_code(envelope.code, cookie_present))
    }
}

fn map_api_code(code: i64, cookie_present: bool) -> AppError {
    match code {
        -101 if cookie_present => AppError::new(ErrorCode::AuthExpired),
        -101 => AppError::new(ErrorCode::AuthRequired),
        -352 => AppError::new(ErrorCode::RiskControl).retry_after(5_000),
        -400 | -404 => AppError::new(ErrorCode::VideoNotFound),
        -412 => AppError::new(ErrorCode::SignatureFailed).retryable(),
        _ => AppError::new(ErrorCode::PlatformError),
    }
}

fn diagnostics_enabled() -> bool {
    std::env::var("CHAPTUNE_DIAGNOSTICS")
        .map(|value| value != "0")
        .unwrap_or(false)
}

#[cfg(test)]
mod tests;
