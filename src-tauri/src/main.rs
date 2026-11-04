#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cache;
mod commands;
mod logging;
#[cfg(all(feature = "mock-e2e", debug_assertions))]
mod mock_e2e;
mod state;

use std::sync::Arc;

use chaptune_adapters::{BilibiliAdapter, SourceAdapter};
use chaptune_app::{AppService, PlaybackEventSink, ProxyEventSink};
use chaptune_auth_vault::KeyringVault;
use chaptune_core::{CookieProvider, CredentialStore, ErrorCode, MetadataStore, RuntimeConfig};
use chaptune_storage::{SqliteStore, UnavailableStore};
use chaptune_stream_proxy::{ProxyLimits, StreamProxy};
use tauri::{Emitter, Manager, RunEvent};

use crate::state::AppState;

struct TauriEventSink {
    app: tauri::AppHandle,
}

impl PlaybackEventSink for TauriEventSink {
    fn stream_error(&self, token: &str, code: ErrorCode, upstream_status: Option<u16>) {
        let payload = serde_json::json!({
            "token": token,
            "code": code,
            "upstreamStatus": upstream_status,
        });
        let _ = self.app.emit("playback://stream-error", payload);
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--diagnostics") {
        std::env::set_var("CHAPTUNE_DIAGNOSTICS", "1");
    }
    let app = tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|_| "无法获取应用数据目录")?;
            let log_dir = data_dir.join("logs");
            let db_path = data_dir.join("chaptune.sqlite3");
            let _ = logging::init(&log_dir);
            tracing::info!(event = "startup", version = env!("CARGO_PKG_VERSION"));
            if let Ok(local_dir) = app.path().app_local_data_dir() {
                let warnings = cache::cleanup_webview_media_cache(&local_dir);
                for warning in warnings {
                    tracing::warn!(event = "cache_cleanup_failed", detail = warning);
                }
            }

            #[cfg(all(feature = "mock-e2e", debug_assertions))]
            let mock_mode = std::env::args().any(|arg| arg == "--mock-e2e");

            #[allow(unused_mut)]
            let mut store: Arc<dyn MetadataStore> = match SqliteStore::open(&db_path) {
                Ok(store) => Arc::new(store),
                Err(error) => {
                    tracing::error!(
                        event = "storage_open_failed",
                        code = ?error.code
                    );
                    Arc::new(UnavailableStore)
                }
            };

            let vault = Arc::new(KeyringVault::new());
            let cookie_provider: Arc<dyn CookieProvider> = vault.clone();
            #[allow(unused_mut)]
            let mut credential_store: Arc<dyn CredentialStore> = vault;
            #[allow(unused_mut)]
            let mut adapter: Arc<dyn SourceAdapter> =
                Arc::new(BilibiliAdapter::new(cookie_provider));

            #[cfg(all(feature = "mock-e2e", debug_assertions))]
            let mut allow_loopback_media = false;
            #[cfg(all(feature = "mock-e2e", debug_assertions))]
            if mock_mode {
                let media = tauri::async_runtime::block_on(mock_e2e::start_media_server())
                    .map_err(|_| "mock media server failed")?;
                adapter = Arc::new(mock_e2e::MockAdapter::new(media.url));
                store = Arc::new(mock_e2e::MockStore::new());
                credential_store = Arc::new(mock_e2e::MockVault::default());
                allow_loopback_media = true;
                tracing::info!(event = "mock_e2e_ready", media_port = media.port);
            }

            let event_sink = Arc::new(TauriEventSink {
                app: app.handle().clone(),
            });
            let proxy_sink = Arc::new(ProxyEventSink::new(event_sink));
            let proxy_result = tauri::async_runtime::block_on(StreamProxy::start(
                ProxyLimits::default(),
                proxy_sink,
            ));
            let (proxy, proxy_available) = match proxy_result {
                Ok(proxy) => (Some(Arc::new(proxy)), true),
                Err(error) => {
                    tracing::error!(event = "proxy_start_failed", detail = ?error);
                    (None, false)
                }
            };

            let runtime = RuntimeConfig {
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                platform: std::env::consts::OS.to_string(),
                proxy_base_url: proxy.as_ref().map(|proxy| proxy.base_url().to_string()),
                proxy_available,
            };

            #[cfg(all(feature = "mock-e2e", debug_assertions))]
            let service = if allow_loopback_media {
                AppService::new_with_loopback_media(adapter, store, credential_store, proxy)
            } else {
                AppService::new(adapter, store, credential_store, proxy)
            };
            #[cfg(not(all(feature = "mock-e2e", debug_assertions)))]
            let service = AppService::new(adapter, store, credential_store, proxy);
            app.manage(AppState {
                service: Arc::new(service),
                runtime,
            });
            tracing::info!(
                event = "startup_complete",
                proxy_available,
                platform = std::env::consts::OS
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_runtime_config,
            commands::parse_video,
            commands::list_library,
            commands::get_video,
            commands::prepare_playback,
            commands::release_stream,
            commands::get_settings,
            commands::set_autoplay_next,
            commands::list_favorites,
            commands::set_favorite,
            commands::rename_track,
            commands::list_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::get_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::move_playlist_item,
            commands::get_auth_status,
            commands::import_cookie,
            commands::clear_cookie,
            commands::check_auth,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Chaptune");
    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            tauri::async_runtime::block_on(state.service.shutdown());
            if let Ok(local_dir) = app_handle.path().app_local_data_dir() {
                let warnings = cache::cleanup_webview_media_cache(&local_dir);
                for warning in warnings {
                    tracing::warn!(event = "cache_cleanup_failed", detail = warning);
                }
            }
            tracing::info!(event = "shutdown_complete");
        }
    });
}
