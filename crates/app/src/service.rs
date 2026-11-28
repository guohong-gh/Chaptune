use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use chaptune_adapters::{AudioStreamDescriptor, SourceAdapter};
use chaptune_core::{
    track_builder::now_ms, AccountProfile, AppError, AuthCheck, AuthStatus, CredentialStore,
    ErrorCode, FavoriteFolder, FeedPage, FeedVideo, FollowingPage, LibraryVideo, MetadataStore,
    MoveDirection, PlaybackSource, Playlist, PlaylistDetail, QrLoginPoll, QrLoginSession,
    QrLoginStatus, ResolvedVideo, SavedTrack, Settings, Track, VideoDetail, WatchRecord,
    WatchSource, WatchSync,
};
use chaptune_stream_proxy::{ProxyHandle, UpstreamDescriptor};

/// 账号档案的缓存窗口：5 分钟内重复打开个人中心不再打网络。
pub(crate) fn profile_cache_usable(checked_at_ms: Option<i64>, now: i64) -> bool {
    const PROFILE_TTL_MS: i64 = 5 * 60 * 1000;
    checked_at_ms
        .map(|at| (0..PROFILE_TTL_MS).contains(&(now - at)))
        .unwrap_or(false)
}

pub struct AppService {
    adapter: Arc<dyn SourceAdapter>,
    store: Arc<dyn MetadataStore>,
    vault: Arc<dyn CredentialStore>,
    proxy: Option<Arc<ProxyHandle>>,
    #[cfg(debug_assertions)]
    allow_loopback_media: bool,
    last_auth: Mutex<Option<AuthCheck>>,
    last_profile: Mutex<Option<AccountProfile>>,
    /// 凭据代次。Cookie 变更后递增，避免在途档案请求把旧账号写回缓存。
    account_epoch: AtomicU64,
    /// 仅 Cookie 真正变更时递增；检查登录态不会让已排队的播放进度失效。
    credential_epoch: AtomicU64,
    last_watch_sync: Mutex<Option<i64>>,
    /// 每个视频（分 P）最近一次回写 B 站的状态：节流时间 + 已写到的秒数。
    remote_reports: Mutex<HashMap<String, RemoteReportState>>,
    /// bvid → aid 的内存缓存，避免每次上报都调视频详情接口。
    aid_cache: Mutex<HashMap<String, i64>>,
    /// 最近一次播放进度，退出软件时兜底 flush 用。
    pending_report: Mutex<Option<PendingReport>>,
}

/// 回写 B 站的节流与单调状态。`last_position_secs` 只增不减，防止回看
/// 或者退出时的旧进度把网页端已经看到的进度改小。
#[derive(Clone, Copy, Debug, Default)]
struct RemoteReportState {
    last_attempt_ms: i64,
    last_position_secs: i64,
}

