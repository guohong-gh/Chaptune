use std::sync::{Arc, Mutex};

use chaptune_adapters::{AudioStreamDescriptor, SourceAdapter};
use chaptune_core::{
    track_builder::now_ms, AppError, AuthCheck, AuthStatus, CredentialStore, ErrorCode,
    LibraryVideo, MetadataStore, MoveDirection, PlaybackSource, Playlist, PlaylistDetail,
    ResolvedVideo, SavedTrack, Settings, Track, VideoDetail,
};
use chaptune_stream_proxy::{ProxyHandle, UpstreamDescriptor};

pub struct AppService {
    adapter: Arc<dyn SourceAdapter>,
    store: Arc<dyn MetadataStore>,
    vault: Arc<dyn CredentialStore>,
    proxy: Option<Arc<ProxyHandle>>,
    #[cfg(debug_assertions)]
    allow_loopback_media: bool,
    last_auth: Mutex<Option<AuthCheck>>,
}

impl AppService {
    pub fn new(
        adapter: Arc<dyn SourceAdapter>,
        store: Arc<dyn MetadataStore>,
        vault: Arc<dyn CredentialStore>,
        proxy: Option<Arc<ProxyHandle>>,
    ) -> Self {
        Self {
            adapter,
            store,
            vault,
            proxy,
            #[cfg(debug_assertions)]
            allow_loopback_media: false,
            last_auth: Mutex::new(None),
        }
    }

    /// Debug-only constructor used by the local mock E2E harness. It permits
    /// the proxy to fetch the harness media server from loopback HTTP.
    #[cfg(debug_assertions)]
    pub fn new_with_loopback_media(
        adapter: Arc<dyn SourceAdapter>,
        store: Arc<dyn MetadataStore>,
        vault: Arc<dyn CredentialStore>,
        proxy: Option<Arc<ProxyHandle>>,
    ) -> Self {
        let mut service = Self::new(adapter, store, vault, proxy);
        service.allow_loopback_media = true;
        service
    }

