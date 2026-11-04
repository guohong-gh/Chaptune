use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use regex::Regex;
use tracing_subscriber::prelude::*;

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_FILES: usize = 5;
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub fn init(log_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(log_dir).map_err(|_| "无法创建日志目录".to_string())?;
    let rolling = RollingWriter::new(log_dir.join("chaptune.log"))
        .map_err(|_| "无法创建日志文件".to_string())?;
    let shared = SharedRollingWriter(Arc::new(Mutex::new(rolling)));

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,chaptune=debug,keyring=warn"));

    let console_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(|| RedactingWriter::new(io::stderr()));
    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(move || RedactingWriter::new(shared.clone()));

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(console_layer)
        .with(file_layer)
        .try_init();

    std::panic::set_hook(Box::new(|info| {
        // Do not call the default hook: its output is not redacted.
        tracing::error!(event = "panic", detail = %info);
    }));
    Ok(())
}

struct RollingWriter {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl RollingWriter {
    fn new(path: PathBuf) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        cleanup_old(&path);
        let mut writer = Self {
            path,
            file: None,
            size: 0,
        };
        writer.open_current()?;
        if writer.size >= MAX_BYTES {
            writer.rotate()?;
        }
        Ok(writer)
    }

    fn open_current(&mut self) -> io::Result<()> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
        self.file = Some(file);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            let _ = file.flush();
        }
        for index in (1..MAX_FILES).rev() {
            let from = rotated_path(&self.path, index);
            let to = rotated_path(&self.path, index + 1);
            if from.exists() {
                if index + 1 >= MAX_FILES {
                    let _ = std::fs::remove_file(&from);
                } else {
                    let _ = std::fs::rename(&from, &to);
                }
            }
        }
        let first = rotated_path(&self.path, 1);
        let _ = std::fs::rename(&self.path, &first);
        self.open_current()
    }
}

impl Write for RollingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.size + buf.len() as u64 > MAX_BYTES {
            self.rotate()?;
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("log file closed"))?;
        let written = file.write(buf)?;
        self.size += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file
            .as_mut()
            .map(|file| file.flush())
            .unwrap_or(Ok(()))
    }
}

#[derive(Clone)]
struct SharedRollingWriter(Arc<Mutex<RollingWriter>>);

impl Write for SharedRollingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut writer = self
            .0
            .lock()
            .map_err(|_| io::Error::other("log lock poisoned"))?;
        writer.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut writer = self
            .0
            .lock()
            .map_err(|_| io::Error::other("log lock poisoned"))?;
        writer.flush()
    }
}

struct RedactingWriter<W: Write> {
    inner: W,
    pending: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            pending: Vec::new(),
        }
    }

    fn write_line(&mut self, line: &[u8]) -> io::Result<()> {
        let text = String::from_utf8_lossy(line);
        let clean = redact_line(&text);
        self.inner.write_all(clean.as_bytes())?;
        self.inner.write_all(b"\n")?;
        self.inner.flush()
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        for byte in buf {
            if *byte == b'\n' {
                let line = std::mem::take(&mut self.pending);
                self.write_line(&line)?;
            } else {
                self.pending.push(*byte);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            self.write_line(&line)?;
        }
        self.inner.flush()
    }
}

fn rotated_path(path: &Path, index: usize) -> PathBuf {
    PathBuf::from(format!("{}.{}", path.display(), index))
}

fn cleanup_old(path: &Path) {
    let Some(parent) = path.parent() else {
        return;
    };
    let Some(prefix) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with(prefix) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if now.duration_since(modified).unwrap_or_default() > RETENTION {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn redact_line(input: &str) -> String {
    let mut output = url_regex()
        .replace_all(input, |caps: &regex::Captures<'_>| {
            caps[0]
                .split('?')
                .next()
                .unwrap_or("")
                .split('#')
                .next()
                .unwrap_or("")
                .to_string()
        })
        .to_string();
    for regex in redaction_regexes() {
        output = regex
            .replace_all(&output, |caps: &regex::Captures<'_>| {
                if caps.len() >= 2 {
                    let key = caps.get(1).map(|m| m.as_str()).unwrap_or("secret");
                    format!("{key}=<redacted>")
                } else {
                    "<redacted>".to_string()
                }
            })
            .to_string();
    }
    output
}

fn url_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(r"https?://[^\s)]+").expect("url regex"))
}

