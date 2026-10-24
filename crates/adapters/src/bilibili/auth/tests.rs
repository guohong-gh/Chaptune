use super::*;

#[test]
fn accepts_full_cookie_and_bare_sessdata() {
    let full = normalize_credential("SESSDATA=abc%2C123; bili_jct=xyz").unwrap();
    assert_eq!(full.expose(), "SESSDATA=abc%2C123; bili_jct=xyz");
    let bare = normalize_credential("  abc%2C123  ").unwrap();
    assert_eq!(bare.expose(), "SESSDATA=abc%2C123");
}

#[test]
fn rejects_malformed_or_unsafe_cookie() {
    for value in [
        "",
        "foo=bar",
        "SESSDATA=abc\r\nInjected: 1",
        "SESSDATA=abc\0",
        &"x".repeat(MAX_COOKIE_BYTES + 1),
    ] {
        assert_eq!(
            normalize_credential(value).unwrap_err().code,
            ErrorCode::InvalidCookie,
            "{value:?}"
        );
    }
}

#[test]
fn does_not_debug_print_the_secret() {
    let cookie = normalize_credential("SESSDATA=super-secret").unwrap();
    assert!(!format!("{cookie:?}").contains("super-secret"));
}

use std::sync::Arc;

use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chaptune_core::{CookieProvider, SecretCookie};
use serde_json::{json, Value};

struct NoCookie;

impl CookieProvider for NoCookie {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(None)
    }
}

async fn start_nav(response: Value, status: StatusCode) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new().route(
        "/x/web-interface/nav",
        get(move || {
            let response = response.clone();
            async move { (status, Json(response)) }
        }),
    );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

#[tokio::test]
async fn check_auth_reports_login_anonymous_and_network_states() {
    let (base, handle) = start_nav(
        json!({"code": 0, "data": {"isLogin": true}}),
        StatusCode::OK,
    )
    .await;
    let check = check_auth(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert!(check.is_login);
    assert!(check.checked_at_ms > 0);
    handle.abort();

    let (base, handle) = start_nav(
        json!({"code": 0, "data": {"isLogin": false}}),
        StatusCode::OK,
    )
    .await;
    let check = check_auth(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert!(!check.is_login);
    handle.abort();

    let (base, handle) = start_nav(json!({"code": -101}), StatusCode::OK).await;
    let check = check_auth(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert!(!check.is_login);
    handle.abort();

    let (base, handle) = start_nav(json!({"code": 0}), StatusCode::SERVICE_UNAVAILABLE).await;
    assert_eq!(
        check_auth(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
            .await
            .unwrap_err()
            .code,
        ErrorCode::NetworkError
    );
    handle.abort();
}

#[test]
fn normalizes_lowercase_and_character_class_edge_cases() {
    assert_eq!(
        normalize_credential(" sessdata=abc ").unwrap().expose(),
        "sessdata=abc"
    );
    assert_eq!(
        normalize_credential("abc.def-ghi_jkl~%").unwrap().expose(),
        "SESSDATA=abc.def-ghi_jkl~%"
    );
    for value in ["abc!", "abc def", "=abc", "SESSDATA="] {
        assert_eq!(
            normalize_credential(value).unwrap_err().code,
            ErrorCode::InvalidCookie,
            "{value:?}"
        );
    }
}
