use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::Query;
use axum::http::{header, HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chaptune_core::{AppError, CookieProvider, ErrorCode, SecretCookie};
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
        .route("/flaky", get(flaky))
        .route("/bad-json", get(|| async { (StatusCode::OK, "not-json") }))
        .route("/big", get(|| async { vec![b'x'; MAX_BODY_BYTES + 1] }))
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
        );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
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
        let error = api.request_once(path, &[], None, false).await.unwrap_err();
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
