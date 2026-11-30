use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::{header, HeaderValue};
use axum::routing::get;
use bytes::Bytes;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::*;

const CHUNK_BYTES: usize = 64 * 1024;
const PER_STREAM_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<UpstreamStatusEvent>>,
}

impl RecordingSink {
    fn events(&self) -> Vec<UpstreamStatusEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl UpstreamStatusSink for RecordingSink {
    fn on_status(&self, event: UpstreamStatusEvent) {
        self.events.lock().unwrap().push(event);
    }
}

async fn start_upstream() -> (String, CancellationToken) {
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/media", get(media))
        .route("/forbidden", get(|| async { StatusCode::FORBIDDEN }))
        .route("/gone", get(|| async { StatusCode::GONE }))
        .route(
            "/precondition",
            get(|| async { StatusCode::PRECONDITION_FAILED }),
        )
        .route("/missing", get(|| async { StatusCode::NOT_FOUND }))
        .route(
            "/limited",
            get(|| async {
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(header::RETRY_AFTER, "7")],
                    "wait",
                )
            }),
        )
        .route(
            "/server-error",
            get(|| async { (StatusCode::SERVICE_UNAVAILABLE, "upstream down") }),
        )
        .route(
            "/slow",
            get(|| async {
                sleep(Duration::from_millis(200)).await;
                "slow"
            }),
        )
        .route("/slow-stream", get(slow_stream))
        .route("/chunks-exact", get(|| async { chunked_media(128).await }))
        .route("/chunks-over", get(|| async { chunked_media(129).await }))
        .route("/flaky", get(flaky_media));
    let shutdown = CancellationToken::new();
    let token = shutdown.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(token.cancelled_owned())
            .await;
    });
    (format!("http://127.0.0.1:{}", addr.port()), shutdown)
}

async fn media(headers: HeaderMap) -> Response {
    let body = Bytes::from_static(b"0123456789abcdef");
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());

    let Some((start, end)) = range.and_then(|value| parse_range(value, body.len())) else {
        if range.is_some() {
            let mut response = (StatusCode::RANGE_NOT_SATISFIABLE, Body::empty()).into_response();
            response.headers_mut().insert(
                header::CONTENT_RANGE,
                HeaderValue::from_str(&format!("bytes */{}", body.len())).unwrap(),
            );
            return response;
        }
        let mut response = (StatusCode::OK, body.clone()).into_response();
        response
            .headers_mut()
            .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, HeaderValue::from(body.len()));
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        return response;
    };

    let slice = body.slice(start..=end);
    let mut response = (StatusCode::PARTIAL_CONTENT, slice.clone()).into_response();
    response.headers_mut().insert(
        header::CONTENT_RANGE,
        HeaderValue::from_str(&format!("bytes {start}-{end}/{}", body.len())).unwrap(),
    );
    response
        .headers_mut()
        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response
        .headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(slice.len()));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    response
}

fn parse_range(value: &str, len: usize) -> Option<(usize, usize)> {
    let spec = value.strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    if start.is_empty() {
        let suffix = end.parse::<usize>().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = len.saturating_sub(suffix);
        return Some((start, len - 1));
    }
    let start = start.parse::<usize>().ok()?;
    let end = if end.is_empty() {
        len - 1
    } else {
        end.parse::<usize>().ok()?.min(len - 1)
    };
    if start >= len || end < start {
        return None;
    }
    Some((start, end))
}

async fn slow_stream() -> Response {
    let stream = async_stream::stream! {
        yield Ok::<_, Infallible>(Bytes::from_static(b"first"));
        sleep(Duration::from_secs(5)).await;
        yield Ok::<_, Infallible>(Bytes::from_static(b"second"));
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "audio/mp4")],
        Body::from_stream(stream),
    )
        .into_response()
}

