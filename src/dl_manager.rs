//! Background download manager & detached daemon for APK Store.
//! Handles persistent download queue, concurrent-file vs queue mode,
//! per-file multi-threaded downloads, and wake-lock / stay_awake coordination
//! that coexists safely with RemoteDebug.
#![allow(dead_code)]

use crate::net::{self, DownloadProgress};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const THREAD_CHOICES: &[usize] = &[1, 2, 4, 6, 8];
pub const CONCURRENT_FILE_CHOICES: &[usize] = &[1, 2, 3, 4];

const RUNTIME_DIR: &str = "/tmp/apkstore-dl";
const CMD_DIR: &str = "/tmp/apkstore-dl/cmds";
const PID_FILE: &str = "/tmp/apkstore-dl/daemon.pid";
const STATUS_FILE: &str = "/tmp/apkstore-dl/status.json";
const DAEMON_LOG: &str = "/tmp/apkstore-dl/daemon.log";
const WAKE_LOCK_NAME: &str = "apkvision-store-dl";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Queued,
    Downloading,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: u64,
    pub title: String,
    pub file_name: String,
    pub url: String,
    pub target_path: String,
    pub fallback_bytes: u64,
    pub downloaded: u64,
    pub total: u64,
    pub speed: u64,
    pub percent: f32,
    pub status: TaskStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonSnapshot {
    pub tasks: Vec<DownloadTask>,
    pub wake_hold_active: bool,
    pub daemon_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreSettings {
    pub download_threads: usize,
    pub max_concurrent_files: usize,
}

impl Default for StoreSettings {
    fn default() -> Self {
        Self {
            download_threads: 4,
            max_concurrent_files: 1, // 1 = Queue mode by default
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum DaemonCmd {
    Enqueue {
        id: u64,
        title: String,
        file_name: String,
        url: String,
        target_path: String,
        fallback_bytes: u64,
    },
    Cancel { id: u64 },
    Retry { id: u64 },
    Remove { id: u64 },
    ClearFinished,
    ReloadSettings,
}

pub fn settings_file_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("settings.conf")))
        .unwrap_or_else(|| PathBuf::from("/tmp/apkvision-store-settings.conf"))
}

pub fn load_settings() -> StoreSettings {
    let mut s = StoreSettings::default();
    let content = std::fs::read_to_string(settings_file_path())
        .or_else(|_| std::fs::read_to_string("/tmp/apkvision-store-settings.conf"));
    if let Ok(text) = content {
        for line in text.lines() {
            if let Some(val) = line.strip_prefix("download_threads=") {
                if let Ok(n) = val.trim().parse::<usize>() {
                    s.download_threads = n.clamp(1, 8);
                }
            } else if let Some(val) = line.strip_prefix("max_concurrent_files=") {
                if let Ok(n) = val.trim().parse::<usize>() {
                    s.max_concurrent_files = n.clamp(1, 4);
                }
            }
        }
    }
    s
}

pub fn save_settings(s: StoreSettings) {
    let content = format!(
        "download_threads={}\nmax_concurrent_files={}\n",
        s.download_threads.clamp(1, 8),
        s.max_concurrent_files.clamp(1, 4)
    );
    if std::fs::write(settings_file_path(), &content).is_err() {
        let _ = std::fs::write("/tmp/apkvision-store-settings.conf", content);
    }
    let _ = send_cmd(DaemonCmd::ReloadSettings);
}

fn queue_file_path() -> PathBuf {
    let sd_dir = Path::new("/mnt/SDCARD/Data/apk");
    if sd_dir.exists() {
        sd_dir.join(".apkstore-queue.json")
    } else {
        PathBuf::from("/tmp/apkstore-dl/queue.json")
    }
}

fn next_id() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

fn remote_debug_owns(sa_name: &str) -> bool {
    let candidates = [
        format!("/var/run/remote-debug/{}.owned", sa_name),
        format!("/run/remote-debug/{}.owned", sa_name),
    ];
    candidates.iter().any(|p| Path::new(p).exists())
}

/// Manages /sys/power/wake_lock + /tmp/stay_awake + /tmp/stay_alive
/// without disturbing RemoteDebug if RemoteDebug also holds them.
struct WakeHold {
    active: bool,
    owned_stay_awake: bool,
    owned_stay_alive: bool,
    stay_awake_path: PathBuf,
    stay_alive_path: PathBuf,
}

impl WakeHold {
    fn new_with_paths(stay_awake_path: PathBuf, stay_alive_path: PathBuf) -> Self {
        Self {
            active: false,
            owned_stay_awake: false,
            owned_stay_alive: false,
            stay_awake_path,
            stay_alive_path,
        }
    }

    fn new() -> Self {
        Self::new_with_paths(
            PathBuf::from("/tmp/stay_awake"),
            PathBuf::from("/tmp/stay_alive"),
        )
    }

    fn acquire(&mut self) {
        if self.active {
            return;
        }
        // Kernel wake_lock is reference-counted per lock name
        let _ = std::fs::write("/sys/power/wake_lock", format!("{}\n", WAKE_LOCK_NAME));

        // Create /tmp/stay_awake & /tmp/stay_alive as directories (matching RemoteDebug / keymon)
        // Only mark owned if we created them ourselves.
        if !self.stay_awake_path.exists() && std::fs::create_dir(&self.stay_awake_path).is_ok() {
            self.owned_stay_awake = true;
        }
        if !self.stay_alive_path.exists() && std::fs::create_dir(&self.stay_alive_path).is_ok() {
            self.owned_stay_alive = true;
        }
        self.active = true;
    }

    fn release(&mut self) {
        if !self.active {
            return;
        }
        let _ = std::fs::write("/sys/power/wake_unlock", format!("{}\n", WAKE_LOCK_NAME));

        if self.owned_stay_awake && !remote_debug_owns("stay_awake") {
            let _ = std::fs::remove_dir(&self.stay_awake_path);
        }
        if self.owned_stay_alive && !remote_debug_owns("stay_alive") {
            let _ = std::fs::remove_dir(&self.stay_alive_path);
        }
        self.owned_stay_awake = false;
        self.owned_stay_alive = false;
        self.active = false;
    }
}

impl Drop for WakeHold {
    fn drop(&mut self) {
        self.release();
    }
}

pub fn is_daemon_running() -> bool {
    if let Ok(pid_str) = std::fs::read_to_string(PID_FILE) {
        if let Ok(pid) = pid_str.trim().parse::<u32>() {
            return Path::new(&format!("/proc/{}", pid)).exists();
        }
    }
    false
}

pub fn ensure_daemon_running() {
    if is_daemon_running() {
        return;
    }
    let _ = std::fs::create_dir_all(CMD_DIR);
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return,
    };

    let log_file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(DAEMON_LOG)
        .ok();

    let mut cmd = Command::new(exe);
    cmd.arg("--daemon");
    cmd.stdin(Stdio::null());
    if let Some(f) = log_file {
        if let Ok(f2) = f.try_clone() {
            cmd.stdout(Stdio::from(f));
            cmd.stderr(Stdio::from(f2));
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }

    // Detach into its own session so exiting the UI app leaves the daemon alive
    unsafe {
        extern "C" {
            fn setsid() -> i32;
        }
        cmd.pre_exec(|| {
            setsid();
            Ok(())
        });
    }

    let _ = cmd.spawn();
}

fn send_cmd(cmd: DaemonCmd) -> Result<(), String> {
    std::fs::create_dir_all(CMD_DIR).map_err(|e| e.to_string())?;
    let id = next_id();
    let tmp = PathBuf::from(format!("{}/{}.tmp", CMD_DIR, id));
    let dst = PathBuf::from(format!("{}/{}.json", CMD_DIR, id));
    let json = serde_json::to_string(&cmd).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn enqueue_download(
    inbox: &Path,
    title: String,
    url: String,
    file_name: String,
    fallback_bytes: u64,
) -> Result<(), String> {
    let target_path = inbox.join(&file_name).to_string_lossy().into_owned();
    let id = next_id();
    send_cmd(DaemonCmd::Enqueue {
        id,
        title,
        file_name,
        url,
        target_path,
        fallback_bytes,
    })?;
    ensure_daemon_running();
    Ok(())
}

pub fn cancel_task(id: u64) {
    let _ = send_cmd(DaemonCmd::Cancel { id });
}

pub fn retry_task(id: u64) {
    let _ = send_cmd(DaemonCmd::Retry { id });
    ensure_daemon_running();
}

pub fn remove_task(id: u64) {
    let _ = send_cmd(DaemonCmd::Remove { id });
}

pub fn clear_finished() {
    let _ = send_cmd(DaemonCmd::ClearFinished);
}

pub fn read_snapshot() -> DaemonSnapshot {
    if let Ok(raw) = std::fs::read_to_string(STATUS_FILE) {
        if let Ok(mut snap) = serde_json::from_str::<DaemonSnapshot>(&raw) {
            snap.daemon_running = is_daemon_running();
            if !snap.daemon_running {
                snap.wake_hold_active = false;
            }
            return snap;
        }
    }
    let tasks = load_persisted_tasks();
    DaemonSnapshot {
        tasks,
        wake_hold_active: false,
        daemon_running: is_daemon_running(),
    }
}

fn load_persisted_tasks() -> Vec<DownloadTask> {
    let path = queue_file_path();
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(mut tasks) = serde_json::from_str::<Vec<DownloadTask>>(&raw) {
            for t in &mut tasks {
                if t.status == TaskStatus::Downloading {
                    t.status = TaskStatus::Queued;
                    t.speed = 0;
                }
            }
            return tasks;
        }
    }
    Vec::new()
}

fn save_snapshot(tasks: &[DownloadTask], wake_hold_active: bool) {
    let _ = std::fs::create_dir_all(RUNTIME_DIR);
    let snap = DaemonSnapshot {
        tasks: tasks.to_vec(),
        wake_hold_active,
        daemon_running: true,
    };
    if let Ok(json) = serde_json::to_string(&snap) {
        let tmp = PathBuf::from(format!("{}.tmp", STATUS_FILE));
        if std::fs::write(&tmp, &json).is_ok() {
            let _ = std::fs::rename(&tmp, STATUS_FILE);
        }
    }
    if let Ok(q_json) = serde_json::to_string(tasks) {
        let q_path = queue_file_path();
        if let Some(parent) = q_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(q_path, q_json);
    }
}

struct ActiveWorker {
    stop: Arc<AtomicBool>,
    rx: Receiver<DownloadProgress>,
}

/// Entry point for `apkvision-store --daemon`
pub fn run_daemon() {
    let _ = std::fs::create_dir_all(CMD_DIR);
    if is_daemon_running() {
        return;
    }
    let pid = std::process::id();
    let _ = std::fs::write(PID_FILE, format!("{}\n", pid));

    let mut settings = load_settings();
    let mut tasks = load_persisted_tasks();
    let mut workers: HashMap<u64, ActiveWorker> = HashMap::new();
    let mut wake_hold = WakeHold::new();
    let mut idle_ticks = 0u32;

    loop {
        // 1. Process incoming commands from UI
        if let Ok(entries) = std::fs::read_dir(CMD_DIR) {
            let mut cmd_files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect();
            cmd_files.sort();

            for path in cmd_files {
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(cmd) = serde_json::from_str::<DaemonCmd>(&raw) {
                        apply_cmd(cmd, &mut tasks, &mut workers, &mut settings);
                        idle_ticks = 0;
                    }
                }
                let _ = std::fs::remove_file(&path);
            }
        }

        // 2. Poll progress from active download workers
        let mut finished_ids = Vec::new();
        for (&id, w) in &workers {
            while let Ok(prog) = w.rx.try_recv() {
                if let Some(task) = tasks.iter_mut().find(|t| t.id == id) {
                    task.downloaded = prog.downloaded;
                    if prog.total > 0 {
                        task.total = prog.total;
                    }
                    task.speed = prog.speed;
                    task.percent = prog.percent;
                    if prog.done {
                        task.status = TaskStatus::Done;
                        task.percent = 1.0;
                        task.speed = 0;
                        task.error = None;
                        finished_ids.push(id);
                    } else if let Some(err) = prog.error {
                        if task.status != TaskStatus::Cancelled {
                            task.status = if w.stop.load(Ordering::SeqCst) {
                                TaskStatus::Cancelled
                            } else {
                                TaskStatus::Failed
                            };
                        }
                        task.speed = 0;
                        task.error = Some(err);
                        finished_ids.push(id);
                    }
                }
            }
        }
        for id in finished_ids {
            workers.remove(&id);
        }

        // 3. Start queued downloads up to max_concurrent_files
        let max_files = settings.max_concurrent_files.clamp(1, 4);
        while workers.len() < max_files {
            let next_idx = tasks.iter().position(|t| t.status == TaskStatus::Queued);
            let Some(idx) = next_idx else {
                break;
            };
            tasks[idx].status = TaskStatus::Downloading;
            tasks[idx].error = None;
            let task = tasks[idx].clone();

            let stop = Arc::new(AtomicBool::new(false));
            let stop_clone = stop.clone();
            let (tx, rx) = channel();
            let threads = settings.download_threads.clamp(1, 8);
            std::thread::spawn(move || {
                net::start_download(
                    &task.url,
                    Path::new(&task.target_path),
                    task.fallback_bytes,
                    threads,
                    tx,
                    stop_clone,
                );
            });
            workers.insert(task.id, ActiveWorker { stop, rx });
            idle_ticks = 0;
        }

        // 4. Manage wake-hold: keep device awake while any task is Queued or Downloading
        let has_pending = tasks
            .iter()
            .any(|t| matches!(t.status, TaskStatus::Queued | TaskStatus::Downloading));

        if has_pending {
            wake_hold.acquire();
            idle_ticks = 0;
        } else {
            wake_hold.release();
            idle_ticks += 1;
        }

        save_snapshot(&tasks, wake_hold.active);

        // Exit cleanly after 2 seconds idle with no pending downloads so device sleeps normally
        if !has_pending && idle_ticks >= 8 {
            break;
        }

        std::thread::sleep(Duration::from_millis(250));
    }

    wake_hold.release();
    save_snapshot(&tasks, false);
    let _ = std::fs::remove_file(PID_FILE);
}

