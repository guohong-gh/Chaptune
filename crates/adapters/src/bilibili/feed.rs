//! 账号态来源列表：关注 UP、收藏夹、稍后再看、历史。
//!
//! 设计约束（见 CR-07）：
//! - 一次动作只发一次业务请求（`nav` 会话信息按 5 分钟缓存）；
//! - 只拉一页（`ps=20`），不做后台轮询、不预取音频；
//! - 返回值只保留听音频所需字段，封面只接受 B 站图床的 https 地址；
//! - 列表数据不落盘，仅存在于本次进程内存。

use chaptune_core::{AppError, FavoriteFolder, FeedPage, FeedVideo, FollowingPage, FollowingUser};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::api::BilibiliApi;
use super::wbi;

const PAGE_SIZE: u32 = 20;

#[derive(Serialize, Deserialize)]
struct HistoryCursor {
    max: i64,
    view_at: i64,
    business: String,
}

/// 收藏夹（默认「创建的收藏夹」）。
pub async fn favorite_folders(api: &BilibiliApi) -> Result<Vec<FavoriteFolder>, AppError> {
    let session = api.account_session().await?;
    let data = api
        .get_json(
            "/x/v3/fav/folder/created/list-all",
            &[("up_mid", session.mid.to_string())],
        )
        .await?;
    let list = data
        .get("list")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_folder).collect())
        .unwrap_or_default();
    Ok(list)
}

/// 收藏夹内容，`page` 从 1 开始。
pub async fn favorite_items(
    api: &BilibiliApi,
    media_id: i64,
    page: u32,
) -> Result<FeedPage, AppError> {
    let data = api
        .get_json(
            "/x/v3/fav/resource/list",
            &[
                ("media_id", media_id.to_string()),
                ("pn", page.to_string()),
                ("ps", PAGE_SIZE.to_string()),
                ("platform", "web".to_string()),
                ("order", "mctime".to_string()),
                ("type", "0".to_string()),
            ],
        )
        .await?;
    let items = data
        .get("medias")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_favorite_media).collect())
        .unwrap_or_default();
    let has_more = data
        .get("has_more")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(FeedPage {
        items,
        has_more,
        cursor: None,
    })
}

/// 我关注的 UP，`page` 从 1 开始。
pub async fn followings(api: &BilibiliApi, page: u32) -> Result<FollowingPage, AppError> {
    let session = api.account_session().await?;
    let data = api
        .get_json(
            "/x/relation/followings",
            &[
                ("vmid", session.mid.to_string()),
                ("pn", page.to_string()),
                ("ps", PAGE_SIZE.to_string()),
                ("order", "desc".to_string()),
                ("order_type", "attention".to_string()),
            ],
        )
        .await?;
    let users: Vec<FollowingUser> = data
        .get("list")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_following_user).collect())
        .unwrap_or_default();
    let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
    let has_more = if total > 0 {
        i64::from(page) * i64::from(PAGE_SIZE) < total
    } else {
        users.len() == PAGE_SIZE as usize
    };
    Ok(FollowingPage { users, has_more })
}

/// 某个 UP 的投稿视频，需要 WBI 签名。
pub async fn space_videos(api: &BilibiliApi, mid: i64, page: u32) -> Result<FeedPage, AppError> {
    let session = api.account_session().await?;
    let mixin = wbi::mixin_key(&session.img_key, &session.sub_key);
    let params = vec![
        ("mid".to_string(), mid.to_string()),
        ("ps".to_string(), PAGE_SIZE.to_string()),
        ("pn".to_string(), page.to_string()),
        ("order".to_string(), "pubdate".to_string()),
        ("platform".to_string(), "web".to_string()),
        ("web_location".to_string(), "1550101".to_string()),
        ("order_avoided".to_string(), "true".to_string()),
    ];
    let query = wbi::sign(&params, &mixin, now_secs());
    let data = api
        .get_json_raw_query("/x/space/wbi/arc/search", &query)
        .await?;
    let items: Vec<FeedVideo> = data
        .get("list")
        .and_then(|list| list.get("vlist"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| parse_space_video(item, mid))
                .collect()
        })
        .unwrap_or_default();
    let total = data
        .get("page")
        .and_then(|page| page.get("count"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let has_more = if total > 0 {
        i64::from(page) * i64::from(PAGE_SIZE) < total
    } else {
        items.len() == PAGE_SIZE as usize
    };
    Ok(FeedPage {
        items,
        has_more,
        cursor: None,
    })
}

/// 稍后再看（接口一次返回全部）。
pub async fn watch_later(api: &BilibiliApi) -> Result<FeedPage, AppError> {
    let data = api.get_json("/x/v2/history/toview", &[]).await?;
    let items = data
        .get("list")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_watch_later).collect())
        .unwrap_or_default();
    Ok(FeedPage {
        items,
        has_more: false,
        cursor: None,
    })
}

