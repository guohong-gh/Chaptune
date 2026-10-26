use std::path::Path;
use std::time::Duration;

/// Removes only WebView2 cache directories. Local Storage, IndexedDB and all
/// application files are intentionally preserved.
pub fn cleanup_webview_media_cache(local_data_dir: &Path) -> Vec<String> {
    let default_dir = local_data_dir.join("EBWebView").join("Default");
    let targets = ["Cache", "Code Cache", "GPUCache", "Media Cache"];
    let mut warnings = Vec::new();
    for name in targets {
        let path = default_dir.join(name);
        if !path.exists() {
            continue;
        }
        // WebView2 can still hold files in Code Cache for a short time after
        // the window closes. Retry briefly before reporting a cleanup warning.
        let mut last_error = None;
        for attempt in 0..5 {
            match std::fs::remove_dir_all(&path) {
                Ok(()) => {
                    last_error = None;
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    last_error = None;
                    break;
                }
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 4 {
                        std::thread::sleep(Duration::from_millis(100 * (attempt + 1)));
                    }
                }
            }
        }
        if let Some(error) = last_error {
            warnings.push(format!("{}: {}", path.display(), error.kind()));
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_webview_cache_directories() {
        let root = std::env::temp_dir().join(format!(
            "chaptune-cache-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let default = root.join("EBWebView").join("Default");
        for name in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "Media Cache",
            "Local Storage",
        ] {
            let dir = default.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("keep-or-delete.txt"), b"data").unwrap();
        }
        let warnings = cleanup_webview_media_cache(&root);
        assert!(warnings.is_empty(), "{warnings:?}");
        for name in ["Cache", "Code Cache", "GPUCache", "Media Cache"] {
            assert!(!default.join(name).exists(), "{name} should be removed");
        }
        assert!(default.join("Local Storage").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_directories_are_a_noop() {
        let root = std::env::temp_dir().join(format!(
            "chaptune-cache-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        assert!(cleanup_webview_media_cache(&root).is_empty());
    }
}
