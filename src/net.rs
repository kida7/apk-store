//! Network helper for TrimUI: executes curl with cacert.pem, User-Agent,
//! streaming downloads with real-time progress and speed measurement,
//! and image fetching/decoding (PNG, JPEG, WebP).
#![allow(dead_code, unused_imports, unused_variables)]

use crate::kit::png::Image;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// Find CA bundle path shipped with the app or system
pub fn ca_args() -> Vec<String> {
    let candidate = std::env::var("TP_CACERT")
        .ok()
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("cacert.pem"))))
        .or_else(|| std::env::current_dir().ok().map(|d| d.join("cacert.pem")))
        .or_else(|| std::env::current_dir().ok().map(|d| d.join("trimui/cacert.pem")));

    if let Some(p) = candidate {
        if p.exists() {
            return vec!["--cacert".into(), p.to_string_lossy().into_owned()];
        }
    }
    for sys in &["/etc/ssl/certs/ca-certificates.crt", "/etc/pki/tls/certs/ca-bundle.crt"] {
        if Path::new(sys).exists() {
            return vec!["--cacert".into(), (*sys).into()];
        }
    }
    Vec::new()
}

/// Fetch HTML from URL with curl
pub fn fetch_html(url: &str) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "-m", "20", "--connect-timeout", "10", "-L"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT]);
    cmd.arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());

    let output = cmd.output().map_err(|e| format!("curl execute error: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() { format!("curl failed with code {}", output.status) } else { err });
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Fetch URL with custom HTTP headers
pub fn fetch_with_headers(url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "-m", "20", "--connect-timeout", "10", "-L"]);
    cmd.args(ca_args());
    for (k, v) in headers {
        cmd.args(["-H", &format!("{}: {}", k, v)]);
    }
    cmd.arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());

    let output = cmd.output().map_err(|e| format!("curl execute error: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() { format!("curl failed with code {}", output.status) } else { err });
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Send HTTP POST JSON request with headers
pub fn post_json(url: &str, body: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "-m", "20", "--connect-timeout", "10", "-L", "-X", "POST"]);
    cmd.args(ca_args());
    for (k, v) in headers {
        cmd.args(["-H", &format!("{}: {}", k, v)]);
    }
    cmd.args(["--data-raw", body]);
    cmd.arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());

    let output = cmd.output().map_err(|e| format!("curl execute error: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() { format!("curl failed with code {}", output.status) } else { err });
    }

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Decode raw image bytes (PNG, JPEG, WebP) into an RGBA Image
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Image {
        w: w as usize,
        h: h as usize,
        rgba: rgba.into_raw(),
    })
}

/// Fetch an image from URL and decode into RGBA Image
pub fn fetch_image(url: &str) -> Option<Image> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "-m", "10", "--connect-timeout", "5", "-L"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT]);
    cmd.arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());

    let output = cmd.output().ok()?;
    if !output.status.success() { return None; }
    decode_image(&output.stdout)
}

fn referer_for(url: &str) -> &'static str {
    if url.contains("winudf.com") || url.contains("apkpure") {
        "Referer: https://apkpure.com/"
    } else if url.contains("apkaward") {
        "Referer: https://apkaward.com/"
    } else {
        "Referer: https://apkvision.org/"
    }
}

/// Query Content-Length and Accept-Ranges via HTTP HEAD request
pub fn query_file_head(url: &str) -> (Option<u64>, bool) {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-I", "-m", "10", "--connect-timeout", "6", "-L"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT, "-H", referer_for(url)]);
    cmd.arg(url);

    let output = match cmd.output() {
        Ok(o) if o.status.success() => o,
        _ => return (None, false),
    };
    let head = String::from_utf8_lossy(&output.stdout);
    let mut last_len = None;
    let mut accept_ranges = false;
    for line in head.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("content-length:") {
            if let Some(val) = line.split(':').nth(1) {
                if let Ok(num) = val.trim().parse::<u64>() {
                    if num > 0 { last_len = Some(num); }
                }
            }
        } else if lower.starts_with("accept-ranges:") {
            if lower.contains("bytes") {
                accept_ranges = true;
            }
        }
    }
    (last_len, accept_ranges)
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub file_name: String,
    pub downloaded: u64,
    pub total: u64,
    pub speed: u64, // bytes / second
    pub percent: f32,
    pub done: bool,
    pub error: Option<String>,
}

