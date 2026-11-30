use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chaptune_core::{AppError, CookieProvider, ErrorCode, SecretCookie};
use futures_util::StreamExt;
use serde_json::{json, Value};

use super::*;

struct StaticCookie(Option<&'static str>);

impl CookieProvider for StaticCookie {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(self.0.map(|value| SecretCookie::new(value.to_string())))
    }
}

struct FailingCookie;

impl CookieProvider for FailingCookie {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Err(AppError::new(ErrorCode::AuthExpired))
    }
}

async fn start_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/ok",
            get(|| async { Json(json!({"code": 0, "data": {"ok": true}})) }),
        )
        .route("/echo", get(echo))
        .route("/forbidden", get(|| async { StatusCode::FORBIDDEN }))
        .route("/missing", get(|| async { StatusCode::NOT_FOUND }))
        .route("/gone", get(|| async { StatusCode::GONE }))
        .route(
            "/limited",
            get(|| async { (StatusCode::TOO_MANY_REQUESTS, [(header::RETRY_AFTER, "3")]) }),
        )
        .route(
            "/limited-default",
            get(|| async { StatusCode::TOO_MANY_REQUESTS }),
        )
        .route(
            "/server-error",
            get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .route("/teapot", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route("/x/web-interface/nav", get(nav))
        .route("/flaky", get(flaky))
        .route("/bad-json", get(|| async { (StatusCode::OK, "not-json") }))
        .route("/big", get(|| async { vec![b'x'; MAX_BODY_BYTES + 1] }))
        .route("/endless", get(endless))
        .route("/null-data", get(|| async { Json(json!({"code": 0})) }))
        .route(
            "/envelope-auth",
            get(|| async { Json(json!({"code": -101})) }),
        )
        .route(
            "/envelope-risk",
            get(|| async { Json(json!({"code": -352})) }),
        )
        .route(
            "/envelope-signature",
            get(|| async { Json(json!({"code": -412})) }),
        )
        .route(
            "/envelope-not-found",
            get(|| async { Json(json!({"code": -400})) }),
        )
        .route(
            "/envelope-unknown",
            get(|| async { Json(json!({"code": 999})) }),
        )
        .route(
            "/redirect",
            get(|| async { (StatusCode::FOUND, [(header::LOCATION, "/ok")]) }),
        )
        .route("/report", post(report_echo))
        .route(
            "/report-bad-csrf",
            post(|| async { Json(json!({"code": -111})) }),
        );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

/// 永不结束的响应体：用来证明超限是"边读边判、立即断"，而不是"读完再判"。
async fn endless() -> axum::response::Response {
    let chunk = Bytes::from(vec![b'x'; 64 * 1024]);
    let stream = futures_util::stream::repeat(chunk).map(Ok::<_, std::io::Error>);
    (StatusCode::OK, axum::body::Body::from_stream(stream)).into_response()
}

async fn nav() -> Json<Value> {
    static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
    let mid = 9001 + ATTEMPTS.fetch_add(1, Ordering::Relaxed) as i64;
    Json(json!({
        "code": 0,
        "data": {
            "isLogin": true,
            "mid": mid,
            "wbi_img": {
                "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caf2ee5a8b16b0d4a0e1c0a1b0c0.png",
            }
        }
    }))
}

async fn flaky() -> (StatusCode, Json<Value>) {
    static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
    if ATTEMPTS.fetch_add(1, Ordering::Relaxed) == 0 {
        (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"code": 0})))
    } else {
        (
            StatusCode::OK,
            Json(json!({"code": 0, "data": {"retried": true}})),
        )
    }
}

