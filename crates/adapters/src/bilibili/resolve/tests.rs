use super::*;

fn select_audio_url(value: &serde_json::Value) -> Result<url::Url, AppError> {
    select_audio_urls(value).map(|(url, _)| url)
}

#[test]
fn converts_bilibili_seconds_to_milliseconds() {
    assert_eq!(number_to_ms(Some(&serde_json::json!(12))), Some(12_000));
    assert_eq!(number_to_ms(Some(&serde_json::json!(12.5))), Some(12_500));
    assert_eq!(number_to_ms(Some(&serde_json::json!("12"))), None);
    assert_eq!(number_to_ms(None), None);
}

#[test]
fn chooses_highest_bandwidth_aac_fmp4_audio_and_ignores_other_codecs() {
    let value = serde_json::json!({
        "dash": {
            "audio": [
                {
                    "codecs": "mp4a.40.2",
                    "mimeType": "audio/mp4",
                    "bandwidth": 128000,
                    "baseUrl": "https://media.example.test/a.m4s"
                },
                {
                    "codecs": "mp4a.40.5",
                    "mimeType": "audio/mp4",
                    "bandwidth": 64000,
                    "baseUrl": "https://media.example.test/b.m4s"
                },
                {
                    "codecs": "ec-3",
                    "mimeType": "audio/mp4",
                    "bandwidth": 999999,
                    "baseUrl": "https://media.example.test/c.m4s"
                },
                {
                    "codecs": "mp4a.40.2",
                    "mimeType": "audio/mp4",
                    "bandwidth": 999999,
                    "baseUrl": "http://insecure.example.test/d.m4s"
                }
            ]
        }
    });
    let selected = select_audio_url(&value).unwrap();
    assert_eq!(selected.as_str(), "https://media.example.test/a.m4s");
}

#[test]
fn prefers_official_backup_when_base_is_mcdn_and_keeps_base_as_fallback() {
    let value = serde_json::json!({
        "dash": {
            "audio": [{
                "codecs": "mp4a.40.2",
                "mimeType": "audio/mp4",
                "bandwidth": 175223,
                "baseUrl": "https://xy1x2x3x4xy.mcdn.bilivideo.cn:8082/a.m4s",
                "backupUrl": [
                    "https://upos-sz-mirrorcoso1.bilivideo.com/a.m4s",
                    "https://upos-sz-mirrorcoso1.bilivideo.com/a.m4s"
                ]
            }]
        }
    });
    let (primary, fallbacks) = select_audio_urls(&value).unwrap();
    assert_eq!(
        primary.as_str(),
        "https://upos-sz-mirrorcoso1.bilivideo.com/a.m4s"
    );
    assert_eq!(fallbacks.len(), 1);
    assert_eq!(
        fallbacks[0].as_str(),
        "https://xy1x2x3x4xy.mcdn.bilivideo.cn:8082/a.m4s"
    );

    let non_mcdn = serde_json::json!({
        "dash": {
            "audio": [{
                "codecs": "mp4a.40.2",
                "mimeType": "audio/mp4",
                "bandwidth": 1,
                "baseUrl": "https://upos-sz-mirrorcoso1.bilivideo.com/a.m4s",
                "backupUrl": ["https://backup.example.test/a.m4s"]
            }]
        }
    });
    let (primary, fallbacks) = select_audio_urls(&non_mcdn).unwrap();
    assert_eq!(
        primary.as_str(),
        "https://upos-sz-mirrorcoso1.bilivideo.com/a.m4s"
    );
    assert_eq!(fallbacks.len(), 1);
}

