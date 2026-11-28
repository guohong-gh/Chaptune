use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chaptune_adapters::{AudioStreamDescriptor, QrLoginPollResult, SourceAdapter};
use chaptune_core::{
    track_builder::now_ms, AccountProfile, AppError, AuthCheck, AuthStatus, CookieProvider,
    CredentialStatus, CredentialStore, ErrorCode, LibraryVideo, MetadataStore, MoveDirection,
    Playlist, PlaylistDetail, QrLoginSession, QrLoginStatus, ResolvedVideo, SavedTrack,
    SecretCookie, Settings, Track, TrackStrategy, Video, VideoDetail, WatchRecord, WatchSource,
};
use chaptune_storage::SqliteStore;
use chaptune_stream_proxy::{
    ProxyHandle, ProxyLimits, StreamProxy, UpstreamStatusEvent, UpstreamStatusSink,
};

use super::{profile_cache_usable, AppService};

#[derive(Default)]
struct StoreState {
    videos: HashMap<String, VideoDetail>,
    settings: Settings,
    upserts: usize,
    watch: Vec<WatchRecord>,
}

struct FakeStore {
    state: Mutex<StoreState>,
}

impl FakeStore {
    fn new() -> Self {
        Self {
            state: Mutex::new(StoreState::default()),
        }
    }

    fn upserts(&self) -> usize {
        self.state.lock().unwrap().upserts
    }
}