async fn chunked_media(chunks: usize) -> Response {
    let chunk = Bytes::from(vec![0u8; CHUNK_BYTES]);
    let stream = async_stream::stream! {
        for _ in 0..chunks {
            yield Ok::<_, Infallible>(chunk.clone());
        }
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "audio/mp4")],
        Body::from_stream(stream),
    )
        .into_response()
}

const FLAKY_BYTES: &[u8] = b"0123456789abcdef";
static FLAKY_CALLS: AtomicUsize = AtomicUsize::new(0);
static FLAKY_RANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// 第一次请求只发一半就断开连接，之后的请求按 Range 正常返回剩余字节，
/// 用来复现 B 站 CDN 传了约 10 MB 后掐断长连接的情况。
async fn flaky_media(headers: HeaderMap) -> Response {
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("bytes=0-")
        .to_string();
    FLAKY_RANGES.lock().unwrap().push(range.clone());
    let call = FLAKY_CALLS.fetch_add(1, Ordering::SeqCst);
    let start = range
        .strip_prefix("bytes=")
        .and_then(|spec| spec.split_once('-'))
        .and_then(|(start, _)| start.parse::<usize>().ok())
        .unwrap_or(0);
    let total = FLAKY_BYTES.len();
    if start >= total {
        let mut response = (StatusCode::RANGE_NOT_SATISFIABLE, Body::empty()).into_response();
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes */{total}")).unwrap(),
        );
        return response;
    }
    let body = if call == 0 {
        let stream = async_stream::stream! {
            yield Ok::<_, std::io::Error>(Bytes::from_static(b"01234567"));
            // 让首块先刷出去，确保客户端能收到响应头，再制造连接中断。
            sleep(Duration::from_millis(50)).await;
            yield Err(std::io::Error::other("upstream connection cut"));
        };
        Body::from_stream(stream)
    } else {
        Body::from(Bytes::copy_from_slice(&FLAKY_BYTES[start..]))
    };
    let mut response = (StatusCode::PARTIAL_CONTENT, body).into_response();
    response.headers_mut().insert(
        header::CONTENT_RANGE,
        HeaderValue::from_str(&format!("bytes {start}-{}/{}", total - 1, total)).unwrap(),
    );
    if call > 0 {
        response
            .headers_mut()
            .insert(header::CONTENT_LENGTH, HeaderValue::from(total - start));
    }
    response
}

async fn start_proxy(sink: Arc<RecordingSink>) -> (ProxyHandle, String, CancellationToken) {
    let (upstream, upstream_shutdown) = start_upstream().await;
    let proxy = StreamProxy::start(
        ProxyLimits {
            idle_timeout: Duration::from_secs(60),
            // 预算类测试依赖固定的小上限，不跟着生产默认值走。
            per_stream_bytes: PER_STREAM_BYTES,
            total_bytes: 4 * PER_STREAM_BYTES,
            ..ProxyLimits::default()
        },
        sink,
    )
    .await
    .unwrap();
    (proxy, upstream, upstream_shutdown)
}

fn descriptor(upstream: &str, path: &str) -> UpstreamDescriptor {
    UpstreamDescriptor {
        url: Url::parse(&format!("{upstream}{path}")).unwrap(),
        fallback_urls: Vec::new(),
        headers: HeaderMap::new(),
        mime_type: "audio/mp4".to_string(),
        expires_at_ms: None,
    }
}