#[test]
fn accepts_snake_case_audio_fields_and_rejects_missing_or_unsafe_urls() {
    let snake_case = serde_json::json!({
        "dash": {
            "audio": [{
                "codecs": "mp4a.40.2",
                "mime_type": "audio/mp4",
                "base_url": "https://media.example.test/audio.m4s"
            }]
        }
    });
    assert_eq!(
        select_audio_url(&snake_case).unwrap().as_str(),
        "https://media.example.test/audio.m4s"
    );

    let no_audio = serde_json::json!({ "dash": { "video": [] } });
    assert_eq!(
        select_audio_url(&no_audio).unwrap_err().code,
        ErrorCode::NoAudioTrack
    );

    let only_video = serde_json::json!({
        "dash": {
            "audio": [{
                "codecs": "avc1.64001f",
                "mimeType": "video/mp4",
                "baseUrl": "https://media.example.test/video.m4s"
            }]
        }
    });
    assert_eq!(
        select_audio_url(&only_video).unwrap_err().code,
        ErrorCode::NoAudioTrack
    );

    for url in [
        "not a url",
        "https://user:pass@media.example.test/a.m4s",
        "https://media.example.test/a.m4s#fragment",
    ] {
        let value = serde_json::json!({
            "dash": {
                "audio": [{
                    "codecs": "mp4a.40.2",
                    "mimeType": "audio/mp4",
                    "baseUrl": url
                }]
            }
        });
        assert_eq!(
            select_audio_url(&value).unwrap_err().code,
            ErrorCode::ApiChanged,
            "{url}"
        );
    }
}

#[test]
fn extracts_only_verified_chapter_points() {
    let value = serde_json::json!({
        "view_points": [
            { "type": 2, "from": 0, "to": 12.5, "content": " 开场 " },
            { "type": 1, "from": 12.5, "to": 20, "content": "不是章节" },
            { "type": 2, "from": 20, "to": 40, "content": "第二段" },
            { "type": 2, "from": "bad", "to": 50, "content": "无效" }
        ]
    });
    let chapters = extract_chapters(&value).expect("chapters");
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].start_ms, 0);
    assert_eq!(chapters[0].end_ms, 12_500);
    assert_eq!(chapters[0].title, "开场");
    assert_eq!(chapters[1].start_ms, 20_000);
    assert_eq!(chapters[1].end_ms, 40_000);
}

#[test]
fn missing_or_empty_chapter_points_are_not_an_error() {
    assert!(extract_chapters(&serde_json::json!({})).is_none());
    assert!(extract_chapters(&serde_json::json!({ "view_points": [] })).is_none());
    assert!(extract_chapters(&serde_json::json!({
        "view_points": [{ "type": 1, "from": 0, "to": 10, "content": "x" }]
    }))
    .is_none());
}

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::Query;
use axum::routing::get;
use axum::{Json, Router};
use chaptune_core::{CookieProvider, SecretCookie, TrackStrategy};
use serde_json::{json, Value};

struct NoCookie;

impl CookieProvider for NoCookie {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(None)
    }
}

async fn start_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/x/web-interface/view", get(view))
        .route("/x/player/v2", get(player))
        .route("/x/player/playurl", get(playurl));
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{}", address.port()), handle)
}

async fn view(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    let bvid = query.get("bvid").map(String::as_str).unwrap_or("");
    match bvid {
        "BV0000000001" => Json(json!({"code": 0, "data": {"duration": 120, "pages": []}})),
        "BV0000000002" => Json(json!({
            "code": 0,
            "data": {
                "title": "缺 cid",
                "duration": 120,
                "pages": [{"page": 1, "duration": 120, "part": "P1"}]
            }
        })),
        "BV0000000003" => Json(json!({"code": -403, "message": "forbidden"})),
        _ => Json(json!({
            "code": 0,
            "data": {
                "title": "混合分P",
                "duration": 120,
                "pages": [
                    {"page": 1, "cid": 101, "duration": 60, "part": "第一P"},
                    {"page": 2, "cid": 102, "duration": 30, "part": "第二P"},
                    {"page": 3, "cid": 103, "duration": 30, "part": "第三P"}
                ]
            }
        })),
    }
}

async fn player(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    match query.get("cid").map(String::as_str) {
        Some("101") => Json(json!({
            "code": 0,
            "data": {
                "view_points": [
                    {"type": 2, "from": 0, "to": 20, "content": "开场"},
                    {"type": 2, "from": 20, "to": 60, "content": "主体"}
                ]
            }
        })),
        Some("102") => Json(json!({"code": 0, "data": {"view_points": []}})),
        Some("103") => Json(json!({"code": -352, "message": "risk"})),
        _ => Json(json!({"code": 0, "data": {"view_points": []}})),
    }
}