#[derive(Clone, Debug)]
struct PendingReport {
    bvid: String,
    page_no: u32,
    cid: i64,
    position_ms: i64,
    credential_epoch: u64,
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
            last_profile: Mutex::new(None),
            account_epoch: AtomicU64::new(0),
            credential_epoch: AtomicU64::new(0),
            last_watch_sync: Mutex::new(None),
            remote_reports: Mutex::new(HashMap::new()),
            aid_cache: Mutex::new(HashMap::new()),
            pending_report: Mutex::new(None),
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
        self.credential_epoch.fetch_add(1, Ordering::SeqCst);
        self.adapter.invalidate_session();
        self.invalidate_profile();
        self.clear_playback_report();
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
        self.credential_epoch.fetch_add(1, Ordering::SeqCst);
        self.adapter.invalidate_session();
        self.invalidate_profile();
        self.clear_playback_report();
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
        self.invalidate_profile();
        Ok(check)
    }

    /// 个人中心账号档案：无 Cookie 不发请求，5 分钟内复用缓存，
    /// 刷新失败时回退到上一次成功结果（标记 stale）。
    ///
    /// 凭据变更会让代次前进；在途请求返回时不再写入缓存，也不会把旧账号的
    /// 成功或失败结果交给新账号。
    pub async fn account_profile(&self) -> Result<AccountProfile, AppError> {
        if !self.vault.status()?.stored {
            self.invalidate_profile();
            return Ok(AccountProfile::default());
        }
        for attempt in 0..2 {
            let epoch = self.account_epoch.load(Ordering::SeqCst);
            let now = now_ms();
            let cached = self
                .last_profile
                .lock()
                .ok()
                .and_then(|guard| guard.clone());
            if let Some(profile) = cached
                .as_ref()
                .filter(|profile| profile_cache_usable(profile.checked_at_ms, now))
            {
                if epoch == self.account_epoch.load(Ordering::SeqCst) {
                    return Ok(profile.clone());
                }
            }
            match self.adapter.account_profile().await {
                Ok(profile) => {
                    if epoch != self.account_epoch.load(Ordering::SeqCst) {
                        if attempt == 0 {
                            continue;
                        }
                        return Err(AppError::new(ErrorCode::NetworkError));
                    }
                    let mut profile = profile;
                    profile.stored = true;
                    profile.stale = false;
                    let saved = profile.clone();
                    if let Ok(mut guard) = self.last_profile.lock() {
                        if epoch == self.account_epoch.load(Ordering::SeqCst) {
                            *guard = Some(saved);
                        }
                    }
                    if epoch != self.account_epoch.load(Ordering::SeqCst) {
                        if attempt == 0 {
                            continue;
                        }
                        return Err(AppError::new(ErrorCode::NetworkError));
                    }
                    return Ok(profile);
                }
                Err(error) => {
                    if epoch != self.account_epoch.load(Ordering::SeqCst) {
                        if attempt == 0 {
                            continue;
                        }
                        return Err(error);
                    }
                    return match cached {
                        Some(profile) => {
                            let mut profile = profile;
                            profile.stored = true;
                            profile.stale = true;
                            Ok(profile)
                        }
                        None => Err(error),
                    };
                }
            }
        }
        Err(AppError::new(ErrorCode::NetworkError))
    }

    fn invalidate_profile(&self) {
        self.account_epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.last_profile.lock() {
            *guard = None;
        }
    }

    /// 换账号后旧播放进度不能再回写；节流状态也必须清空，否则新账号第一次
    /// 上报可能被旧账号的“已写到秒数”挡住。
    fn clear_playback_report(&self) {
        if let Ok(mut guard) = self.pending_report.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = self.remote_reports.lock() {
            guard.clear();
        }
    }

    pub async fn start_qr_login(&self) -> Result<QrLoginSession, AppError> {
        self.adapter.login_qrcode().await
    }

    /// 轮询扫码状态；确认后把 Cookie 写入凭据库并清空档案缓存，
    /// 前端只拿到状态，凭据不出后端。
    pub async fn qr_login_poll(&self, qrcode_key: &str) -> Result<QrLoginPoll, AppError> {
        let key = qrcode_key.trim();
        if key.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidInput));
        }
        let result = self.adapter.poll_login_qrcode(key).await?;
        if result.status == QrLoginStatus::Confirmed {
            let cookie = result
                .cookie
                .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
            self.vault.set_cookie(cookie)?;
            self.credential_epoch.fetch_add(1, Ordering::SeqCst);
            self.adapter.invalidate_session();
            self.invalidate_profile();
            self.clear_playback_report();
            if let Ok(check) = self.adapter.check_auth().await {
                if let Ok(mut guard) = self.last_auth.lock() {
                    *guard = Some(check);
                }
            }
        }
        Ok(QrLoginPoll {
            status: result.status,
        })
    }

    pub async fn feed_favorite_folders(&self) -> Result<Vec<FavoriteFolder>, AppError> {
        self.adapter.favorite_folders().await
    }

    pub async fn feed_favorite_items(
        &self,
        media_id: i64,
        page: u32,
    ) -> Result<FeedPage, AppError> {
        if media_id <= 0 {
            return Err(AppError::new(ErrorCode::InvalidInput));
        }
        self.adapter
            .favorite_items(media_id, page.clamp(1, 50))
            .await
    }

    pub async fn feed_followings(&self, page: u32) -> Result<FollowingPage, AppError> {
        self.adapter.followings(page.clamp(1, 50)).await
    }

    pub async fn feed_space_videos(&self, mid: i64, page: u32) -> Result<FeedPage, AppError> {
        if mid <= 0 {
            return Err(AppError::new(ErrorCode::InvalidInput));
        }
        self.adapter.space_videos(mid, page.clamp(1, 50)).await
    }

    pub async fn feed_watch_later(&self) -> Result<FeedPage, AppError> {
        self.adapter.watch_later().await
    }

    pub async fn feed_history(&self, cursor: Option<String>) -> Result<FeedPage, AppError> {
        let cursor = match cursor {
            Some(value) if value.len() > 512 => {
                return Err(AppError::new(ErrorCode::InvalidInput));
            }
            Some(value) if !value.trim().is_empty() => Some(value),
            _ => None,
        };
        self.adapter.history(cursor.as_deref()).await
    }

    /// 拉最近若干页历史写进本地观看记录；节流窗口内直接返回缓存。
    /// `force` 只给手动刷新用，避免打开页面就重复打网络。
    pub async fn sync_watch_history(&self, pages: u32, force: bool) -> Result<WatchSync, AppError> {
        let now = now_ms();
        if !force {
            let cached_at = self.last_watch_sync.lock().ok().and_then(|guard| *guard);
            if let Some(at) = cached_at {
                if (0..WATCH_SYNC_TTL_MS).contains(&(now - at)) {
                    let records = self.watch_records(WATCH_LIMIT as u32).await?;
                    return Ok(WatchSync {
                        records,
                        synced: false,
                        synced_at_ms: Some(at),
                    });
                }
            }
        }
        let pages = pages.clamp(1, 10);
        let mut cursor: Option<String> = None;
        let mut merged: Vec<WatchRecord> = Vec::new();
        for _ in 0..pages {
            let page = self.adapter.history(cursor.as_deref()).await?;
            for item in page.items {
                merged.push(watch_record_from_feed(item, now));
            }
            match (page.has_more, page.cursor) {
                (true, Some(next)) => cursor = Some(next),
                _ => break,
            }
        }
        let batch = merged;
        self.store_task(move |store| store.upsert_watch_records(&batch))
            .await?;
        if let Ok(mut guard) = self.last_watch_sync.lock() {
            *guard = Some(now);
        }
        let records = self.watch_records(WATCH_LIMIT as u32).await?;
        Ok(WatchSync {
            records,
            synced: true,
            synced_at_ms: Some(now),
        })
    }

    pub async fn watch_records(&self, limit: u32) -> Result<Vec<WatchRecord>, AppError> {
        let limit = limit.clamp(1, WATCH_LIMIT as u32);
        self.store_task(move |store| store.list_watch_records(limit))
            .await
    }

    pub async fn watch_records_by_mid(
        &self,
        mid: i64,
        limit: u32,
    ) -> Result<Vec<WatchRecord>, AppError> {
        if mid <= 0 {
            return Err(AppError::new(ErrorCode::InvalidInput));
        }
        let limit = limit.clamp(1, WATCH_LIMIT as u32);
        self.store_task(move |store| store.list_watch_records_by_mid(mid, limit))
            .await
    }

    /// 软件内播放的进度：补写应用侧字段后，按 60 秒一次的节奏回写 B 站；
    /// `flush=true` 表示暂停/切歌/退出等需要立刻上报的时刻。
    #[allow(clippy::too_many_arguments)]
    pub async fn record_playback_progress(
        &self,
        bvid: &str,
        page_no: u32,
        cid: i64,
        title: &str,
        author_mid: Option<i64>,
        author: Option<&str>,
        cover_url: Option<&str>,
        position_ms: i64,
        furthest_ms: i64,
        duration_ms: i64,
        flush: bool,
    ) -> Result<(), AppError> {
        let bvid = bvid.trim();
        if !bvid.starts_with("BV")
            || !(9..=16).contains(&bvid.len())
            || !bvid.chars().all(|ch| ch.is_ascii_alphanumeric())
            || page_no == 0
        {
            return Err(AppError::new(ErrorCode::InvalidInput));
        }
        let title = title.trim();
        let author_mid = author_mid.filter(|mid| *mid > 0);
        let author = author.unwrap_or("").trim();
        let cover_url = cover_url.map(str::trim).filter(|value| !value.is_empty());
        let now = now_ms();
        let position_ms = position_ms.max(0);
        let duration_ms = duration_ms.max(0);
        let position_ms = if duration_ms > 0 {
            position_ms.min(duration_ms)
        } else {
            position_ms
        };
        // 先按库里已有的最远进度给回写状态定一个下限，避免软件从头播放时
        // 把网页端已经看到的进度改小。
        self.prepare_remote_state(bvid, page_no).await;
        let record = WatchRecord {
            bvid: bvid.to_string(),
            page_no,
            author_mid,
            title: if title.is_empty() {
                bvid.to_string()
            } else {
                title.to_string()
            },
            author: author.to_string(),
            cover_url: cover_url.map(str::to_string),
            duration_ms,
            position_ms,
            furthest_ms: furthest_ms.max(position_ms),
            source: WatchSource::App,
            viewed_at_ms: now,
            updated_at_ms: now,
        };
        let batch = vec![record];
        self.store_task(move |store| store.upsert_watch_records(&batch))
            .await?;

        let pending = PendingReport {
            bvid: bvid.to_string(),
            page_no,
            cid,
            position_ms,
            credential_epoch: self.credential_epoch.load(Ordering::SeqCst),
        };
        if let Ok(mut guard) = self.pending_report.lock() {
            *guard = Some(pending.clone());
        }
        self.report_remote(&pending, flush).await;
        Ok(())
    }

    /// 退出软件时由主进程调用：把最近一次播放进度强制回写一次（只进不退）。
    pub async fn flush_watch_report(&self) {
        let pending = self
            .pending_report
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        tracing::info!(
            event = "exit_flush_begin",
            has_pending = pending.is_some(),
            bvid = ?pending.as_ref().map(|item| item.bvid.as_str()),
            progress_ms = ?pending.as_ref().map(|item| item.position_ms)
        );
        if let Some(pending) = pending {
            self.report_remote(&pending, true).await;
        }
        tracing::info!(event = "exit_flush_end");
    }

    async fn prepare_remote_state(&self, bvid: &str, page_no: u32) {
        let key = remote_key(bvid, page_no);
        if self
            .remote_reports
            .lock()
            .map(|map| map.contains_key(&key))
            .unwrap_or(false)
        {
            return;
        }
        let seed_ms = self
            .watch_records(WATCH_LIMIT as u32)
            .await
            .ok()
            .and_then(|records| {
                records
                    .into_iter()
                    .find(|record| record.bvid == bvid && record.page_no == page_no)
            })
            .map(|record| record.furthest_ms.max(record.position_ms))
            .unwrap_or(0);
        if let Ok(mut map) = self.remote_reports.lock() {
            map.entry(key).or_insert(RemoteReportState {
                // 视频刚开始播放时先等满一个窗口，避免第一个 timeupdate 就上报。
                last_attempt_ms: now_ms(),
                last_position_secs: seed_ms / 1000,
            });
        }
    }

    async fn report_remote(&self, pending: &PendingReport, force: bool) {
        if pending.cid <= 0 || pending.position_ms <= 0 {
            return;
        }
        if pending.credential_epoch != self.credential_epoch.load(Ordering::SeqCst) {
            return;
        }
        let position_secs = pending.position_ms / 1000;
        if position_secs <= 0 {
            return;
        }
        let key = remote_key(&pending.bvid, pending.page_no);
        let now = now_ms();
        let Some(state) = self
            .remote_reports
            .lock()
            .ok()
            .and_then(|map| map.get(&key).copied())
        else {
            return;
        };
        if !force && (0..REMOTE_REPORT_TTL_MS).contains(&(now - state.last_attempt_ms)) {
            return;
        }
        if position_secs <= state.last_position_secs {
            return;
        }
        if !self
            .vault
            .status()
            .map(|status| status.stored)
            .unwrap_or(false)
        {
            // 未登录也要记下这次尝试，避免每 5 秒读一次凭据库。
            if let Ok(mut map) = self.remote_reports.lock() {
                if let Some(state) = map.get_mut(&key) {
                    state.last_attempt_ms = now;
                }
            }
            return;
        }
        // 先占位再发网络请求：即使失败，下一次自动上报也要等满一个节流窗口。
        if let Ok(mut map) = self.remote_reports.lock() {
            map.insert(
                key,
                RemoteReportState {
                    last_attempt_ms: now,
                    last_position_secs: state.last_position_secs,
                },
            );
        }
        let Some(aid) = self.aid_for(&pending.bvid).await else {
            return;
        };
        if pending.credential_epoch != self.credential_epoch.load(Ordering::SeqCst) {
            return;
        }
        match self
            .adapter
            .report_history_progress(aid, pending.cid, position_secs)
            .await
        {
            Ok(()) => {
                if let Ok(mut map) = self.remote_reports.lock() {
                    map.insert(
                        remote_key(&pending.bvid, pending.page_no),
                        RemoteReportState {
                            last_attempt_ms: now,
                            last_position_secs: position_secs,
                        },
                    );
                }
                tracing::debug!(
                    event = "history_report_ok",
                    bvid = %pending.bvid,
                    page_no = pending.page_no,
                    progress_secs = position_secs
                );
            }
            Err(error) if error.code == ErrorCode::SourceUnsupported => {}
            Err(error)
                if matches!(error.code, ErrorCode::AuthRequired | ErrorCode::AuthExpired) =>
            {
                tracing::debug!(
                    event = "history_report_skipped",
                    bvid = %pending.bvid,
                    code = ?error.code
                );
            }
            Err(error) => {
                tracing::warn!(
                    event = "history_report_failed",
                    bvid = %pending.bvid,
                    page_no = pending.page_no,
                    code = ?error.code
                );
            }
        }
    }

    async fn aid_for(&self, bvid: &str) -> Option<i64> {
        if let Some(aid) = self
            .aid_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(bvid).copied())
        {
            return Some(aid);
        }
        match self.adapter.video_aid(bvid).await {
            Ok(aid) if aid > 0 => {
                if let Ok(mut cache) = self.aid_cache.lock() {
                    cache.insert(bvid.to_string(), aid);
                }
                Some(aid)
            }
            Ok(_) => None,
            Err(error) => {
                if error.code != ErrorCode::SourceUnsupported {
                    tracing::warn!(
                        event = "history_report_aid_failed",
                        bvid = %bvid,
                        code = ?error.code
                    );
                }
                None
            }
        }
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