#[tokio::test]
async fn forwards_get_head_range_and_cors_without_cache() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink.clone()).await;
    let upstream_descriptor = descriptor(&upstream, "/media");
    let debug = format!("{upstream_descriptor:?}");
    assert!(!debug.contains(&upstream));
    assert!(debug.contains("<redacted>"));
    let ticket = proxy.register_for_test(upstream_descriptor).unwrap();
    let client = reqwest::Client::new();

    let response = client
        .get(&ticket.url)
        .header(header::ORIGIN, "http://tauri.localhost")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://tauri.localhost"
    );
    assert_eq!(
        response.headers().get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "audio/mp4"
    );
    assert_eq!(
        response.bytes().await.unwrap(),
        Bytes::from_static(b"0123456789abcdef")
    );

    let response = client.head(&ticket.url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_LENGTH).unwrap(),
        "16"
    );
    assert!(response.bytes().await.unwrap().is_empty());

    let response = client
        .get(&ticket.url)
        .header(header::RANGE, "bytes=2-5")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes 2-5/16"
    );
    assert_eq!(response.bytes().await.unwrap(), Bytes::from_static(b"2345"));

    let response = client
        .get(&ticket.url)
        .header(header::ORIGIN, "https://evil.example")
        .send()
        .await
        .unwrap();
    assert!(response
        .headers()
        .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .is_none());

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn covers_open_ended_suffix_and_head_range_matrix() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink.clone()).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/media"))
        .unwrap();
    let client = reqwest::Client::new();

    let response = client
        .get(&ticket.url)
        .header(header::RANGE, "bytes=8-")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes 8-15/16"
    );
    assert_eq!(
        response.bytes().await.unwrap(),
        Bytes::from_static(b"89abcdef")
    );

    let response = client
        .get(&ticket.url)
        .header(header::RANGE, "bytes=-4")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes 12-15/16"
    );
    assert_eq!(response.bytes().await.unwrap(), Bytes::from_static(b"cdef"));

    let response = client
        .head(&ticket.url)
        .header(header::RANGE, "bytes=2-5")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes 2-5/16"
    );
    assert!(response.bytes().await.unwrap().is_empty());

    let response = client
        .get(&ticket.url)
        .header(header::RANGE, "bytes=99-")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        response.headers().get(header::CONTENT_RANGE).unwrap(),
        "bytes */16"
    );
    assert_eq!(
        sink.events()
            .iter()
            .filter(|event| event.kind == UpstreamStatusKind::RangeNotSatisfiable)
            .count(),
        1
    );

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn reports_upstream_statuses_and_forwards_retry_after() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink.clone()).await;
    let client = reqwest::Client::new();

    for (path, status, kind) in [
        (
            "/forbidden",
            StatusCode::FORBIDDEN,
            UpstreamStatusKind::ExpiredOrForbidden,
        ),
        (
            "/gone",
            StatusCode::GONE,
            UpstreamStatusKind::ExpiredOrForbidden,
        ),
        (
            "/precondition",
            StatusCode::PRECONDITION_FAILED,
            UpstreamStatusKind::ExpiredOrForbidden,
        ),
        (
            "/missing",
            StatusCode::NOT_FOUND,
            UpstreamStatusKind::NotFound,
        ),
    ] {
        let ticket = proxy
            .register_for_test(descriptor(&upstream, path))
            .unwrap();
        let response = client.get(&ticket.url).send().await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        assert!(
            sink.events()
                .iter()
                .any(|event| event.status == status.as_u16() && event.kind == kind),
            "{path}"
        );
    }

    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/limited"))
        .unwrap();
    let response = client.get(&ticket.url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers().get(header::RETRY_AFTER).unwrap(), "7");
    assert!(sink
        .events()
        .iter()
        .any(|event| event.kind == UpstreamStatusKind::RateLimited));

    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/server-error"))
        .unwrap();
    let response = client.get(&ticket.url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert!(sink
        .events()
        .iter()
        .any(|event| event.kind == UpstreamStatusKind::UpstreamServerError));

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn rejects_unknown_tokens_wrong_methods_and_unsafe_registrations() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let client = reqwest::Client::new();

    let response = client
        .get(format!("{}/stream/not-a-token", proxy.base_url()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/media"))
        .unwrap();
    let response = client.post(&ticket.url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    let mut http = descriptor("http://127.0.0.1:1", "/media");
    assert!(matches!(
        proxy.register(http.clone()),
        Err(ProxyError::InvalidRegistration)
    ));

    let mut insecure_fallback = descriptor("https://upos.example.com/a.m4s", "");
    insecure_fallback.fallback_urls = vec![Url::parse("http://127.0.0.1:1/media").unwrap()];
    assert!(matches!(
        proxy.register(insecure_fallback),
        Err(ProxyError::InvalidRegistration)
    ));

    http.url = Url::parse("https://upos.example.com/a.m4s").unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, HeaderValue::from_static("SESSDATA=secret"));
    http.headers = headers;
    assert!(matches!(
        proxy.register(http.clone()),
        Err(ProxyError::SensitiveHeader)
    ));

    let mut expired = descriptor("https://upos.example.com/a.m4s", "");
    expired.expires_at_ms = Some(now_ms() - 1);
    assert!(matches!(
        proxy.register(expired),
        Err(ProxyError::InvalidRegistration)
    ));

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn loopback_registration_serves_the_declared_audio_mime() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let mut loopback = descriptor(&upstream, "/media");
    loopback.mime_type = "audio/wav".to_string();
    let ticket = proxy.register_loopback(loopback).unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "audio/wav"
    );

    let mut public = descriptor("https://upos.example.com", "/a.m4s");
    public.mime_type = "audio/wav".to_string();
    assert!(matches!(
        proxy.register_loopback(public),
        Err(ProxyError::InvalidRegistration)
    ));

    let mut video = descriptor(&upstream, "/media");
    video.mime_type = "video/mp4".to_string();
    assert!(matches!(
        proxy.register_loopback(video),
        Err(ProxyError::InvalidRegistration)
    ));

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn retries_an_official_backup_when_the_primary_returns_5xx() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink.clone()).await;
    let mut descriptor = descriptor(&upstream, "/server-error");
    descriptor.fallback_urls = vec![Url::parse(&format!("{upstream}/media")).unwrap()];
    let ticket = proxy.register_for_test(descriptor).unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .header(header::RANGE, "bytes=0-3")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.bytes().await.unwrap(), Bytes::from_static(b"0123"));
    assert!(sink.events().is_empty());

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn resumes_upstream_stream_after_a_mid_body_disconnect() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/flaky"))
        .unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        response.bytes().await.unwrap(),
        Bytes::from_static(FLAKY_BYTES)
    );
    let ranges = FLAKY_RANGES.lock().unwrap().clone();
    assert!(ranges.len() >= 2, "应发生一次续传请求，实际 {ranges:?}");
    assert_eq!(ranges[0], "bytes=0-");
    assert_eq!(ranges[1], "bytes=8-", "续传请求应从未发完的偏移继续");

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn release_cancels_an_active_upstream_stream() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/slow-stream"))
        .unwrap();
    let client = reqwest::Client::new();
    let response = client.get(&ticket.url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(1), stream.next())
        .await
        .unwrap()
        .expect("first chunk")
        .unwrap();
    assert_eq!(first, Bytes::from_static(b"first"));

    proxy.release(&ticket.token);
    let next = tokio::time::timeout(Duration::from_secs(1), stream.next()).await;
    assert!(
        matches!(next, Ok(None) | Ok(Some(Err(_)))),
        "stream should be cancelled after token release"
    );

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn local_proxy_range_overhead_is_within_budget() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/media"))
        .unwrap();
    let client = reqwest::Client::new();

    for _ in 0..3 {
        let response = client
            .get(&ticket.url)
            .header(header::RANGE, "bytes=0-15")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.bytes().await.unwrap().len(), 16);
    }

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let started = Instant::now();
        let response = client
            .get(&ticket.url)
            .header(header::RANGE, "bytes=0-15")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.bytes().await.unwrap().len(), 16);
        samples.push(started.elapsed());
    }
    samples.sort();
    let p95 = samples[18];
    eprintln!("local proxy Range p95={p95:?}");
    assert!(
        p95 < Duration::from_millis(100),
        "local proxy Range p95 {p95:?} exceeds 100ms"
    );

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn aborts_stream_when_a_chunk_exceeds_the_byte_budget() {
    let (upstream, upstream_shutdown) = start_upstream().await;

    // Default limits serve /media (16 bytes) in full; the cases below shrink
    // one budget below that, so the failure is attributable to the budget.
    for limits in [
        ProxyLimits {
            per_stream_bytes: 8,
            ..ProxyLimits::default()
        },
        ProxyLimits {
            total_bytes: 8,
            ..ProxyLimits::default()
        },
    ] {
        let proxy = StreamProxy::start(limits, Arc::new(RecordingSink::default()))
            .await
            .unwrap();
        let ticket = proxy
            .register_for_test(descriptor(&upstream, "/media"))
            .unwrap();
        let aborted = match reqwest::Client::new().get(&ticket.url).send().await {
            Ok(response) => response.bytes().await.is_err(),
            Err(_) => true,
        };
        assert!(aborted, "oversized chunk should abort the response body");

        proxy.shutdown().await;
    }

    upstream_shutdown.cancel();
}

