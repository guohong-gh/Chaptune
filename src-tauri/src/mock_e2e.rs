//! Local, network-free full-chain fixture for the S6 mock E2E.
//!
//! This module is only compiled for debug builds with the `mock-e2e` feature.
//! It never reads a real Cookie, never calls Bilibili, and serves a generated
//! silent WAV from an OS-assigned loopback port. The release binary has no
//! access to this adapter or the loopback proxy registration.

use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use bytes::Bytes;
use chaptune_adapters::{AudioStreamDescriptor, SourceAdapter};
use chaptune_core::{
    track_builder::now_ms, AccountProfile, AppError, AuthCheck, CookieProvider, CredentialStatus,
    CredentialStore, ErrorCode, LibraryVideo, MetadataStore, MoveDirection, Playlist,
    PlaylistDetail, ResolvedVideo, SavedTrack, SecretCookie, Settings, Track, TrackStrategy, Video,
    VideoDetail,
};
use chaptune_storage::SqliteStore;
use tokio::net::TcpListener;
use url::Url;

const TRACK_DURATION_MS: i64 = 3_000;
const TRACK_COUNT: usize = 3;
const VIDEO_DURATION_MS: i64 = TRACK_DURATION_MS * TRACK_COUNT as i64;

pub struct MockMedia {
    pub url: Url,
    pub port: u16,
}

pub async fn start_media_server() -> Result<MockMedia, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| "mock media bind failed".to_string())?;
    let address = listener
        .local_addr()
        .map_err(|_| "mock media address failed".to_string())?;
    let media = Arc::new(build_wav(9));
    let app = Router::new()
        .route("/media.wav", any(media_handler))
        .with_state(media);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let url = Url::parse(&format!("http://127.0.0.1:{}/media.wav", address.port()))
        .map_err(|_| "mock media URL failed".to_string())?;
    Ok(MockMedia {
        url,
        port: address.port(),
    })
}

async fn media_handler(
    State(media): State<Arc<Vec<u8>>>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "").into_response();
    }
    let total = media.len();
    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let range = range_header.and_then(|value| parse_range(value, total));
    if range_header.is_some() && range.is_none() {
        let mut response = (StatusCode::RANGE_NOT_SATISFIABLE, "").into_response();
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes */{total}"))
                .unwrap_or_else(|_| HeaderValue::from_static("bytes */0")),
        );
        return response;
    }

    let (status, start, end) = match range {
        Some((start, end)) => (StatusCode::PARTIAL_CONTENT, start, end),
        None => (StatusCode::OK, 0, total.saturating_sub(1)),
    };
    let length = end.saturating_sub(start) + 1;
    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    response_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response_headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&length.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );
    if status == StatusCode::PARTIAL_CONTENT {
        response_headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {start}-{end}/{total}"))
                .unwrap_or_else(|_| HeaderValue::from_static("bytes */0")),
        );
    }
    tracing::info!(
        event = "mock_media_served",
        status = status.as_u16(),
        range = range_header.unwrap_or("-"),
        bytes = length
    );
    if method == Method::HEAD {
        return (status, response_headers).into_response();
    }
    let body = Bytes::copy_from_slice(&media[start..=end]);
    (status, response_headers, Body::from(body)).into_response()
}

fn parse_range(value: &str, total: usize) -> Option<(usize, usize)> {
    let value = value.strip_prefix("bytes=")?;
    let (start, end) = value.split_once('-')?;
    if start.is_empty() {
        let suffix = end.parse::<usize>().ok()?;
        if suffix == 0 || total == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start = start.parse::<usize>().ok()?;
    if start >= total {
        return None;
    }
    let end = if end.is_empty() {
        total - 1
    } else {
        end.parse::<usize>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn build_wav(duration_seconds: u32) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44_100;
    const CHANNELS: u16 = 1;
    const BITS_PER_SAMPLE: u16 = 16;
    let sample_count = SAMPLE_RATE * duration_seconds;
    let data_len = sample_count * (CHANNELS as u32) * (BITS_PER_SAMPLE as u32 / 8);
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&CHANNELS.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(
        &(SAMPLE_RATE * CHANNELS as u32 * (BITS_PER_SAMPLE as u32 / 8)).to_le_bytes(),
    );
    wav.extend_from_slice(&(CHANNELS * (BITS_PER_SAMPLE / 8)).to_le_bytes());
    wav.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);
    wav
}

pub struct MockAdapter {
    media_url: Url,
}

impl MockAdapter {
    pub fn new(media_url: Url) -> Self {
        Self { media_url }
    }
}

#[async_trait]
impl SourceAdapter for MockAdapter {
    fn id(&self) -> &'static str {
        "mock"
    }

    fn can_handle(&self, _input: &str) -> bool {
        true
    }

    async fn resolve_video(&self, _input: &str) -> Result<ResolvedVideo, AppError> {
        let video_id = "mock-video-1".to_string();
        let source_video_id = "BV1MOCK".to_string();
        let tracks = (0..TRACK_COUNT)
            .map(|index| Track {
                id: format!("mock-track-{}", index + 1),
                video_id: video_id.clone(),
                source_video_id: source_video_id.clone(),
                page_no: 1,
                cid: 1,
                title: format!("Mock Part {}", index + 1),
                custom_title: None,
                start_ms: index as i64 * TRACK_DURATION_MS,
                end_ms: (index as i64 + 1) * TRACK_DURATION_MS,
                order_index: index as u32,
                strategy: TrackStrategy::Single,
            })
            .collect();
        Ok(ResolvedVideo {
            video: Video {
                id: video_id,
                source: "mock".to_string(),
                source_video_id,
                title: "Mock E2E Video".to_string(),
                duration_ms: VIDEO_DURATION_MS,
                page_count: 1,
                fetched_at_ms: now_ms(),
            },
            tracks,
            warnings: vec![],
        })
    }

    async fn resolve_audio_stream(
        &self,
        _track: &Track,
    ) -> Result<AudioStreamDescriptor, AppError> {
        Ok(AudioStreamDescriptor {
            upstream_url: self.media_url.clone(),
            fallback_urls: Vec::new(),
            headers: HeaderMap::new(),
            mime_type: "audio/wav".to_string(),
            expires_at_ms: None,
        })
    }

    fn normalize_credential(&self, input: &str) -> Result<SecretCookie, AppError> {
        if input.trim().is_empty() {
            return Err(AppError::new(ErrorCode::InvalidCookie));
        }
        Ok(SecretCookie::new(input.to_string()))
    }

    async fn check_auth(&self) -> Result<AuthCheck, AppError> {
        Ok(AuthCheck {
            is_login: false,
            checked_at_ms: now_ms(),
        })
    }

    async fn account_profile(&self) -> Result<AccountProfile, AppError> {
        Ok(AccountProfile {
            stored: true,
            is_login: Some(false),
            checked_at_ms: Some(now_ms()),
            ..AccountProfile::default()
        })
    }
}