/// Downloads a file in background to `target_path` with `threads` parallel connections
/// (when server supports HTTP Range) and sends live progress updates over `tx`.
pub fn start_download(
    url: &str,
    target_path: &Path,
    fallback_bytes: u64,
    threads: usize,
    tx: Sender<DownloadProgress>,
    stop: Arc<AtomicBool>,
) {
    if let Some(parent) = target_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let file_name = target_path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file.apk".to_string());

    let part_path = PathBuf::from(format!("{}.part", target_path.display()));

    // Query total file size and Range support
    let (queried, supports_ranges) = query_file_head(url);
    let total_size = queried.unwrap_or(fallback_bytes);
    let threads = threads.clamp(1, 8);

    // Use multi-connection Range download if supported and file >= 2 MB
    if threads > 1 && supports_ranges && total_size >= 2 * 1024 * 1024 {
        if try_parallel_download(url, target_path, &part_path, &file_name, total_size, threads, &tx, &stop) {
            return;
        }
        // If user cancelled, don't fall back to single-stream
        if stop.load(Ordering::SeqCst) {
            return;
        }
    }

    let mut cmd = Command::new("curl");
    cmd.args(["-fL", "-sS", "--retry", "3", "-C", "-", "-m", "7200", "--connect-timeout", "15"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT, "-H", referer_for(url)]);
    cmd.arg("-o").arg(&part_path).arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(DownloadProgress {
                file_name,
                downloaded: 0,
                total: total_size,
                speed: 0,
                percent: 0.0,
                done: false,
                error: Some(format!("Failed to start curl: {}", e)),
            });
            return;
        }
    };

    let mut last_bytes: u64 = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
    let mut last_time = Instant::now();

    loop {
        std::thread::sleep(Duration::from_millis(250));

        if stop.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(DownloadProgress {
                file_name,
                downloaded: last_bytes,
                total: total_size,
                speed: 0,
                percent: 0.0,
                done: false,
                error: Some("Đã hủy tải về theo yêu cầu".to_string()),
            });
            return;
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    let final_bytes = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(last_bytes);
                    if let Err(e) = std::fs::rename(&part_path, target_path) {
                        let _ = tx.send(DownloadProgress {
                            file_name,
                            downloaded: final_bytes,
                            total: if total_size == 0 { final_bytes } else { total_size },
                            speed: 0,
                            percent: 0.0,
                            done: false,
                            error: Some(format!("Không thể lưu file: {}", e)),
                        });
                    } else {
                        let _ = tx.send(DownloadProgress {
                            file_name,
                            downloaded: final_bytes,
                            total: if total_size == 0 { final_bytes } else { total_size },
                            speed: 0,
                            percent: 1.0,
                            done: true,
                            error: None,
                        });
                    }
                } else {
                    let mut stderr_msg = String::new();
                    if let Some(mut err_pipe) = child.stderr.take() {
                        use std::io::Read;
                        let _ = err_pipe.read_to_string(&mut stderr_msg);
                    }
                    let _ = tx.send(DownloadProgress {
                        file_name,
                        downloaded: last_bytes,
                        total: total_size,
                        speed: 0,
                        percent: 0.0,
                        done: false,
                        error: Some(if stderr_msg.is_empty() {
                            format!("curl exited with code {}", status)
                        } else {
                            stderr_msg.trim().to_string()
                        }),
                    });
                }
                break;
            }
            Ok(None) => {
                let current_bytes = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(last_bytes);
                let now = Instant::now();
                let dt = now.duration_since(last_time).as_secs_f64();
                let speed = if dt > 0.0 && current_bytes >= last_bytes {
                    ((current_bytes - last_bytes) as f64 / dt) as u64
                } else {
                    0
                };

                let percent = if total_size > 0 {
                    (current_bytes as f32 / total_size as f32).min(0.99)
                } else {
                    0.0
                };

                last_bytes = current_bytes;
                last_time = now;

                let _ = tx.send(DownloadProgress {
                    file_name: file_name.clone(),
                    downloaded: current_bytes,
                    total: total_size,
                    speed,
                    percent,
                    done: false,
                    error: None,
                });
            }
            Err(e) => {
                let _ = tx.send(DownloadProgress {
                    file_name,
                    downloaded: last_bytes,
                    total: total_size,
                    speed: 0,
                    percent: 0.0,
                    done: false,
                    error: Some(format!("Error monitoring download: {}", e)),
                });
                break;
            }
        }
    }
}

