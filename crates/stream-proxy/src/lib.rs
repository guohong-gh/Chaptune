use std::collections::HashMap;
use std::error::Error as _;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt;
use http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, LAST_MODIFIED,
    PRAGMA, RETRY_AFTER,
};
use reqwest::redirect::Policy;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct ProxyLimits {
    pub max_concurrent: usize,
    pub per_stream_bytes: usize,
    pub total_bytes: usize,
    pub idle_timeout: Duration,
    pub connect_timeout: Duration,
    pub first_byte_timeout: Duration,
    pub chunk_size: usize,
}

impl Default for ProxyLimits {
    fn default() -> Self {
        Self {
            max_concurrent: 4,
            // 单个音频流动辄 300–400 MB，8 MB 的“单流上限”会让 WebView 每 8 MB
            // 就被代理掐断一次，每次重连都要重新握手 B 站 CDN，表现为播放中途卡住。
            // 上限只用于兜底防滥用，放宽到一次能缓冲约 5 分钟音频。
            per_stream_bytes: 64 * 1024 * 1024,
            total_bytes: 128 * 1024 * 1024,
            idle_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(4),
            first_byte_timeout: Duration::from_secs(10),
            chunk_size: 64 * 1024,
        }
    }
}

#[derive(Clone)]
pub struct UpstreamDescriptor {
    pub url: Url,
    pub fallback_urls: Vec<Url>,
    pub headers: HeaderMap,
    pub mime_type: String,
    pub expires_at_ms: Option<i64>,
}

impl std::fmt::Debug for UpstreamDescriptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpstreamDescriptor")
            .field("url", &"<redacted>")
            .field("fallback_count", &self.fallback_urls.len())
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .field("mime_type", &self.mime_type)
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct StreamTicket {
    pub token: String,
    pub url: String,
    pub expires_at_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpstreamStatusKind {
    ExpiredOrForbidden,
    NotFound,
    RangeNotSatisfiable,
    RateLimited,
    UpstreamServerError,
}

#[derive(Clone, Debug)]
pub struct UpstreamStatusEvent {
    pub token: String,
    pub status: u16,
    pub kind: UpstreamStatusKind,
}

pub trait UpstreamStatusSink: Send + Sync {
    fn on_status(&self, event: UpstreamStatusEvent);
}

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("failed to bind proxy")]
    Bind,
    #[error("invalid upstream registration")]
    InvalidRegistration,
    #[error("sensitive header is not allowed in media registration")]
    SensitiveHeader,
    #[error("upstream request failed")]
    Upstream,
}

struct StreamEntry {
    descriptor: UpstreamDescriptor,
    last_access: Mutex<Instant>,
    active: AtomicUsize,
    cancelled: CancellationToken,
    /// 上次握手成功的上游地址。CDN 的备用域名列表顺序不总是可用的，
    /// 记住成功过的那个，续传时先试它，避免每次都先吃一遍主地址超时。
    preferred: Mutex<Option<Url>>,
    /// 已经转发出去的连续字节窗口。播放器缓冲吃满会取消当前请求，
    /// 等它的缓冲耗尽再来要下一段时，这里能直接命中，不必再握手上游。
    cache: Mutex<CacheWindow>,
    total_length: Mutex<Option<u64>>,
}

/// 每个 token 本地缓存的最大窗口（≈ 1–1.5 分钟音频）。
///
/// 缓存窗口不计入 `BufferedBytes` 预算，所以内存上界只能靠"条目数 × 窗口"推出来：
/// `MAX_ENTRIES * CACHE_WINDOW_BYTES` 必须 ≤ 默认 `total_bytes`（128 MiB），
/// 否则"总量有上限"只是假象。
const CACHE_WINDOW_BYTES: usize = 16 * 1024 * 1024;
/// 内存中同时保留的 token 条目上限；超出后按最久未访问淘汰空闲条目。
const MAX_ENTRIES: usize = 8;
/// 一次请求被客户端取消后，后台向上游再预取的字节数。
const PREFETCH_BYTES: u64 = 8 * 1024 * 1024;
/// 后台预取的并发上限。预取只是播放优化，必须与前台播放的
/// `max_concurrent` 分开计数，否则预取会把真正的播放请求挤成 429。
const PREFETCH_CONCURRENCY: usize = 2;

#[derive(Default)]
struct CacheWindow {
    start: u64,
    data: Vec<u8>,
}

impl CacheWindow {
    /// 把一段（绝对偏移 offset 起的）字节并入窗口；不连续就重开窗口。
    fn extend(&mut self, offset: u64, bytes: &[u8], limit: usize) {
        if bytes.is_empty() {
            return;
        }
        let end = self.start + self.data.len() as u64;
        if self.data.is_empty() {
            self.start = offset;
        } else if offset == end {
            // 恰好接在窗口尾部
        } else if offset >= self.start && offset < end {
            self.data.truncate((offset - self.start) as usize);
        } else {
            self.start = offset;
            self.data.clear();
        }
        self.data.extend_from_slice(bytes);
        if self.data.len() > limit {
            let excess = self.data.len() - limit;
            self.data.drain(0..excess);
            self.start += excess as u64;
        }
    }

