use std::sync::Arc;

use axum::routing::get;
use axum::{Json, Router};
use chaptune_core::{AppError, CookieProvider, SecretCookie};
use serde_json::json;

use super::*;

#[test]
fn parses_favorite_folder_and_skips_broken_entries() {
    let folder = parse_folder(&json!({
        "id": 12345,
        "title": "  时政  ",
        "media_count": 42
    }))
    .expect("folder");
    assert_eq!(folder.media_id, 12345);
    assert_eq!(folder.title, "时政");
    assert_eq!(folder.media_count, 42);

    assert!(parse_folder(&json!({ "title": "no id" })).is_none());
    assert_eq!(
        parse_folder(&json!({ "id": 7, "title": "" }))
            .expect("folder")
            .title,
        "未命名收藏夹"
    );
}

#[test]
fn parses_following_user_and_normalizes_face() {
    let user = parse_following_user(&json!({
        "mid": 8899,
        "uname": "某 UP",
        "face": "http://i0.hdslb.com/bfs/face/a.jpg"
    }))
    .expect("user");
    assert_eq!(user.mid, 8899);
    assert_eq!(user.name, "某 UP");
    assert_eq!(
        user.face_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/face/a.jpg")
    );

    assert!(parse_following_user(&json!({ "mid": 0, "uname": "x" })).is_none());
    assert_eq!(
        parse_following_user(&json!({ "mid": 1, "uname": "" }))
            .expect("user")
            .name,
        "未命名 UP"
    );
}

#[test]
fn parses_favorite_media_with_duration_and_cover() {
    let item = parse_favorite_media(&json!({
        "bvid": "BV1Xdnc6jEbL",
        "title": "  一个收藏的视频  ",
        "cover": "http://i1.hdslb.com/bfs/archive/b.jpg",
        "duration": 754,
        "pubtime": 1710000000,
        "upper": { "name": "UP 名", "mid": 42 }
    }))
    .expect("item");
    assert_eq!(item.source_video_id, "BV1Xdnc6jEbL");
    assert_eq!(item.title, "一个收藏的视频");
    assert_eq!(item.author, "UP 名");
    assert_eq!(item.author_mid, Some(42));
    assert_eq!(item.duration_ms, 754_000);
    assert_eq!(
        item.cover_url.as_deref(),
        Some("https://i1.hdslb.com/bfs/archive/b.jpg")
    );
    assert_eq!(item.published_at_ms, Some(1_710_000_000_000));

    // 失效视频没有 bvid，直接丢弃，避免列表里出现点不开的条目。
    assert!(parse_favorite_media(&json!({ "title": "已失效视频" })).is_none());
    // 标题缺失时退回 bvid，保证列表可读。
    assert_eq!(
        parse_favorite_media(&json!({ "bvid": "BV1Xdnc6jEbL" }))
            .expect("item")
            .title,
        "BV1Xdnc6jEbL"
    );
}

#[test]
fn parses_space_video_length_text() {
    let item = parse_space_video(
        &json!({
            "bvid": "BV1Xdnc6jEbL",
            "title": "投稿",
            "author": "UP",
            "cover": "https://i2.hdslb.com/bfs/archive/c.jpg",
            "length": "12:34",
            "created": 1700000000
        }),
        42,
    )
    .expect("item");
    assert_eq!(item.author_mid, Some(42));
    assert_eq!(item.duration_ms, 754_000);
    assert_eq!(
        item.cover_url.as_deref(),
        Some("https://i2.hdslb.com/bfs/archive/c.jpg")
    );
    assert_eq!(item.published_at_ms, Some(1_700_000_000_000));
}

#[test]
fn parses_watch_later_and_history_items() {
    let later = parse_watch_later(&json!({
        "bvid": "BV1Xdnc6jEbL",
        "title": "稍后再看",
        "cover": "https://i0.hdslb.com/bfs/archive/d.jpg",
        "duration": 300,
        "add_at": 1700000000,
        "owner": { "name": "UP", "mid": 42 }
    }))
    .expect("later");
    assert_eq!(later.duration_ms, 300_000);
    assert_eq!(later.author, "UP");
    assert_eq!(later.author_mid, Some(42));

    let history = parse_history_item(&json!({
        "title": "看过",
        "cover": "https://i0.hdslb.com/bfs/archive/e.jpg",
        "author_name": "UP2",
        "author_mid": 42,
        "duration": 120,
        "progress": 90,
        "view_at": 1700000001,
        "history": { "bvid": "BV1Xdnc6jEbL", "business": "archive", "page": 2 }
    }))
    .expect("history");
    assert_eq!(history.source_video_id, "BV1Xdnc6jEbL");
    assert_eq!(history.duration_ms, 120_000);
    assert_eq!(history.published_at_ms, Some(1_700_000_001_000));
    assert_eq!(history.progress_ms, Some(90_000));
    assert_eq!(history.page_no, Some(2));
    assert_eq!(history.author_mid, Some(42));

    // 进度超过时长时截到时长，负值/缺失按未记录处理。
    let capped = parse_history_item(&json!({
        "title": "看完",
        "duration": 60,
        "progress": 90,
        "history": { "bvid": "BV1Xdnc6jEbL" }
    }))
    .expect("capped");
    assert_eq!(capped.progress_ms, Some(60_000));
    assert_eq!(capped.page_no, None);
    assert_eq!(capped.author_mid, None);

    assert!(parse_history_item(&json!({ "title": "无 bvid" })).is_none());
}

