use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sysinfo::{get_current_pid, Pid, ProcessesToUpdate, System};

/// 最近一次前端请求后继续采样的时间；超过后采样线程进入空闲，不再枚举进程。
const IDLE_STOP: Duration = Duration::from_secs(3);

/// 一次资源采样。CPU 百分比按整机逻辑核心归一化（0–100）。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceStats {
    pub sampled_at_ms: u64,
    pub cpu_percent: f32,
    pub main_cpu_percent: f32,
    pub child_cpu_percent: f32,
    pub memory_bytes: u64,
    pub main_memory_bytes: u64,
    pub child_memory_bytes: u64,
    pub system_memory_bytes: u64,
    pub process_count: u32,
    pub child_process_count: u32,
    pub webview_process_count: u32,
    pub disk_read_bytes_per_sec: u64,
    pub disk_write_bytes_per_sec: u64,
    pub uptime_secs: u64,
}

/// 按需采样：第一次读取时启动线程；连续 3 秒没有前端读取后停止枚举进程。
pub struct ResourceMonitor {
    latest: Arc<Mutex<ResourceStats>>,
    last_request: Arc<Mutex<Instant>>,
    started: Arc<AtomicBool>,
}

impl ResourceMonitor {
    pub fn start() -> Self {
        Self {
            latest: Arc::new(Mutex::new(ResourceStats::default())),
            last_request: Arc::new(Mutex::new(Instant::now())),
            started: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self) -> ResourceStats {
        if let Ok(mut guard) = self.last_request.lock() {
            *guard = Instant::now();
        }
        self.ensure_sampler();
        self.latest
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    fn ensure_sampler(&self) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let latest = self.latest.clone();
        let last_request = self.last_request.clone();
        let spawn = std::thread::Builder::new()
            .name("chaptune-resource-sampler".to_string())
            .spawn(move || sample_loop(latest, last_request));
        if let Err(error) = spawn {
            self.started.store(false, Ordering::SeqCst);
            tracing::warn!(event = "resource_sampler_start_failed", detail = %error);
        }
    }
}

fn sample_loop(latest: Arc<Mutex<ResourceStats>>, last_request: Arc<Mutex<Instant>>) {
    let Ok(root) = get_current_pid() else {
        tracing::warn!(event = "resource_sampler_no_pid");
        return;
    };
    let mut system = System::new_all();
    let mut last_sample = Instant::now();
    let mut previous_read: Option<u64> = None;
    let mut previous_write: Option<u64> = None;

    loop {
        let idle = match last_request.lock() {
            Ok(at) => at.elapsed() >= IDLE_STOP,
            Err(poisoned) => poisoned.into_inner().elapsed() >= IDLE_STOP,
        };
        if idle {
            // 重新开始采样时以当前为基线，避免把空闲期间的时间算进磁盘速率。
            last_sample = Instant::now();
            previous_read = None;
            previous_write = None;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }

        let started = Instant::now();
        system.refresh_processes(ProcessesToUpdate::All, true);
        let stats = build_snapshot(
            &system,
            root,
            last_sample.elapsed(),
            &mut previous_read,
            &mut previous_write,
        );
        if let Ok(mut guard) = latest.lock() {
            *guard = stats;
        }
        last_sample = started;

        let elapsed = started.elapsed();
        std::thread::sleep(Duration::from_secs(1).saturating_sub(elapsed));
    }
}

fn build_snapshot(
    system: &System,
    root: Pid,
    elapsed: Duration,
    previous_read: &mut Option<u64>,
    previous_write: &mut Option<u64>,
) -> ResourceStats {
    let tree = collect_tree(
        root,
        system
            .processes()
            .iter()
            .map(|(pid, process)| (*pid, process.parent())),
    );
    let cores = system.cpus().len().max(1) as f32;
    let mut main_cpu = 0.0;
    let mut child_cpu = 0.0;
    let mut main_memory = 0_u64;
    let mut child_memory = 0_u64;
    let mut total_read = 0_u64;
    let mut total_write = 0_u64;
    let mut webview_count = 0_u32;
    let mut uptime_secs = 0_u64;

    for pid in &tree {
        let Some(process) = system.process(*pid) else {
            continue;
        };
        let cpu = process.cpu_usage();
        let memory = process.memory();
        let disk = process.disk_usage();
        total_read = total_read.saturating_add(disk.total_read_bytes);
        total_write = total_write.saturating_add(disk.total_written_bytes);

        if *pid == root {
            main_cpu = cpu;
            main_memory = memory;
            uptime_secs = process.run_time();
        } else {
            child_cpu += cpu;
            child_memory = child_memory.saturating_add(memory);
            if process
                .name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("webview")
            {
                webview_count += 1;
            }
        }
    }

    let elapsed_secs = elapsed.as_secs_f64();
    let read_rate = previous_read
        .map(|previous| total_read.saturating_sub(previous))
        .filter(|_| elapsed_secs >= 0.2)
        .map_or(0, |bytes| (bytes as f64 / elapsed_secs) as u64);
    let write_rate = previous_write
        .map(|previous| total_write.saturating_sub(previous))
        .filter(|_| elapsed_secs >= 0.2)
        .map_or(0, |bytes| (bytes as f64 / elapsed_secs) as u64);
    *previous_read = Some(total_read);
    *previous_write = Some(total_write);

    let child_count = tree.len().saturating_sub(1) as u32;
    ResourceStats {
        sampled_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis() as u64),
        cpu_percent: (main_cpu + child_cpu) / cores,
        main_cpu_percent: main_cpu / cores,
        child_cpu_percent: child_cpu / cores,
        memory_bytes: main_memory.saturating_add(child_memory),
        main_memory_bytes: main_memory,
        child_memory_bytes: child_memory,
        system_memory_bytes: system.total_memory(),
        process_count: tree.len() as u32,
        child_process_count: child_count,
        webview_process_count: webview_count,
        disk_read_bytes_per_sec: read_rate,
        disk_write_bytes_per_sec: write_rate,
        uptime_secs,
    }
}

