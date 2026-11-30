#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cache;
mod commands;
mod logging;
#[cfg(all(feature = "mock-e2e", debug_assertions))]
mod mock_e2e;
mod resources;
mod state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use chaptune_adapters::{BilibiliAdapter, SourceAdapter};
use chaptune_app::{AppService, PlaybackEventSink, ProxyEventSink};
use chaptune_auth_vault::KeyringVault;
use chaptune_core::{CookieProvider, CredentialStore, ErrorCode, MetadataStore, RuntimeConfig};
use chaptune_storage::{SqliteStore, UnavailableStore};
use chaptune_stream_proxy::{ProxyLimits, StreamProxy};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, RunEvent};

use crate::state::AppState;

const SINGLE_INSTANCE_PORT: u16 = 45_917;

/// 托盘创建成功后才拦截窗口关闭，避免无托盘的构建把用户“关不掉的窗口”困住。
static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// 退出前已经启动过一次进度回写；第二次退出请求直接放行，避免循环拦截。
static EXIT_FLUSH_STARTED: AtomicBool = AtomicBool::new(false);

/// 托盘里的“窗口置顶”勾选项；没有托盘的环境保持空。
static TOP_MENU_ITEM: OnceLock<CheckMenuItem<tauri::Wry>> = OnceLock::new();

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

fn should_hold_single_instance() -> bool {
    // 发布构建永远持锁：`--allow-multiple` 之类的旁路只留给调试与 e2e，
    // 否则两个实例会同时抢同一个 SQLite 文件与本地代理端口。
    if cfg!(debug_assertions) {
        !std::env::args()
            .any(|arg| arg == "--diagnostics" || arg == "--mock-e2e" || arg == "--allow-multiple")
    } else {
        true
    }
}

/// 单实例握手标识：端口占用者必须回这一行，才算「本应用已在运行」。
const SINGLE_INSTANCE_MAGIC: &str = "chaptune-single-instance";
const SINGLE_INSTANCE_PROBE_TIMEOUT: Duration = Duration::from_millis(300);

enum SingleInstance {
    /// 拿到锁；listener 要随进程存活，drop 即释放。
    Held(std::net::TcpListener),
    /// 确认是本应用的另一个实例，附带对方 pid。
    AlreadyRunning(u32),
    /// 端口被别的程序占着：不阻断启动，只记录。
    PortOccupied,
}

fn acquire_single_instance() -> SingleInstance {
    match std::net::TcpListener::bind(("127.0.0.1", SINGLE_INSTANCE_PORT)) {
        Ok(listener) => {
            if let Ok(probe_listener) = listener.try_clone() {
                std::thread::spawn(move || serve_instance_identity(probe_listener));
            }
            SingleInstance::Held(listener)
        }
        Err(_) => match probe_instance_owner(SINGLE_INSTANCE_PORT) {
            Some(pid) => SingleInstance::AlreadyRunning(pid),
            None => SingleInstance::PortOccupied,
        },
    }
}

/// 后台应答线程：只认 `PING` 一行，回 `<magic> <pid>`，其余输入一律不响应。
fn serve_instance_identity(listener: std::net::TcpListener) {
    use std::io::{BufRead, BufReader, Write};

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(SINGLE_INSTANCE_PROBE_TIMEOUT));
        let _ = stream.set_write_timeout(Some(SINGLE_INSTANCE_PROBE_TIMEOUT));
        let Ok(clone) = stream.try_clone() else {
            continue;
        };
        let mut reader = BufReader::new(clone);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            continue;
        }
        if line.trim() != "PING" {
            continue;
        }
        let mut writer = stream;
        let _ = writeln!(writer, "{} {}", SINGLE_INSTANCE_MAGIC, std::process::id());
    }
}

/// 探测端口占用者。只有回出 magic + pid 才认定是我们自己的上一实例；
/// 别的程序占着端口时返回 `None`，不再把「端口被占」误判成「应用已在运行」。
fn probe_instance_owner(port: u16) -> Option<u32> {
    use std::io::{BufRead, BufReader, Write};

    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream =
        std::net::TcpStream::connect_timeout(&address, SINGLE_INSTANCE_PROBE_TIMEOUT).ok()?;
    stream
        .set_read_timeout(Some(SINGLE_INSTANCE_PROBE_TIMEOUT))
        .ok()?;
    stream
        .set_write_timeout(Some(SINGLE_INSTANCE_PROBE_TIMEOUT))
        .ok()?;
    stream.write_all(b"PING\n").ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    if parts.next()? != SINGLE_INSTANCE_MAGIC {
        return None;
    }
    parts.next()?.parse().ok()
}

#[cfg(windows)]
fn notify_already_running() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut std::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            utype: u32,
        ) -> i32;
    }
    let text: Vec<u16> = "聆章已在运行，请从系统托盘或任务栏打开它的窗口。\0"
        .encode_utf16()
        .collect();
    let caption: Vec<u16> = "聆章\0".encode_utf16().collect();
    // MB_ICONINFORMATION | MB_OK
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            0x0000_0040,
        );
    }
}

#[cfg(not(windows))]
fn notify_already_running() {
    eprintln!("聆章已在运行，请打开已有窗口。");
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn top_tooltip(enabled: bool) -> String {
    if enabled {
        "聆章 · 置顶中".to_string()
    } else {
        "聆章 · 未置顶".to_string()
    }
}

/// 置顶状态变化后同步托盘：菜单勾选 + tooltip + 前端开关，界面开关和托盘点击都走这里。
pub(crate) fn sync_tray_top(app: &tauri::AppHandle, enabled: bool) {
    if let Some(item) = TOP_MENU_ITEM.get() {
        let _ = item.set_checked(enabled);
    }
    if let Some(tray) = app.tray_by_id("chaptune-tray") {
        let _ = tray.set_tooltip(Some(top_tooltip(enabled)));
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit("top-changed", enabled);
    }
}

fn set_topmost(app: &tauri::AppHandle, enabled: bool) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(enabled);
    }
    sync_tray_top(app, enabled);
}

