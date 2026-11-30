use chaptune_adapters::{is_valid_bvid, normalize_cover_url};
use chaptune_core::{
    AccountProfile, AppError, AuthCheck, AuthStatus, ErrorCode, FavoriteFolder, FeedPage,
    FollowingPage, LibraryVideo, MoveDirection, PlaybackSource, Playlist, PlaylistDetail,
    QrLoginPoll, QrLoginSession, ResolvedVideo, RuntimeConfig, SavedTrack, Settings, VideoDetail,
    WatchRecord, WatchSync,
};
use tauri::{Manager, State};

use crate::resources::ResourceStats;
use crate::state::AppState;

/// 与前端提示保持一致：歌单名 80 字符、曲目标题 120 字符。
const MAX_PLAYLIST_NAME_CHARS: usize = 80;
const MAX_TRACK_TITLE_CHARS: usize = 120;
/// 观看记录字段上限：标题比曲目标题宽松一点，作者与封面按展示长度给。
const MAX_WATCH_TITLE_CHARS: usize = 200;
const MAX_WATCH_AUTHOR_CHARS: usize = 100;

#[tauri::command]
pub fn get_runtime_config(state: State<'_, AppState>) -> RuntimeConfig {
    state.runtime.clone()
}

#[tauri::command]
pub fn get_resource_stats(state: State<'_, AppState>) -> ResourceStats {
    state.resources.snapshot()
}

#[tauri::command]
pub async fn parse_video(
    state: State<'_, AppState>,
    input: String,
) -> Result<ResolvedVideo, AppError> {
    let input = input.trim();
    if input.is_empty() || input.len() > 2048 {
        return Err(AppError::new(ErrorCode::InvalidUrl));
    }
    state.service.parse_video(input).await
}

#[tauri::command]
pub async fn list_library(state: State<'_, AppState>) -> Result<Vec<LibraryVideo>, AppError> {
    state.service.list_library().await
}

#[tauri::command]
pub async fn get_video(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<VideoDetail, AppError> {
    state.service.get_video(&video_id).await
}

#[tauri::command]
pub async fn prepare_playback(
    state: State<'_, AppState>,
    track_id: String,
) -> Result<PlaybackSource, AppError> {
    state.service.prepare_playback(&track_id).await
}

#[tauri::command]
pub fn release_stream(state: State<'_, AppState>, token: String) -> Result<(), AppError> {
    state.service.release_stream(&token);
    Ok(())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    state.service.get_settings().await
}

#[tauri::command]
pub async fn set_autoplay_next(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<Settings, AppError> {
    state.service.set_autoplay_next(enabled).await
}

#[tauri::command]
pub async fn list_favorites(state: State<'_, AppState>) -> Result<Vec<SavedTrack>, AppError> {
    state.service.list_favorites().await
}

#[tauri::command]
pub async fn set_favorite(
    state: State<'_, AppState>,
    track_id: String,
    favorite: bool,
) -> Result<SavedTrack, AppError> {
    require_id(&track_id)?;
    state.service.set_favorite(&track_id, favorite).await
}

#[tauri::command]
pub async fn rename_track(
    state: State<'_, AppState>,
    track_id: String,
    title: Option<String>,
) -> Result<SavedTrack, AppError> {
    require_id(&track_id)?;
    // 空串/纯空白表示「恢复原标题」，交给 service 按 None 处理。
    let title = optional_text(title, MAX_TRACK_TITLE_CHARS)?;
    state.service.rename_track(&track_id, title).await
}

#[tauri::command]
pub async fn list_playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, AppError> {
    state.service.list_playlists().await
}

#[tauri::command]
pub async fn create_playlist(
    state: State<'_, AppState>,
    name: String,
) -> Result<Playlist, AppError> {
    let name = require_text(&name, MAX_PLAYLIST_NAME_CHARS)?;
    state.service.create_playlist(&name).await
}

#[tauri::command]
pub async fn rename_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
) -> Result<Playlist, AppError> {
    require_id(&playlist_id)?;
    let name = require_text(&name, MAX_PLAYLIST_NAME_CHARS)?;
    state.service.rename_playlist(&playlist_id, &name).await
}

#[tauri::command]
pub async fn delete_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<(), AppError> {
    require_id(&playlist_id)?;
    state.service.delete_playlist(&playlist_id).await
}

#[tauri::command]
pub async fn get_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistDetail, AppError> {
    require_id(&playlist_id)?;
    state.service.get_playlist(&playlist_id).await
}

#[tauri::command]
pub async fn add_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> Result<PlaylistDetail, AppError> {
    require_id(&playlist_id)?;
    require_id(&track_id)?;
    state.service.add_to_playlist(&playlist_id, &track_id).await
}

#[tauri::command]
pub async fn remove_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> Result<PlaylistDetail, AppError> {
    require_id(&playlist_id)?;
    require_id(&track_id)?;
    state
        .service
        .remove_from_playlist(&playlist_id, &track_id)
        .await
}

#[tauri::command]
pub async fn move_playlist_item(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
    direction: MoveDirection,
) -> Result<PlaylistDetail, AppError> {
    require_id(&playlist_id)?;
    require_id(&track_id)?;
    state
        .service
        .move_playlist_item(&playlist_id, &track_id, direction)
        .await
}

fn require_id(value: &str) -> Result<(), AppError> {
    if value.trim().is_empty() || value.len() > 128 {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    Ok(())
}

/// 必填短文本：去空白后不能为空，按**字符数**（不是字节数）限长。
fn require_text(value: &str, max_chars: usize) -> Result<String, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max_chars {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    Ok(trimmed.to_string())
}

/// 可选文本：`None` 与纯空白都归一到 `None`；超长直接拒绝，不做静默截断。
fn optional_text(value: Option<String>, max_chars: usize) -> Result<Option<String>, AppError> {
    match value {
        None => Ok(None),
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > max_chars {
                return Err(AppError::new(ErrorCode::InvalidInput));
            }
            Ok(Some(trimmed.to_string()))
        }
    }
}

#[tauri::command]
pub fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    state.service.auth_status()
}