async fn playurl(Query(query): Query<HashMap<String, String>>) -> Json<Value> {
    if query.get("cid").map(String::as_str) == Some("104") {
        return Json(json!({"code": 0, "data": {"dash": {"audio": []}}}));
    }
    Json(json!({
        "code": 0,
        "data": {
            "dash": {
                "audio": [
                    {
                        "codecs": "mp4a.40.2",
                        "mimeType": "audio/mp4",
                        "bandwidth": 128000,
                        "baseUrl": "https://media.example.test/high.m4s"
                    },
                    {
                        "codecs": "mp4a.40.2",
                        "mimeType": "audio/mp4",
                        "bandwidth": 64000,
                        "baseUrl": "https://media.example.test/low.m4s"
                    }
                ]
            }
        }
    }))
}

fn api(base: String) -> BilibiliApi {
    BilibiliApi::for_test(base, Arc::new(NoCookie))
}

#[tokio::test]
async fn resolves_mixed_chapters_pages_and_probe_failures() {
    let (base, handle) = start_server().await;
    let resolved = resolve_video(&api(base), "BV1Xdnc6jEbL").await.unwrap();
    assert_eq!(resolved.video.title, "混合分P");
    assert_eq!(resolved.video.page_count, 3);
    assert_eq!(resolved.video.duration_ms, 120_000);
    assert_eq!(resolved.tracks.len(), 4);
    assert_eq!(resolved.tracks[0].strategy, TrackStrategy::Chapter);
    assert_eq!(resolved.tracks[1].strategy, TrackStrategy::Chapter);
    assert_eq!(resolved.tracks[2].strategy, TrackStrategy::Single);
    assert_eq!(resolved.tracks[3].strategy, TrackStrategy::Single);
    assert_eq!(resolved.tracks[0].start_ms, 0);
    assert_eq!(resolved.tracks[0].end_ms, 20_000);
    assert_eq!(resolved.tracks[2].title, "第二P");
    assert_eq!(resolved.tracks[3].title, "第三P");
    assert!(resolved.warnings.iter().any(|warning| {
        warning.code == WarningCode::ChapterProbeFailed && warning.page_no == Some(3)
    }));
    handle.abort();
}

#[tokio::test]
async fn resolves_audio_stream_and_ignores_video_metadata() {
    let (base, handle) = start_server().await;
    let resolved = resolve_video(&api(base.clone()), "BV1Xdnc6jEbL")
        .await
        .unwrap();
    let descriptor = resolve_audio_stream(&api(base), &resolved.tracks[0])
        .await
        .unwrap();
    assert_eq!(
        descriptor.upstream_url.as_str(),
        "https://media.example.test/high.m4s"
    );
    assert_eq!(descriptor.mime_type, "audio/mp4");
    assert!(descriptor.fallback_urls.is_empty());
    assert_eq!(
        descriptor.headers.get(REFERER).unwrap(),
        "https://www.bilibili.com/"
    );
    assert!(descriptor.headers.contains_key(USER_AGENT));
    let debug = format!("{descriptor:?}");
    assert!(!debug.contains("media.example.test"));
    assert!(debug.contains("<redacted>"));
    handle.abort();
}

#[tokio::test]
async fn reports_invalid_view_shapes_and_missing_audio() {
    let (base, handle) = start_server().await;
    for bvid in ["BV0000000001", "BV0000000002"] {
        assert_eq!(
            resolve_video(&api(base.clone()), bvid)
                .await
                .unwrap_err()
                .code,
            ErrorCode::ApiChanged,
            "{bvid}"
        );
    }
    assert_eq!(
        resolve_video(&api(base.clone()), "BV0000000003")
            .await
            .unwrap_err()
            .code,
        ErrorCode::PlatformError
    );

    let track = Track {
        id: "track".to_string(),
        video_id: "video".to_string(),
        source_video_id: "BV1Xdnc6jEbL".to_string(),
        page_no: 1,
        cid: 104,
        title: "无音频".to_string(),
        custom_title: None,
        start_ms: 0,
        end_ms: 1000,
        order_index: 0,
        strategy: TrackStrategy::Single,
    };
    assert_eq!(
        resolve_audio_stream(&api(base), &track)
            .await
            .unwrap_err()
            .code,
        ErrorCode::NoAudioTrack
    );
    handle.abort();
}