    fn slice_from(&self, offset: u64) -> Option<Vec<u8>> {
        let end = self.start + self.data.len() as u64;
        if offset >= self.start && offset < end {
            Some(self.data[(offset - self.start) as usize..].to_vec())
        } else {
            None
        }
    }

    fn covers(&self, offset: u64) -> bool {
        let end = self.start + self.data.len() as u64;
        offset >= self.start && offset < end
    }
}

impl StreamEntry {
    fn touch(&self) {
        if let Ok(mut last) = self.last_access.lock() {
            *last = Instant::now();
        }
    }

    fn cache_extend(&self, offset: u64, bytes: &[u8]) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.extend(offset, bytes, CACHE_WINDOW_BYTES);
        }
    }

    fn cache_slice(&self, offset: u64) -> Option<Vec<u8>> {
        self.cache
            .lock()
            .ok()
            .and_then(|cache| cache.slice_from(offset))
    }

    fn cache_covers(&self, offset: u64) -> bool {
        self.cache
            .lock()
            .map(|cache| cache.covers(offset))
            .unwrap_or(false)
    }
}

/// 解析单区间 `Range: bytes=N-M` / `bytes=N-`；后缀形式或多区间返回 None。
fn range_bounds(headers: &HeaderMap) -> Option<(u64, Option<u64>)> {
    let value = headers.get(http::header::RANGE)?.to_str().ok()?;
    let spec = value.strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let start = start.trim().parse::<u64>().ok()?;
    let end = end.trim();
    let end = if end.is_empty() {
        None
    } else {
        Some(end.parse::<u64>().ok()?)
    };
    Some((start, end))
}

struct Registry {
    entries: RwLock<HashMap<String, Arc<StreamEntry>>>,
    limits: ProxyLimits,
    sink: Arc<dyn UpstreamStatusSink>,
}

impl Registry {
    fn new(limits: ProxyLimits, sink: Arc<dyn UpstreamStatusSink>) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            limits,
            sink,
        }
    }

    fn insert(&self, descriptor: UpstreamDescriptor) -> StreamTicket {
        let token = Uuid::new_v4().simple().to_string();
        let entry = Arc::new(StreamEntry {
            descriptor,
            last_access: Mutex::new(Instant::now()),
            active: AtomicUsize::new(0),
            cancelled: CancellationToken::new(),
            preferred: Mutex::new(None),
            cache: Mutex::new(CacheWindow::default()),
            total_length: Mutex::new(None),
        });
        if let Ok(mut entries) = self.entries.write() {
            entries.insert(token.clone(), entry);
            evict_idle_entries(&mut entries, MAX_ENTRIES);
        }
        StreamTicket {
            url: format!("/stream/{token}"),
            token,
            expires_at_ms: None,
        }
    }

    fn get(&self, token: &str) -> Option<Arc<StreamEntry>> {
        self.entries
            .read()
            .ok()
            .and_then(|entries| entries.get(token).cloned())
    }

    fn remove(&self, token: &str) -> Option<Arc<StreamEntry>> {
        self.entries
            .write()
            .ok()
            .and_then(|mut entries| entries.remove(token))
    }

    fn cleanup(&self) {
        let now = Instant::now();
        let mut remove = Vec::new();
        if let Ok(entries) = self.entries.read() {
            for (token, entry) in entries.iter() {
                if entry.active.load(Ordering::Relaxed) == 0 {
                    let idle = entry
                        .last_access
                        .lock()
                        .map(|last| now.duration_since(*last))
                        .unwrap_or_default();
                    let expired = entry
                        .descriptor
                        .expires_at_ms
                        .map(|ms| now_ms() >= ms)
                        .unwrap_or(false);
                    if idle > self.limits.idle_timeout || expired {
                        remove.push(token.clone());
                    }
                }
            }
        }
        for token in remove {
            if let Some(entry) = self.remove(&token) {
                entry.cancelled.cancel();
            }
        }
    }
}

/// 把空闲条目淘汰到 `max` 条以内。正在被读取的条目（`active > 0`）不动，
/// 避免把用户正在播的那条取消掉；如果全部都在读，就允许暂时超出上限。
fn evict_idle_entries(entries: &mut HashMap<String, Arc<StreamEntry>>, max: usize) {
    while entries.len() > max {
        let victim = entries
            .iter()
            .filter(|(_, entry)| entry.active.load(Ordering::Relaxed) == 0)
            .map(|(token, entry)| {
                let last = entry
                    .last_access
                    .lock()
                    .map(|last| *last)
                    .unwrap_or_else(|_| Instant::now());
                (last, token.clone())
            })
            .min_by_key(|(last, _)| *last)
            .map(|(_, token)| token);
        let Some(token) = victim else {
            break;
        };
        if let Some(entry) = entries.remove(&token) {
            entry.cancelled.cancel();
        }
    }
}

