use chaptune_core::{
    AccountProfile, AppError, AuthCheck, AuthStatus, ErrorCode, FavoriteFolder, FeedPage,
    FollowingPage, LibraryVideo, MoveDirection, PlaybackSource, Playlist, PlaylistDetail,
    QrLoginPoll, QrLoginSession, ResolvedVideo, RuntimeConfig, SavedTrack, Settings, VideoDetail,
    WatchRecord, WatchSync,
};
use tauri::{Manager, State};

use crate::resources::ResourceStats;
use crate::state::AppState;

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
    state.service.create_playlist(&name).await
}

#[tauri::command]
pub async fn rename_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
) -> Result<Playlist, AppError> {
    require_id(&playlist_id)?;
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

#[tauri::command]
pub fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    state.service.auth_status()
}

#[tauri::command]
pub async fn import_cookie(
    state: State<'_, AppState>,
    cookie: String,
) -> Result<AuthStatus, AppError> {
    if cookie.len() > 16 * 1024 {
        return Err(AppError::new(ErrorCode::InvalidCookie));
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