#[tokio::test]
async fn forwards_bytes_exactly_at_the_per_stream_budget() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/chunks-exact"))
        .unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.bytes().await.unwrap().len(), PER_STREAM_BYTES);

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn aborts_when_cumulative_held_bytes_exceed_the_per_stream_budget() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/chunks-over"))
        .unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let mut stream = response.bytes_stream();
    let mut total = 0usize;
    let mut aborted = false;
    while let Some(item) = stream.next().await {
        match item {
            Ok(bytes) => total += bytes.len(),
            Err(_) => {
                aborted = true;
                break;
            }
        }
    }
    // 上游总量为 129 × 64 KiB，预算为 128 × 64 KiB。代理在累计持有字节越过
    // 预算后中止；客户端最终读到的字节数受中止时机与本地缓冲影响，可能少于
    // 预算若干块，因此只约束“不越过预算且不提前太多”。
    assert!(total <= PER_STREAM_BYTES, "read {total} bytes past budget");
    assert!(
        total >= PER_STREAM_BYTES - 8 * CHUNK_BYTES,
        "stream aborted too early: {total}"
    );
    assert!(
        aborted,
        "stream should abort once held bytes exceed the budget"
    );

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn serves_subsequent_ranges_from_local_cache() {
    let sink = Arc::new(RecordingSink::default());
    let (proxy, upstream, upstream_shutdown) = start_proxy(sink).await;
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/media"))
        .unwrap();
    let http = reqwest::Client::new();

    let first = http
        .get(&ticket.url)
        .header(header::RANGE, "bytes=0-")
        .send()
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(first.bytes().await.unwrap().as_ref(), b"0123456789abcdef");

    // 第二次请求落在已转发的窗口里，应直接从缓存切出，且尊重请求的 end。
    let second = http
        .get(&ticket.url)
        .header(header::RANGE, "bytes=4-9")
        .send()
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        second
            .headers()
            .get(header::CONTENT_RANGE)
            .unwrap()
            .to_str()
            .unwrap(),
        "bytes 4-9/16"
    );
    assert_eq!(second.bytes().await.unwrap().as_ref(), b"456789");

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