/// 历史记录，用 `cursor` 翻页。
pub async fn history(api: &BilibiliApi, cursor: Option<&str>) -> Result<FeedPage, AppError> {
    let parsed: Option<HistoryCursor> =
        cursor.and_then(|raw| serde_json::from_str::<HistoryCursor>(raw).ok());
    let params: Vec<(&str, String)> = match &parsed {
        Some(value) => vec![
            ("max", value.max.to_string()),
            ("view_at", value.view_at.to_string()),
            ("business", value.business.clone()),
            ("ps", PAGE_SIZE.to_string()),
        ],
        None => vec![("ps", PAGE_SIZE.to_string())],
    };
    let data = api
        .get_json("/x/web-interface/history/cursor", &params)
        .await?;
    let items: Vec<FeedVideo> = data
        .get("list")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_history_item).collect())
        .unwrap_or_default();
    let next = data.get("cursor").and_then(parse_history_cursor);
    // 服务端 cursor 仍在时就有下一页；不能用解析后的条数判断，失效/直播条目
    // 会被 parse_history_item 过滤，导致一页不足 20 条但并不代表没有后续。
    let has_more = next.is_some();
    Ok(FeedPage {
        items,
        has_more,
        cursor: next,
    })
}

fn parse_folder(value: &Value) -> Option<FavoriteFolder> {
    let media_id = value
        .get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)?;
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or("未命名收藏夹")
        .to_string();
    let media_count = value
        .get("media_count")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    Some(FavoriteFolder {
        media_id,
        title,
        media_count,
    })
}

fn parse_following_user(value: &Value) -> Option<FollowingUser> {
    let mid = value
        .get("mid")
        .and_then(Value::as_i64)
        .filter(|mid| *mid > 0)?;
    let name = value
        .get("uname")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("未命名 UP")
        .to_string();
    let face_url = value
        .get("face")
        .and_then(Value::as_str)
        .and_then(cover_url);
    Some(FollowingUser {
        mid,
        name,
        face_url,
    })
}