fn try_parallel_download(
    url: &str,
    target_path: &Path,
    part_path: &Path,
    file_name: &str,
    total_size: u64,
    threads: usize,
    tx: &Sender<DownloadProgress>,
    stop: &Arc<AtomicBool>,
) -> bool {
    let chunk_size = total_size / threads as u64;
    let mut chunk_paths = Vec::with_capacity(threads);
    let mut children = Vec::with_capacity(threads);

    let cleanup = |paths: &[PathBuf]| {
        for p in paths {
            let _ = std::fs::remove_file(p);
        }
    };

    for i in 0..threads {
        let start = i as u64 * chunk_size;
        let end = if i + 1 == threads {
            total_size - 1
        } else {
            (i as u64 + 1) * chunk_size - 1
        };
        let cp = PathBuf::from(format!("{}.c{}", part_path.display(), i));
        let _ = std::fs::remove_file(&cp);

        let mut cmd = Command::new("curl");
        cmd.args(["-fL", "-sS", "--retry", "3", "-m", "7200", "--connect-timeout", "15"]);
        cmd.args(ca_args());
        cmd.args(["-A", USER_AGENT, "-H", referer_for(url)]);
        cmd.args(["-r", &format!("{}-{}", start, end)]);
        cmd.arg("-o").arg(&cp).arg(url);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

        match cmd.spawn() {
            Ok(child) => {
                chunk_paths.push(cp);
                children.push(Some(child));
            }
            Err(_) => {
                for mut ch in children.into_iter().flatten() {
                    let _ = ch.kill();
                    let _ = ch.wait();
                }
                cleanup(&chunk_paths);
                return false;
            }
        }
    }

    let mut last_bytes: u64 = 0;
    let mut last_time = Instant::now();

    loop {
        std::thread::sleep(Duration::from_millis(250));

        if stop.load(Ordering::SeqCst) {
            for mut ch in children.into_iter().flatten() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            cleanup(&chunk_paths);
            let _ = tx.send(DownloadProgress {
                file_name: file_name.to_string(),
                downloaded: last_bytes,
                total: total_size,
                speed: 0,
                percent: 0.0,
                done: false,
                error: Some("Đã hủy tải về theo yêu cầu".to_string()),
            });
            return true;
        }

        let mut all_done = true;
        let mut any_failed = false;

        for slot in &mut children {
            if let Some(ch) = slot {
                match ch.try_wait() {
                    Ok(Some(st)) => {
                        if !st.success() {
                            any_failed = true;
                        }
                        *slot = None;
                    }
                    Ok(None) => {
                        all_done = false;
                    }
                    Err(_) => {
                        any_failed = true;
                        *slot = None;
                    }
                }
            }
        }

        let current_bytes: u64 = chunk_paths
            .iter()
            .map(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .sum();

        let now = Instant::now();
        let dt = now.duration_since(last_time).as_secs_f64();
        let speed = if dt > 0.0 && current_bytes >= last_bytes {
            ((current_bytes - last_bytes) as f64 / dt) as u64
        } else {
            0
        };
        let percent = (current_bytes as f32 / total_size as f32).min(0.99);
        last_bytes = current_bytes;
        last_time = now;

        if any_failed {
            for mut ch in children.into_iter().flatten() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            cleanup(&chunk_paths);
            return false;
        }

        if all_done {
            // Merge chunks into part_path then rename to target_path
            use std::io::{Read, Write};
            let merge_ok = (|| -> std::io::Result<u64> {
                let mut out = std::fs::File::create(part_path)?;
                let mut buf = vec![0u8; 256 * 1024];
                let mut written = 0u64;
                for cp in &chunk_paths {
                    let mut f = std::fs::File::open(cp)?;
                    loop {
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        out.write_all(&buf[..n])?;
                        written += n as u64;
                    }
                }
                out.flush()?;
                Ok(written)
            })();

            cleanup(&chunk_paths);

            match merge_ok {
                Ok(written) if written == total_size => {
                    if let Err(e) = std::fs::rename(part_path, target_path) {
                        let _ = tx.send(DownloadProgress {
                            file_name: file_name.to_string(),
                            downloaded: written,
                            total: total_size,
                            speed: 0,
                            percent: 0.0,
                            done: false,
                            error: Some(format!("Không thể lưu file: {}", e)),
                        });
                    } else {
                        let _ = tx.send(DownloadProgress {
                            file_name: file_name.to_string(),
                            downloaded: written,
                            total: total_size,
                            speed: 0,
                            percent: 1.0,
                            done: true,
                            error: None,
                        });
                    }
                    return true;
                }
                _ => {
                    let _ = std::fs::remove_file(part_path);
                    return false;
                }
            }
        }

        let _ = tx.send(DownloadProgress {
            file_name: file_name.to_string(),
            downloaded: current_bytes,
            total: total_size,
            speed,
            percent,
            done: false,
            error: None,
        });
    }
}