/// 从进程快照里找出根进程及其全部后代，忽略无关进程和异常自环。
fn collect_tree<I>(root: Pid, processes: I) -> Vec<Pid>
where
    I: IntoIterator<Item = (Pid, Option<Pid>)>,
{
    let entries: Vec<_> = processes.into_iter().collect();
    let mut tree = HashSet::from([root]);
    loop {
        let mut changed = false;
        for (pid, parent) in &entries {
            if let Some(parent) = parent {
                if tree.contains(parent) && tree.insert(*pid) {
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    tree.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::collect_tree;
    use sysinfo::Pid;

    #[test]
    fn process_tree_keeps_only_root_and_its_descendants() {
        let root = Pid::from_u32(10);
        let tree = collect_tree(
            root,
            [
                (Pid::from_u32(10), None),
                (Pid::from_u32(11), Some(root)),
                (Pid::from_u32(12), Some(Pid::from_u32(11))),
                (Pid::from_u32(20), Some(Pid::from_u32(99))),
                (Pid::from_u32(99), None),
            ],
        );

        let ids: Vec<u32> = tree.into_iter().map(Pid::as_u32).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&10));
        assert!(ids.contains(&11));
        assert!(ids.contains(&12));
        assert!(!ids.contains(&20));
    }

    #[test]
    fn process_tree_handles_cycles_without_looping_forever() {
        let root = Pid::from_u32(1);
        let tree = collect_tree(
            root,
            [
                (Pid::from_u32(1), None),
                (Pid::from_u32(2), Some(Pid::from_u32(3))),
                (Pid::from_u32(3), Some(Pid::from_u32(2))),
            ],
        );

        assert_eq!(tree, vec![root]);
    }
}