fn apply_cmd(
    cmd: DaemonCmd,
    tasks: &mut Vec<DownloadTask>,
    workers: &mut HashMap<u64, ActiveWorker>,
    settings: &mut StoreSettings,
) {
    match cmd {
        DaemonCmd::Enqueue {
            id,
            title,
            file_name,
            url,
            target_path,
            fallback_bytes,
        } => {
            let already_active = tasks.iter().any(|t| {
                t.file_name == file_name
                    && matches!(t.status, TaskStatus::Queued | TaskStatus::Downloading)
            });
            if !already_active {
                tasks.insert(
                    0,
                    DownloadTask {
                        id,
                        title,
                        file_name,
                        url,
                        target_path,
                        fallback_bytes,
                        downloaded: 0,
                        total: fallback_bytes,
                        speed: 0,
                        percent: 0.0,
                        status: TaskStatus::Queued,
                        error: None,
                    },
                );
            }
        }
        DaemonCmd::Cancel { id } => {
            if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                if matches!(t.status, TaskStatus::Queued | TaskStatus::Downloading) {
                    t.status = TaskStatus::Cancelled;
                    t.speed = 0;
                    if let Some(w) = workers.get(&id) {
                        w.stop.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
        DaemonCmd::Retry { id } => {
            if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                if matches!(t.status, TaskStatus::Failed | TaskStatus::Cancelled) {
                    t.status = TaskStatus::Queued;
                    t.error = None;
                    t.speed = 0;
                }
            }
        }
        DaemonCmd::Remove { id } => {
            if let Some(w) = workers.get(&id) {
                w.stop.store(true, Ordering::SeqCst);
            }
            tasks.retain(|t| t.id != id);
        }
        DaemonCmd::ClearFinished => {
            tasks.retain(|t| matches!(t.status, TaskStatus::Queued | TaskStatus::Downloading));
        }
        DaemonCmd::ReloadSettings => {
            *settings = load_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wake_hold_preserves_preexisting_dirs() {
        let base = PathBuf::from("/tmp/apkstore-test-wake");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::create_dir_all(&base);
        let awake = base.join("stay_awake");
        let alive = base.join("stay_alive");

        // Simulate RemoteDebug already owning stay_awake
        std::fs::create_dir(&awake).unwrap();

        let mut wh = WakeHold::new_with_paths(awake.clone(), alive.clone());
        wh.acquire();
        assert!(wh.active);
        assert!(!wh.owned_stay_awake, "Must not claim ownership of preexisting stay_awake");
        assert!(wh.owned_stay_alive, "Must own newly created stay_alive");
        assert!(awake.exists());
        assert!(alive.exists());

        wh.release();
        assert!(awake.exists(), "Must NOT remove RemoteDebug's preexisting stay_awake");
        assert!(!alive.exists(), "Must remove our own stay_alive on release");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_apply_cmd_queue_lifecycle() {
        let mut tasks = Vec::new();
        let mut workers = HashMap::new();
        let mut settings = StoreSettings::default();

        apply_cmd(
            DaemonCmd::Enqueue {
                id: 1,
                title: "Test Game".into(),
                file_name: "test.apk".into(),
                url: "https://example.com/test.apk".into(),
                target_path: "/tmp/test.apk".into(),
                fallback_bytes: 1000,
            },
            &mut tasks,
            &mut workers,
            &mut settings,
        );
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].status, TaskStatus::Queued);

        apply_cmd(DaemonCmd::Cancel { id: 1 }, &mut tasks, &mut workers, &mut settings);
        assert_eq!(tasks[0].status, TaskStatus::Cancelled);

        apply_cmd(DaemonCmd::Retry { id: 1 }, &mut tasks, &mut workers, &mut settings);
        assert_eq!(tasks[0].status, TaskStatus::Queued);

        apply_cmd(DaemonCmd::Cancel { id: 1 }, &mut tasks, &mut workers, &mut settings);
        apply_cmd(DaemonCmd::ClearFinished, &mut tasks, &mut workers, &mut settings);
        assert!(tasks.is_empty());
    }
}
