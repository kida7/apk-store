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

/// Query Content-Length via HTTP HEAD request
pub fn query_file_size(url: &str) -> Option<u64> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-I", "-m", "10", "--connect-timeout", "6", "-L"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT]);
    let referer = if url.contains("winudf.com") || url.contains("apkpure") {
        "Referer: https://apkpure.com/"
    } else if url.contains("apkaward") {
        "Referer: https://apkaward.com/"
    } else {
        "Referer: https://apkvision.org/"
    };
    cmd.args(["-H", referer]);
    cmd.arg(url);

    let output = cmd.output().ok()?;
    if !output.status.success() { return None; }
    let head = String::from_utf8_lossy(&output.stdout);
    let mut last_len = None;
    for line in head.lines() {
        if line.to_ascii_lowercase().starts_with("content-length:") {
            if let Some(val) = line.split(':').nth(1) {
                if let Ok(num) = val.trim().parse::<u64>() {
                    if num > 0 { last_len = Some(num); }
                }
            }
        }
    }
    last_len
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

/// Downloads a file in background to `target_path` with live progress updates sent over `tx`.
pub fn start_download(
    url: &str,
    target_path: &Path,
    fallback_bytes: u64,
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

    // Attempt to get total file size, with fallback
    let queried = query_file_size(url).unwrap_or(0);
    let total_size = if queried > 0 { queried } else { fallback_bytes };

    let mut cmd = Command::new("curl");
    cmd.args(["-fL", "-sS", "--retry", "3", "-C", "-", "-m", "7200", "--connect-timeout", "15"]);
    cmd.args(ca_args());
    cmd.args(["-A", USER_AGENT]);
    let referer = if url.contains("winudf.com") || url.contains("apkpure") {
        "Referer: https://apkpure.com/"
    } else if url.contains("apkaward") {
        "Referer: https://apkaward.com/"
    } else {
        "Referer: https://apkvision.org/"
    };
    cmd.args(["-H", referer]);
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
