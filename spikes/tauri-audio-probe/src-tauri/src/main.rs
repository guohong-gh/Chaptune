#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let port = std::fs::read_to_string("port.txt")
                .unwrap_or_else(|_| "8787".to_string())
                .trim()
                .to_string();
            if let Some(window) = app.get_webview_window("main") {
                let script = format!("window.__CHAPTUNE_PROXY_PORT__ = {port};");
                let _ = window.eval(&script);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
