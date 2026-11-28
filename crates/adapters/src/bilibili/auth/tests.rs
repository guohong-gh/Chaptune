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

#[tokio::test]
async fn account_profile_reads_identity_and_upgrades_face_to_https() {
    let (base, handle) = start_nav(
        json!({
            "code": 0,
            "data": {
                "isLogin": true,
                "mid": 12345,
                "uname": "聆章测试",
                "face": "http://i0.hdslb.com/bfs/face/abc.jpg"
            }
        }),
        StatusCode::OK,
    )
    .await;
    let profile = account_profile(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert_eq!(profile.is_login, Some(true));
    assert_eq!(profile.nickname.as_deref(), Some("聆章测试"));
    assert_eq!(profile.mid, Some(12345));
    assert_eq!(
        profile.face_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/face/abc.jpg")
    );
    assert!(profile.checked_at_ms.unwrap_or(0) > 0);
    handle.abort();
}

#[tokio::test]
async fn account_profile_keeps_anonymous_identity_empty() {
    let (base, handle) = start_nav(
        json!({"code": 0, "data": {"isLogin": false}}),
        StatusCode::OK,
    )
    .await;
    let profile = account_profile(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert_eq!(profile.is_login, Some(false));
    assert_eq!(profile.nickname, None);
    assert_eq!(profile.mid, None);
    assert_eq!(profile.face_url, None);
    handle.abort();
}

#[tokio::test]
async fn account_profile_distinguishes_network_failure_from_logged_out() {
    let (base, handle) = start_nav(json!({"code": 0}), StatusCode::SERVICE_UNAVAILABLE).await;
    assert_eq!(
        account_profile(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
            .await
            .unwrap_err()
            .code,
        ErrorCode::NetworkError
    );
    handle.abort();
}

#[test]
fn normalizes_face_url_to_https_or_none() {
    assert_eq!(
        normalize_face_url("http://i0.hdslb.com/bfs/face/a.jpg").as_deref(),
        Some("https://i0.hdslb.com/bfs/face/a.jpg")
    );
    assert_eq!(
        normalize_face_url("https://i0.hdslb.com/bfs/face/a.jpg").as_deref(),
        Some("https://i0.hdslb.com/bfs/face/a.jpg")
    );
    assert_eq!(
        normalize_face_url("//i0.hdslb.com/bfs/face/a.jpg").as_deref(),
        Some("https://i0.hdslb.com/bfs/face/a.jpg")
    );
    assert_eq!(normalize_face_url("ftp://i0.hdslb.com/a.jpg"), None);
    assert_eq!(normalize_face_url("  "), None);
}

async fn start_qr_routes(generate: Value, poll: Value) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/x/passport-login/web/qrcode/generate",
            get(move || {
                let generate = generate.clone();
                async move { (StatusCode::OK, Json(generate)) }
            }),
        )
        .route(
            "/x/passport-login/web/qrcode/poll",
            get(move || {
                let poll = poll.clone();
                async move { (StatusCode::OK, Json(poll)) }
            }),
        );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

#[tokio::test]
async fn qr_login_session_reads_url_and_key() {
    let (base, handle) = start_qr_routes(
        json!({
            "code": 0,
            "data": {
                "url": "https://passport.bilibili.com/h5-app/passport/login/scan?navhide=1&qrcode_key=abc123",
                "qrcode_key": "abc123"
            }
        }),
        json!({"code": 0, "data": {"code": 86101}}),
    )
    .await;
    let session = login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
        .await
        .unwrap();
    assert_eq!(session.qrcode_key, "abc123");
    assert!(session.url.starts_with("https://passport.bilibili.com/"));
    assert!(session.url.contains("qrcode_key=abc123"));
    handle.abort();
}

#[tokio::test]
async fn qr_login_session_rejects_incomplete_or_unsafe_payload() {
    for generate in [
        json!({"code": 0, "data": {"qrcode_key": "abc"}}),
        json!({"code": 0, "data": {"url": "https://passport.bilibili.com/x", "qrcode_key": ""}}),
        json!({"code": 0, "data": {"url": "http://evil.example.com/x", "qrcode_key": "abc"}}),
    ] {
        let (base, handle) = start_qr_routes(generate, json!({"code": 0, "data": {}})).await;
        assert_eq!(
            login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)))
                .await
                .unwrap_err()
                .code,
            ErrorCode::ApiChanged
        );
        handle.abort();
    }
}