    pub async fn parse_video(&self, input: &str) -> Result<ResolvedVideo, AppError> {
        let resolved = self.adapter.resolve_video(input).await?;
        let store = self.store.clone();
        let to_write = resolved.clone();
        tokio::task::spawn_blocking(move || store.upsert_resolved(&to_write))
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))??;
        Ok(resolved)
    }

    pub async fn shutdown(&self) {
        if let Some(proxy) = &self.proxy {
            proxy.shutdown().await;
        }
    }

    pub async fn list_library(&self) -> Result<Vec<LibraryVideo>, AppError> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || store.list_videos())
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?
    }

    pub async fn get_video(&self, video_id: &str) -> Result<VideoDetail, AppError> {
        let store = self.store.clone();
        let video_id = video_id.to_string();
        tokio::task::spawn_blocking(move || store.get_video(&video_id))
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))??
            .ok_or_else(|| AppError::new(ErrorCode::VideoNotFound))
    }

    pub async fn prepare_playback(&self, track_id: &str) -> Result<PlaybackSource, AppError> {
        let track = self.get_track(track_id).await?;
        let mut descriptor = self.adapter.resolve_audio_stream(&track).await?;
        if descriptor
            .expires_at_ms
            .map(|ms| now_ms() >= ms)
            .unwrap_or(false)
        {
            descriptor = self.adapter.resolve_audio_stream(&track).await?;
            if descriptor
                .expires_at_ms
                .map(|ms| now_ms() >= ms)
                .unwrap_or(false)
            {
                return Err(AppError::new(ErrorCode::StreamExpired));
            }
        }
        let proxy = self
            .proxy
            .as_ref()
            .ok_or_else(|| AppError::new(ErrorCode::ProxyError))?;
        let mime_type = descriptor.mime_type.clone();
        let upstream = to_upstream(descriptor);
        #[cfg(debug_assertions)]
        let ticket = if self.allow_loopback_media {
            proxy.register_loopback(upstream)
        } else {
            proxy.register(upstream)
        };
        #[cfg(debug_assertions)]
        let ticket = ticket.map_err(|_| AppError::new(ErrorCode::ProxyError))?;
        #[cfg(not(debug_assertions))]
        let ticket = proxy
            .register(upstream)
            .map_err(|_| AppError::new(ErrorCode::ProxyError))?;
        Ok(PlaybackSource {
            track_id: track.id,
            stream_token: ticket.token,
            stream_url: ticket.url,
            mime_type,
            start_ms: track.start_ms,
            end_ms: track.end_ms,
            expires_at_ms: ticket.expires_at_ms,
        })
    }

    pub fn release_stream(&self, token: &str) {
        if let Some(proxy) = &self.proxy {
            proxy.release(token);
        }
    }

    pub async fn get_settings(&self) -> Result<Settings, AppError> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || store.get_settings())
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?
    }

    pub async fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError> {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || store.set_autoplay_next(enabled))
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?
    }

    pub async fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError> {
        self.store_task(|store| store.list_favorites()).await
    }

    pub async fn set_favorite(
        &self,
        track_id: &str,
        favorite: bool,
    ) -> Result<SavedTrack, AppError> {
        let track_id = track_id.to_string();
        self.store_task(move |store| store.set_favorite(&track_id, favorite))
            .await
    }

    pub async fn rename_track(
        &self,
        track_id: &str,
        title: Option<String>,
    ) -> Result<SavedTrack, AppError> {
        let track_id = track_id.to_string();
        self.store_task(move |store| store.rename_track(&track_id, title.as_deref()))
            .await
    }

    pub async fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        self.store_task(|store| store.list_playlists()).await
    }

    pub async fn create_playlist(&self, name: &str) -> Result<Playlist, AppError> {
        let name = name.to_string();
        self.store_task(move |store| store.create_playlist(&name))
            .await
    }

    pub async fn rename_playlist(
        &self,
        playlist_id: &str,
        name: &str,
    ) -> Result<Playlist, AppError> {
        let playlist_id = playlist_id.to_string();
        let name = name.to_string();
        self.store_task(move |store| store.rename_playlist(&playlist_id, &name))
            .await
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<(), AppError> {
        let playlist_id = playlist_id.to_string();
        self.store_task(move |store| store.delete_playlist(&playlist_id))
            .await
    }

    pub async fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail, AppError> {
        let playlist_id = playlist_id.to_string();
        self.store_task(move |store| store.get_playlist(&playlist_id))
            .await
    }

    pub async fn add_to_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        let playlist_id = playlist_id.to_string();
        let track_id = track_id.to_string();
        self.store_task(move |store| store.add_to_playlist(&playlist_id, &track_id))
            .await
    }

    pub async fn remove_from_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        let playlist_id = playlist_id.to_string();
        let track_id = track_id.to_string();
        self.store_task(move |store| store.remove_from_playlist(&playlist_id, &track_id))
            .await
    }

    pub async fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError> {
        let playlist_id = playlist_id.to_string();
        let track_id = track_id.to_string();
        self.store_task(move |store| store.move_playlist_item(&playlist_id, &track_id, direction))
            .await
    }

    pub fn auth_status(&self) -> Result<AuthStatus, AppError> {
        let stored = self.vault.status()?.stored;
        let last = self.last_auth.lock().ok().and_then(|guard| guard.clone());
        Ok(AuthStatus {
            stored,
            is_login: last.as_ref().map(|check| check.is_login),
            checked_at_ms: last.map(|check| check.checked_at_ms),
        })
    }

    pub async fn import_cookie(&self, input: &str) -> Result<AuthStatus, AppError> {
        let cookie = self.adapter.normalize_credential(input)?;
        self.vault.set_cookie(cookie)?;
        let check = match self.adapter.check_auth().await {
            Ok(check) => {
                if let Ok(mut guard) = self.last_auth.lock() {
                    *guard = Some(check.clone());
                }
                Some(check)
            }
            Err(_) => None,
        };
        Ok(AuthStatus {
            stored: true,
            is_login: check.as_ref().map(|check| check.is_login),
            checked_at_ms: check.map(|check| check.checked_at_ms),
        })
    }

    pub fn clear_cookie(&self) -> Result<AuthStatus, AppError> {
        self.vault.clear()?;
        if let Ok(mut guard) = self.last_auth.lock() {
            *guard = None;
        }
        Ok(AuthStatus {
            stored: false,
            is_login: None,
            checked_at_ms: None,
        })
    }

    pub async fn check_auth(&self) -> Result<AuthCheck, AppError> {
        let check = self.adapter.check_auth().await?;
        if let Ok(mut guard) = self.last_auth.lock() {
            *guard = Some(check.clone());
        }
        Ok(check)
    }

    async fn store_task<T, F>(&self, task: F) -> Result<T, AppError>
    where
        T: Send + 'static,
        F: FnOnce(Arc<dyn MetadataStore>) -> Result<T, AppError> + Send + 'static,
    {
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || task(store))
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))?
    }

    async fn get_track(&self, track_id: &str) -> Result<Track, AppError> {
        let store = self.store.clone();
        let track_id = track_id.to_string();
        tokio::task::spawn_blocking(move || store.get_track(&track_id))
            .await
            .map_err(|_| AppError::new(ErrorCode::InternalError))??
            .ok_or_else(|| AppError::new(ErrorCode::VideoNotFound))
    }
}

fn to_upstream(descriptor: AudioStreamDescriptor) -> UpstreamDescriptor {
    UpstreamDescriptor {
        url: descriptor.upstream_url,
        fallback_urls: descriptor.fallback_urls,
        headers: descriptor.headers,
        mime_type: descriptor.mime_type,
        expires_at_ms: descriptor.expires_at_ms,
    }
}

#[cfg(test)]
mod tests;