impl MetadataStore for FakeStore {
    fn upsert_resolved(&self, resolved: &ResolvedVideo) -> Result<(), AppError> {
        let mut state = self.state.lock().unwrap();
        state.upserts += 1;
        state.videos.insert(
            resolved.video.id.clone(),
            VideoDetail {
                video: resolved.video.clone(),
                tracks: resolved.tracks.clone(),
            },
        );
        Ok(())
    }

    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .videos
            .values()
            .map(|detail| LibraryVideo {
                video: detail.video.clone(),
                track_count: detail.tracks.len() as u32,
            })
            .collect())
    }

    fn get_video(&self, video_id: &str) -> Result<Option<VideoDetail>, AppError> {
        Ok(self.state.lock().unwrap().videos.get(video_id).cloned())
    }

    fn get_track(&self, track_id: &str) -> Result<Option<Track>, AppError> {
        let state = self.state.lock().unwrap();
        Ok(state
            .videos
            .values()
            .flat_map(|detail| detail.tracks.iter())
            .find(|track| track.id == track_id)
            .cloned())
    }

    fn get_settings(&self) -> Result<Settings, AppError> {
        Ok(self.state.lock().unwrap().settings.clone())
    }

    fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError> {
        let mut state = self.state.lock().unwrap();
        state.settings.autoplay_next = enabled;
        Ok(state.settings.clone())
    }

    fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError> {
        Ok(Vec::new())
    }

    fn set_favorite(&self, _track_id: &str, _favorite: bool) -> Result<SavedTrack, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn rename_track(&self, _track_id: &str, _title: Option<&str>) -> Result<SavedTrack, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        Ok(Vec::new())
    }

    fn create_playlist(&self, _name: &str) -> Result<Playlist, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn rename_playlist(&self, _playlist_id: &str, _name: &str) -> Result<Playlist, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn delete_playlist(&self, _playlist_id: &str) -> Result<(), AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn get_playlist(&self, _playlist_id: &str) -> Result<PlaylistDetail, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn add_to_playlist(
        &self,
        _playlist_id: &str,
        _track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn remove_from_playlist(
        &self,
        _playlist_id: &str,
        _track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn move_playlist_item(
        &self,
        _playlist_id: &str,
        _track_id: &str,
        _direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError> {
        Err(AppError::new(ErrorCode::StorageError))
    }

    fn upsert_watch_records(&self, records: &[WatchRecord]) -> Result<(), AppError> {
        self.state.lock().unwrap().watch.extend_from_slice(records);
        Ok(())
    }

    fn list_watch_records(&self, limit: u32) -> Result<Vec<WatchRecord>, AppError> {
        let state = self.state.lock().unwrap();
        let mut records = state.watch.clone();
        records.sort_by_key(|record| std::cmp::Reverse(record.viewed_at_ms));
        records.truncate(limit as usize);
        Ok(records)
    }

    fn list_watch_records_by_mid(
        &self,
        mid: i64,
        limit: u32,
    ) -> Result<Vec<WatchRecord>, AppError> {
        let state = self.state.lock().unwrap();
        let mut records: Vec<_> = state
            .watch
            .iter()
            .filter(|record| record.author_mid == Some(mid))
            .cloned()
            .collect();
        records.sort_by_key(|record| std::cmp::Reverse(record.viewed_at_ms));
        records.truncate(limit as usize);
        Ok(records)
    }

    fn integrity_check(&self) -> Result<(), AppError> {
        Ok(())
    }
}

#[derive(Default)]
struct FakeVault {
    cookie: Mutex<Option<SecretCookie>>,
}

impl CookieProvider for FakeVault {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
        Ok(self.cookie.lock().unwrap().clone())
    }
}

impl CredentialStore for FakeVault {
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

#[derive(Clone, Copy)]
enum StreamMode {
    Valid,
    ExpiredOnce,
    ExpiredAlways,
}

struct FakeAdapter {
    stream_mode: Mutex<StreamMode>,
    stream_calls: AtomicUsize,
    auth_ok: AtomicBool,
    auth_error: AtomicBool,
    resolve_error: AtomicBool,
    profile_error: AtomicBool,
    profile_calls: AtomicUsize,
    qr_status: Mutex<QrLoginStatus>,
    qr_calls: AtomicUsize,
    report_calls: Mutex<Vec<(i64, i64, i64)>>,
    report_error: AtomicBool,
}

impl FakeAdapter {
    fn new() -> Self {
        Self {
            stream_mode: Mutex::new(StreamMode::Valid),
            stream_calls: AtomicUsize::new(0),
            auth_ok: AtomicBool::new(true),
            auth_error: AtomicBool::new(false),
            resolve_error: AtomicBool::new(false),
            profile_error: AtomicBool::new(false),
            profile_calls: AtomicUsize::new(0),
            qr_status: Mutex::new(QrLoginStatus::Confirmed),
            qr_calls: AtomicUsize::new(0),
            report_calls: Mutex::new(Vec::new()),
            report_error: AtomicBool::new(false),
        }
    }

    fn set_stream_mode(&self, mode: StreamMode) {
        *self.stream_mode.lock().unwrap() = mode;
    }

    fn stream_calls(&self) -> usize {
        self.stream_calls.load(Ordering::SeqCst)
    }

    fn set_auth_ok(&self, value: bool) {
        self.auth_ok.store(value, Ordering::SeqCst);
    }

    fn set_auth_error(&self, value: bool) {
        self.auth_error.store(value, Ordering::SeqCst);
    }

    fn set_resolve_error(&self, value: bool) {
        self.resolve_error.store(value, Ordering::SeqCst);
    }

    fn set_profile_error(&self, value: bool) {
        self.profile_error.store(value, Ordering::SeqCst);
    }

    fn profile_calls(&self) -> usize {
        self.profile_calls.load(Ordering::SeqCst)
    }

    fn qr_calls(&self) -> usize {
        self.qr_calls.load(Ordering::SeqCst)
    }

    fn report_calls(&self) -> Vec<(i64, i64, i64)> {
        self.report_calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl SourceAdapter for FakeAdapter {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn can_handle(&self, _input: &str) -> bool {
        true
    }

    async fn resolve_video(&self, _input: &str) -> Result<ResolvedVideo, AppError> {
        if self.resolve_error.load(Ordering::SeqCst) {
            return Err(AppError::new(ErrorCode::NetworkError));
        }
        Ok(sample_resolved())
    }

    async fn resolve_audio_stream(
        &self,
        _track: &Track,
    ) -> Result<AudioStreamDescriptor, AppError> {
        let call = self.stream_calls.fetch_add(1, Ordering::SeqCst);
        let mode = *self.stream_mode.lock().unwrap();
        let expired = match mode {
            StreamMode::Valid => false,
            StreamMode::ExpiredOnce => call == 0,
            StreamMode::ExpiredAlways => true,
        };
        Ok(AudioStreamDescriptor {
            upstream_url: "https://media.example.test/audio.m4s"
                .parse()
                .expect("valid URL"),
            fallback_urls: vec!["https://backup.example.test/audio.m4s"
                .parse()
                .expect("valid URL")],
            headers: Default::default(),
            mime_type: "audio/mp4".to_string(),
            expires_at_ms: if expired { Some(now_ms() - 1) } else { None },
        })
    }

    fn normalize_credential(&self, input: &str) -> Result<SecretCookie, AppError> {
        if input == "bad" {
            return Err(AppError::new(ErrorCode::InvalidCookie));
        }
        Ok(SecretCookie::new(input.to_string()))
    }

    async fn check_auth(&self) -> Result<AuthCheck, AppError> {
        if self.auth_error.load(Ordering::SeqCst) {
            return Err(AppError::new(ErrorCode::NetworkError));
        }
        Ok(AuthCheck {
            is_login: self.auth_ok.load(Ordering::SeqCst),
            checked_at_ms: 42,
        })
    }

    async fn account_profile(&self) -> Result<AccountProfile, AppError> {
        self.profile_calls.fetch_add(1, Ordering::SeqCst);
        if self.profile_error.load(Ordering::SeqCst) {
            return Err(AppError::new(ErrorCode::NetworkError));
        }
        let is_login = self.auth_ok.load(Ordering::SeqCst);
        Ok(AccountProfile {
            stored: true,
            is_login: Some(is_login),
            checked_at_ms: Some(now_ms()),
            nickname: is_login.then(|| "测试账号".to_string()),
            mid: is_login.then_some(9001),
            face_url: is_login.then(|| "https://i0.hdslb.com/bfs/face/test.jpg".to_string()),
            stale: false,
        })
    }

    async fn login_qrcode(&self) -> Result<QrLoginSession, AppError> {
        Ok(QrLoginSession {
            url: "https://passport.bilibili.com/h5-app/passport/login/scan?qrcode_key=test-key"
                .to_string(),
            qrcode_key: "test-key".to_string(),
        })
    }

    async fn poll_login_qrcode(&self, _qrcode_key: &str) -> Result<QrLoginPollResult, AppError> {
        self.qr_calls.fetch_add(1, Ordering::SeqCst);
        let status = *self.qr_status.lock().unwrap();
        let cookie = (status == QrLoginStatus::Confirmed)
            .then(|| SecretCookie::new("SESSDATA=qr-value; bili_jct=qr-jct".to_string()));
        Ok(QrLoginPollResult { status, cookie })
    }

    async fn report_history_progress(
        &self,
        aid: i64,
        cid: i64,
        progress_secs: i64,
    ) -> Result<(), AppError> {
        if self.report_error.load(Ordering::SeqCst) {
            return Err(AppError::new(ErrorCode::NetworkError));
        }
        self.report_calls
            .lock()
            .unwrap()
            .push((aid, cid, progress_secs));
        Ok(())
    }

    async fn video_aid(&self, _bvid: &str) -> Result<i64, AppError> {
        Ok(9001)
    }
}

struct NoopSink;

impl UpstreamStatusSink for NoopSink {
    fn on_status(&self, _event: UpstreamStatusEvent) {}
}

async fn start_proxy() -> Arc<ProxyHandle> {
    Arc::new(
        StreamProxy::start(ProxyLimits::default(), Arc::new(NoopSink))
            .await
            .expect("proxy starts"),
    )
}

fn new_service(
    proxy: Option<Arc<ProxyHandle>>,
) -> (
    Arc<AppService>,
    Arc<FakeAdapter>,
    Arc<FakeStore>,
    Arc<FakeVault>,
) {
    let adapter = Arc::new(FakeAdapter::new());
    let store = Arc::new(FakeStore::new());
    let vault = Arc::new(FakeVault::default());
    let adapter_trait: Arc<dyn SourceAdapter> = adapter.clone();
    let store_trait: Arc<dyn MetadataStore> = store.clone();
    let vault_trait: Arc<dyn CredentialStore> = vault.clone();
    (
        Arc::new(AppService::new(
            adapter_trait,
            store_trait,
            vault_trait,
            proxy,
        )),
        adapter,
        store,
        vault,
    )
}

fn sample_resolved() -> ResolvedVideo {
    ResolvedVideo {
        video: Video {
            id: "video-1".to_string(),
            source: "bilibili".to_string(),
            source_video_id: "BV1Xdnc6jEbL".to_string(),
            title: "测试视频".to_string(),
            duration_ms: 120_000,
            page_count: 1,
            fetched_at_ms: 1,
        },
        tracks: vec![Track {
            id: "track-1".to_string(),
            video_id: "video-1".to_string(),
            source_video_id: "BV1Xdnc6jEbL".to_string(),
            page_no: 1,
            cid: 100,
            title: "第一段".to_string(),
            custom_title: None,
            start_ms: 0,
            end_ms: 60_000,
            order_index: 0,
            strategy: TrackStrategy::Single,
        }],
        warnings: vec![],
    }
}

#[tokio::test]
async fn parse_persists_and_reads_library() {
    let (service, adapter, store, _vault) = new_service(None);

    let resolved = service.parse_video("BV1Xdnc6jEbL").await.unwrap();
    assert_eq!(resolved.video.id, "video-1");
    assert_eq!(store.upserts(), 1);

    let library = service.list_library().await.unwrap();
    assert_eq!(library.len(), 1);
    assert_eq!(library[0].track_count, 1);

    let detail = service.get_video("video-1").await.unwrap();
    assert_eq!(detail.video.title, "测试视频");
    assert_eq!(detail.tracks[0].id, "track-1");

    let missing = service.get_video("missing").await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::VideoNotFound);

    adapter.set_resolve_error(true);
    let failure = service.parse_video("BV1Xdnc6jEbL").await.unwrap_err();
    assert_eq!(failure.code, ErrorCode::NetworkError);
    assert_eq!(store.upserts(), 1);
}

#[tokio::test]
async fn prepare_retries_one_expired_stream_and_rejects_a_second_expiry() {
    let proxy = start_proxy().await;
    let (service, adapter, _store, _vault) = new_service(Some(proxy));
    service.parse_video("BV1Xdnc6jEbL").await.unwrap();

    adapter.set_stream_mode(StreamMode::ExpiredOnce);
    let source = service.prepare_playback("track-1").await.unwrap();
    assert_eq!(adapter.stream_calls(), 2);
    assert_eq!(source.track_id, "track-1");
    assert_eq!(source.start_ms, 0);
    assert_eq!(source.end_ms, 60_000);
    assert!(source.stream_url.contains("/stream/"));
    service.release_stream(&source.stream_token);

    adapter.set_stream_mode(StreamMode::ExpiredAlways);
    let expired = service.prepare_playback("track-1").await.unwrap_err();
    assert_eq!(expired.code, ErrorCode::StreamExpired);
    assert_eq!(adapter.stream_calls(), 4);
}

#[tokio::test]
async fn playback_requires_a_track_and_a_proxy() {
    let (service, _adapter, _store, _vault) = new_service(None);
    service.parse_video("BV1Xdnc6jEbL").await.unwrap();

    let missing = service.prepare_playback("missing").await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::VideoNotFound);

    let unavailable = service.prepare_playback("track-1").await.unwrap_err();
    assert_eq!(unavailable.code, ErrorCode::ProxyError);
}

#[tokio::test]
async fn settings_and_cookie_lifecycle_are_orchestrated() {
    let (service, _adapter, _store, vault) = new_service(None);
    assert!(service.get_settings().await.unwrap().autoplay_next);

    let updated = service.set_autoplay_next(false).await.unwrap();
    assert!(!updated.autoplay_next);
    assert!(!service.get_settings().await.unwrap().autoplay_next);

    let initial = service.auth_status().unwrap();
    assert_eq!(
        initial,
        AuthStatus {
            stored: false,
            is_login: None,
            checked_at_ms: None,
        }
    );

    let imported = service.import_cookie("SESSDATA=test-value").await.unwrap();
    assert!(imported.stored);
    assert_eq!(imported.is_login, Some(true));
    assert_eq!(imported.checked_at_ms, Some(42));
    assert_eq!(
        vault.cookie().unwrap().unwrap().expose(),
        "SESSDATA=test-value"
    );

    let check = service.check_auth().await.unwrap();
    assert!(check.is_login);
    assert_eq!(service.auth_status().unwrap().is_login, Some(true));

    let cleared = service.clear_cookie().unwrap();
    assert!(!cleared.stored);
    assert!(!service.auth_status().unwrap().stored);

    let invalid = service.import_cookie("bad").await.unwrap_err();
    assert_eq!(invalid.code, ErrorCode::InvalidCookie);
}

#[tokio::test]
async fn auth_network_failure_keeps_the_saved_cookie() {
    let (service, adapter, _store, _vault) = new_service(None);
    adapter.set_auth_error(true);

    let status = service.import_cookie("SESSDATA=test-value").await.unwrap();
    assert!(status.stored);
    assert_eq!(status.is_login, None);
    assert_eq!(status.checked_at_ms, None);

    adapter.set_auth_error(false);
    adapter.set_auth_ok(false);
    let check = service.check_auth().await.unwrap();
    assert!(!check.is_login);
    assert_eq!(service.auth_status().unwrap().is_login, Some(false));
}

#[tokio::test]
async fn favorites_playlists_and_rename_are_orchestrated() {
    let adapter = Arc::new(FakeAdapter::new());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let vault = Arc::new(FakeVault::default());
    let service = AppService::new(adapter, store, vault, None);
    service.parse_video("BV1Xdnc6jEbL").await.unwrap();

    let favorite = service.set_favorite("track-1", true).await.unwrap();
    assert!(favorite.favorited);
    assert!(favorite.available);
    assert_eq!(service.list_favorites().await.unwrap().len(), 1);

    let renamed = service
        .rename_track("track-1", Some("我的第一段".to_string()))
        .await
        .unwrap();
    assert_eq!(renamed.custom_title.as_deref(), Some("我的第一段"));
    assert_eq!(
        service.get_video("video-1").await.unwrap().tracks[0]
            .custom_title
            .as_deref(),
        Some("我的第一段")
    );

    let playlist = service.create_playlist("通勤").await.unwrap();
    let detail = service
        .add_to_playlist(&playlist.id, "track-1")
        .await
        .unwrap();
    assert_eq!(detail.items.len(), 1);
    assert_eq!(service.list_playlists().await.unwrap()[0].item_count, 1);

    let moved = service
        .move_playlist_item(&playlist.id, "track-1", MoveDirection::Down)
        .await
        .unwrap();
    assert_eq!(moved.items.len(), 1);

    let removed = service
        .remove_from_playlist(&playlist.id, "track-1")
        .await
        .unwrap();
    assert!(removed.items.is_empty());
    service.delete_playlist(&playlist.id).await.unwrap();
    assert!(service.list_playlists().await.unwrap().is_empty());
}

#[tokio::test]
async fn shutdown_is_safe_with_and_without_a_proxy() {
    let (service, _adapter, _store, _vault) = new_service(None);
    service.shutdown().await;

    let proxy = start_proxy().await;
    let (service, _adapter, _store, _vault) = new_service(Some(proxy));
    service.shutdown().await;
}

#[tokio::test]
async fn account_profile_skips_network_without_a_cookie_and_caches_the_result() {
    let (service, adapter, _store, _vault) = new_service(None);
    let anonymous = service.account_profile().await.unwrap();
    assert!(!anonymous.stored);
    assert_eq!(anonymous.is_login, None);
    assert_eq!(adapter.profile_calls(), 0);

    service.import_cookie("SESSDATA=test-value").await.unwrap();
    let first = service.account_profile().await.unwrap();
    assert!(first.stored);
    assert_eq!(first.nickname.as_deref(), Some("测试账号"));
    assert_eq!(first.mid, Some(9001));
    assert_eq!(adapter.profile_calls(), 1);

    let cached = service.account_profile().await.unwrap();
    assert_eq!(cached.checked_at_ms, first.checked_at_ms);
    assert_eq!(adapter.profile_calls(), 1);
}

#[tokio::test]
async fn account_profile_reports_failure_when_nothing_is_cached() {
    let (service, adapter, _store, _vault) = new_service(None);
    service.import_cookie("SESSDATA=test-value").await.unwrap();
    adapter.set_profile_error(true);
    assert_eq!(
        service.account_profile().await.unwrap_err().code,
        ErrorCode::NetworkError
    );
}

#[tokio::test]
async fn account_profile_cache_is_cleared_with_the_cookie() {
    let (service, adapter, _store, _vault) = new_service(None);
    service.import_cookie("SESSDATA=test-value").await.unwrap();
    service.account_profile().await.unwrap();
    assert_eq!(adapter.profile_calls(), 1);

    service.clear_cookie().unwrap();
    adapter.set_profile_error(true);
    let cleared = service.account_profile().await.unwrap();
    assert!(!cleared.stored);
    assert_eq!(adapter.profile_calls(), 1);
}

#[tokio::test]
async fn cookie_change_discards_pending_and_throttled_playback_reports() {
    let (service, _adapter, _store, _vault) = new_service(None);
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            123,
            "测试视频",
            None,
            None,
            None,
            1_000,
            1_000,
            5_000,
            false,
        )
        .await
        .unwrap();
    assert!(service.pending_report.lock().unwrap().is_some());
    assert!(!service.remote_reports.lock().unwrap().is_empty());

    service.clear_cookie().unwrap();
    assert!(service.pending_report.lock().unwrap().is_none());
    assert!(service.remote_reports.lock().unwrap().is_empty());
}

#[test]
fn profile_cache_window_is_five_minutes() {
    let now = 1_000_000;
    assert!(profile_cache_usable(Some(now - 299_999), now));
    assert!(!profile_cache_usable(Some(now - 300_000), now));
    assert!(!profile_cache_usable(None, now));
}

#[tokio::test]
async fn qr_login_confirmation_stores_the_cookie_and_clears_the_profile_cache() {
    let (service, adapter, _store, vault) = new_service(None);
    service.import_cookie("SESSDATA=old-cookie").await.unwrap();
    service.account_profile().await.unwrap();
    assert_eq!(adapter.profile_calls(), 1);

    let session = service.start_qr_login().await.unwrap();
    assert_eq!(session.qrcode_key, "test-key");
    assert!(session.url.starts_with("https://passport.bilibili.com/"));

    let polled = service.qr_login_poll("test-key").await.unwrap();
    assert_eq!(polled.status, QrLoginStatus::Confirmed);
    assert_eq!(adapter.qr_calls(), 1);
    assert_eq!(
        vault.cookie().unwrap().unwrap().expose(),
        "SESSDATA=qr-value; bili_jct=qr-jct"
    );
    service.account_profile().await.unwrap();
    assert_eq!(adapter.profile_calls(), 2);
}

#[tokio::test]
async fn qr_login_waiting_states_leave_the_vault_untouched() {
    let (service, adapter, _store, vault) = new_service(None);
    *adapter.qr_status.lock().unwrap() = QrLoginStatus::Pending;
    let polled = service.qr_login_poll("test-key").await.unwrap();
    assert_eq!(polled.status, QrLoginStatus::Pending);
    assert!(!vault.status().unwrap().stored);
    assert_eq!(adapter.qr_calls(), 1);
}

#[tokio::test]
async fn qr_login_rejects_blank_keys_without_calling_the_adapter() {
    let (service, adapter, _store, _vault) = new_service(None);
    for key in ["", "   "] {
        assert_eq!(
            service.qr_login_poll(key).await.unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
    assert_eq!(adapter.qr_calls(), 0);
}

#[tokio::test]
async fn playback_progress_reports_forward_only_and_flushes_on_demand() {
    let (service, adapter, store, vault) = new_service(None);
    vault
        .set_cookie(SecretCookie::new(
            "SESSDATA=test; bili_jct=test-jct".to_string(),
        ))
        .unwrap();
    store.state.lock().unwrap().watch.push(WatchRecord {
        bvid: "BV1Xdnc6jEbL".to_string(),
        page_no: 1,
        author_mid: None,
        title: "之前看过".to_string(),
        author: String::new(),
        cover_url: None,
        duration_ms: 120_000,
        position_ms: 60_000,
        furthest_ms: 60_000,
        source: WatchSource::Web,
        viewed_at_ms: 1,
        updated_at_ms: 1,
    });

    // 低于网页端已经看到的 60 秒：不写回，避免把网页进度改小。
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            10_000,
            10_000,
            120_000,
            true,
        )
        .await
        .unwrap();
    assert!(adapter.report_calls().is_empty());

    // 超过已有最远进度，暂停立即上报。
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            70_000,
            70_000,
            120_000,
            true,
        )
        .await
        .unwrap();
    assert_eq!(adapter.report_calls(), vec![(9001, 100, 70)]);

    // 回看后退不覆盖已写入的进度。
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            65_000,
            70_000,
            120_000,
            true,
        )
        .await
        .unwrap();
    assert_eq!(adapter.report_calls(), vec![(9001, 100, 70)]);

    // 非强制上报要等满 60 秒节流窗口。
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            75_000,
            75_000,
            120_000,
            false,
        )
        .await
        .unwrap();
    assert_eq!(adapter.report_calls(), vec![(9001, 100, 70)]);

    // 退出时的兜底 flush 会把最后进度补上。
    service.flush_watch_report().await;
    assert_eq!(
        adapter.report_calls(),
        vec![(9001, 100, 70), (9001, 100, 75)]
    );
}

