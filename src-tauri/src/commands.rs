use chaptune_core::{
    AppError, AuthCheck, AuthStatus, ErrorCode, LibraryVideo, MoveDirection, PlaybackSource,
    Playlist, PlaylistDetail, ResolvedVideo, RuntimeConfig, SavedTrack, Settings, VideoDetail,
};
use tauri::State;

use crate::state::AppState;

#[tauri::command]
pub fn get_runtime_config(state: State<'_, AppState>) -> RuntimeConfig {
    state.runtime.clone()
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