fn redaction_regexes() -> &'static Vec<Regex> {
    static REGEXES: OnceLock<Vec<Regex>> = OnceLock::new();
    REGEXES.get_or_init(|| {
        vec![
            Regex::new(r"(?i)(SESSDATA|bili_jct|Cookie|Authorization)\s*[:=]\s*[^;\s,]+")
                .expect("cookie regex"),
            Regex::new(r"(?i)(w_rid|wts|deadline|upsig|sign|token)=([^&\s]+)")
                .expect("query regex"),
            Regex::new(r"(?i)SESSDATA_TEST_SENTINEL").expect("sentinel regex"),
        ]
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chaptune-log-test-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn redacts_cookie_and_query() {
        let input = "Cookie: SESSDATA=abc123; bili_jct=xyz Authorization: Bearer x";
        let output = redact_line(input);
        assert!(!output.contains("abc123"));
        assert!(!output.contains("xyz"));
        assert!(!output.contains("Bearer x"));
        assert!(output.contains("<redacted>"));
    }

    #[test]
    fn redacts_url_query_and_fragment() {
        let input = "url=https://upos.example.com/a.m4s?deadline=123&upsig=abc#frag";
        let output = redact_line(input);
        assert!(output.contains("https://upos.example.com/a.m4s"));
        assert!(!output.contains("deadline"));
        assert!(!output.contains("upsig"));
        assert!(!output.contains("#frag"));
    }

    #[test]
    fn redacts_token_query_and_sentinel() {
        let output = redact_line("token=abc123&keep=yes SESSDATA_TEST_SENTINEL");
        assert!(!output.contains("abc123"));
        assert!(!output.contains("SESSDATA_TEST_SENTINEL"));
        assert!(output.contains("keep=yes"));
    }

    #[test]
    fn writes_and_flushes_current_log() {
        let dir = temp_dir("write");
        let path = dir.join("chaptune.log");
        let mut writer = RollingWriter::new(path.clone()).unwrap();
        writer.write_all(b"hello\n").unwrap();
        writer.flush().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\n");
        // Windows 不允许删除仍被打开的文件；先释放 writer 句柄再清理目录。
        drop(writer);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rotates_when_threshold_is_reached() {
        let dir = temp_dir("rotate");
        let path = dir.join("chaptune.log");
        let mut writer = RollingWriter::new(path.clone()).unwrap();
        writer.size = MAX_BYTES - 1;
        writer.write_all(b"abc").unwrap();
        writer.flush().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "abc");
        assert!(rotated_path(&path, 1).exists());
        drop(writer);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rotation_keeps_only_four_archived_files() {
        let dir = temp_dir("rotate-many");
        let path = dir.join("chaptune.log");
        let mut writer = RollingWriter::new(path.clone()).unwrap();
        for index in 1..MAX_FILES {
            std::fs::write(rotated_path(&path, index), format!("old-{index}")).unwrap();
        }
        writer.size = MAX_BYTES;
        writer.write_all(b"new").unwrap();
        writer.flush().unwrap();
        assert!(rotated_path(&path, 1).exists());
        assert!(rotated_path(&path, 2).exists());
        assert!(rotated_path(&path, 3).exists());
        assert!(rotated_path(&path, 4).exists());
        assert!(!rotated_path(&path, 5).exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        drop(writer);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn new_rotates_an_oversized_existing_file() {
        let dir = temp_dir("oversized");
        let path = dir.join("chaptune.log");
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .unwrap();
        file.set_len(MAX_BYTES).unwrap();
        let _writer = RollingWriter::new(path.clone()).unwrap();
        assert!(rotated_path(&path, 1).exists());
        drop(file);
        drop(_writer);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cleanup_removes_expired_matching_files_only() {
        let dir = temp_dir("cleanup");
        let path = dir.join("chaptune.log");
        let expired = dir.join("chaptune.log.1");
        let fresh = dir.join("chaptune.log.2");
        let unrelated = dir.join("other.log.1");
        std::fs::write(&expired, "old").unwrap();
        std::fs::write(&fresh, "fresh").unwrap();
        std::fs::write(&unrelated, "other").unwrap();
        let old_time = SystemTime::now()
            .checked_sub(RETENTION + Duration::from_secs(60))
            .unwrap();
        OpenOptions::new()
            .write(true)
            .open(&expired)
            .unwrap()
            .set_modified(old_time)
            .unwrap();
        cleanup_old(&path);
        assert!(!expired.exists());
        assert!(fresh.exists());
        assert!(unrelated.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cleanup_ignores_missing_parent() {
        cleanup_old(
            &std::env::temp_dir()
                .join("chaptune-no-such-dir")
                .join("x.log"),
        );
        let dir = temp_dir("cleanup-noop");
        std::fs::write(dir.join("fresh.log"), "x").unwrap();
        cleanup_old(&dir.join("chaptune.log"));
        assert!(dir.join("fresh.log").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn redacting_writer_handles_split_lines_and_flush() {
        let mut output = Vec::new();
        {
            let mut writer = RedactingWriter::new(&mut output);
            writer.write_all(b"Cookie: SESSDATA=abc").unwrap();
            writer.write_all(b"123\nnext").unwrap();
            writer.flush().unwrap();
        }
        let text = String::from_utf8(output).unwrap();
        assert!(!text.contains("abc123"));
        assert!(text.contains("Cookie=<redacted>"));
        assert!(text.contains("next"));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn redacting_writer_preserves_clean_lines() {
        let mut output = Vec::new();
        {
            let mut writer = RedactingWriter::new(&mut output);
            writer.write_all(b"hello\nworld\n").unwrap();
        }
        assert_eq!(String::from_utf8(output).unwrap(), "hello\nworld\n");
    }

    #[test]
    fn shared_writer_serializes_writes() {
        let dir = temp_dir("shared");
        let path = dir.join("chaptune.log");
        let writer = RollingWriter::new(path.clone()).unwrap();
        let shared = SharedRollingWriter(Arc::new(Mutex::new(writer)));
        let mut clone = shared.clone();
        clone.write_all(b"one\n").unwrap();
        clone.flush().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\n");
        drop(clone);
        drop(shared);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shared_writer_reports_poisoned_lock() {
        let dir = temp_dir("poison");
        let path = dir.join("chaptune.log");
        let writer = RollingWriter::new(path).unwrap();
        let shared = SharedRollingWriter(Arc::new(Mutex::new(writer)));
        let clone = shared.clone();
        let _ = std::thread::spawn(move || {
            let _guard = clone.0.lock().unwrap();
            panic!("poison the log lock");
        })
        .join();
        let mut writer = shared;
        assert!(writer.write_all(b"x").is_err());
        drop(writer);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