async fn echo(headers: HeaderMap, Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    Json(json!({
        "code": 0,
        "data": {
            "cookie": headers
                .get(header::COOKIE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or(""),
            "bvid": query.get("bvid").cloned().unwrap_or_default(),
        }
    }))
}

async fn report_echo(headers: HeaderMap, body: Bytes) -> Json<Value> {
    Json(json!({
        "code": 0,
        "data": {
            "body": String::from_utf8_lossy(&body),
            "content_type": headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or(""),
            "cookie": headers
                .get(header::COOKIE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or(""),
        }
    }))
}

fn no_cookie() -> Arc<dyn CookieProvider> {
    Arc::new(StaticCookie(None))
}

#[tokio::test]
async fn forwards_query_and_cookie_through_the_configured_base_url() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, Arc::new(StaticCookie(Some("SESSDATA=secret"))));
    let value = api
        .get_json("/echo", &[("bvid", "BV1Xdnc6jEbL".to_string())])
        .await
        .unwrap();
    assert_eq!(value["cookie"], "SESSDATA=secret");
    assert_eq!(value["bvid"], "BV1Xdnc6jEbL");

    let anonymous = BilibiliApi::for_test(api.base_url.clone(), no_cookie());
    let value = anonymous.get_json("/echo", &[]).await.unwrap();
    assert_eq!(value["cookie"], "");
    handle.abort();
}

#[tokio::test]
async fn maps_http_statuses_without_retrying_or_redirecting() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, no_cookie());
    let cases = [
        ("/forbidden", ErrorCode::AccessDenied, false, None),
        ("/missing", ErrorCode::VideoNotFound, false, None),
        ("/gone", ErrorCode::VideoNotFound, false, None),
        ("/limited", ErrorCode::RateLimited, true, Some(3_000)),
        (
            "/limited-default",
            ErrorCode::RateLimited,
            true,
            Some(2_000),
        ),
        ("/server-error", ErrorCode::NetworkError, true, None),
        ("/teapot", ErrorCode::PlatformError, false, None),
        ("/redirect", ErrorCode::PlatformError, false, None),
    ];
    for (path, code, retryable, retry_after_ms) in cases {
        let error = api
            .request_once(&api.base_url, path, Some(&[]), None, None, false)
            .await
            .unwrap_err();
        assert_eq!(error.code, code, "{path}");
        assert_eq!(error.retryable, retryable, "{path}");
        assert_eq!(error.retry_after_ms, retry_after_ms, "{path}");
    }
    handle.abort();
}

#[tokio::test]
async fn rejects_malformed_oversized_and_non_success_envelopes() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, no_cookie());

    assert_eq!(
        api.get_json("/bad-json", &[]).await.unwrap_err().code,
        ErrorCode::ApiChanged
    );
    assert_eq!(
        api.get_json("/big", &[]).await.unwrap_err().code,
        ErrorCode::ApiChanged
    );
    assert_eq!(api.get_json("/null-data", &[]).await.unwrap(), Value::Null);
    assert_eq!(
        api.get_json("/envelope-auth", &[]).await.unwrap_err().code,
        ErrorCode::AuthRequired
    );
    assert_eq!(
        api.get_json("/envelope-risk", &[]).await.unwrap_err().code,
        ErrorCode::RiskControl
    );
    assert_eq!(
        api.get_json("/envelope-signature", &[])
            .await
            .unwrap_err()
            .code,
        ErrorCode::SignatureFailed
    );
    assert_eq!(
        api.get_json("/envelope-not-found", &[])
            .await
            .unwrap_err()
            .code,
        ErrorCode::VideoNotFound
    );
    assert_eq!(
        api.get_json("/envelope-unknown", &[])
            .await
            .unwrap_err()
            .code,
        ErrorCode::PlatformError
    );
    handle.abort();
}

/// C-01 回归：超限必须就地截断。
/// 旧实现 `response.bytes().await` 会一直读到 20s 请求超时才报 NetworkError；
/// 改成流式累计后应在毫秒级返回 ApiChanged。
#[tokio::test]
async fn aborts_an_endless_response_body_once_it_exceeds_the_cap() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, no_cookie());

    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        api.get_json("/endless", &[]),
    )
    .await
    .expect("超限响应没有被就地截断，仍在整段读取");

    assert_eq!(outcome.unwrap_err().code, ErrorCode::ApiChanged);
    handle.abort();
}