/// 观看记录一次最多展示/同步多少条（10 页 × 20 条）。
const WATCH_LIMIT: usize = 200;
/// 历史同步节流：1 小时内重复打开历史页不再打网络。
const WATCH_SYNC_TTL_MS: i64 = 60 * 60 * 1000;
/// 回写 B 站的自动上报间隔；暂停/切歌/退出会绕过这个窗口。
const REMOTE_REPORT_TTL_MS: i64 = 60 * 1000;

fn remote_key(bvid: &str, page_no: u32) -> String {
    format!("{bvid}:{page_no}")
}

fn watch_record_from_feed(item: FeedVideo, now: i64) -> WatchRecord {
    let duration_ms = item.duration_ms.max(0);
    let position_ms = item.progress_ms.unwrap_or(0).max(0);
    let position_ms = if duration_ms > 0 {
        position_ms.min(duration_ms)
    } else {
        position_ms
    };
    WatchRecord {
        bvid: item.source_video_id,
        page_no: item.page_no.unwrap_or(1),
        author_mid: item.author_mid,
        title: item.title,
        author: item.author,
        cover_url: item.cover_url,
        duration_ms,
        position_ms,
        furthest_ms: position_ms,
        source: WatchSource::Web,
        viewed_at_ms: item.published_at_ms.unwrap_or(now),
        updated_at_ms: now,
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