#[tokio::test]
async fn first_byte_timeout_returns_bad_gateway() {
    let sink = Arc::new(RecordingSink::default());
    let (upstream, upstream_shutdown) = start_upstream().await;
    let proxy = StreamProxy::start(
        ProxyLimits {
            first_byte_timeout: Duration::from_millis(50),
            ..ProxyLimits::default()
        },
        sink,
    )
    .await
    .unwrap();
    let ticket = proxy
        .register_for_test(descriptor(&upstream, "/slow"))
        .unwrap();
    let response = reqwest::Client::new()
        .get(&ticket.url)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);

    proxy.shutdown().await;
    upstream_shutdown.cancel();
}

/// B-01 回归：后台预取必须和前台的并发、字节预算共用同一套闸门。
/// 只要任一闸门关着，预取就必须放弃，而不是无条件 spawn 一个上游请求。
#[tokio::test]
async fn prefetch_slot_never_bypasses_concurrency_or_byte_budget() {
    let semaphore = Arc::new(Semaphore::new(1));
    let buffered = Arc::new(BufferedBytes::default());

    // 并发额度被占满（模拟前台播放已用尽名额）→ 放弃预取。
    let held = semaphore.clone().try_acquire_owned().unwrap();
    assert!(
        reserve_prefetch_slot(&semaphore, &buffered, 1, 1024).is_none(),
        "并发额度耗尽时预取仍被放行"
    );
    drop(held);

    // 字节预算装不下 → 放弃预取。
    assert!(
        reserve_prefetch_slot(&semaphore, &buffered, 2048, 1024).is_none(),
        "字节预算不足时预取仍被放行"
    );

    // 两个闸门都开 → 拿到额度；额度释放后并发名额必须归还，否则长期运行会耗尽。
    let slot = reserve_prefetch_slot(
        &semaphore,
        &buffered,
        PREFETCH_BYTES as usize,
        (PREFETCH_BYTES as usize) * 2,
    );
    assert!(slot.is_some(), "预算充足时预取被误拒");
    drop(slot);
    assert!(
        semaphore.clone().try_acquire_owned().is_ok(),
        "预取结束后并发名额没有归还"
    );
}