#[test]
fn history_cursor_is_serialized_and_rejected_when_exhausted() {
    let cursor = parse_history_cursor(&json!({
        "max": 1700000000,
        "view_at": 1700000001,
        "business": "archive"
    }))
    .expect("cursor");
    assert_eq!(
        cursor,
        r#"{"max":1700000000,"view_at":1700000001,"business":"archive"}"#
    );
    assert!(parse_history_cursor(&json!({ "max": 0 })).is_none());
}

#[test]
fn duration_text_handles_minutes_and_hours() {
    assert_eq!(parse_duration_text("12:34"), Some(754_000));
    assert_eq!(parse_duration_text("1:02:03"), Some(3_723_000));
    assert_eq!(parse_duration_text("45"), Some(45_000));
    assert_eq!(parse_duration_text(""), None);
    assert_eq!(parse_duration_text("1:2:3:4"), None);
    assert_eq!(parse_duration_text("a:b"), None);
}

#[test]
fn cover_url_only_allows_bilibili_image_hosts_over_https() {
    assert_eq!(
        cover_url("https://i0.hdslb.com/bfs/archive/x.jpg").as_deref(),
        Some("https://i0.hdslb.com/bfs/archive/x.jpg")
    );
    assert_eq!(
        cover_url("//i0.hdslb.com/bfs/archive/x.jpg").as_deref(),
        Some("https://i0.hdslb.com/bfs/archive/x.jpg")
    );
    assert_eq!(cover_url("http://example.com/x.jpg"), None);
    assert_eq!(cover_url("https://evil.example.com/x.jpg"), None);
    assert_eq!(cover_url("https://user:pass@i0.hdslb.com/x.jpg"), None);
    assert_eq!(cover_url("  "), None);
}

#[test]
fn space_video_accepts_pic_field_as_cover() {
    let item = parse_space_video(
        &json!({
            "bvid": "BV1Xdnc6jEbL",
            "title": "投稿",
            "pic": "//i2.hdslb.com/bfs/archive/c.jpg"
        }),
        42,
    )
    .expect("item");
    assert_eq!(item.author_mid, Some(42));
    assert_eq!(
        item.cover_url.as_deref(),
        Some("https://i2.hdslb.com/bfs/archive/c.jpg")
    );
}

#[test]
fn bvid_validation_keeps_list_clickable() {
    assert!(valid_bvid("BV1Xdnc6jEbL"));
    assert!(!valid_bvid("bv1xdnc6jebl"));
    assert!(!valid_bvid("BV1"));
    assert!(!valid_bvid("BV1Xdnc6jEbL!"));
    assert!(!valid_bvid(""));
}

struct NoCookie;

impl CookieProvider for NoCookie {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(None)
    }
}

#[tokio::test]
async fn history_keeps_cursor_when_filtered_items_shorten_the_page() {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new().route(
        "/x/web-interface/history/cursor",
        get(|| async {
            Json(json!({
                "code": 0,
                "data": {
                    "list": [
                        {
                            "title": "有效条目",
                            "duration": 120,
                            "progress": 30,
                            "history": { "bvid": "BV1Xdnc6jEbL" }
                        },
                        { "title": "失效条目" }
                    ],
                    "cursor": {
                        "max": 1700000000,
                        "view_at": 1700000001,
                        "business": "archive"
                    }
                }
            }))
        }),
    );
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let api = BilibiliApi::for_test(
        format!("http://127.0.0.1:{}", address.port()),
        Arc::new(NoCookie),
    );

    let page = history(&api, None).await.unwrap();

    // 过滤后只剩 1 条，但服务端 cursor 仍在，必须继续翻页。
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert_eq!(
        page.cursor.as_deref(),
        Some(r#"{"max":1700000000,"view_at":1700000001,"business":"archive"}"#)
    );
    handle.abort();
}
