use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chaptune_core::{AppError, CookieProvider, ErrorCode};
use futures_util::StreamExt;
use reqwest::redirect::Policy;
use reqwest::StatusCode;
use serde::Deserialize;
use tokio::sync::{Mutex, Semaphore};

const API_BASE: &str = "https://api.bilibili.com";
const PASSPORT_BASE: &str = "https://passport.bilibili.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Chaptune/0.1.0";
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// 账号会话（mid + WBI key）缓存时间。Cookie 变更时会主动失效。
const SESSION_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Deserialize)]
struct Envelope {
    code: i64,
    #[serde(default)]
    data: Option<serde_json::Value>,
}

#[derive(Debug)]
struct ResponseBody {
    value: serde_json::Value,
    headers: reqwest::header::HeaderMap,
}

#[derive(Clone, Debug)]
pub struct AccountSession {
    pub mid: i64,
    pub img_key: String,
    pub sub_key: String,
}

struct CachedSession {
    at: Instant,
    epoch: u64,
    value: AccountSession,
}

pub struct BilibiliApi {
    client: reqwest::Client,
    base_url: String,
    passport_base: String,
    cookie_provider: Arc<dyn CookieProvider>,
    semaphore: Arc<Semaphore>,
    session: Mutex<Option<CachedSession>>,
    session_epoch: AtomicU64,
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
            passport_base: PASSPORT_BASE.to_string(),
            cookie_provider,
            semaphore: Arc::new(Semaphore::new(2)),
            session: Mutex::new(None),
            session_epoch: AtomicU64::new(0),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        base_url: impl Into<String>,
        cookie_provider: Arc<dyn CookieProvider>,
    ) -> Self {
        let base_url = base_url.into();
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("test client");
        Self {
            client,
            base_url: base_url.clone(),
            passport_base: base_url,
            cookie_provider,
            semaphore: Arc::new(Semaphore::new(2)),
            session: Mutex::new(None),
            session_epoch: AtomicU64::new(0),
        }
    }

    /// Cookie 变更后必须调用，否则可能沿用上一个账号的 mid / WBI key。
    ///
    /// 先递增代次再清缓存：即使缓存锁暂时被在途请求持有、`try_lock` 失败，
    /// 那个请求返回时也无法把旧账号会话写成可命中的缓存。
    pub fn invalidate_session(&self) {
        self.session_epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.session.try_lock() {
            *guard = None;
        }
    }

    pub async fn account_session(&self) -> Result<AccountSession, AppError> {
        // 凭据可能在请求途中变化。最多重试一次，避免把旧 Cookie 的会话返回给新账号。
        for attempt in 0..2 {
            let epoch = self.session_epoch.load(Ordering::SeqCst);
            if let Ok(guard) = self.session.try_lock() {
                if let Some(cached) = guard.as_ref() {
                    if cached.epoch == epoch && cached.at.elapsed() < SESSION_TTL {
                        return Ok(cached.value.clone());
                    }
                }
            }

            let nav = self.get_json("/x/web-interface/nav", &[]).await?;
            if !nav
                .get("isLogin")
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
            {
                return Err(AppError::new(ErrorCode::AuthRequired));
            }
            let mid = nav
                .get("mid")
                .and_then(|value| value.as_i64())
                .filter(|mid| *mid > 0)
                .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
            let img_key = nav
                .get("wbi_img")
                .and_then(|value| value.get("img_url"))
                .and_then(|value| value.as_str())
                .and_then(super::wbi::key_from_url)
                .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
            let sub_key = nav
                .get("wbi_img")
                .and_then(|value| value.get("sub_url"))
                .and_then(|value| value.as_str())
                .and_then(super::wbi::key_from_url)
                .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
            let session = AccountSession {
                mid,
                img_key,
                sub_key,
            };

            if epoch != self.session_epoch.load(Ordering::SeqCst) {
                if attempt == 0 {
                    continue;
                }
                return Err(AppError::new(ErrorCode::NetworkError));
            }

            if let Ok(mut guard) = self.session.try_lock() {
                if epoch == self.session_epoch.load(Ordering::SeqCst) {
                    *guard = Some(CachedSession {
                        at: Instant::now(),
                        epoch,
                        value: session.clone(),
                    });
                }
            }
            if epoch == self.session_epoch.load(Ordering::SeqCst) {
                return Ok(session);
            }
        }
        Err(AppError::new(ErrorCode::NetworkError))
    }

    pub async fn get_json(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<serde_json::Value, AppError> {
        self.get_json_inner(&self.base_url, path, Some(query), None)
            .await
    }

    /// 已经由调用方拼好（并签名）的查询串，直接附加到 URL。
    pub async fn get_json_raw_query(
        &self,
        path: &str,
        raw_query: &str,
    ) -> Result<serde_json::Value, AppError> {
        self.get_json_inner(&self.base_url, path, None, Some(raw_query))
            .await
    }

    /// passport 域（扫码登录）用的只读请求。
    pub async fn get_json_passport(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<serde_json::Value, AppError> {
        self.get_json_inner(&self.passport_base, path, Some(query), None)
            .await
    }

    /// 扫码轮询需要同时拿到 `Set-Cookie`，作为回调地址缺参数时的兜底。
    pub async fn get_json_passport_with_headers(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<(serde_json::Value, reqwest::header::HeaderMap), AppError> {
        let body = self
            .request_json(&self.passport_base, path, Some(query), None)
            .await?;
        Ok((body.value, body.headers))
    }

    /// 从已保存的 Cookie 串里取一个值（例如 `bili_jct` 作为 csrf）。
    /// 只读取本地凭据，不发网络请求。
    pub fn cookie_value(&self, name: &str) -> Result<Option<String>, AppError> {
        let Some(cookie) = self.cookie_provider.cookie()? else {
            return Ok(None);
        };
        for pair in cookie.expose().split(';') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            if key.trim() == name {
                let value = value.trim();
                if !value.is_empty() {
                    return Ok(Some(value.to_string()));
                }
            }
        }
        Ok(None)
    }

    /// 表单 POST（如观看进度上报）。Cookie 与请求头由这里统一附加。
    pub async fn post_form(
        &self,
        path: &str,
        form: &[(&str, String)],
    ) -> Result<serde_json::Value, AppError> {
        let cookie = self.cookie_provider.cookie()?;
        let cookie_present = cookie.is_some();
        let cookie_header = cookie
            .map(|value| value.expose().to_string())
            .map(|value| reqwest::header::HeaderValue::from_str(&value))
            .transpose()
            .map_err(|_| AppError::new(ErrorCode::InvalidCookie))?;

        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?;
        let url = format!("{}{}", self.base_url, path);
        let mut request = self
            .client
            .post(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::REFERER, "https://www.bilibili.com/")
            .header(reqwest::header::ACCEPT, "application/json")
            .form(form);
        if let Some(cookie) = cookie_header {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
        Ok(self
            .decode_response(response, path, &self.base_url, cookie_present)
            .await?
            .value)
    }

    async fn get_json_inner(
        &self,
        base: &str,
        path: &str,
        query: Option<&[(&str, String)]>,
        raw_query: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        Ok(self.request_json(base, path, query, raw_query).await?.value)
    }

    async fn request_json(
        &self,
        base: &str,
        path: &str,
        query: Option<&[(&str, String)]>,
        raw_query: Option<&str>,
    ) -> Result<ResponseBody, AppError> {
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
                .request_once(
                    base,
                    path,
                    query,
                    raw_query,
                    cookie_header.as_ref(),
                    cookie_present,
                )
                .await;
            match result {
                Ok(body) => return Ok(body),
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
        base: &str,
        path: &str,
        query: Option<&[(&str, String)]>,
        raw_query: Option<&str>,
        cookie: Option<&reqwest::header::HeaderValue>,
        cookie_present: bool,
    ) -> Result<ResponseBody, AppError> {
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?;
        let diagnostics = diagnostics_enabled();
        let diagnostic_host = base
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
        let mut url = format!("{base}{path}");
        if let Some(raw) = raw_query {
            if raw.is_empty() {
                return Err(AppError::new(ErrorCode::InternalError));
            }
            url.push('?');
            url.push_str(raw);
        }
        let mut request = self
            .client
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::REFERER, "https://www.bilibili.com/")
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(query) = query {
            request = request.query(query);
        }
        if let Some(cookie) = cookie {
            request = request.header(reqwest::header::COOKIE, cookie.clone());
        }
        let response = request
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
        self.decode_response(response, path, base, cookie_present)
            .await
    }

    /// 统一处理 HTTP 状态与 B 站 envelope，GET / POST 共用。
    async fn decode_response(
        &self,
        response: reqwest::Response,
        path: &str,
        base: &str,
        cookie_present: bool,
    ) -> Result<ResponseBody, AppError> {
        let diagnostics = diagnostics_enabled();
        let diagnostic_host = base
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("-");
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
        let headers = response.headers().clone();
        // 快路径：声明长度就超限的，不必开始读。
        if let Some(declared) = headers
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
        {
            if declared > MAX_BODY_BYTES as u64 {
                return Err(AppError::new(ErrorCode::ApiChanged));
            }
        }
        let body = read_body_capped(response, MAX_BODY_BYTES).await?;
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
            return Ok(ResponseBody {
                value: envelope.data.unwrap_or(serde_json::Value::Null),
                headers,
            });
        }
        Err(map_api_code(envelope.code, cookie_present))
    }
}

fn map_api_code(code: i64, cookie_present: bool) -> AppError {
    match code {
        -101 if cookie_present => AppError::new(ErrorCode::AuthExpired),
        -101 => AppError::new(ErrorCode::AuthRequired),
        -111 => AppError::new(ErrorCode::AuthExpired),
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

/// 边读边累计响应体，超过 `limit` 立即中止。
///
/// 不能用 `response.bytes()`：那是"整段读进内存再判断长度"，缓冲期间完全不受
/// 上限约束，异常响应可以在 20s 超时前把内存吃掉几百 MB。
async fn read_body_capped(response: reqwest::Response, limit: usize) -> Result<Vec<u8>, AppError> {
    let mut stream = response.bytes_stream();
    let mut collected: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| AppError::new(ErrorCode::NetworkError).retryable())?;
        if collected.len().saturating_add(chunk.len()) > limit {
            return Err(AppError::new(ErrorCode::ApiChanged));
        }
        collected.extend_from_slice(&chunk);
    }
    Ok(collected)
}

#[cfg(test)]
mod tests;