#[derive(Default)]
struct BufferedBytes {
    used: AtomicUsize,
}

impl BufferedBytes {
    fn reserve(self: &Arc<Self>, bytes: usize, limit: usize) -> Option<BufferedBytesGuard> {
        let mut current = self.used.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_add(bytes);
            if next > limit {
                return None;
            }
            match self.used.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    return Some(BufferedBytesGuard {
                        budget: self.clone(),
                        bytes,
                    })
                }
                Err(actual) => current = actual,
            }
        }
    }
}

struct BufferedBytesGuard {
    budget: Arc<BufferedBytes>,
    bytes: usize,
}

impl Drop for BufferedBytesGuard {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[derive(Clone)]
struct AppState {
    registry: Arc<Registry>,
    client: reqwest::Client,
    semaphore: Arc<Semaphore>,
    prefetch_semaphore: Arc<Semaphore>,
    buffered: Arc<BufferedBytes>,
    limits: ProxyLimits,
}

pub struct ProxyHandle {
    base_url: Url,
    registry: Arc<Registry>,
    shutdown: CancellationToken,
}

impl ProxyHandle {
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    pub fn register(&self, descriptor: UpstreamDescriptor) -> Result<StreamTicket, ProxyError> {
        validate_descriptor(&descriptor)?;
        self.register_validated(descriptor)
    }

    /// Debug-only registration for the local mock E2E media server. Release
    /// builds do not expose this path; production media must stay HTTPS.
    #[cfg(debug_assertions)]
    pub fn register_loopback(
        &self,
        descriptor: UpstreamDescriptor,
    ) -> Result<StreamTicket, ProxyError> {
        validate_loopback_descriptor(&descriptor)?;
        self.register_validated(descriptor)
    }

    fn register_validated(
        &self,
        descriptor: UpstreamDescriptor,
    ) -> Result<StreamTicket, ProxyError> {
        if descriptor
            .expires_at_ms
            .map(|ms| now_ms() >= ms)
            .unwrap_or(false)
        {
            return Err(ProxyError::InvalidRegistration);
        }
        let expires_at_ms = descriptor.expires_at_ms;
        let ticket = self.registry.insert(descriptor);
        Ok(StreamTicket {
            url: format!(
                "{}/stream/{}",
                self.base_url.as_str().trim_end_matches('/'),
                ticket.token
            ),
            token: ticket.token,
            expires_at_ms,
        })
    }

    pub fn release(&self, token: &str) {
        if let Some(entry) = self.registry.remove(token) {
            entry.cancelled.cancel();
        }
    }

    #[cfg(test)]
    pub(crate) fn register_for_test(
        &self,
        descriptor: UpstreamDescriptor,
    ) -> Result<StreamTicket, ProxyError> {
        let ticket = self.registry.insert(descriptor);
        Ok(StreamTicket {
            url: format!(
                "{}/stream/{}",
                self.base_url.as_str().trim_end_matches('/'),
                ticket.token
            ),
            token: ticket.token,
            expires_at_ms: ticket.expires_at_ms,
        })
    }

    pub async fn shutdown(&self) {
        self.shutdown.cancel();
        if let Ok(mut entries) = self.registry.entries.write() {
            for entry in entries.values() {
                entry.cancelled.cancel();
            }
            entries.clear();
        }
    }
}

pub struct StreamProxy;

impl StreamProxy {
    pub async fn start(
        limits: ProxyLimits,
        sink: Arc<dyn UpstreamStatusSink>,
    ) -> Result<ProxyHandle, ProxyError> {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .map_err(|_| ProxyError::Bind)?;
        let addr = listener.local_addr().map_err(|_| ProxyError::Bind)?;
        let base_url = Url::parse(&format!("http://127.0.0.1:{}", addr.port()))
            .map_err(|_| ProxyError::Bind)?;
        let registry = Arc::new(Registry::new(limits.clone(), sink));
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            // Bilibili's media CDN intermittently resets HTTP/2 streams after
            // a few KiB; HTTP/1.1 with Range requests is stable for playback.
            .http1_only()
            .tcp_nodelay(true)
            .connect_timeout(limits.connect_timeout)
            // 不能用请求级 timeout：reqwest 的 timeout 覆盖整个 body 读取，
            // 长流播到一半会被整体掐断，表现成“播放突然暂停”。
            // 这里只限制单次读取的间隔，超时交给首字节超时控制。
            .read_timeout(limits.first_byte_timeout)
            .pool_max_idle_per_host(4)
            .build()
            .map_err(|_| ProxyError::Upstream)?;
        let state = AppState {
            registry: registry.clone(),
            client,
            semaphore: Arc::new(Semaphore::new(limits.max_concurrent)),
            prefetch_semaphore: Arc::new(Semaphore::new(PREFETCH_CONCURRENCY)),
            buffered: Arc::new(BufferedBytes::default()),
            limits: limits.clone(),
        };
        let shutdown = CancellationToken::new();
        let app = Router::new()
            .route("/stream/{token}", any(stream_handler))
            .with_state(state);

        let shutdown_for_server = shutdown.clone();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_for_server.cancelled_owned())
                .await;
        });

        let registry_for_cleanup = registry.clone();
        let shutdown_for_cleanup = shutdown.clone();
        let idle = limits.idle_timeout;
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5).min(idle));
            loop {
                tokio::select! {
                    _ = shutdown_for_cleanup.cancelled() => break,
                    _ = ticker.tick() => registry_for_cleanup.cleanup(),
                }
            }
        });

        Ok(ProxyHandle {
            base_url,
            registry,
            shutdown,
        })
    }
}