#[tokio::test]
async fn first_automatic_report_waits_for_the_one_minute_window() {
    let (service, adapter, _store, vault) = new_service(None);
    vault
        .set_cookie(SecretCookie::new(
            "SESSDATA=test; bili_jct=test-jct".to_string(),
        ))
        .unwrap();
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            70_000,
            70_000,
            120_000,
            false,
        )
        .await
        .unwrap();
    assert!(adapter.report_calls().is_empty());
    service.flush_watch_report().await;
    assert_eq!(adapter.report_calls(), vec![(9001, 100, 70)]);
}

#[tokio::test]
async fn playback_progress_skips_remote_report_without_a_cookie() {
    let (service, adapter, _store, _vault) = new_service(None);
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            None,
            None,
            None,
            70_000,
            70_000,
            120_000,
            true,
        )
        .await
        .unwrap();
    assert!(adapter.report_calls().is_empty());
}

#[tokio::test]
async fn playback_progress_persists_author_metadata() {
    let (service, _adapter, _store, _vault) = new_service(None);
    service
        .record_playback_progress(
            "BV1Xdnc6jEbL",
            1,
            100,
            "测试视频",
            Some(42),
            Some("某 UP"),
            Some("https://i0.hdslb.com/bfs/archive/x.jpg"),
            10_000,
            10_000,
            120_000,
            true,
        )
        .await
        .unwrap();

    let records = service.watch_records_by_mid(42, 10).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].author_mid, Some(42));
    assert_eq!(records[0].author, "某 UP");
    assert_eq!(
        records[0].cover_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/archive/x.jpg")
    );
}