fn toggle_always_on_top(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let current = window.is_always_on_top().unwrap_or(false);
        set_topmost(app, !current);
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
    let current_top = app
        .get_webview_window("main")
        .and_then(|window| window.is_always_on_top().ok())
        .unwrap_or(true);
    let top_item = CheckMenuItem::with_id(
        app,
        "toggle-top",
        "窗口置顶",
        true,
        current_top,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &top_item,
            &PredefinedMenuItem::separator(app)?,
            &quit_item,
        ],
    )?;
    let _ = TOP_MENU_ITEM.set(top_item.clone());

    let mut builder = TrayIconBuilder::with_id("chaptune-tray")
        .tooltip(top_tooltip(current_top))
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main_window(app),
            "toggle-top" => toggle_always_on_top(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { .. } = event {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    // 交给 AppHandle 持有，避免 setup 结束时被回收。
    app.manage(builder.build(app)?);
    Ok(())
}

fn main() {
    if std::env::args().any(|arg| arg == "--diagnostics") {
        std::env::set_var("CHAPTUNE_DIAGNOSTICS", "1");
    }

    // 单实例：固定回环端口 + 握手。端口被别的程序占着时不再直接退出——
    // 只有对方回出本应用的握手标识，才判定「已在运行」。
    let _single_instance = if should_hold_single_instance() {
        match acquire_single_instance() {
            SingleInstance::Held(listener) => Some(listener),
            SingleInstance::AlreadyRunning(pid) => {
                eprintln!("聆章已在运行（pid {pid}），请从系统托盘或任务栏打开它的窗口。");
                notify_already_running();
                return;
            }
            SingleInstance::PortOccupied => {
                eprintln!(
                    "单实例端口 {SINGLE_INSTANCE_PORT} 被其他程序占用，本次不启用单实例保护，继续启动。"
                );
                None
            }
        }
    } else {
        None
    };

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
                resources: resources::ResourceMonitor::start(),
            });

            // 副屏常驻：默认置顶，用户可在界面或托盘里关掉。
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_always_on_top(true);
            }
            match setup_tray(app) {
                Ok(()) => {
                    TRAY_AVAILABLE.store(true, Ordering::SeqCst);
                }
                Err(error) => {
                    tracing::warn!(event = "tray_setup_failed", detail = %error);
                }
            }

            tracing::info!(
                event = "startup_complete",
                proxy_available,
                platform = std::env::consts::OS
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if TRAY_AVAILABLE.load(Ordering::SeqCst) {
                    api.prevent_close();
                    // 由前端决定：收进托盘、退出程序，或弹确认框。
                    // 前端未就绪时兜底收进托盘，避免窗口关不掉。
                    if window.emit("close-requested", ()).is_err() {
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_runtime_config,
            commands::get_resource_stats,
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
            commands::get_account_profile,
            commands::start_qr_login,
            commands::poll_qr_login,
            commands::feed_favorite_folders,
            commands::feed_favorite_items,
            commands::feed_followings,
            commands::feed_space_videos,
            commands::feed_watch_later,
            commands::feed_history,
            commands::sync_watch_history,
            commands::list_watch_records,
            commands::list_watch_records_by_mid,
            commands::record_playback_progress,
            commands::set_always_on_top,
            commands::hide_main_window,
            commands::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Chaptune");
    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            if !EXIT_FLUSH_STARTED.swap(true, Ordering::SeqCst) {
                // 先拦住退出，等最后一次进度回写完成（最多 5 秒）再真正结束。
                api.prevent_exit();
                let handle = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let state = handle.state::<AppState>();
                    tracing::info!(event = "exit_flush_task_start");
                    let result = tokio::time::timeout(
                        Duration::from_secs(5),
                        state.service.flush_watch_report(),
                    )
                    .await;
                    tracing::info!(event = "exit_flush_task_result", ok = result.is_ok());
                    state.service.shutdown().await;
                    handle.exit(0);
                });
            }
        }
        RunEvent::Exit => {
            if let Ok(local_dir) = app_handle.path().app_local_data_dir() {
                let warnings = cache::cleanup_webview_media_cache(&local_dir);
                for warning in warnings {
                    tracing::warn!(event = "cache_cleanup_failed", detail = warning);
                }
            }
            tracing::info!(event = "shutdown_complete");
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::top_tooltip;
    use super::{probe_instance_owner, serve_instance_identity};

    #[test]
    fn tooltip_reports_topmost_state() {
        assert_eq!(top_tooltip(true), "聆章 · 置顶中");
        assert_eq!(top_tooltip(false), "聆章 · 未置顶");
    }

    #[test]
    fn probe_recognizes_our_own_instance() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("绑定测试端口");
        let port = listener.local_addr().expect("取测试端口").port();
        std::thread::spawn(move || serve_instance_identity(listener));

        assert_eq!(probe_instance_owner(port), Some(std::process::id()));
    }

    #[test]
    fn probe_rejects_a_foreign_listener_on_the_same_port() {
        use std::io::Write;

        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("绑定测试端口");
        let port = listener.local_addr().expect("取测试端口").port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                // 模拟一个占着端口、但完全不是本应用的程序。
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
            }
        });

        assert_eq!(probe_instance_owner(port), None);
    }
}