async fn stream_handler(
    State(state): State<AppState>,
    Path(token): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return status_response(StatusCode::METHOD_NOT_ALLOWED, &headers);
    }
    let Some(entry) = state.registry.get(&token) else {
        return status_response(StatusCode::NOT_FOUND, &headers);
    };
    if entry
        .descriptor
        .expires_at_ms
        .map(|ms| now_ms() >= ms)
        .unwrap_or(false)
    {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: 410,
            kind: UpstreamStatusKind::ExpiredOrForbidden,
        });
        state.registry.remove(&token);
        return status_response(StatusCode::GONE, &headers);
    }

    // 命中本地缓存：播放器上一轮已经把这些字节拉走过，这里直接吐出去，
    // 不再握手上游 CDN（B 站镜像的建连超时正是卡顿的主要来源）。
    if method != Method::HEAD {
        if let Some((start, requested_end)) = range_bounds(&headers) {
            let total = entry.total_length.lock().ok().and_then(|guard| *guard);
            if let (Some(bytes), Some(total)) = (entry.cache_slice(start), total) {
                let cache_end = start + bytes.len() as u64 - 1;
                let end = requested_end
                    .map(|value| value.min(total - 1))
                    .unwrap_or(total - 1)
                    .min(cache_end);
                if !bytes.is_empty() && total > start && end >= start {
                    let len = (end - start + 1) as usize;
                    let mut response_headers = HeaderMap::new();
                    response_headers.insert(
                        CONTENT_RANGE,
                        HeaderValue::from_str(&format!("bytes {start}-{end}/{total}"))
                            .unwrap_or_else(|_| HeaderValue::from_static("bytes */0")),
                    );
                    if let Ok(value) = HeaderValue::from_str(&len.to_string()) {
                        response_headers.insert(CONTENT_LENGTH, value);
                    }
                    response_headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    let content_type = HeaderValue::from_str(&entry.descriptor.mime_type)
                        .unwrap_or_else(|_| HeaderValue::from_static("audio/mp4"));
                    response_headers.insert(CONTENT_TYPE, content_type);
                    response_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    response_headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
                    add_cors(&headers, &mut response_headers);
                    entry.touch();
                    tracing::debug!(event = "proxy_cache_hit", offset = start, len);
                    return (
                        StatusCode::PARTIAL_CONTENT,
                        response_headers,
                        bytes[..len].to_vec(),
                    )
                        .into_response();
                }
            }
        }
    }

    let permit = match state.semaphore.clone().try_acquire_owned() {
        Ok(permit) => permit,
        Err(_) => {
            let mut response = status_response(StatusCode::TOO_MANY_REQUESTS, &headers);
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from_static("1"));
            return response;
        }
    };
    entry.active.fetch_add(1, Ordering::Relaxed);
    entry.touch();
    // 这个 guard 必须跟着响应体活，不能留在这里：handler 返回后 active 就归零，
    // 空闲清理会在 30 秒后把仍在传输的流取消，表现出来就是播放每隔一阵卡一下。
    let active_guard = ActiveGuard(entry.clone());

    let mut candidates: Vec<Url> = Vec::with_capacity(1 + entry.descriptor.fallback_urls.len());
    if let Ok(guard) = entry.preferred.lock() {
        if let Some(url) = guard.as_ref() {
            candidates.push(url.clone());
        }
    }
    for url in std::iter::once(&entry.descriptor.url).chain(entry.descriptor.fallback_urls.iter()) {
        if !candidates.iter().any(|candidate| candidate == url) {
            candidates.push(url.clone());
        }
    }
    let mut upstream = None;
    let mut upstream_url = entry.descriptor.url.clone();
    for (index, url) in candidates.iter().enumerate() {
        let is_last = index + 1 == candidates.len();
        let mut request = state
            .client
            .request(
                if method == Method::HEAD {
                    reqwest::Method::HEAD
                } else {
                    reqwest::Method::GET
                },
                url.clone(),
            )
            .headers(entry.descriptor.headers.clone());
        if let Some(range) = headers.get(http::header::RANGE) {
            request = request.header(reqwest::header::RANGE, range);
        }
        request = request.header(reqwest::header::ACCEPT_ENCODING, "identity");

        match tokio::time::timeout(state.limits.first_byte_timeout, request.send()).await {
            Ok(Ok(response)) if response.status().is_server_error() && !is_last => {
                tracing::warn!(
                    event = "proxy_upstream_fallback",
                    status = response.status().as_u16(),
                    attempt = index + 1
                );
                continue;
            }
            Ok(Ok(response)) => {
                if !response.status().is_server_error() {
                    if let Ok(mut guard) = entry.preferred.lock() {
                        *guard = Some(url.clone());
                    }
                }
                upstream = Some(response);
                upstream_url = url.clone();
                break;
            }
            Ok(Err(error)) => {
                tracing::warn!(
                    event = "proxy_upstream_failed",
                    attempt = index + 1,
                    timeout = error.is_timeout(),
                    connect = error.is_connect(),
                    request = error.is_request(),
                    source_type = error
                        .source()
                        .map(std::any::type_name_of_val)
                        .unwrap_or("-")
                );
                if !is_last {
                    continue;
                }
                drop(permit);
                return status_response(StatusCode::BAD_GATEWAY, &headers);
            }
            Err(_) => {
                tracing::warn!(
                    event = "proxy_upstream_failed",
                    attempt = index + 1,
                    first_byte_timeout = true
                );
                if !is_last {
                    continue;
                }
                drop(permit);
                return status_response(StatusCode::BAD_GATEWAY, &headers);
            }
        }
    }
    let Some(upstream) = upstream else {
        drop(permit);
        return status_response(StatusCode::BAD_GATEWAY, &headers);
    };
    let status = upstream.status();
    tracing::debug!(event = "proxy_upstream_status", status = status.as_u16());
    if diagnostics_enabled() {
        let range = headers
            .get(http::header::RANGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("-");
        tracing::info!(
            event = "diag_media_upstream",
            host = upstream_url.host_str().unwrap_or("-"),
            status = status.as_u16(),
            range = %range,
            client_cookie_present = headers.contains_key(http::header::COOKIE),
            upstream_cookie_present = entry.descriptor.headers.contains_key(http::header::COOKIE)
        );
    }
    if status == reqwest::StatusCode::FORBIDDEN
        || status == reqwest::StatusCode::GONE
        || status == reqwest::StatusCode::PRECONDITION_FAILED
    {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: status.as_u16(),
            kind: UpstreamStatusKind::ExpiredOrForbidden,
        });
    } else if status == reqwest::StatusCode::NOT_FOUND {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: 404,
            kind: UpstreamStatusKind::NotFound,
        });
    } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: 416,
            kind: UpstreamStatusKind::RangeNotSatisfiable,
        });
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: 429,
            kind: UpstreamStatusKind::RateLimited,
        });
    } else if status.is_server_error() {
        state.registry.sink.on_status(UpstreamStatusEvent {
            token: token.clone(),
            status: status.as_u16(),
            kind: UpstreamStatusKind::UpstreamServerError,
        });
    }

    if status.is_server_error() {
        tracing::warn!(
            event = "proxy_upstream_server_error",
            status = status.as_u16()
        );
        drop(permit);
        return status_response(StatusCode::BAD_GATEWAY, &headers);
    }

    let mut response_headers = HeaderMap::new();
    for name in [
        CONTENT_RANGE,
        ACCEPT_RANGES,
        LAST_MODIFIED,
        ETAG,
        CONTENT_LENGTH,
        RETRY_AFTER,
    ] {
        if let Some(value) = upstream.headers().get(&name) {
            response_headers.insert(name, value.clone());
        }
    }
    let content_type = HeaderValue::from_str(&entry.descriptor.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("audio/mp4"));
    response_headers.insert(CONTENT_TYPE, content_type);
    response_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response_headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
    add_cors(&headers, &mut response_headers);

    if method == Method::HEAD {
        drop(permit);
        return (status_code(status), response_headers).into_response();
    }

    let range = headers
        .get(http::header::RANGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("-")
        .to_owned();
    let content_encoding = upstream
        .headers()
        .get(http::header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("-")
        .to_owned();
    let upstream_start = range_bounds(&headers).map(|(start, _)| start).unwrap_or(0);
    if let Some(length) = upstream.content_length() {
        if let Ok(mut guard) = entry.total_length.lock() {
            if guard.is_none() {
                *guard = Some(upstream_start + length);
            }
        }
    }
    tracing::debug!(
        event = "proxy_stream_start",
        host = upstream_url.host_str().unwrap_or("-"),
        status = status.as_u16(),
        range = %range,
        content_length = upstream.content_length().unwrap_or(0),
        content_encoding = %content_encoding
    );
    let mut byte_stream = upstream.bytes_stream();
    let chunk_size = state.limits.chunk_size.max(1024);
    let per_stream_bytes = state.limits.per_stream_bytes;
    let total_bytes = state.limits.total_bytes;
    let buffered = state.buffered.clone();
    let cancelled = entry.cancelled.clone();
    let cache_entry = entry.clone();
    let progress = Arc::new(AtomicU64::new(u64::MAX));
    let progress_for_stream = progress.clone();
    // 续传素材：B 站 CDN 会在传了约 10 MB 后把长连接掐断（表现为 body decode
    // 中断）。这里按已发字节偏移对同一批候选地址重发 Range 把剩余数据接上，
    // 而不是把截断的响应丢给 WebView（那会让音频元素直接报 NETWORK_ERROR）。
    let resume_client = state.client.clone();
    let resume_urls = candidates.clone();
    let resume_headers = entry.descriptor.headers.clone();
    let resume_timeout = state.limits.first_byte_timeout;
    let prefetch_guard = PrefetchGuard {
        entry: entry.clone(),
        client: state.client.clone(),
        urls: candidates.clone(),
        headers: entry.descriptor.headers.clone(),
        progress,
        semaphore: state.prefetch_semaphore.clone(),
        buffered: state.buffered.clone(),
        total_bytes: state.limits.total_bytes,
    };
    let stream = async_stream::stream! {
        // 跟着响应体一起存活：无论正常读完、触到预算，还是客户端直接断开
        // 把流 drop 掉，都会在 Drop 里安排下一段预取。
        let _prefetch_guard = prefetch_guard;
        let _active_guard = active_guard;
        let progress = progress_for_stream;
        // Hold the concurrency permit until the client finishes (or drops)
        // the response body. Releasing the token or shutting down cancels
        // the upstream stream immediately.
        let _permit = permit;
        let mut sent = 0u64;
        let mut held = 0usize;
        let mut resumes = 0u32;
        const MAX_RESUMES: u32 = 3;
        'body: loop {
            let item = tokio::select! {
                _ = cancelled.cancelled() => {
                    tracing::debug!(event = "proxy_body_cancelled", sent);
                    break 'body;
                }
                item = byte_stream.next() => item,
            };
            let Some(item) = item else {
                tracing::debug!(event = "proxy_body_end", sent);
                break 'body;
            };
            match item {
                Ok(bytes) => {
                    cache_entry.cache_extend(upstream_start + sent, &bytes);
                    held = held.saturating_add(bytes.len());
                    if held > per_stream_bytes {
                        tracing::warn!(
                            event = "proxy_body_budget_exceeded",
                            sent,
                            chunk = bytes.len(),
                            held,
                            limit = "per_stream"
                        );
                        yield Err(std::io::Error::other("budget"));
                        break 'body;
                    }
                    let Some(_budget) = buffered.reserve(bytes.len(), total_bytes) else {
                        tracing::warn!(
                            event = "proxy_body_budget_exceeded",
                            sent,
                            chunk = bytes.len(),
                            limit = "total"
                        );
                        yield Err(std::io::Error::other("budget"));
                        break 'body;
                    };
                    sent = sent.saturating_add(bytes.len() as u64);
                    progress.store(upstream_start + sent, Ordering::Relaxed);
                    if bytes.len() <= chunk_size {
                        yield Ok::<_, std::io::Error>(bytes);
                    } else {
                        let mut offset = 0;
                        while offset < bytes.len() {
                            let end = (offset + chunk_size).min(bytes.len());
                            yield Ok(bytes.slice(offset..end));
                            offset = end;
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        event = "proxy_body_error",
                        sent,
                        timeout = error.is_timeout(),
                        connect = error.is_connect(),
                        body = error.is_body(),
                        decode = error.is_decode(),
                        request = error.is_request(),
                        source_type = error
                            .source()
                            .map(std::any::type_name_of_val)
                            .unwrap_or("-")
                    );
                    if resumes >= MAX_RESUMES {
                        yield Err(std::io::Error::other("upstream"));
                        break 'body;
                    }
                    resumes += 1;
                    let resume_from = upstream_start + sent;
                    let mut resumed = None;
                    for url in resume_urls.iter() {
                        let request = resume_client
                            .get(url.clone())
                            .headers(resume_headers.clone())
                            .header(reqwest::header::RANGE, format!("bytes={resume_from}-"))
                            .header(reqwest::header::ACCEPT_ENCODING, "identity");
                        match tokio::time::timeout(resume_timeout, request.send()).await {
                            Ok(Ok(response)) => {
                                let start_matches = response
                                    .headers()
                                    .get(CONTENT_RANGE)
                                    .and_then(|value| value.to_str().ok())
                                    .and_then(|value| value.strip_prefix("bytes "))
                                    .and_then(|value| value.split_once('-'))
                                    .and_then(|(start, _)| start.parse::<u64>().ok())
                                    == Some(resume_from);
                                let usable =
                                    if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
                                        start_matches
                                    } else {
                                        // 上游忽略 Range 返回 200 时，只有从 0 开始才安全。
                                        response.status() == reqwest::StatusCode::OK
                                            && resume_from == 0
                                    };
                                if usable {
                                    resumed = Some((url.clone(), response));
                                    break;
                                }
                                tracing::warn!(
                                    event = "proxy_body_resume_mismatch",
                                    status = response.status().as_u16(),
                                    from = resume_from,
                                    host = url.host_str().unwrap_or("-")
                                );
                            }
                            Ok(Err(error)) => {
                                tracing::warn!(
                                    event = "proxy_body_resume_failed",
                                    from = resume_from,
                                    timeout = error.is_timeout(),
                                    connect = error.is_connect(),
                                    host = url.host_str().unwrap_or("-")
                                );
                            }
                            Err(_) => {
                                tracing::warn!(
                                    event = "proxy_body_resume_failed",
                                    from = resume_from,
                                    first_byte_timeout = true,
                                    host = url.host_str().unwrap_or("-")
                                );
                            }
                        }
                    }
                    match resumed {
                        Some((url, response)) => {
                            tracing::info!(
                                event = "proxy_body_resume",
                                from = resume_from,
                                attempt = resumes,
                                host = url.host_str().unwrap_or("-")
                            );
                            byte_stream = response.bytes_stream();
                            continue 'body;
                        }
                        None => {
                            yield Err(std::io::Error::other("upstream"));
                            break 'body;
                        }
                    }
                }
            }
        }
    };
    let body = Body::from_stream(stream);
    (status_code(status), response_headers, body).into_response()
}