fn parse_favorite_media(value: &Value) -> Option<FeedVideo> {
    let bvid = value.get("bvid").and_then(Value::as_str).map(str::trim)?;
    if !valid_bvid(bvid) {
        return None;
    }
    let title = text_or(value.get("title"), bvid);
    let author = value
        .get("upper")
        .and_then(|upper| upper.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let cover_url = image_field(value);
    let author_mid = value
        .get("upper")
        .and_then(|upper| upper.get("mid"))
        .and_then(Value::as_i64)
        .filter(|mid| *mid > 0);
    Some(FeedVideo {
        source_video_id: bvid.to_string(),
        title,
        author,
        duration_ms: duration_ms(value.get("duration")),
        cover_url,
        published_at_ms: seconds_to_ms(value.get("pubtime")),
        progress_ms: None,
        page_no: None,
        author_mid,
    })
}

fn parse_space_video(value: &Value, mid: i64) -> Option<FeedVideo> {
    let bvid = value.get("bvid").and_then(Value::as_str).map(str::trim)?;
    if !valid_bvid(bvid) {
        return None;
    }
    let title = text_or(value.get("title"), bvid);
    let author = value
        .get("author")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let cover_url = image_field(value);
    let duration = value
        .get("length")
        .and_then(Value::as_str)
        .and_then(parse_duration_text)
        .or_else(|| {
            value
                .get("duration")
                .and_then(Value::as_f64)
                .map(|seconds| (seconds.max(0.0) * 1000.0).round() as i64)
        })
        .unwrap_or(0);
    Some(FeedVideo {
        source_video_id: bvid.to_string(),
        title,
        author,
        duration_ms: duration,
        cover_url,
        published_at_ms: seconds_to_ms(value.get("created")),
        progress_ms: None,
        page_no: None,
        author_mid: (mid > 0).then_some(mid),
    })
}

fn parse_watch_later(value: &Value) -> Option<FeedVideo> {
    let bvid = value.get("bvid").and_then(Value::as_str).map(str::trim)?;
    if !valid_bvid(bvid) {
        return None;
    }
    let title = text_or(value.get("title"), bvid);
    let author = value
        .get("owner")
        .and_then(|owner| owner.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let cover_url = image_field(value);
    let author_mid = value
        .get("owner")
        .and_then(|owner| owner.get("mid"))
        .and_then(Value::as_i64)
        .filter(|mid| *mid > 0);
    Some(FeedVideo {
        source_video_id: bvid.to_string(),
        title,
        author,
        duration_ms: duration_ms(value.get("duration")),
        cover_url,
        published_at_ms: seconds_to_ms(value.get("add_at")),
        progress_ms: None,
        page_no: None,
        author_mid,
    })
}

fn parse_history_item(value: &Value) -> Option<FeedVideo> {
    let bvid = value
        .get("history")
        .and_then(|history| history.get("bvid"))
        .and_then(Value::as_str)
        .or_else(|| value.get("bvid").and_then(Value::as_str))
        .map(str::trim)?;
    if !valid_bvid(bvid) {
        return None;
    }
    let title = text_or(value.get("title"), bvid);
    let author = value
        .get("author_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let cover_url = image_field(value);
    let duration = duration_ms(value.get("duration"));
    let progress_ms = value
        .get("progress")
        .and_then(Value::as_i64)
        .filter(|seconds| *seconds > 0)
        .map(|seconds| seconds.saturating_mul(1000))
        .map(|ms| clamp_position(ms, duration));
    let page_no = value
        .get("history")
        .and_then(|history| history.get("page"))
        .and_then(Value::as_i64)
        .filter(|page| *page >= 1)
        .map(|page| page as u32);
    let author_mid = value
        .get("author_mid")
        .and_then(Value::as_i64)
        .filter(|mid| *mid > 0);
    Some(FeedVideo {
        source_video_id: bvid.to_string(),
        title,
        author,
        duration_ms: duration,
        cover_url,
        published_at_ms: seconds_to_ms(value.get("view_at")),
        progress_ms,
        page_no,
        author_mid,
    })
}

fn parse_history_cursor(value: &Value) -> Option<String> {
    let max = value.get("max").and_then(Value::as_i64)?;
    if max <= 0 {
        return None;
    }
    let cursor = HistoryCursor {
        max,
        view_at: value.get("view_at").and_then(Value::as_i64).unwrap_or(0),
        business: value
            .get("business")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    };
    serde_json::to_string(&cursor).ok()
}

fn text_or(value: Option<&Value>, fallback: &str) -> String {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn valid_bvid(value: &str) -> bool {
    value.starts_with("BV")
        && (9..=16).contains(&value.len())
        && value.chars().all(|ch| ch.is_ascii_alphanumeric())
}

/// B 站不同列表接口对封面的字段命名不一致：收藏/历史用 `cover`，空间投稿用 `pic`。
fn image_field(value: &Value) -> Option<String> {
    ["cover", "pic"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .and_then(cover_url)
}

/// 只有 B 站图床的 https 地址可以通过；`http://` 自动升级为 https。
fn cover_url(value: &str) -> Option<String> {
    let raw = value.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = if let Some(rest) = raw.strip_prefix("//") {
        format!("https://{rest}")
    } else if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    };
    let url = url::Url::parse(&candidate).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    if host != "hdslb.com" && !host.ends_with(".hdslb.com") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(url.to_string())
}

/// 上游可能给出超过视频时长的进度（看完后再看、时长字段缺失等），
/// 超出部分一律截到时长，避免进度条超过 100%。
fn clamp_position(ms: i64, duration_ms: i64) -> i64 {
    if duration_ms > 0 {
        ms.clamp(0, duration_ms)
    } else {
        ms.max(0)
    }
}

fn duration_ms(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number
            .as_f64()
            .map(|seconds| (seconds.max(0.0) * 1000.0).round() as i64)
            .unwrap_or(0),
        Some(Value::String(text)) => parse_duration_text(text).unwrap_or(0),
        _ => 0,
    }
}

fn parse_duration_text(input: &str) -> Option<i64> {
    let parts: Vec<&str> = input.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut seconds: i64 = 0;
    for part in parts {
        let value: i64 = part.trim().parse().ok()?;
        seconds = seconds.checked_mul(60)?.checked_add(value)?;
    }
    Some(seconds.saturating_mul(1000))
}

fn seconds_to_ms(value: Option<&Value>) -> Option<i64> {
    value
        .and_then(Value::as_i64)
        .filter(|seconds| *seconds > 0)
        .map(|seconds| seconds.saturating_mul(1000))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