#[tokio::test]
async fn cookie_provider_errors_and_invalid_header_values_are_reported() {
    let (base, handle) = start_server().await;
    let failing = BilibiliApi::for_test(base.clone(), Arc::new(FailingCookie));
    assert_eq!(
        failing.get_json("/ok", &[]).await.unwrap_err().code,
        ErrorCode::AuthExpired
    );

    let invalid = BilibiliApi::for_test(base, Arc::new(StaticCookie(Some("bad\nvalue"))));
    assert_eq!(
        invalid.get_json("/ok", &[]).await.unwrap_err().code,
        ErrorCode::InvalidCookie
    );
    handle.abort();
}

#[tokio::test]
async fn a_cookie_changes_auth_error_mapping() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, Arc::new(StaticCookie(Some("SESSDATA=secret"))));
    assert_eq!(
        api.get_json("/envelope-auth", &[]).await.unwrap_err().code,
        ErrorCode::AuthExpired
    );
    handle.abort();
}

#[tokio::test]
async fn posts_urlencoded_form_with_the_saved_cookie() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(
        base,
        Arc::new(StaticCookie(Some("SESSDATA=secret; bili_jct=jct-token"))),
    );
    let value = api
        .post_form(
            "/report",
            &[
                ("aid", "13662970".to_string()),
                ("cid", "126654047".to_string()),
                ("progress", "1248".to_string()),
                ("csrf", "jct-token".to_string()),
            ],
        )
        .await
        .unwrap();
    let body = value["body"].as_str().unwrap();
    assert!(body.contains("aid=13662970"), "{body}");
    assert!(body.contains("cid=126654047"), "{body}");
    assert!(body.contains("progress=1248"), "{body}");
    assert!(body.contains("csrf=jct-token"), "{body}");
    assert_eq!(value["cookie"], "SESSDATA=secret; bili_jct=jct-token");
    assert_eq!(value["content_type"], "application/x-www-form-urlencoded");

    let rejected = api.post_form("/report-bad-csrf", &[]).await.unwrap_err();
    assert_eq!(rejected.code, ErrorCode::AuthExpired);
    handle.abort();
}

#[tokio::test]
async fn reads_cookie_values_without_network() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(
        base,
        Arc::new(StaticCookie(Some("SESSDATA=secret; bili_jct=jct-token"))),
    );
    assert_eq!(
        api.cookie_value("bili_jct").unwrap().as_deref(),
        Some("jct-token")
    );
    assert_eq!(api.cookie_value("missing").unwrap(), None);

    let anonymous = BilibiliApi::for_test(api.base_url.clone(), no_cookie());
    assert_eq!(anonymous.cookie_value("bili_jct").unwrap(), None);
    handle.abort();
}

#[tokio::test]
async fn account_session_does_not_reuse_the_previous_credential_after_invalidate() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(
        base,
        Arc::new(StaticCookie(Some("SESSDATA=old; bili_jct=jct-token"))),
    );
    let first = api.account_session().await.unwrap();
    let cached = api.account_session().await.unwrap();
    assert_eq!(first.mid, cached.mid);

    api.invalidate_session();
    let second = api.account_session().await.unwrap();
    assert_ne!(first.mid, second.mid);
    handle.abort();
}

#[tokio::test]
async fn production_constructor_uses_the_public_api_base() {
    let api = BilibiliApi::new(no_cookie());
    assert_eq!(api.base_url, API_BASE);
}

#[tokio::test]
async fn retries_one_network_error_then_succeeds() {
    let (base, handle) = start_server().await;
    let api = BilibiliApi::for_test(base, no_cookie());
    let value = api.get_json("/flaky", &[]).await.unwrap();
    assert_eq!(value["retried"], true);
    handle.abort();
}