/// 响应体结束时安排下一段预取。放进响应体的生命周期里，Drop 时触发，
/// 这样正常读完、触到单流上限、客户端直接断开（WebView 取消）都能覆盖。
struct PrefetchGuard {
    entry: Arc<StreamEntry>,
    client: reqwest::Client,
    urls: Vec<Url>,
    headers: HeaderMap,
    progress: Arc<AtomicU64>,
    semaphore: Arc<Semaphore>,
    buffered: Arc<BufferedBytes>,
    total_bytes: usize,
}

/// 预取前先取一个并发额度与一段内存预算。
/// 预取只是播放优化，拿不到就直接放弃——不允许它绕过前台的并发与字节上限。
fn reserve_prefetch_slot(
    semaphore: &Arc<Semaphore>,
    buffered: &Arc<BufferedBytes>,
    bytes: usize,
    limit: usize,
) -> Option<(tokio::sync::OwnedSemaphorePermit, BufferedBytesGuard)> {
    let permit = semaphore.clone().try_acquire_owned().ok()?;
    let budget = buffered.reserve(bytes, limit)?;
    Some((permit, budget))
}

impl Drop for PrefetchGuard {
    fn drop(&mut self) {
        let from = self.progress.load(Ordering::Relaxed);
        if from == u64::MAX {
            return;
        }
        if self.entry.cancelled.is_cancelled() || self.entry.cache_covers(from) {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let Some((permit, budget)) = reserve_prefetch_slot(
            &self.semaphore,
            &self.buffered,
            PREFETCH_BYTES as usize,
            self.total_bytes,
        ) else {
            tracing::debug!(event = "proxy_prefetch_skipped", from);
            return;
        };
        let client = self.client.clone();
        let entry = self.entry.clone();
        let urls = self.urls.clone();
        let headers = self.headers.clone();
        tracing::debug!(event = "proxy_prefetch_scheduled", from);
        handle.spawn(async move {
            // 额度与任务同寿命：任务结束才归还并发名额与字节预算。
            let _permit = permit;
            let _budget = budget;
            prefetch_into_cache(client, entry, urls, headers, from).await;
        });
    }
}

/// 顺序预取 `from` 之后的一小段，写进 token 的本地缓存。
/// 只是优化：失败、超时、被取消都不上报，下一轮请求会照常回源。
async fn prefetch_into_cache(
    client: reqwest::Client,
    entry: Arc<StreamEntry>,
    urls: Vec<Url>,
    headers: HeaderMap,
    from: u64,
) {
    let want_end = from + PREFETCH_BYTES;
    tracing::debug!(event = "proxy_prefetch_start", from);
    for url in urls {
        if entry.cancelled.is_cancelled() {
            return;
        }
        let request = client
            .get(url)
            .headers(headers.clone())
            .header(
                reqwest::header::RANGE,
                format!("bytes={from}-{}", want_end.saturating_sub(1)),
            )
            .header(reqwest::header::ACCEPT_ENCODING, "identity");
        let response = match tokio::time::timeout(Duration::from_secs(10), request.send()).await {
            Ok(Ok(response)) if response.status().is_success() => response,
            Ok(Ok(response)) => {
                tracing::debug!(
                    event = "proxy_prefetch_status",
                    status = response.status().as_u16()
                );
                continue;
            }
            Ok(Err(error)) => {
                tracing::debug!(
                    event = "proxy_prefetch_failed",
                    timeout = error.is_timeout(),
                    connect = error.is_connect()
                );
                continue;
            }
            Err(_) => {
                tracing::debug!(event = "proxy_prefetch_timeout");
                continue;
            }
        };
        let mut stream = response.bytes_stream();
        let mut offset = from;
        while let Some(item) = stream.next().await {
            let Ok(bytes) = item else {
                break;
            };
            entry.cache_extend(offset, &bytes);
            offset = offset.saturating_add(bytes.len() as u64);
            if offset >= want_end {
                break;
            }
        }
        if offset > from {
            tracing::debug!(event = "proxy_prefetch", bytes = offset - from);
            return;
        }
    }
}

struct ActiveGuard(Arc<StreamEntry>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
        self.0.touch();
    }
}

