use std::convert::Infallible;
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
        .route("/chunks-over", get(|| async { chunked_media(129).await }));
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

async fn start_proxy(sink: Arc<RecordingSink>) -> (ProxyHandle, String, CancellationToken) {
    let (upstream, upstream_shutdown) = start_upstream().await;
    let proxy = StreamProxy::start(
        ProxyLimits {
            idle_timeout: Duration::from_secs(60),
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
    assert_eq!(total, PER_STREAM_BYTES);
    assert!(
        aborted,
        "stream should abort once held bytes exceed the budget"
    );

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