pub struct MockStore {
    inner: SqliteStore,
}

impl MockStore {
    pub fn new() -> Self {
        Self {
            inner: SqliteStore::open_in_memory().expect("mock in-memory store"),
        }
    }
}

impl MetadataStore for MockStore {
    fn upsert_resolved(&self, resolved: &ResolvedVideo) -> Result<(), AppError> {
        self.inner.upsert_resolved(resolved)
    }

    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError> {
        self.inner.list_videos()
    }

    fn get_video(&self, video_id: &str) -> Result<Option<VideoDetail>, AppError> {
        self.inner.get_video(video_id)
    }

    fn get_track(&self, track_id: &str) -> Result<Option<Track>, AppError> {
        self.inner.get_track(track_id)
    }

    fn get_settings(&self) -> Result<Settings, AppError> {
        self.inner.get_settings()
    }

    fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError> {
        self.inner.set_autoplay_next(enabled)
    }

    fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError> {
        self.inner.list_favorites()
    }

    fn set_favorite(&self, track_id: &str, favorite: bool) -> Result<SavedTrack, AppError> {
        self.inner.set_favorite(track_id, favorite)
    }

    fn rename_track(&self, track_id: &str, title: Option<&str>) -> Result<SavedTrack, AppError> {
        self.inner.rename_track(track_id, title)
    }

    fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        self.inner.list_playlists()
    }

    fn create_playlist(&self, name: &str) -> Result<Playlist, AppError> {
        self.inner.create_playlist(name)
    }

    fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<Playlist, AppError> {
        self.inner.rename_playlist(playlist_id, name)
    }

    fn delete_playlist(&self, playlist_id: &str) -> Result<(), AppError> {
        self.inner.delete_playlist(playlist_id)
    }

    fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail, AppError> {
        self.inner.get_playlist(playlist_id)
    }

    fn add_to_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        self.inner.add_to_playlist(playlist_id, track_id)
    }

    fn remove_from_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        self.inner.remove_from_playlist(playlist_id, track_id)
    }

    fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError> {
        self.inner
            .move_playlist_item(playlist_id, track_id, direction)
    }

    fn upsert_watch_records(&self, records: &[chaptune_core::WatchRecord]) -> Result<(), AppError> {
        self.inner.upsert_watch_records(records)
    }

    fn list_watch_records(&self, limit: u32) -> Result<Vec<chaptune_core::WatchRecord>, AppError> {
        self.inner.list_watch_records(limit)
    }

    fn list_watch_records_by_mid(
        &self,
        mid: i64,
        limit: u32,
    ) -> Result<Vec<chaptune_core::WatchRecord>, AppError> {
        self.inner.list_watch_records_by_mid(mid, limit)
    }

    fn integrity_check(&self) -> Result<(), AppError> {
        self.inner.integrity_check()
    }
}

#[derive(Default)]
pub struct MockVault {
    cookie: Mutex<Option<SecretCookie>>,
}

impl CookieProvider for MockVault {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(self.cookie.lock().unwrap().clone())
    }
}

impl CredentialStore for MockVault {
    fn status(&self) -> Result<CredentialStatus, AppError> {
        Ok(CredentialStatus {
            stored: self.cookie.lock().unwrap().is_some(),
        })
    }

    fn set_cookie(&self, cookie: SecretCookie) -> Result<(), AppError> {
        *self.cookie.lock().unwrap() = Some(cookie);
        Ok(())
    }

    fn clear(&self) -> Result<(), AppError> {
        *self.cookie.lock().unwrap() = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_parser_handles_common_forms() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-50", 1000), Some((950, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=5-4", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    #[test]
    fn wav_header_is_well_formed() {
        let wav = build_wav(1);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 44_100 * 2);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 44_100);
    }
}
