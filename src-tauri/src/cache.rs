use std::path::Path;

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
        if let Err(error) = std::fs::remove_dir_all(&path) {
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