#[tokio::test]
async fn qr_login_poll_reports_each_waiting_state() {
    for (code, expected) in [
        (86101, QrLoginStatus::Pending),
        (86090, QrLoginStatus::Scanned),
        (86038, QrLoginStatus::Expired),
    ] {
        let (base, handle) = start_qr_routes(
            json!({"code": 0, "data": {}}),
            json!({"code": 0, "data": {"code": code}}),
        )
        .await;
        let result = poll_login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)), "abc123")
            .await
            .unwrap();
        assert_eq!(result.status, expected);
        assert!(result.cookie.is_none());
        handle.abort();
    }
}

#[tokio::test]
async fn qr_login_poll_extracts_cookie_from_redirect_url() {
    let (base, handle) = start_qr_routes(
        json!({"code": 0, "data": {}}),
        json!({
            "code": 0,
            "data": {
                "code": 0,
                "url": "https://passport.biligame.com/crossDomain?DedeUserID=123456&DedeUserID__ckMd5=abc123&SESSDATA=xyz%2C1710&bili_jct=csrf-token&gourl=https%3A%2F%2Fwww.bilibili.com%2F"
            }
        }),
    )
    .await;
    let result = poll_login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)), "abc123")
        .await
        .unwrap();
    assert_eq!(result.status, QrLoginStatus::Confirmed);
    let cookie = result.cookie.expect("confirmed carries a cookie");
    assert_eq!(
        cookie.expose(),
        "SESSDATA=xyz%2C1710; bili_jct=csrf-token; DedeUserID=123456; DedeUserID__ckMd5=abc123"
    );
    handle.abort();
}

#[tokio::test]
async fn qr_login_poll_rejects_broken_confirmation() {
    for poll in [
        json!({"code": 0, "data": {"code": 0}}),
        json!({"code": 0, "data": {"code": 0, "url": "https://passport.biligame.com/crossDomain?DedeUserID=1"}}),
        json!({"code": 0, "data": {"code": 99}}),
    ] {
        let (base, handle) = start_qr_routes(json!({"code": 0, "data": {}}), poll).await;
        assert_eq!(
            poll_login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)), "abc123")
                .await
                .unwrap_err()
                .code,
            ErrorCode::ApiChanged
        );
        handle.abort();
    }
}

#[tokio::test]
async fn qr_login_poll_rejects_unsafe_keys_without_network() {
    let api = BilibiliApi::for_test("http://127.0.0.1:1", Arc::new(NoCookie));
    for key in ["", "  ", "abc def", "abc;def", &"x".repeat(129)] {
        assert_eq!(
            poll_login_qrcode(&api, key).await.unwrap_err().code,
            ErrorCode::InvalidInput,
            "{key:?}"
        );
    }
}

async fn start_qr_routes_with_cookie(
    generate: Value,
    poll: Value,
    set_cookie: &'static str,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route(
            "/x/passport-login/web/qrcode/generate",
            get(move || {
                let generate = generate.clone();
                async move { (StatusCode::OK, Json(generate)) }
            }),
        )
        .route(
            "/x/passport-login/web/qrcode/poll",
            get(move || {
                let poll = poll.clone();
                async move { ([(axum::http::header::SET_COOKIE, set_cookie)], Json(poll)) }
            }),
        );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

#[tokio::test]
async fn qr_login_poll_falls_back_to_set_cookie_headers() {
    let (base, handle) = start_qr_routes_with_cookie(
        json!({"code": 0, "data": {}}),
        json!({
            "code": 0,
            "data": {
                "code": 0,
                "url": "https://passport.biligame.com/crossDomain?DedeUserID=123456"
            }
        }),
        "SESSDATA=from-header%2C1; Path=/; Domain=.bilibili.com",
    )
    .await;
    let result = poll_login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)), "abc123")
        .await
        .unwrap();
    assert_eq!(result.status, QrLoginStatus::Confirmed);
    assert_eq!(
        result.cookie.expect("header cookie").expose(),
        "SESSDATA=from-header%2C1"
    );
    handle.abort();
}

#[tokio::test]
async fn qr_login_poll_accepts_string_status_codes() {
    let (base, handle) = start_qr_routes(
        json!({"code": 0, "data": {}}),
        json!({"code": 0, "data": {"code": "86101"}}),
    )
    .await;
    let result = poll_login_qrcode(&BilibiliApi::for_test(base, Arc::new(NoCookie)), "abc123")
        .await
        .unwrap();
    assert_eq!(result.status, QrLoginStatus::Pending);
    handle.abort();
}