#[tauri::command]
pub async fn import_cookie(
    state: State<'_, AppState>,
    cookie: String,
    replace_existing: Option<bool>,
) -> Result<AuthStatus, AppError> {
    if cookie.len() > 16 * 1024 {
        return Err(AppError::new(ErrorCode::InvalidCookie));
    }
    // 覆盖既有凭据等于把当前会话换成调用方给的 Cookie，必须由用户显式确认。
    // 首次导入（库里没有凭据）不受影响。
    let stored = state.service.auth_status()?.stored;
    if stored && !replace_existing.unwrap_or(false) {
        return Err(
            AppError::new(ErrorCode::InvalidInput).with_message("覆盖已保存的 Cookie 需要二次确认")
        );
    }
    state.service.import_cookie(&cookie).await
}

#[tauri::command]
pub fn clear_cookie(state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    state.service.clear_cookie()
}

#[tauri::command]
pub async fn check_auth(state: State<'_, AppState>) -> Result<AuthCheck, AppError> {
    state.service.check_auth().await
}

#[tauri::command]
pub async fn get_account_profile(state: State<'_, AppState>) -> Result<AccountProfile, AppError> {
    state.service.account_profile().await
}

#[tauri::command]
pub async fn start_qr_login(state: State<'_, AppState>) -> Result<QrLoginSession, AppError> {
    state.service.start_qr_login().await
}

#[tauri::command]
pub async fn poll_qr_login(
    state: State<'_, AppState>,
    qrcode_key: String,
) -> Result<QrLoginPoll, AppError> {
    state.service.qr_login_poll(&qrcode_key).await
}

#[tauri::command]
pub async fn feed_favorite_folders(
    state: State<'_, AppState>,
) -> Result<Vec<FavoriteFolder>, AppError> {
    state.service.feed_favorite_folders().await
}

#[tauri::command]
pub async fn feed_favorite_items(
    state: State<'_, AppState>,
    media_id: i64,
    page: u32,
) -> Result<FeedPage, AppError> {
    state.service.feed_favorite_items(media_id, page).await
}

#[tauri::command]
pub async fn feed_followings(
    state: State<'_, AppState>,
    page: u32,
) -> Result<FollowingPage, AppError> {
    state.service.feed_followings(page).await
}

#[tauri::command]
pub async fn feed_space_videos(
    state: State<'_, AppState>,
    mid: i64,
    page: u32,
) -> Result<FeedPage, AppError> {
    state.service.feed_space_videos(mid, page).await
}

#[tauri::command]
pub async fn feed_watch_later(state: State<'_, AppState>) -> Result<FeedPage, AppError> {
    state.service.feed_watch_later().await
}

#[tauri::command]
pub async fn feed_history(
    state: State<'_, AppState>,
    cursor: Option<String>,
) -> Result<FeedPage, AppError> {
    state.service.feed_history(cursor).await
}