/// B-03 回归：条目数上限生效，且不会误杀正在读的条目。
#[test]
fn registry_evicts_idle_entries_beyond_the_cap() {
    let make = || {
        Arc::new(StreamEntry {
            descriptor: descriptor("https://example.com", "/media"),
            last_access: Mutex::new(Instant::now()),
            active: AtomicUsize::new(0),
            cancelled: CancellationToken::new(),
            preferred: Mutex::new(None),
            cache: Mutex::new(CacheWindow::default()),
            total_length: Mutex::new(None),
        })
    };

    let mut idle = HashMap::new();
    for index in 0..(MAX_ENTRIES + 3) {
        idle.insert(format!("idle-{index}"), make());
    }
    evict_idle_entries(&mut idle, MAX_ENTRIES);
    assert_eq!(idle.len(), MAX_ENTRIES, "空闲条目没有被淘汰到上限");

    let mut busy = HashMap::new();
    for index in 0..(MAX_ENTRIES + 2) {
        let entry = make();
        entry.active.store(1, Ordering::Relaxed);
        busy.insert(format!("busy-{index}"), entry);
    }
    evict_idle_entries(&mut busy, MAX_ENTRIES);
    assert_eq!(busy.len(), MAX_ENTRIES + 2, "正在读取的条目被误杀");
}

/// B-04 回归：生产注册不得接受本机/私网地址，公网地址不能被误拒。
#[test]
fn rejects_private_and_loopback_hosts_on_registration() {
    for target in [
        "https://127.0.0.1/media",
        "https://10.1.2.3/media",
        "https://172.16.0.9/media",
        "https://192.168.1.10/media",
        "https://169.254.1.1/media",
        "https://[::1]/media",
        "https://[fd00::1]/media",
        "https://localhost/media",
        "https://foo.localhost/media",
    ] {
        let mut candidate = descriptor("https://example.com", "/media");
        candidate.url = Url::parse(target).unwrap();
        assert!(
            validate_descriptor(&candidate).is_err(),
            "{target} 未被拒绝"
        );
    }

    let mut public = descriptor("https://example.com", "/media");
    public.url = Url::parse("https://upos-sz-mirror.bilivideo.com/media").unwrap();
    assert!(validate_descriptor(&public).is_ok(), "公网地址被误拒");
}