fn validate_descriptor(descriptor: &UpstreamDescriptor) -> Result<(), ProxyError> {
    validate_urls(descriptor, "https", false)?;
    validate_common(descriptor)
}

#[cfg(debug_assertions)]
fn validate_loopback_descriptor(descriptor: &UpstreamDescriptor) -> Result<(), ProxyError> {
    validate_urls(descriptor, "http", true)?;
    validate_common(descriptor)
}

fn validate_urls(
    descriptor: &UpstreamDescriptor,
    scheme: &str,
    require_loopback: bool,
) -> Result<(), ProxyError> {
    for url in std::iter::once(&descriptor.url).chain(descriptor.fallback_urls.iter()) {
        if url.scheme() != scheme
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err(ProxyError::InvalidRegistration);
        }
        if require_loopback {
            if !is_loopback_url(url) {
                return Err(ProxyError::InvalidRegistration);
            }
        } else if is_private_host(url.host_str().unwrap_or_default()) {
            // 纵深防御：生产注册只接受公网媒体地址，避免本机代理被当成
            // 访问内网/环回 https 服务的受限转发器。
            return Err(ProxyError::InvalidRegistration);
        }
    }
    Ok(())
}

/// 是否为本机/私网/链路本地地址。只做字面量判断，不做 DNS 解析——
/// 在注册路径上引入阻塞解析不划算，且解析结果自带重绑定窗口。
fn is_private_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return true;
    }
    // `Url::host_str()` 对 IPv6 会带方括号（如 `[::1]`），解析前先剥掉。
    let bare = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    match bare.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified()
        }
        Ok(IpAddr::V6(v6)) => {
            let first = v6.segments()[0];
            // fc00::/7 唯一本地地址、fe80::/10 链路本地地址
            v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

fn is_loopback_url(url: &Url) -> bool {
    url.host_str()
        .map(|host| {
            let bare = host
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
                .unwrap_or(host);
            bare.eq_ignore_ascii_case("localhost")
                || bare
                    .parse::<IpAddr>()
                    .map(|address| address.is_loopback())
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn validate_common(descriptor: &UpstreamDescriptor) -> Result<(), ProxyError> {
    if !descriptor.mime_type.starts_with("audio/")
        || HeaderValue::from_str(&descriptor.mime_type).is_err()
    {
        return Err(ProxyError::InvalidRegistration);
    }
    for name in descriptor.headers.keys() {
        if is_sensitive_header(name) {
            return Err(ProxyError::SensitiveHeader);
        }
    }
    Ok(())
}

fn is_sensitive_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str().to_ascii_lowercase().as_str(),
        "cookie" | "authorization" | "proxy-authorization"
    )
}

fn diagnostics_enabled() -> bool {
    std::env::var("CHAPTUNE_DIAGNOSTICS")
        .map(|value| value != "0")
        .unwrap_or(false)
}

fn add_cors(request: &HeaderMap, response: &mut HeaderMap) {
    let Some(origin_header) = request.get(http::header::ORIGIN) else {
        return;
    };
    let Some(origin) = origin_header.to_str().ok() else {
        return;
    };
    let tauri_origin = matches!(origin, "http://tauri.localhost" | "https://tauri.localhost");
    // dev 源只在调试构建里放行：生产二进制若仍认 1420，本机任何占用该端口的
    // 进程都能拿到本代理的跨域读取权限。
    let dev_origin = cfg!(debug_assertions)
        && matches!(origin, "http://127.0.0.1:1420" | "http://localhost:1420");
    if tauri_origin || dev_origin {
        response.insert(
            http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
            origin_header.clone(),
        );
        response.insert(
            http::header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static("Content-Range, Content-Length, Accept-Ranges, Content-Type"),
        );
        response.insert(http::header::VARY, HeaderValue::from_static("Origin"));
    }
}

fn status_code(status: reqwest::StatusCode) -> StatusCode {
    StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY)
}

fn status_response(status: StatusCode, request_headers: &HeaderMap) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    add_cors(request_headers, &mut headers);
    (status, headers).into_response()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