/// 拉最近若干页 B 站历史并入本地观看记录；`force` 表示手动刷新。
#[tauri::command]
pub async fn sync_watch_history(
    state: State<'_, AppState>,
    pages: Option<u32>,
    force: Option<bool>,
) -> Result<WatchSync, AppError> {
    state
        .service
        .sync_watch_history(pages.unwrap_or(10), force.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn list_watch_records(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<WatchRecord>, AppError> {
    state.service.watch_records(limit.unwrap_or(200)).await
}

#[tauri::command]
pub async fn list_watch_records_by_mid(
    state: State<'_, AppState>,
    mid: i64,
    limit: Option<u32>,
) -> Result<Vec<WatchRecord>, AppError> {
    state
        .service
        .watch_records_by_mid(mid, limit.unwrap_or(200))
        .await
}

/// 播放器每 5 秒（以及暂停/切歌/退出时）上报一次绝对进度。
/// `flush=true` 会让后端立刻把进度回写 B 站，不等 60 秒节流窗口。
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn record_playback_progress(
    state: State<'_, AppState>,
    bvid: String,
    page_no: u32,
    cid: i64,
    title: String,
    author_mid: Option<i64>,
    author: Option<String>,
    cover_url: Option<String>,
    position_ms: i64,
    furthest_ms: i64,
    duration_ms: i64,
    flush: Option<bool>,
) -> Result<(), AppError> {
    if !is_valid_bvid(&bvid) {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    let title = require_text(&title, MAX_WATCH_TITLE_CHARS)?;
    let author = optional_text(author, MAX_WATCH_AUTHOR_CHARS)?;
    // 封面必须归一化成功才写库：非 hdslb 图床地址直接丢弃，而不是带着外链落盘。
    let cover_url = cover_url.and_then(|value| normalize_cover_url(value.trim()));
    state
        .service
        .record_playback_progress(
            &bvid,
            page_no,
            cid,
            &title,
            author_mid,
            author.as_deref(),
            cover_url.as_deref(),
            position_ms,
            furthest_ms,
            duration_ms,
            flush.unwrap_or(false),
        )
        .await
}

/// 副屏常驻：置顶由后端直接设置窗口，不依赖前端窗口权限。
#[tauri::command]
pub fn set_always_on_top(app: tauri::AppHandle, enabled: bool) -> Result<bool, AppError> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::new(ErrorCode::InternalError))?;
    window
        .set_always_on_top(enabled)
        .map_err(|_| AppError::new(ErrorCode::PlatformError))?;
    crate::sync_tray_top(&app, enabled);
    Ok(enabled)
}

#[tauri::command]
pub fn hide_main_window(app: tauri::AppHandle) -> Result<(), AppError> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::new(ErrorCode::InternalError))?;
    window
        .hide()
        .map_err(|_| AppError::new(ErrorCode::PlatformError))
}

/// 真正结束进程；关闭确认弹窗里的“退出程序”走这里，与收进托盘区分。
#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_text_rejects_blank_and_overlong_values() {
        assert!(require_text("", MAX_PLAYLIST_NAME_CHARS).is_err());
        assert!(require_text("   \t\n", MAX_PLAYLIST_NAME_CHARS).is_err());
        assert_eq!(
            require_text("  深夜歌单  ", MAX_PLAYLIST_NAME_CHARS).unwrap(),
            "深夜歌单"
        );

        let at_limit = "字".repeat(MAX_PLAYLIST_NAME_CHARS);
        assert!(require_text(&at_limit, MAX_PLAYLIST_NAME_CHARS).is_ok());
        // 80 个汉字是 240 字节：按字符计数，不应被误判超长。
        assert!(at_limit.len() > MAX_PLAYLIST_NAME_CHARS);

        let over_limit = "字".repeat(MAX_PLAYLIST_NAME_CHARS + 1);
        assert!(require_text(&over_limit, MAX_PLAYLIST_NAME_CHARS).is_err());
    }

    #[test]
    fn optional_text_normalizes_blank_and_keeps_the_limit() {
        assert_eq!(optional_text(None, MAX_TRACK_TITLE_CHARS).unwrap(), None);
        assert_eq!(
            optional_text(Some("   ".to_string()), MAX_TRACK_TITLE_CHARS).unwrap(),
            None
        );
        assert_eq!(
            optional_text(Some("  片头 ".to_string()), MAX_TRACK_TITLE_CHARS)
                .unwrap()
                .as_deref(),
            Some("片头")
        );
        let over_limit = "字".repeat(MAX_TRACK_TITLE_CHARS + 1);
        assert!(optional_text(Some(over_limit), MAX_TRACK_TITLE_CHARS).is_err());
    }

    #[test]
    fn cover_url_only_survives_for_the_hdslb_image_host() {
        assert_eq!(
            normalize_cover_url("http://i0.hdslb.com/bfs/archive/a.jpg").as_deref(),
            Some("https://i0.hdslb.com/bfs/archive/a.jpg")
        );
        assert_eq!(normalize_cover_url("https://evil.example/a.jpg"), None);
        assert_eq!(normalize_cover_url("   "), None);
    }
}
