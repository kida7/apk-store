//! apkvision-store: TrimUI native client for browsing, searching,
//! and downloading APKs from APKVision directly into /mnt/SDCARD/Data/apk.
//! Compatible with both TrimUI Smart Pro (1280x720) and TrimUI Brick (1024x768).
#![allow(dead_code, unused_imports, unused_variables)]

mod apkaward;
mod apkpure;
mod crawler;
mod dl_manager;
mod kb;
mod kit;
mod look;
mod net;

use crawler::{format_bytes, parse_size_to_bytes, AppDetail, AppItem, DownloadOption};
use kb::VirtualKeyboard;
use kit::input::{Key, Pads, BTN_A, BTN_B, BTN_MENU, BTN_X, BTN_Y, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP};
use kit::png::Image;
use kit::screen::Screen;
use kit::ui::{Rgb, Ui};
use net::DownloadProgress;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BTN_L1: u16 = 310;
const BTN_R1: u16 = 311;
const BTN_L2: u16 = 312;
const BTN_R2: u16 = 313;
const BTN_SELECT: u16 = 314;
const BTN_START: u16 = 315;
const BTN_L3: u16 = 317;
const BTN_R3: u16 = 318;

const COLOR_SURFACE: Rgb = (26, 28, 35);
const COLOR_RAISED: Rgb = (36, 39, 49);
const COLOR_ACCENT: Rgb = (92, 150, 255);
const COLOR_GREEN: Rgb = (61, 220, 151);
const COLOR_YELLOW: Rgb = (245, 196, 82);
const COLOR_RED: Rgb = (240, 88, 88);
const COLOR_TEXT: Rgb = (238, 240, 244);
const COLOR_DIM: Rgb = (148, 154, 168);
const COLOR_INK: Rgb = (12, 16, 20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreSource {
    ApkVision,
    ApkPure,
    ApkAward,
}

impl StoreSource {
    pub fn name(&self) -> &'static str {
        match self {
            StoreSource::ApkVision => "APKVision",
            StoreSource::ApkPure => "APKPure",
            StoreSource::ApkAward => "APKAward",
        }
    }

    pub fn next(&self) -> StoreSource {
        match self {
            StoreSource::ApkVision => StoreSource::ApkPure,
            StoreSource::ApkPure => StoreSource::ApkAward,
            StoreSource::ApkAward => StoreSource::ApkVision,
        }
    }

    pub fn color(&self) -> Rgb {
        match self {
            StoreSource::ApkVision => COLOR_ACCENT,
            StoreSource::ApkPure => COLOR_GREEN,
            StoreSource::ApkAward => COLOR_YELLOW,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CategoryTab {
    Games,
    Ports,
    Apps,
    Top100,
    Search,
    Downloads,
    Downloaded,
}

impl CategoryTab {
    fn label(&self) -> &'static str {
        self.label_for(StoreSource::ApkVision)
    }

    fn label_for(&self, source: StoreSource) -> &'static str {
        match (source, self) {
            (_, CategoryTab::Search) => "Tìm kiếm",
            (_, CategoryTab::Downloads) => "Đang tải",
            (_, CategoryTab::Downloaded) => "Đã tải",
            (StoreSource::ApkVision, CategoryTab::Games) => "Trò chơi",
            (StoreSource::ApkVision, CategoryTab::Ports) => "Bản Port",
            (StoreSource::ApkVision, CategoryTab::Apps) => "Ứng dụng",
            (StoreSource::ApkVision, CategoryTab::Top100) => "Top 100",
            (StoreSource::ApkPure, CategoryTab::Games) => "Trò chơi",
            (StoreSource::ApkPure, CategoryTab::Ports) => "Giả lập",
            (StoreSource::ApkPure, CategoryTab::Apps) => "Công cụ",
            (StoreSource::ApkPure, CategoryTab::Top100) => "Phổ biến",
            (StoreSource::ApkAward, CategoryTab::Games) => "Mod Games",
            (StoreSource::ApkAward, CategoryTab::Ports) => "Game PSP",
            (StoreSource::ApkAward, CategoryTab::Apps) => "Ứng dụng",
            (StoreSource::ApkAward, CategoryTab::Top100) => "Phổ biến",
        }
    }

    fn url(&self, page: usize) -> Option<String> {
        match self {
            CategoryTab::Games => {
                if page <= 1 { Some("https://apkvision.org/games/".into()) }
                else { Some(format!("https://apkvision.org/games/page/{}/", page)) }
            }
            CategoryTab::Ports => {
                if page <= 1 { Some("https://apkvision.org/ports/".into()) }
                else { Some(format!("https://apkvision.org/ports/page/{}/", page)) }
            }
            CategoryTab::Apps => {
                if page <= 1 { Some("https://apkvision.org/app/".into()) }
                else { Some(format!("https://apkvision.org/app/page/{}/", page)) }
            }
            CategoryTab::Top100 => {
                if page <= 1 { Some("https://apkvision.org/top-100-games/".into()) }
                else { Some(format!("https://apkvision.org/top-100-games/page/{}/", page)) }
            }
            CategoryTab::Search | CategoryTab::Downloads | CategoryTab::Downloaded => None,
        }
    }
}

const TABS: &[CategoryTab] = &[
    CategoryTab::Games,
    CategoryTab::Ports,
    CategoryTab::Apps,
    CategoryTab::Top100,
    CategoryTab::Search,
    CategoryTab::Downloads,
    CategoryTab::Downloaded,
];

#[derive(Clone)]
struct DownloadedFile {
    name: String,
    path: PathBuf,
    bytes: u64,
}

#[derive(Clone)]
enum ScreenMode {
    Catalog,
    Detail {
        item: AppItem,
        detail: Option<AppDetail>,
        sel_option: usize,
        sel_screenshot: usize,
        focus_shots: bool,
        fullscreen_shot: bool,
        show_desc_modal: bool,
        desc_scroll: usize,
        loading: bool,
    },
    ConfirmDownload {
        item_title: String,
        option_title: String,
        direct_url: String,
        file_name: String,
        size_str: String,
        size_bytes: u64,
    },
    Downloading {
        item_title: String,
        file_name: String,
        progress: DownloadProgress,
        stop_signal: Arc<AtomicBool>,
    },
    Keyboard,
    Settings {
        sel_row: usize,
    },
    Message {
        title: String,
        message: String,
        is_error: bool,
    },
}

enum WorkerMsg {
    CatalogLoaded(u64, Result<Vec<AppItem>, String>),
    MoreLoaded(u64, Result<Vec<AppItem>, String>, usize),
    DetailLoaded(u64, Result<AppDetail, String>),
    DirectResolved(Result<(String, String, Option<String>), String>),
    DownloadTick(DownloadProgress),
    ImageLoaded(String, Image),
    ImageFailed(String),
}

struct App {
    inbox: PathBuf,
    source: StoreSource,
    tab: CategoryTab,
    page: usize,
    catalog_req_id: u64,
    detail_req_id: u64,
    items: Vec<AppItem>,
    sel_idx: usize,
    scroll_offset: usize,
    loading: bool,
    loading_more: bool,
    has_more: bool,
    search_query: String,
    kb: VirtualKeyboard,
    downloaded_files: Vec<DownloadedFile>,
    sel_download_idx: usize,
    download_scroll_offset: usize,
    mode: ScreenMode,
    return_mode: Option<Box<ScreenMode>>,
    rx: Option<Receiver<WorkerMsg>>,
    tx: std::sync::mpsc::Sender<WorkerMsg>,
    images: HashMap<String, Image>,
    pending_images: HashSet<String>,
    failed_images: HashSet<String>,
    detail_screenshots: Vec<Image>,
    status_toast: Option<(String, Instant)>,
    view_zoom: f32,
    view_pan_x: f32,
    view_pan_y: f32,
    settings: dl_manager::StoreSettings,
    dl_snapshot: dl_manager::DaemonSnapshot,
    sel_dl_idx: usize,
    dl_scroll_offset: usize,
    last_dl_poll: Instant,
    t0: Instant,
}

impl App {
    fn new(inbox: PathBuf, tx: std::sync::mpsc::Sender<WorkerMsg>, rx: Receiver<WorkerMsg>) -> Self {
        let _ = std::fs::create_dir_all(&inbox);
        let dl_snapshot = dl_manager::read_snapshot();
        Self {
            inbox,
            source: StoreSource::ApkVision,
            tab: CategoryTab::Games,
            page: 1,
            catalog_req_id: 0,
            detail_req_id: 0,
            items: Vec::new(),
            sel_idx: 0,
            scroll_offset: 0,
            loading: false,
            loading_more: false,
            has_more: true,
            search_query: String::new(),
            kb: VirtualKeyboard::new(),
            downloaded_files: Vec::new(),
            sel_download_idx: 0,
            download_scroll_offset: 0,
            mode: ScreenMode::Catalog,
            return_mode: None,
            rx: Some(rx),
            tx,
            images: HashMap::new(),
            pending_images: HashSet::new(),
            failed_images: HashSet::new(),
            detail_screenshots: Vec::new(),
            status_toast: None,
            view_zoom: 1.0,
            view_pan_x: 0.0,
            view_pan_y: 0.0,
            settings: dl_manager::load_settings(),
            dl_snapshot,
            sel_dl_idx: 0,
            dl_scroll_offset: 0,
            last_dl_poll: Instant::now(),
            t0: Instant::now(),
        }
    }

    fn catalog_visible_rows(&self, cols: usize) -> usize {
        if cols == 1 { 4 } else { 5 }
    }

    fn downloaded_visible_rows(&self, cols: usize) -> usize {
        if cols == 1 { 9 } else { 10 }
    }

    fn toast(&mut self, text: &str) {
        self.status_toast = Some((text.to_string(), Instant::now()));
    }

    fn toggle_source(&mut self) {
        if matches!(self.tab, CategoryTab::Downloaded | CategoryTab::Downloads) {
            self.toast("Chuyển sang tab danh mục để đổi nguồn.");
            return;
        }
        self.source = self.source.next();
        if self.source == StoreSource::ApkAward {
            std::thread::spawn(|| {
                apkaward::warm_cache();
            });
        }
        let toast_msg = format!("Đã chuyển sang nguồn: {}", self.source.name());
        self.toast(&toast_msg);
        self.load_catalog();
    }

    fn refresh_downloaded(&mut self) {
        let mut list = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.inbox) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                    if matches!(ext.as_str(), "apk" | "xapk" | "rar" | "zip" | "obb") {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        let bytes = path.metadata().map(|m| m.len()).unwrap_or(0);
                        list.push(DownloadedFile { name, path, bytes });
                    }
                }
            }
        }
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.downloaded_files = list;
        if self.sel_download_idx >= self.downloaded_files.len() {
            self.sel_download_idx = self.downloaded_files.len().saturating_sub(1);
        }
        if self.download_scroll_offset >= self.downloaded_files.len() {
            self.download_scroll_offset = self.downloaded_files.len().saturating_sub(1);
        }
    }

    fn load_catalog(&mut self) {
        if self.tab == CategoryTab::Downloaded {
            self.refresh_downloaded();
            return;
        }
        if self.tab == CategoryTab::Downloads {
            self.dl_snapshot = dl_manager::read_snapshot();
            self.loading = false;
            return;
        }
        if self.tab == CategoryTab::Search && self.search_query.trim().is_empty() {
            self.loading = false;
            self.loading_more = false;
            self.has_more = false;
            self.items.clear();
            return;
        }

        self.page = 1;
        self.has_more = true;
        self.loading_more = false;
        self.pending_images.clear();
        self.failed_images.clear();
        self.catalog_req_id = self.catalog_req_id.wrapping_add(1);
        let req_id = self.catalog_req_id;

        let source = self.source;
        let tab = self.tab;
        let query = self.search_query.clone();

        self.loading = true;
        let tx = self.tx.clone();

        std::thread::spawn(move || {
            let res = match source {
                StoreSource::ApkVision => {
                    let url = if tab == CategoryTab::Search {
                        if query.is_empty() {
                            return;
                        }
                        format!("https://apkvision.org/?s={}", url_encode(&query))
                    } else {
                        match tab.url(1) {
                            Some(u) => u,
                            None => return,
                        }
                    };
                    net::fetch_html(&url).map(|html| crawler::parse_catalog(&html))
                }
                StoreSource::ApkPure => {
                    if tab == CategoryTab::Search {
                        if query.is_empty() {
                            return;
                        }
                        apkpure::search_apps(&query, 1)
                    } else {
                        let cat_key = match tab {
                            CategoryTab::Games => "games",
                            CategoryTab::Ports => "ports",
                            CategoryTab::Apps => "apps",
                            CategoryTab::Top100 => "top",
                            _ => "games",
                        };
                        apkpure::fetch_catalog(cat_key, 1)
                    }
                }
                StoreSource::ApkAward => {
                    if tab == CategoryTab::Search {
                        if query.is_empty() {
                            return;
                        }
                        apkaward::search_apps(&query, 1)
                    } else {
                        let cat_key = match tab {
                            CategoryTab::Games => "games",
                            CategoryTab::Ports => "ports",
                            CategoryTab::Apps => "apps",
                            CategoryTab::Top100 => "top",
                            _ => "games",
                        };
                        apkaward::fetch_catalog(cat_key, 1)
                    }
                }
            };
            let _ = tx.send(WorkerMsg::CatalogLoaded(req_id, res));
        });
    }

    fn maybe_load_more(&mut self) {
        if self.loading || self.loading_more || !self.has_more {
            return;
        }
        if matches!(self.tab, CategoryTab::Downloaded | CategoryTab::Downloads) {
            return;
        }

        let next_page = self.page + 1;
        let req_id = self.catalog_req_id;
        let source = self.source;
        let tab = self.tab;
        let query = self.search_query.clone();

        self.loading_more = true;
        let tx = self.tx.clone();

        std::thread::spawn(move || {
            let res = match source {
                StoreSource::ApkVision => {
                    let url = if tab == CategoryTab::Search {
                        if query.is_empty() { return; }
                        format!("https://apkvision.org/page/{}/?s={}", next_page, url_encode(&query))
                    } else {
                        match tab.url(next_page) {
                            Some(u) => u,
                            None => return,
                        }
                    };
                    net::fetch_html(&url).map(|html| crawler::parse_catalog(&html))
                }
                StoreSource::ApkPure => {
                    if tab == CategoryTab::Search {
                        if query.is_empty() { return; }
                        apkpure::search_apps(&query, next_page)
                    } else {
                        let cat_key = match tab {
                            CategoryTab::Games => "games",
                            CategoryTab::Ports => "ports",
                            CategoryTab::Apps => "apps",
                            CategoryTab::Top100 => "top",
                            _ => "games",
                        };
                        apkpure::fetch_catalog(cat_key, next_page)
                    }
                }
                StoreSource::ApkAward => {
                    if tab == CategoryTab::Search {
                        if query.is_empty() { return; }
                        apkaward::search_apps(&query, next_page)
                    } else {
                        let cat_key = match tab {
                            CategoryTab::Games => "games",
                            CategoryTab::Ports => "ports",
                            CategoryTab::Apps => "apps",
                            CategoryTab::Top100 => "top",
                            _ => "games",
                        };
                        apkaward::fetch_catalog(cat_key, next_page)
                    }
                }
            };
            let _ = tx.send(WorkerMsg::MoreLoaded(req_id, res, next_page));
        });
    }

    fn load_detail(&mut self, item: AppItem) {
        let url = item.url.clone();
        let tx = self.tx.clone();
        if let Some(ref iu) = item.icon_url {
            if !self.images.contains_key(iu) && !self.pending_images.contains(iu) {
                self.pending_images.insert(iu.clone());
                let iu_clone = iu.clone();
                let tx_icon = self.tx.clone();
                std::thread::spawn(move || {
                    if let Some(img) = net::fetch_image(&iu_clone) {
                        let resized = img.resized(72, 72);
                        let _ = tx_icon.send(WorkerMsg::ImageLoaded(iu_clone, resized));
                    } else {
                        let _ = tx_icon.send(WorkerMsg::ImageFailed(iu_clone));
                    }
                });
            }
        }
        self.detail_screenshots.clear();
        self.return_mode = None;
        self.mode = ScreenMode::Detail {
            item,
            detail: None,
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: false,
            fullscreen_shot: false,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: true,
        };

        self.detail_req_id = self.detail_req_id.wrapping_add(1);
        let req_id = self.detail_req_id;

        std::thread::spawn(move || {
            let res = if url.starts_with("apkpure://") {
                apkpure::fetch_detail(&url)
            } else if url.contains("apkaward.com") {
                apkaward::fetch_detail(&url)
            } else {
                net::fetch_html(&url).map(|html| crawler::parse_detail(&html, &url))
            };
            let _ = tx.send(WorkerMsg::DetailLoaded(req_id, res));
        });
    }

    fn resolve_and_confirm(&mut self, item_title: String, opt: DownloadOption) {
        if let Some(ref direct) = opt.direct_url {
            let file_name = opt.filename.clone().unwrap_or_else(|| {
                let clean = item_title.replace(' ', "-").replace('/', "-");
                format!("{}.{}", clean, opt.kind.to_lowercase())
            });
            if matches!(self.mode, ScreenMode::Detail { .. }) {
                self.return_mode = Some(Box::new(self.mode.clone()));
            }
            self.mode = ScreenMode::ConfirmDownload {
                item_title,
                option_title: opt.title,
                direct_url: direct.clone(),
                file_name,
                size_str: opt.size,
                size_bytes: opt.size_bytes,
            };
            return;
        }

        let page_url = opt.page_url.clone();
        let tx = self.tx.clone();
        self.toast("Đang lấy link tải trực tiếp...");

        std::thread::spawn(move || {
            let res = net::fetch_html(&page_url).and_then(|html| {
                let parsed = if page_url.contains("apkaward.com") {
                    apkaward::parse_direct_download(&html)
                } else {
                    crawler::parse_direct_download(&html)
                };
                parsed.ok_or_else(|| "Không tìm thấy link tải trực tiếp".to_string())
            });
            let _ = tx.send(WorkerMsg::DirectResolved(res));
        });
    }

    fn start_download(&mut self, item_title: String, direct_url: String, file_name: String, fallback_bytes: u64) {
        let target_path = self.inbox.join(&file_name);
        let stop_signal = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_signal.clone();
        let tx = self.tx.clone();

        let initial_progress = DownloadProgress {
            file_name: file_name.clone(),
            downloaded: 0,
            total: fallback_bytes,
            speed: 0,
            percent: 0.0,
            done: false,
            error: None,
        };

        self.mode = ScreenMode::Downloading {
            item_title,
            file_name,
            progress: initial_progress,
            stop_signal,
        };

        let threads = self.settings.download_threads;
        std::thread::spawn(move || {
            let (p_tx, p_rx) = channel();
            let p_tx_worker = p_tx.clone();

            std::thread::spawn(move || {
                net::start_download(&direct_url, &target_path, fallback_bytes, threads, p_tx_worker, stop_clone);
            });

            while let Ok(prog) = p_rx.recv() {
                let is_term = prog.done || prog.error.is_some();
                let _ = tx.send(WorkerMsg::DownloadTick(prog));
                if is_term { break; }
            }
        });
    }

    fn pump(&mut self) {
        if self.last_dl_poll.elapsed() >= Duration::from_millis(250) {
            self.last_dl_poll = Instant::now();
            let prev_done: usize = self
                .dl_snapshot
                .tasks
                .iter()
                .filter(|t| t.status == dl_manager::TaskStatus::Done)
                .count();
            self.dl_snapshot = dl_manager::read_snapshot();
            let cur_done: usize = self
                .dl_snapshot
                .tasks
                .iter()
                .filter(|t| t.status == dl_manager::TaskStatus::Done)
                .count();
            if cur_done > prev_done && self.tab == CategoryTab::Downloaded {
                self.refresh_downloaded();
            }
            if !self.dl_snapshot.tasks.is_empty() && self.sel_dl_idx >= self.dl_snapshot.tasks.len() {
                self.sel_dl_idx = self.dl_snapshot.tasks.len() - 1;
            }
        }

        let mut msgs = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }

        for msg in msgs {
            match msg {
                WorkerMsg::CatalogLoaded(req_id, res) => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.loading = false;
                    match res {
                        Ok(items) => {
                            self.items = items;
                            self.sel_idx = 0;
                            self.scroll_offset = 0;
                            self.pending_images.clear();
                            if self.items.is_empty() {
                                self.toast("Không tìm thấy kết quả nào.");
                            }
                        }
                        Err(e) => {
                            self.toast(&format!("Lỗi kết nối: {}", e));
                        }
                    }
                }
                WorkerMsg::MoreLoaded(req_id, res, next_page) => {
                    if req_id != self.catalog_req_id {
                        continue;
                    }
                    self.loading_more = false;
                    match res {
                        Ok(new_items) => {
                            let mut added = 0usize;
                            for it in new_items {
                                if !self.items.iter().any(|existing| existing.url == it.url) {
                                    self.items.push(it);
                                    added += 1;
                                }
                            }
                            if added == 0 {
                                self.has_more = false;
                            } else {
                                self.page = next_page;
                                self.toast(&format!("Đã tải trang {} ({} mục)", next_page, self.items.len()));
                            }
                        }
                        Err(_) => {
                            self.has_more = false;
                        }
                    }
                }
                WorkerMsg::DetailLoaded(req_id, res) => {
                    if req_id != self.detail_req_id {
                        continue;
                    }
                    if let ScreenMode::Detail { item, detail, loading, .. } = &mut self.mode {
                        *loading = false;
                        match res {
                            Ok(d) => {
                                // Ensure detail icon is fetched if item lacked one
                                if item.icon_url.is_none() {
                                    if let Some(ref diu) = d.icon_url {
                                        item.icon_url = Some(diu.clone());
                                        if !self.images.contains_key(diu) && !self.pending_images.contains(diu) {
                                            self.pending_images.insert(diu.clone());
                                            let iu_clone = diu.clone();
                                            let tx = self.tx.clone();
                                            std::thread::spawn(move || {
                                                if let Some(img) = net::fetch_image(&iu_clone) {
                                                    let resized = img.resized(72, 72);
                                                    let _ = tx.send(WorkerMsg::ImageLoaded(iu_clone, resized));
                                                } else {
                                                    let _ = tx.send(WorkerMsg::ImageFailed(iu_clone));
                                                }
                                            });
                                        }
                                    }
                                }
                                // Load screenshots in background (up to 4), skipping already cached ones
                                for shot_url in d.screenshots.iter().take(4) {
                                    if self.images.contains_key(shot_url) || self.pending_images.contains(shot_url) {
                                        continue;
                                    }
                                    self.pending_images.insert(shot_url.clone());
                                    let su = shot_url.clone();
                                    let tx = self.tx.clone();
                                    std::thread::spawn(move || {
                                        if let Some(img) = net::fetch_image(&su) {
                                            let thumb = img.resized(280, 158);
                                            let _ = tx.send(WorkerMsg::ImageLoaded(format!("{}_thumb", su), thumb));
                                            let _ = tx.send(WorkerMsg::ImageLoaded(su, img));
                                        } else {
                                            let _ = tx.send(WorkerMsg::ImageFailed(su));
                                        }
                                    });
                                }
                                *detail = Some(d);
                            }
                            Err(e) => {
                                self.mode = ScreenMode::Message {
                                    title: "Lỗi tải thông tin".into(),
                                    message: format!("Không thể lấy chi tiết: {}", e),
                                    is_error: true,
                                };
                            }
                        }
                    }
                }
                WorkerMsg::DirectResolved(res) => {
                    match res {
                        Ok((direct_url, file_name, resolved_size_str)) => {
                            if let ScreenMode::Detail { item, detail, sel_option, .. } = &self.mode {
                                let opt = detail.as_ref().and_then(|d| d.options.get(*sel_option));
                                let size_str = resolved_size_str
                                    .or_else(|| opt.map(|o| o.size.clone()))
                                    .unwrap_or_else(|| "N/A".into());
                                let size_bytes = parse_size_to_bytes(&size_str);
                                let opt_title = opt.map(|o| o.title.clone()).unwrap_or_else(|| "APK".into());
                                let item_title = item.title.clone();

                                self.return_mode = Some(Box::new(self.mode.clone()));
                                self.mode = ScreenMode::ConfirmDownload {
                                    item_title,
                                    option_title: opt_title,
                                    direct_url,
                                    file_name,
                                    size_str,
                                    size_bytes,
                                };
                            }
                        }
                        Err(e) => {
                            if matches!(self.mode, ScreenMode::Detail { .. }) {
                                self.return_mode = Some(Box::new(self.mode.clone()));
                            }
                            self.mode = ScreenMode::Message {
                                title: "Không thể lấy link".into(),
                                message: format!("Lỗi: {}", e),
                                is_error: true,
                            };
                        }
                    }
                }
                WorkerMsg::DownloadTick(prog) => {
                    if let ScreenMode::Downloading { progress, file_name, .. } = &mut self.mode {
                        *progress = prog.clone();
                        if prog.done {
                            let fn_saved = file_name.clone();
                            self.mode = ScreenMode::Message {
                                title: "Tải thành công!".into(),
                                message: format!("File đã được lưu vào:\n/mnt/SDCARD/Data/apk/{}\n\nBạn có thể mở ứng dụng 'APK Installer' để cài đặt.", fn_saved),
                                is_error: false,
                            };
                            self.refresh_downloaded();
                        } else if let Some(err) = prog.error {
                            self.mode = ScreenMode::Message {
                                title: "Lỗi tải file".into(),
                                message: format!("Quá trình tải thất bại:\n{}", err),
                                is_error: true,
                            };
                        }
                    }
                }
                WorkerMsg::ImageLoaded(url, img) => {
                    self.pending_images.remove(&url);
                    self.images.insert(url, img);
                }
                WorkerMsg::ImageFailed(url) => {
                    self.pending_images.remove(&url);
                    self.failed_images.insert(url);
                }
            }
        }
    }

    fn update_analog(&mut self, axes: &crate::kit::input::AnalogAxes) {
        if let ScreenMode::Detail { fullscreen_shot: true, .. } = self.mode {
            // Right stick Y: Zoom in/out (deadzone 0.15)
            // Stick up (negative Y) = zoom in, stick down (positive Y) = zoom out
            if axes.right_y.abs() > 0.15 {
                let dz = -axes.right_y * 0.045;
                self.view_zoom = (self.view_zoom + dz).clamp(1.0, 4.0);
                if self.view_zoom <= 1.02 {
                    self.view_zoom = 1.0;
                    self.view_pan_x = 0.0;
                    self.view_pan_y = 0.0;
                }
            }

            // Left stick X & Y: Pan / Move view (deadzone 0.15)
            if self.view_zoom > 1.01 {
                let pan_speed = 16.0 * self.view_zoom;
                if axes.left_x.abs() > 0.15 {
                    self.view_pan_x -= axes.left_x * pan_speed;
                }
                if axes.left_y.abs() > 0.15 {
                    self.view_pan_y -= axes.left_y * pan_speed;
                }
            } else {
                self.view_pan_x = 0.0;
                self.view_pan_y = 0.0;
            }
        }
    }

    fn handle_key(&mut self, key: Key, cols: usize) -> bool {
        if !key.down { return false; }

        match &mut self.mode {
            ScreenMode::Keyboard => {
                match key.code {
                    KEY_UP => self.kb.move_up(),
                    KEY_DOWN => self.kb.move_down(),
                    KEY_LEFT => self.kb.move_left(),
                    KEY_RIGHT => self.kb.move_right(),
                    BTN_A => {
                        if let Some(query) = self.kb.type_selected() {
                            self.search_query = query;
                            self.tab = CategoryTab::Search;
                            self.mode = ScreenMode::Catalog;
                            self.load_catalog();
                        }
                    }
                    BTN_B => self.kb.backspace(),
                    BTN_X => self.kb.space(),
                    BTN_Y => self.kb.toggle_caps(),
                    BTN_L1 | BTN_R1 => self.kb.toggle_page(),
                    BTN_START => {
                        self.search_query = self.kb.text.trim().to_string();
                        self.tab = CategoryTab::Search;
                        self.mode = ScreenMode::Catalog;
                        self.load_catalog();
                    }
                    BTN_MENU | BTN_SELECT => {
                        self.mode = ScreenMode::Catalog;
                    }
                    _ => {}
                }
                return false;
            }

            ScreenMode::Settings { sel_row } => {
                match key.code {
                    KEY_UP | KEY_DOWN => {
                        *sel_row = 1 - *sel_row;
                    }
                    KEY_LEFT => {
                        if *sel_row == 0 {
                            let choices = dl_manager::CONCURRENT_FILE_CHOICES;
                            let idx = choices.iter().position(|&v| v == self.settings.max_concurrent_files).unwrap_or(0);
                            let next = if idx == 0 { choices.len() - 1 } else { idx - 1 };
                            self.settings.max_concurrent_files = choices[next];
                        } else {
                            let choices = dl_manager::THREAD_CHOICES;
                            let idx = choices.iter().position(|&v| v == self.settings.download_threads).unwrap_or(2);
                            let next = if idx == 0 { choices.len() - 1 } else { idx - 1 };
                            self.settings.download_threads = choices[next];
                        }
                        dl_manager::save_settings(self.settings);
                    }
                    KEY_RIGHT | BTN_A => {
                        if *sel_row == 0 {
                            let choices = dl_manager::CONCURRENT_FILE_CHOICES;
                            let idx = choices.iter().position(|&v| v == self.settings.max_concurrent_files).unwrap_or(0);
                            self.settings.max_concurrent_files = choices[(idx + 1) % choices.len()];
                        } else {
                            let choices = dl_manager::THREAD_CHOICES;
                            let idx = choices.iter().position(|&v| v == self.settings.download_threads).unwrap_or(2);
                            self.settings.download_threads = choices[(idx + 1) % choices.len()];
                        }
                        dl_manager::save_settings(self.settings);
                    }
                    BTN_B | BTN_START | BTN_MENU => {
                        dl_manager::save_settings(self.settings);
                        let mode_lbl = if self.settings.max_concurrent_files <= 1 {
                            "Hàng đợi".to_string()
                        } else {
                            format!("{} file song song", self.settings.max_concurrent_files)
                        };
                        self.toast(&format!("Đã lưu: {}, {} luồng/file", mode_lbl, self.settings.download_threads));
                        self.mode = ScreenMode::Catalog;
                    }
                    _ => {}
                }
                return false;
            }

            ScreenMode::Message { .. } => {
                if key.code == BTN_A || key.code == BTN_B || key.code == BTN_START {
                    self.mode = self.return_mode.take().map(|b| *b).unwrap_or(ScreenMode::Catalog);
                }
                return false;
            }

            ScreenMode::ConfirmDownload { item_title, direct_url, file_name, size_bytes, .. } => {
                if key.code == BTN_A || key.code == BTN_START {
                    let it = item_title.clone();
                    let du = direct_url.clone();
                    let fn_str = file_name.clone();
                    let sb = *size_bytes;
                    match dl_manager::enqueue_download(&self.inbox, it, du, fn_str, sb) {
                        Ok(()) => {
                            self.dl_snapshot = dl_manager::read_snapshot();
                            self.toast("Đã thêm vào hàng đợi tải nền (Tab Đang tải)");
                            self.mode = self.return_mode.take().map(|b| *b).unwrap_or(ScreenMode::Catalog);
                        }
                        Err(e) => {
                            self.toast(&format!("Lỗi thêm tải nền: {}", e));
                        }
                    }
                } else if key.code == BTN_B {
                    self.mode = self.return_mode.take().map(|b| *b).unwrap_or(ScreenMode::Catalog);
                }
                return false;
            }

            ScreenMode::Downloading { stop_signal, .. } => {
                if key.code == BTN_B || key.code == BTN_MENU {
                    stop_signal.store(true, Ordering::SeqCst);
                    self.toast("Đang hủy tải về...");
                }
                return false;
            }

            ScreenMode::Detail { item, detail, sel_option, sel_screenshot, focus_shots, fullscreen_shot, show_desc_modal, desc_scroll, loading } => {
                if *loading {
                    if key.code == BTN_B { self.mode = ScreenMode::Catalog; }
                    return false;
                }
                if let Some(d) = detail {
                    let num_opts = d.options.len();
                    let num_shots = d.screenshots.len().min(4);

                    if *show_desc_modal {
                        match key.code {
                            KEY_UP => {
                                if *desc_scroll > 0 { *desc_scroll -= 1; }
                            }
                            KEY_DOWN => {
                                *desc_scroll += 1;
                            }
                            BTN_L1 | BTN_L2 => {
                                *desc_scroll = desc_scroll.saturating_sub(5);
                            }
                            BTN_R1 | BTN_R2 => {
                                *desc_scroll += 5;
                            }
                            BTN_B | BTN_A | BTN_Y | BTN_X | BTN_MENU => {
                                *show_desc_modal = false;
                            }
                            _ => {}
                        }
                        return false;
                    }

                    if *fullscreen_shot {
                        match key.code {
                            BTN_B | BTN_MENU => {
                                self.view_zoom = 1.0;
                                self.view_pan_x = 0.0;
                                self.view_pan_y = 0.0;
                                *fullscreen_shot = false;
                            }
                            BTN_A => {
                                if self.view_zoom > 1.05 {
                                    self.view_zoom = 1.0;
                                    self.view_pan_x = 0.0;
                                    self.view_pan_y = 0.0;
                                } else {
                                    *fullscreen_shot = false;
                                }
                            }
                            BTN_SELECT | BTN_L3 | BTN_R3 => {
                                self.view_zoom = 1.0;
                                self.view_pan_x = 0.0;
                                self.view_pan_y = 0.0;
                                self.toast("Đã đặt lại 1.0x");
                            }
                            BTN_X | BTN_R1 | BTN_R2 => {
                                self.view_zoom = (self.view_zoom + 0.35).min(4.0);
                            }
                            BTN_Y | BTN_L1 | BTN_L2 => {
                                self.view_zoom = (self.view_zoom - 0.35).max(1.0);
                                if self.view_zoom <= 1.05 {
                                    self.view_zoom = 1.0;
                                    self.view_pan_x = 0.0;
                                    self.view_pan_y = 0.0;
                                }
                            }
                            KEY_LEFT => {
                                if self.view_zoom > 1.05 {
                                    self.view_pan_x += 50.0;
                                } else if *sel_screenshot > 0 {
                                    *sel_screenshot -= 1;
                                    self.view_zoom = 1.0;
                                    self.view_pan_x = 0.0;
                                    self.view_pan_y = 0.0;
                                }
                            }
                            KEY_RIGHT => {
                                if self.view_zoom > 1.05 {
                                    self.view_pan_x -= 50.0;
                                } else if *sel_screenshot + 1 < num_shots {
                                    *sel_screenshot += 1;
                                    self.view_zoom = 1.0;
                                    self.view_pan_x = 0.0;
                                    self.view_pan_y = 0.0;
                                }
                            }
                            KEY_UP => {
                                if self.view_zoom > 1.05 {
                                    self.view_pan_y += 50.0;
                                }
                            }
                            KEY_DOWN => {
                                if self.view_zoom > 1.05 {
                                    self.view_pan_y -= 50.0;
                                }
                            }
                            _ => {}
                        }
                        return false;
                    }

                    match key.code {
                        KEY_UP => {
                            if *focus_shots {
                                // Already at top
                            } else if *sel_option == 0 && num_shots > 0 {
                                *focus_shots = true;
                            } else if *sel_option > 0 {
                                *sel_option -= 1;
                            }
                        }
                        KEY_DOWN => {
                            if *focus_shots {
                                *focus_shots = false;
                                *sel_option = 0;
                            } else if num_opts > 0 && *sel_option + 1 < num_opts {
                                *sel_option += 1;
                            }
                        }
                        KEY_LEFT => {
                            if *focus_shots && *sel_screenshot > 0 {
                                *sel_screenshot -= 1;
                            }
                        }
                        KEY_RIGHT => {
                            if *focus_shots && *sel_screenshot + 1 < num_shots {
                                *sel_screenshot += 1;
                            }
                        }
                        BTN_A => {
                            if *focus_shots {
                                self.view_zoom = 1.0;
                                self.view_pan_x = 0.0;
                                self.view_pan_y = 0.0;
                                *fullscreen_shot = true;
                            } else if let Some(opt) = d.options.get(*sel_option).cloned() {
                                let it = item.title.clone();
                                self.resolve_and_confirm(it, opt);
                            }
                        }
                        BTN_Y | BTN_X => {
                            *show_desc_modal = true;
                            *desc_scroll = 0;
                        }
                        BTN_B => {
                            self.mode = ScreenMode::Catalog;
                        }
                        _ => {}
                    }
                } else if key.code == BTN_B {
                    self.mode = ScreenMode::Catalog;
                }
                return false;
            }

            ScreenMode::Catalog => {
                match key.code {
                    BTN_B | BTN_MENU => return true,
                    BTN_L1 => self.switch_tab_prev(),
                    BTN_R1 => self.switch_tab_next(),
                    BTN_SELECT => self.toggle_source(),
                    BTN_START => {
                        self.mode = ScreenMode::Settings { sel_row: 0 };
                    }
                    BTN_X => {
                        self.kb.reset(&self.search_query);
                        self.mode = ScreenMode::Keyboard;
                    }
                    BTN_Y => {
                        if self.tab == CategoryTab::Downloads {
                            dl_manager::clear_finished();
                            self.dl_snapshot = dl_manager::read_snapshot();
                            self.toast("Đã dọn các mục đã xong/lỗi");
                        } else {
                            self.load_catalog();
                        }
                    }
                    _ => {
                        if self.tab == CategoryTab::Downloaded {
                            self.handle_downloaded_nav(key.code, cols);
                        } else if self.tab == CategoryTab::Downloads {
                            self.handle_downloads_nav(key.code);
                        } else {
                            self.handle_catalog_nav(key.code, cols);
                        }
                    }
                }
            }
        }

        false
    }

    fn switch_tab_next(&mut self) {
        let cur_idx = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        let next_idx = (cur_idx + 1) % TABS.len();
        self.tab = TABS[next_idx];
        self.page = 1;
        self.sel_idx = 0;
        self.scroll_offset = 0;
        self.sel_download_idx = 0;
        self.download_scroll_offset = 0;
        self.load_catalog();
    }

    fn switch_tab_prev(&mut self) {
        let cur_idx = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        let prev_idx = if cur_idx == 0 { TABS.len() - 1 } else { cur_idx - 1 };
        self.tab = TABS[prev_idx];
        self.page = 1;
        self.sel_idx = 0;
        self.scroll_offset = 0;
        self.sel_download_idx = 0;
        self.download_scroll_offset = 0;
        self.load_catalog();
    }

    fn handle_catalog_nav(&mut self, code: u16, cols: usize) {
        let n = self.items.len();
        if n == 0 {
            if self.tab == CategoryTab::Search && code == BTN_A {
                self.kb.reset(&self.search_query);
                self.mode = ScreenMode::Keyboard;
            }
            return;
        }

        match code {
            KEY_UP => {
                if self.sel_idx >= cols {
                    self.sel_idx -= cols;
                }
            }
            KEY_DOWN => {
                if self.sel_idx + cols < n {
                    self.sel_idx += cols;
                } else if self.sel_idx + 1 < n {
                    self.sel_idx = n - 1;
                }
                if self.sel_idx + cols * 2 >= n {
                    self.maybe_load_more();
                }
            }
            KEY_LEFT => {
                if cols > 1 {
                    if self.sel_idx > 0 { self.sel_idx -= 1; }
                } else {
                    self.switch_tab_prev();
                }
            }
            KEY_RIGHT => {
                if cols > 1 {
                    if self.sel_idx + 1 < n {
                        self.sel_idx += 1;
                        if self.sel_idx + cols * 2 >= n {
                            self.maybe_load_more();
                        }
                    }
                } else {
                    self.switch_tab_next();
                }
            }
            BTN_A => {
                if let Some(item) = self.items.get(self.sel_idx).cloned() {
                    self.load_detail(item);
                }
            }
            BTN_SELECT => {
                self.toggle_source();
            }
            _ => {}
        }

        let row = self.sel_idx / cols;
        let visible_rows = self.catalog_visible_rows(cols);
        if row < self.scroll_offset {
            self.scroll_offset = row;
        } else if row >= self.scroll_offset + visible_rows {
            self.scroll_offset = row + 1 - visible_rows;
        }

        let icon_sz = if cols == 1 { 80 } else { 72 };
        self.prefetch_catalog_icons(cols, icon_sz);
    }

    fn prefetch_catalog_icons(&mut self, cols: usize, icon_sz: usize) {
        if self.items.is_empty() {
            return;
        }

        const MAX_CONCURRENT_FETCH: usize = 4;
        if self.pending_images.len() >= MAX_CONCURRENT_FETCH {
            return;
        }

        let cols = cols.max(1);
        let start_row = self.scroll_offset;
        let visible_rows = self.catalog_visible_rows(cols);
        let lookahead_rows = 4;
        let lookbehind_rows = 2;

        let total_items = self.items.len();

        // Priority 1: Currently visible items in viewport (including partial peek row at bottom)
        let vis_start = start_row * cols;
        let vis_end = ((start_row + visible_rows + 1) * cols).min(total_items);

        // Priority 2: Lookahead items (about to enter viewport when scrolling down)
        let ahead_start = vis_end;
        let ahead_end = ((start_row + visible_rows + lookahead_rows) * cols).min(total_items);

        // Priority 3: Lookbehind items (about to enter viewport when scrolling up)
        let behind_start = start_row.saturating_sub(lookbehind_rows) * cols;
        let behind_end = vis_start.min(total_items);

        let priority_ranges = [
            vis_start..vis_end,
            ahead_start..ahead_end,
            behind_start..behind_end,
        ];

        for range in priority_ranges {
            for idx in range {
                if self.pending_images.len() >= MAX_CONCURRENT_FETCH {
                    return;
                }
                if let Some(item) = self.items.get(idx) {
                    if let Some(ref icon_url) = item.icon_url {
                        if !self.images.contains_key(icon_url)
                            && !self.pending_images.contains(icon_url)
                            && !self.failed_images.contains(icon_url)
                        {
                            self.pending_images.insert(icon_url.clone());
                            let u = icon_url.clone();
                            let tx = self.tx.clone();
                            std::thread::spawn(move || {
                                if let Some(img) = net::fetch_image(&u) {
                                    let resized = img.resized(icon_sz, icon_sz);
                                    let _ = tx.send(WorkerMsg::ImageLoaded(u, resized));
                                } else {
                                    let _ = tx.send(WorkerMsg::ImageFailed(u));
                                }
                            });
                        }
                    }
                }
            }
        }
    }

    fn handle_downloads_nav(&mut self, code: u16) {
        let n = self.dl_snapshot.tasks.len();
        if n == 0 {
            return;
        }
        match code {
            KEY_UP => {
                if self.sel_dl_idx > 0 {
                    self.sel_dl_idx -= 1;
                    if self.sel_dl_idx < self.dl_scroll_offset {
                        self.dl_scroll_offset = self.sel_dl_idx;
                    }
                }
            }
            KEY_DOWN => {
                if self.sel_dl_idx + 1 < n {
                    self.sel_dl_idx += 1;
                    let vis = 5usize;
                    if self.sel_dl_idx >= self.dl_scroll_offset + vis {
                        self.dl_scroll_offset = self.sel_dl_idx + 1 - vis;
                    }
                }
            }
            BTN_A => {
                if let Some(t) = self.dl_snapshot.tasks.get(self.sel_dl_idx) {
                    match t.status {
                        dl_manager::TaskStatus::Queued | dl_manager::TaskStatus::Downloading => {
                            dl_manager::cancel_task(t.id);
                            self.toast("Đã gửi lệnh hủy tải");
                        }
                        dl_manager::TaskStatus::Failed | dl_manager::TaskStatus::Cancelled => {
                            dl_manager::retry_task(t.id);
                            self.toast("Đã đưa lại vào hàng đợi tải");
                        }
                        dl_manager::TaskStatus::Done => {
                            self.toast("Đã tải xong vào /mnt/SDCARD/Data/apk");
                        }
                    }
                    self.dl_snapshot = dl_manager::read_snapshot();
                }
            }
            BTN_X => {
                if let Some(t) = self.dl_snapshot.tasks.get(self.sel_dl_idx) {
                    dl_manager::remove_task(t.id);
                    self.dl_snapshot = dl_manager::read_snapshot();
                    self.toast("Đã xóa khỏi danh sách");
                }
            }
            _ => {}
        }
    }

    fn handle_downloaded_nav(&mut self, code: u16, cols: usize) {
        let n = self.downloaded_files.len();
        if n == 0 { return; }

        match code {
            KEY_UP => {
                if self.sel_download_idx > 0 { self.sel_download_idx -= 1; }
            }
            KEY_DOWN => {
                if self.sel_download_idx + 1 < n { self.sel_download_idx += 1; }
            }
            BTN_A => {
                let file = &self.downloaded_files[self.sel_download_idx];
                let sz_str = format_bytes(file.bytes);
                self.mode = ScreenMode::Message {
                    title: "Thông tin file".into(),
                    message: format!("Tên: {}\nDung lượng: {}\nĐường dẫn: {}\n\nBạn có thể cài đặt bằng APK Installer.", file.name, sz_str, file.path.display()),
                    is_error: false,
                };
            }
            _ => {}
        }

        let visible_rows = self.downloaded_visible_rows(cols);
        if self.sel_download_idx < self.download_scroll_offset {
            self.download_scroll_offset = self.sel_download_idx;
        } else if self.sel_download_idx >= self.download_scroll_offset + visible_rows {
            self.download_scroll_offset = self.sel_download_idx + 1 - visible_rows;
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        look::background(ui);

        if matches!(self.mode, ScreenMode::Catalog) {
            self.draw_header(ui);
            if self.tab == CategoryTab::Downloaded {
                self.draw_downloaded_list(ui);
            } else if self.tab == CategoryTab::Downloads {
                self.draw_downloads_manager(ui);
            } else {
                let icon_sz = if ui.is_brick { 80 } else { 72 };
                self.prefetch_catalog_icons(ui.cols(), icon_sz);
                self.draw_catalog_grid(ui);
            }
            self.draw_footer(ui);
        } else {
            match &self.mode {
                ScreenMode::Catalog => unreachable!(),
                ScreenMode::Detail { item, detail, sel_option, sel_screenshot, focus_shots, fullscreen_shot, show_desc_modal, desc_scroll, loading } => {
                if *fullscreen_shot {
                    if let Some(d) = detail.as_ref() {
                        self.draw_fullscreen_screenshot(ui, item, d, *sel_screenshot);
                    }
                } else {
                    self.draw_header(ui);
                    self.draw_detail_view(ui, item, detail.as_ref(), *sel_option, *sel_screenshot, *focus_shots, *show_desc_modal, *desc_scroll, *loading);
                }
            }
            ScreenMode::ConfirmDownload { item_title, option_title, file_name, size_str, .. } => {
                self.draw_header(ui);
                self.draw_confirm_modal(ui, item_title, option_title, file_name, size_str);
            }
            ScreenMode::Downloading { item_title, file_name, progress, .. } => {
                self.draw_header(ui);
                self.draw_downloading_modal(ui, item_title, file_name, progress);
            }
            ScreenMode::Keyboard => {
                let kb_title = format!("TÌM KIẾM TRÊN {}", self.source.name().to_uppercase());
                self.kb.draw(ui, &kb_title);
            }
            ScreenMode::Settings { sel_row } => {
                self.draw_header(ui);
                self.draw_settings_modal(ui, *sel_row);
                self.draw_footer(ui);
            }
            ScreenMode::Message { title, message, is_error } => {
                self.draw_header(ui);
                self.draw_message_dialog(ui, title, message, *is_error);
            }
        }
        }

        // Draw toast
        if let Some((toast_msg, t0)) = &self.status_toast {
            if t0.elapsed() < Duration::from_secs(3) {
                let tw = ui.measure(toast_msg, 20) + ui.px(36);
                let tx = (ui.w() - tw) / 2;
                let ty = ui.h() - ui.px(95);
                look::round(ui, tx, ty, tw, ui.px(38), ui.px(8), COLOR_SURFACE, 0.95);
                look::outline(ui, tx, ty, tw, ui.px(38), ui.px(8), ui.px(1), COLOR_ACCENT, 0.8);
                ui.text_center(tx + tw / 2, ty + ui.px(8), toast_msg, 20, COLOR_TEXT);
            }
        }
    }

    fn draw_header(&self, ui: &mut Ui) {
        let w = ui.w();
        let header_h = if ui.is_brick { ui.px(74) } else { ui.px(68) };

        look::round(ui, 0, 0, w, header_h, 0, COLOR_SURFACE, 1.0);
        look::line_h(ui, 0, header_h, w, COLOR_RAISED);

        // Logo: APK STORE
        let logo_sz = if ui.is_brick { 32 } else { 28 };
        let store_sz = if ui.is_brick { 24 } else { 22 };
        let start_x = ui.px(16);
        let start_y = if ui.is_brick { ui.px(16) } else { ui.px(15) };
        ui.text(start_x, start_y, "APK", logo_sz, COLOR_ACCENT);
        let store_x = start_x + ui.measure("APK", logo_sz) + ui.px(6);
        ui.text(store_x, start_y + ui.px(2), "STORE", store_sz, COLOR_TEXT);

        // Compact 3-source selector badge (fits cleanly on both 1024px Brick and 1280px Smart Pro)
        let src_font = if ui.is_brick { 18 } else { 16 };
        let src_h = if ui.is_brick { ui.px(34) } else { ui.px(30) };
        let src_y = (header_h - src_h) / 2;
        let src_color = self.source.color();
        let src_name = self.source.name();
        let dots_w = ui.px(30);
        let src_box_w = dots_w + ui.measure(src_name, src_font) + ui.px(16);
        let src_box_x = store_x + ui.measure("STORE", store_sz) + ui.px(14);

        look::round(ui, src_box_x, src_y, src_box_w, src_h, ui.px(6), src_color, 1.0);
        let active_idx = match self.source {
            StoreSource::ApkVision => 0,
            StoreSource::ApkPure => 1,
            StoreSource::ApkAward => 2,
        };
        for i in 0..3 {
            let dot_r = ui.px(3);
            let dot_x = src_box_x + ui.px(10) + (i as i32) * ui.px(9);
            let dot_y = src_y + src_h / 2 - dot_r;
            let dot_alpha = if i == active_idx { 1.0 } else { 0.35 };
            look::round(ui, dot_x, dot_y, dot_r * 2, dot_r * 2, dot_r, COLOR_INK, dot_alpha);
        }
        ui.text(
            src_box_x + dots_w + ui.px(6),
            src_y + (src_h - src_font) / 2 - ui.px(1),
            src_name,
            src_font,
            COLOR_INK,
        );

        // Category Tabs
        let active_dl_count = self
            .dl_snapshot
            .tasks
            .iter()
            .filter(|t| matches!(t.status, dl_manager::TaskStatus::Queued | dl_manager::TaskStatus::Downloading))
            .count();

        let mut tab_x = src_box_x + src_box_w + ui.px(12);
        let tab_font = if ui.is_brick { 18 } else { 19 };
        let tab_h = if ui.is_brick { ui.px(38) } else { ui.px(36) };
        let tab_y = (header_h - tab_h) / 2;

        for tab in TABS {
            let is_sel = *tab == self.tab;
            let lbl_owned;
            let lbl = if *tab == CategoryTab::Downloads && active_dl_count > 0 {
                lbl_owned = format!("Đang tải ({})", active_dl_count);
                lbl_owned.as_str()
            } else {
                tab.label_for(self.source)
            };
            let tw = ui.measure(lbl, tab_font) + ui.px(12);

            if is_sel {
                let pill_color = self.source.color();
                look::round(ui, tab_x, tab_y, tw, tab_h, ui.px(8), pill_color, 1.0);
                ui.text_center(tab_x + tw / 2, tab_y + (tab_h - tab_font) / 2 - ui.px(1), lbl, tab_font, COLOR_INK);
            } else {
                look::round(ui, tab_x, tab_y, tw, tab_h, ui.px(8), COLOR_RAISED, 0.6);
                ui.text_center(tab_x + tw / 2, tab_y + (tab_h - tab_font) / 2 - ui.px(1), lbl, tab_font, COLOR_DIM);
            }
            tab_x += tw + ui.px(4);
        }

        // Search query indicator on right
        if !self.search_query.is_empty() && self.tab == CategoryTab::Search {
            let q_str = format!("\"{}\"", self.search_query);
            let qw = ui.measure(&q_str, 20) + ui.px(18);
            let qx = w - qw - ui.px(16);
            look::round(ui, qx, tab_y, qw, tab_h, ui.px(6), COLOR_RAISED, 0.9);
            ui.text(qx + ui.px(8), tab_y + ui.px(8), &q_str, 20, COLOR_YELLOW);
        }
    }

    fn draw_catalog_grid(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = if ui.is_brick { ui.px(84) } else { ui.px(78) };
        let bottom_y = h - ui.px(56);

        if self.loading {
            self.draw_loading_indicator(
                ui,
                w / 2,
                (top_y + bottom_y) / 2,
                &format!("Đang tải dữ liệu từ {}", self.source.name()),
                self.source.color(),
            );
            return;
        }

        if self.items.is_empty() {
            let cy = h / 2;
            let fsz = 22;
            if self.tab == CategoryTab::Search {
                let prefix = "Nhấn ";
                let suffix = format!(" để mở bàn phím và tìm kiếm trên {}", self.source.name());
                let kw = ui.measure("X", 20).max(ui.px(16)) + ui.px(22);
                let total_w = ui.measure(prefix, fsz) + kw + ui.measure(&suffix, fsz) + ui.px(12);
                let mut x = (w - total_w) / 2;
                ui.text(x, cy - ui.px(fsz) * 52 / 100, prefix, fsz, COLOR_DIM);
                x += ui.measure(prefix, fsz) + ui.px(6);
                look::keycap(ui, x, cy, "X", 20);
                x += kw + ui.px(6);
                ui.text(x, cy - ui.px(fsz) * 52 / 100, &suffix, fsz, COLOR_DIM);
            } else {
                let prefix = format!("Không có ứng dụng nào trên {}. Nhấn ", self.source.name());
                let suffix = " để tải lại.";
                let kw = ui.measure("Y", 20).max(ui.px(16)) + ui.px(22);
                let total_w = ui.measure(&prefix, fsz) + kw + ui.measure(suffix, fsz) + ui.px(12);
                let mut x = (w - total_w) / 2;
                ui.text(x, cy - ui.px(fsz) * 52 / 100, &prefix, fsz, COLOR_DIM);
                x += ui.measure(&prefix, fsz) + ui.px(6);
                look::keycap(ui, x, cy, "Y", 20);
                x += kw + ui.px(6);
                ui.text(x, cy - ui.px(fsz) * 52 / 100, suffix, fsz, COLOR_DIM);
            }
            return;
        }

        let margin_x = ui.px(24);
        // Adaptive layout: 1 column on TrimUI Brick Pro (1024x768 4:3) with large readable cards
        // 2 columns on TrimUI Smart Pro (1280x720 16:9)
        let cols = ui.cols() as i32;
        let gap_x = ui.px(14);
        let scrollbar_reserve = ui.px(14);
        let col_w = (w - margin_x * 2 - scrollbar_reserve - (cols - 1) * gap_x) / cols;
        let card_h = if ui.is_brick { ui.px(114) } else { ui.px(102) };
        let gap_y = if ui.is_brick { ui.px(12) } else { ui.px(10) };
        let row_slot = card_h + gap_y;

        let title_font = 26;
        let ver_font = 20;
        let ed_font = 18;
        let icon_sz = if ui.is_brick { ui.px(80) } else { ui.px(72) };

        let start_row = self.scroll_offset;
        // In virtualized list, render all rows that intersect the viewport down to bottom bar,
        // so the user sees the partial peek of the next row indicating more content below!
        let max_rows = ((bottom_y - top_y + row_slot - 1) / row_slot) as usize + 1;

        for r in 0..max_rows {
            let row_idx = start_row + r;
            let cy = top_y + r as i32 * row_slot;
            if cy >= bottom_y { break; }

            for c in 0..cols {
                let item_idx = row_idx * (cols as usize) + (c as usize);
                if item_idx >= self.items.len() { break; }

                let item = &self.items[item_idx];
                let cx = margin_x + c * (col_w + gap_x);
                let is_sel = item_idx == self.sel_idx;

                let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };
                look::round(ui, cx, cy, col_w, card_h, ui.px(10), fill, 1.0);

                if is_sel {
                    look::glow_round(ui, cx, cy, col_w, card_h, ui.px(10), COLOR_ACCENT, 0.85);
                    look::outline(ui, cx, cy, col_w, card_h, ui.px(10), ui.px(2), COLOR_ACCENT, 1.0);
                } else {
                    look::outline(ui, cx, cy, col_w, card_h, ui.px(10), ui.px(1), COLOR_RAISED, 0.8);
                }

                // App Icon / Thumbnail
                let icon_x = cx + ui.px(12);
                let icon_y = cy + (card_h - icon_sz) / 2;

                let mut drawn_icon = false;
                if let Some(u) = &item.icon_url {
                    if let Some(cached_img) = self.images.get(u) {
                        let ix = icon_x + (icon_sz - cached_img.w as i32) / 2;
                        let iy = icon_y + (icon_sz - cached_img.h as i32) / 2;
                        ui.image(ix, iy, cached_img);
                        drawn_icon = true;
                    }
                }
                if !drawn_icon {
                    let initial = item.title.chars().next().unwrap_or('A').to_uppercase().to_string();
                    look::round(ui, icon_x, icon_y, icon_sz, icon_sz, ui.px(8), COLOR_SURFACE, 1.0);
                    look::outline(ui, icon_x, icon_y, icon_sz, icon_sz, ui.px(8), ui.px(1), COLOR_ACCENT, 0.5);
                    ui.text_center(icon_x + icon_sz / 2, icon_y + icon_sz / 2 - ui.px(12), &initial, 28, COLOR_ACCENT);
                }

                // Text body next to icon
                let text_x = icon_x + icon_sz + ui.px(16);
                let text_w = col_w - icon_sz - ui.px(42);

                let title_clipped = clip_text(ui, &item.title, title_font, text_w);
                let title_c = if is_sel { COLOR_ACCENT } else { COLOR_TEXT };
                ui.text(text_x, cy + ui.px(16), &title_clipped, title_font, title_c);

                let ver_txt = if item.version.is_empty() { "Phiên bản mới nhất" } else { &item.version };
                let ver_clipped = clip_text(ui, ver_txt, ver_font, text_w - ui.px(90));
                ui.text(text_x, cy + card_h - ui.px(42), &ver_clipped, ver_font, COLOR_DIM);

                // Edition badge
                if !item.edition.is_empty() {
                    let ew = ui.measure(&item.edition, ed_font) + ui.px(16);
                    let ex = cx + col_w - ew - ui.px(14);
                    let ey = cy + card_h - ui.px(44);
                    let badge_h = if ui.is_brick { ui.px(28) } else { ui.px(24) };
                    look::round(ui, ex, ey, ew, badge_h, ui.px(4), COLOR_SURFACE, 1.0);
                    look::outline(ui, ex, ey, ew, badge_h, ui.px(4), ui.px(1), COLOR_GREEN, 0.8);
                    ui.text_center(ex + ew / 2, ey + ui.px(4), &item.edition, ed_font, COLOR_GREEN);
                }
            }
        }

        // Draw scrollbar for the virtualized catalog list
        let total_items = self.items.len();
        let total_rows = (total_items + cols as usize - 1) / cols as usize;
        let track_h = bottom_y - top_y;
        let full_visible_rows = self.catalog_visible_rows(ui.cols());
        look::scrollbar(ui, w - ui.px(16), top_y, track_h, start_row, full_visible_rows, total_rows);
    }

    fn draw_downloads_manager(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(80);
        let bottom_y = h - ui.px(56);
        let margin_x = ui.px(24);
        let card_w = w - margin_x * 2;

        // Top summary bar: mode, speed, wake-hold status
        let bar_h = ui.px(44);
        look::round(ui, margin_x, top_y, card_w, bar_h, ui.px(8), COLOR_SURFACE, 0.95);
        look::outline(ui, margin_x, top_y, card_w, bar_h, ui.px(8), ui.px(1), COLOR_RAISED, 0.9);

        let mode_str = if self.settings.max_concurrent_files <= 1 {
            "Chế độ: Hàng đợi (1 file)".to_string()
        } else {
            format!("Chế độ: Song song ({} file)", self.settings.max_concurrent_files)
        };
        let total_speed: u64 = self.dl_snapshot.tasks.iter().map(|t| t.speed).sum();
        let summary_left = format!(
            "{}  •  {} luồng/file  •  Tổng tốc độ: {}/s",
            mode_str,
            self.settings.download_threads,
            format_bytes(total_speed)
        );
        ui.text(margin_x + ui.px(14), top_y + ui.px(11), &clip_text(ui, &summary_left, 18, card_w - ui.px(240)), 18, COLOR_TEXT);

        if self.dl_snapshot.wake_hold_active {
            let badge = "Giữ chạy khi tắt màn";
            let bw = ui.measure(badge, 16) + ui.px(18);
            let bx = margin_x + card_w - bw - ui.px(10);
            look::round(ui, bx, top_y + ui.px(8), bw, ui.px(28), ui.px(6), COLOR_GREEN, 0.2);
            look::outline(ui, bx, top_y + ui.px(8), bw, ui.px(28), ui.px(6), ui.px(1), COLOR_GREEN, 0.8);
            ui.text_center(bx + bw / 2, top_y + ui.px(13), badge, 16, COLOR_GREEN);
        }

        let list_top = top_y + bar_h + ui.px(10);
        let tasks = &self.dl_snapshot.tasks;
        if tasks.is_empty() {
            ui.text_center(w / 2, (list_top + bottom_y) / 2 - ui.px(20), "Chưa có tác vụ tải xuống nào.", 24, COLOR_DIM);
            ui.text_center(w / 2, (list_top + bottom_y) / 2 + ui.px(16), "Chọn game ở các tab khác để thêm vào hàng đợi tải nền.", 20, COLOR_DIM);
            return;
        }

        let scrollbar_reserve = ui.px(14);
        let row_w = card_w - scrollbar_reserve;
        let row_h = ui.px(94);
        let gap = ui.px(10);
        let slot_h = row_h + gap;
        let vis_rows = ((bottom_y - list_top + slot_h - 1) / slot_h) as usize + 1;
        let start_idx = self.dl_scroll_offset.min(tasks.len().saturating_sub(1));
        let end_idx = (start_idx + vis_rows).min(tasks.len());

        for (pos, idx) in (start_idx..end_idx).enumerate() {
            let t = &tasks[idx];
            let ry = list_top + pos as i32 * slot_h;
            if ry >= bottom_y {
                break;
            }
            let is_sel = idx == self.sel_dl_idx;
            let (st_label, st_color) = match t.status {
                dl_manager::TaskStatus::Downloading => ("Đang tải", COLOR_GREEN),
                dl_manager::TaskStatus::Queued => ("Chờ tải", COLOR_YELLOW),
                dl_manager::TaskStatus::Done => ("Hoàn tất", COLOR_ACCENT),
                dl_manager::TaskStatus::Failed => ("Lỗi", COLOR_RED),
                dl_manager::TaskStatus::Cancelled => ("Đã hủy", COLOR_DIM),
            };

            let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };
            look::round(ui, margin_x, ry, row_w, row_h, ui.px(10), fill, 1.0);
            if is_sel {
                look::glow_round(ui, margin_x, ry, row_w, row_h, ui.px(10), st_color, 0.85);
                look::outline(ui, margin_x, ry, row_w, row_h, ui.px(10), ui.px(2), st_color, 1.0);
            } else {
                look::outline(ui, margin_x, ry, row_w, row_h, ui.px(10), ui.px(1), COLOR_RAISED, 0.8);
            }

            // Status pill on top-right
            let sw = ui.measure(st_label, 18) + ui.px(20);
            let sx = margin_x + row_w - sw - ui.px(14);
            look::round(ui, sx, ry + ui.px(10), sw, ui.px(26), ui.px(6), st_color, 0.2);
            look::outline(ui, sx, ry + ui.px(10), sw, ui.px(26), ui.px(6), ui.px(1), st_color, 0.85);
            ui.text_center(sx + sw / 2, ry + ui.px(13), st_label, 18, st_color);

            let title_clipped = clip_text(ui, &t.title, 24, row_w - sw - ui.px(44));
            ui.text(margin_x + ui.px(16), ry + ui.px(10), &title_clipped, 24, if is_sel { COLOR_TEXT } else { COLOR_DIM });

            // Progress bar
            let pb_x = margin_x + ui.px(16);
            let pb_y = ry + ui.px(44);
            let pb_w = row_w - ui.px(32);
            let pb_h = ui.px(12);
            look::round(ui, pb_x, pb_y, pb_w, pb_h, ui.px(4), COLOR_SURFACE, 1.0);
            let fill_w = ((pb_w as f32) * t.percent.clamp(0.0, 1.0)).round() as i32;
            if fill_w > 0 {
                look::round(ui, pb_x, pb_y, fill_w, pb_h, ui.px(4), st_color, 1.0);
            }

            // Bottom stats line
            let dl_s = format_bytes(t.downloaded);
            let tot_s = if t.total > 0 { format_bytes(t.total) } else { "?".into() };
            let stats_txt = match t.status {
                dl_manager::TaskStatus::Downloading => format!("{}  •  {} / {} ({:.0}%)  •  {}/s", t.file_name, dl_s, tot_s, t.percent * 100.0, format_bytes(t.speed)),
                dl_manager::TaskStatus::Failed => format!("{}  •  {}", t.file_name, t.error.as_deref().unwrap_or("Tải thất bại")),
                _ => format!("{}  •  {} / {}", t.file_name, dl_s, tot_s),
            };
            ui.text(margin_x + ui.px(16), ry + ui.px(64), &clip_text(ui, &stats_txt, 18, row_w - ui.px(32)), 18, COLOR_DIM);
        }

        let full_vis = ((bottom_y - list_top) / slot_h).max(1) as usize;
        look::scrollbar(ui, w - ui.px(16), list_top, bottom_y - list_top, start_idx, full_vis, tasks.len());
    }

    fn draw_downloaded_list(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(80);
        let bottom_y = h - ui.px(56);

        if self.downloaded_files.is_empty() {
            let empty_msg = format!("Chưa có file nào trong thư mục:\n{}", self.inbox.display());
            ui.text_center(w / 2, h / 2 - ui.px(20), &empty_msg, 24, COLOR_DIM);
            return;
        }

        let margin_x = ui.px(24);
        let scrollbar_reserve = ui.px(14);
        let row_w = w - margin_x * 2 - scrollbar_reserve;
        let row_h = if ui.is_brick { ui.px(58) } else { ui.px(50) };
        let gap = ui.px(8);
        let slot_h = row_h + gap;
        let full_visible_rows = self.downloaded_visible_rows(ui.cols());

        let name_font = if ui.is_brick { 24 } else { 21 };
        let badge_font = if ui.is_brick { 20 } else { 18 };
        let size_font = if ui.is_brick { 22 } else { 19 };

        let start_idx = self.download_scroll_offset;
        let max_rows = ((bottom_y - top_y + slot_h - 1) / slot_h) as usize + 1;
        let end_idx = (start_idx + max_rows).min(self.downloaded_files.len());

        for (row_pos, idx) in (start_idx..end_idx).enumerate() {
            let file = &self.downloaded_files[idx];
            let ry = top_y + row_pos as i32 * slot_h;
            if ry >= bottom_y { break; }
            let is_sel = idx == self.sel_download_idx;

            let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };
            look::round(ui, margin_x, ry, row_w, row_h, ui.px(8), fill, 1.0);
            if is_sel {
                look::glow_round(ui, margin_x, ry, row_w, row_h, ui.px(8), COLOR_ACCENT, 0.85);
                look::outline(ui, margin_x, ry, row_w, row_h, ui.px(8), ui.px(2), COLOR_ACCENT, 1.0);
            }

            // File pill badge
            let bw = ui.measure("APK", badge_font) + ui.px(16);
            let bh = row_h - ui.px(18);
            let by = ry + ui.px(9);
            look::round(ui, margin_x + ui.px(12), by, bw, bh, ui.px(6), COLOR_SURFACE, 1.0);
            ui.text_center(margin_x + ui.px(12) + bw / 2, by + ui.px(4), "APK", badge_font, COLOR_GREEN);

            let name_clipped = clip_text(ui, &file.name, name_font, row_w - bw - ui.px(200));
            ui.text(margin_x + ui.px(20) + bw, ry + (row_h - name_font) / 2 - ui.px(1), &name_clipped, name_font, if is_sel { COLOR_TEXT } else { COLOR_DIM });

            let sz_str = format_bytes(file.bytes);
            let sw = ui.measure(&sz_str, size_font);
            ui.text(margin_x + row_w - sw - ui.px(18), ry + (row_h - size_font) / 2 - ui.px(1), &sz_str, size_font, COLOR_YELLOW);
        }

        // Draw scrollbar for downloaded files list
        let track_h = bottom_y - top_y;
        look::scrollbar(ui, w - ui.px(16), top_y, track_h, start_idx, full_visible_rows, self.downloaded_files.len());
    }

    fn draw_detail_view(&self, ui: &mut Ui, item: &AppItem, detail: Option<&AppDetail>, sel_option: usize, sel_screenshot: usize, focus_shots: bool, show_desc_modal: bool, desc_scroll: usize, loading: bool) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(74);

        let margin_x = ui.px(24);
        let card_w = w - margin_x * 2;

        // Top info card
        let top_card_h = if ui.is_brick { ui.px(94) } else { ui.px(84) };
        look::round(ui, margin_x, top_y, card_w, top_card_h, ui.px(12), COLOR_SURFACE, 1.0);
        look::outline(ui, margin_x, top_y, card_w, top_card_h, ui.px(12), ui.px(1), COLOR_RAISED, 0.9);

        // Icon
        let icon_x = margin_x + ui.px(14);
        let icon_y = top_y + ui.px(12);
        let icon_sz = if ui.is_brick { ui.px(70) } else { ui.px(60) };
        let mut drawn_icon = false;
        if let Some(u) = &item.icon_url {
            if let Some(cached_img) = self.images.get(u) {
                ui.image(icon_x, icon_y, cached_img);
                drawn_icon = true;
            }
        }
        if !drawn_icon {
            let initial = item.title.chars().next().unwrap_or('A').to_uppercase().to_string();
            look::round(ui, icon_x, icon_y, icon_sz, icon_sz, ui.px(8), COLOR_SURFACE, 1.0);
            ui.text_center(icon_x + icon_sz / 2, icon_y + icon_sz / 2 - ui.px(12), &initial, 28, COLOR_ACCENT);
        }

        // Title & metadata (large typography matching apk-installer)
        let title_font = 30;
        let sub_font = 20;
        let info_x = icon_x + icon_sz + ui.px(16);
        let title_clipped = clip_text(ui, &item.title, title_font, card_w - icon_sz - ui.px(48));
        ui.text(info_x, top_y + ui.px(10), &title_clipped, title_font, COLOR_ACCENT);

        let dev_str = detail
            .map(|d| if d.developer.is_empty() { "APKVision" } else { d.developer.as_str() })
            .unwrap_or("APKVision");
        let edition_str = if item.edition.is_empty() { "Bản đầy đủ" } else { item.edition.as_str() };
        let ver_str = if item.version.is_empty() { "Mới nhất" } else { item.version.as_str() };
        let mut sub = format!("{}  •  {}  •  {}", edition_str, ver_str, dev_str);
        if let Some(d) = detail {
            for (k, v) in &d.specs {
                if k.eq_ignore_ascii_case("Processor") || k.eq_ignore_ascii_case("Android") || k.eq_ignore_ascii_case("OS Version") {
                    sub.push_str(&format!("  •  {}: {}", k, v));
                }
            }
        }
        ui.text(info_x, top_y + ui.px(50), &clip_text(ui, &sub, sub_font, card_w - icon_sz - ui.px(48)), sub_font, COLOR_DIM);

        if loading {
            self.draw_loading_indicator(
                ui,
                w / 2,
                top_y + ui.px(220),
                &format!("Đang tải chi tiết & hình ảnh từ {}", self.source.name()),
                self.source.color(),
            );
            return;
        }

        let Some(d) = detail else {
            ui.text_center(w / 2, top_y + ui.px(220), "Không có dữ liệu chi tiết.", 24, COLOR_DIM);
            return;
        };

        // Screenshots gallery row
        let shots_y = top_y + top_card_h + ui.px(8);
        let num_shots = if ui.is_brick { d.screenshots.len().min(3) } else { d.screenshots.len().min(4) };

        let (shot_w, shot_h) = if num_shots > 0 {
            let label_font = 18;
            let lbl = "ẢNH CHỤP MÀN HÌNH";
            let cy_lbl = shots_y + ui.px(10);
            ui.text(margin_x, cy_lbl - ui.px(label_font) * 52 / 100, lbl, label_font, COLOR_TEXT);
            let kx = margin_x + ui.measure(lbl, label_font) + ui.px(12);
            let kw = look::keycap(ui, kx, cy_lbl, "A", 16);
            ui.text(kx + kw + ui.px(8), cy_lbl - ui.px(label_font) * 52 / 100, "Phóng to", label_font, COLOR_DIM);
            let gap = ui.px(10);
            let max_sw = if ui.is_brick { ui.px(240) } else { ui.px(210) };
            let sw = ((card_w - gap * (num_shots as i32 - 1).max(0)) / num_shots as i32).min(max_sw);
            let sh = (sw * 9) / 16;
            let mut sx = margin_x;
            for s_idx in 0..num_shots {
                let su = &d.screenshots[s_idx];
                let is_sel_shot = focus_shots && s_idx == sel_screenshot;

                let sy = shots_y + ui.px(24);
                look::round(ui, sx, sy, sw, sh, ui.px(8), COLOR_SURFACE, 1.0);

                let thumb_key = format!("{}_thumb", su);
                if let Some(cached_shot) = self.images.get(&thumb_key).or_else(|| self.images.get(su)) {
                    ui.image(sx, sy, cached_shot);
                } else {
                    let phase = (self.t0.elapsed().as_millis() / 33) as usize;
                    let dots = ".".repeat((phase / 12) % 4);
                    ui.text_center(sx + sw / 2, sy + sh / 2 - ui.px(10), &format!("Đang tải{}", dots), 16, COLOR_DIM);
                }

                if is_sel_shot {
                    look::glow_round(ui, sx, sy, sw, sh, ui.px(8), COLOR_ACCENT, 0.9);
                    look::outline(ui, sx, sy, sw, sh, ui.px(8), ui.px(2), COLOR_ACCENT, 1.0);
                } else {
                    look::outline(ui, sx, sy, sw, sh, ui.px(8), ui.px(1), COLOR_RAISED, 0.7);
                }

                sx += sw + gap;
            }
            (sw, sh)
        } else {
            (0, 0)
        };

        // Download options section
        let opts_y = if num_shots > 0 { shots_y + shot_h + ui.px(24) } else { shots_y + ui.px(8) };
        let opts_hdr_font = 20;
        ui.text(margin_x, opts_y, "CÁC BẢN CÀI ĐẶT CÓ SẴN (Lưu vào /mnt/SDCARD/Data/apk):", opts_hdr_font, COLOR_TEXT);

        let mut cur_y = opts_y + ui.px(26);
        let opt_h = ui.px(48);
        let opt_title_font = 22;
        let opt_badge_font = 18;
        let opt_size_font = 20;

        for (idx, opt) in d.options.iter().enumerate().take(3) {
            let is_sel = !focus_shots && idx == sel_option;
            let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };

            look::round(ui, margin_x, cur_y, card_w, opt_h, ui.px(8), fill, 1.0);
            if is_sel {
                look::glow_round(ui, margin_x, cur_y, card_w, opt_h, ui.px(8), COLOR_GREEN, 0.85);
                look::outline(ui, margin_x, cur_y, card_w, opt_h, ui.px(8), ui.px(2), COLOR_GREEN, 1.0);
            } else {
                look::outline(ui, margin_x, cur_y, card_w, opt_h, ui.px(8), ui.px(1), COLOR_RAISED, 0.8);
            }

            // Kind badge
            let kw = ui.measure(&opt.kind, opt_badge_font) + ui.px(16);
            let badge_h = if ui.is_brick { ui.px(32) } else { ui.px(28) };
            let badge_y = cur_y + (opt_h - badge_h) / 2;
            look::round(ui, margin_x + ui.px(10), badge_y, kw, badge_h, ui.px(6), COLOR_SURFACE, 1.0);
            ui.text_center(margin_x + ui.px(10) + kw / 2, badge_y + ui.px(4), &opt.kind, opt_badge_font, COLOR_ACCENT);

            // Clean Title without size duplication
            let opt_text = clip_text(ui, &opt.title, opt_title_font, card_w - kw - ui.px(180));
            ui.text(margin_x + ui.px(18) + kw, cur_y + (opt_h - opt_title_font) / 2 - ui.px(1), &opt_text, opt_title_font, COLOR_TEXT);

            // Accurate Size badge
            let sw = ui.measure(&opt.size, opt_size_font) + ui.px(18);
            let sx = margin_x + card_w - sw - ui.px(12);
            look::round(ui, sx, badge_y, sw, badge_h, ui.px(6), COLOR_SURFACE, 1.0);
            ui.text_center(sx + sw / 2, badge_y + ui.px(4), &opt.size, opt_size_font, COLOR_YELLOW);

            cur_y += opt_h + ui.px(6);
        }

        // Per-file installation guide or game description note box (expanded vertical space)
        let foot_y = h - ui.px(56);
        let note_y = cur_y + ui.px(6);
        if note_y + ui.px(40) < foot_y {
            let note_box_h = foot_y - note_y - ui.px(8);
            look::round(ui, margin_x, note_y, card_w, note_box_h, ui.px(8), COLOR_SURFACE, 0.9);
            look::outline(ui, margin_x, note_y, card_w, note_box_h, ui.px(8), ui.px(1), COLOR_RAISED, 0.7);

            let active_opt = d.options.get(sel_option);
            let note_text = active_opt
                .and_then(|o| o.note.as_deref())
                .or(d.note.as_deref())
                .unwrap_or(d.description.as_str());

            let has_guide = active_opt.and_then(|o| o.note.as_deref()).is_some() || d.note.is_some();
            let note_label = if has_guide {
                "HƯỚNG DẪN CÀI ĐẶT / GHI CHÚ BẢN TẢI:"
            } else {
                "MÔ TẢ TRÒ CHƠI:"
            };

            let lbl_font = if ui.is_brick { 20 } else { 17 };
            let body_font = if ui.is_brick { 22 } else { 18 };
            ui.text(margin_x + ui.px(14), note_y + ui.px(8), note_label, lbl_font, COLOR_YELLOW);

            // Pill hint in the top-right corner to open full description modal
            let more_cap = "Xem đầy đủ";
            let kw_y = ui.measure("Y", 18).max(ui.px(16)) + ui.px(22);
            let cap_w = ui.measure(more_cap, lbl_font);
            let more_x = margin_x + card_w - kw_y - cap_w - ui.px(22);
            let cy_more = note_y + ui.px(18);
            let actual_kw = look::keycap(ui, more_x, cy_more, "Y", 18);
            ui.text(more_x + actual_kw + ui.px(8), cy_more - ui.px(lbl_font) * 52 / 100, more_cap, lbl_font, COLOR_TEXT);

            let max_text_w = card_w - ui.px(28);
            let line_h = if ui.is_brick { ui.px(26) } else { ui.px(22) };
            let max_lines = ((note_box_h - ui.px(38)) / line_h).max(1) as usize;
            let lines = wrap_text(ui, note_text, body_font, max_text_w, max_lines);
            let mut line_y = note_y + ui.px(36);
            for l in lines {
                ui.text(margin_x + ui.px(14), line_y, &l, body_font, COLOR_TEXT);
                line_y += line_h;
            }
        }

        // Bottom footer bar with pill buttons
        let hints = if focus_shots {
            vec![("◄ ►", "Ảnh"), ("A", "Phóng to"), ("▼", "Bản tải"), ("Y", "Mô tả"), ("B", "Quay lại")]
        } else {
            vec![("▲ ▼", "Chọn"), ("▲", "Ảnh"), ("A", "Tải về"), ("Y", "Mô tả"), ("B", "Quay lại")]
        };
        self.draw_footer_bar(ui, &hints, None);

        // Show full description modal overlay if active
        if show_desc_modal {
            self.draw_description_modal(ui, item, d, desc_scroll);
        }
    }

    fn draw_description_modal(&self, ui: &mut Ui, item: &AppItem, d: &AppDetail, scroll_offset: usize) {
        let (w, h) = (ui.w(), ui.h());
        ui.shade(85);

        let mw = if ui.is_brick { ui.px(940).min(w - ui.px(32)) } else { ui.px(800).min(w - ui.px(40)) };
        let mh = if ui.is_brick { ui.px(660).min(h - ui.px(48)) } else { ui.px(440).min(h - ui.px(32)) };
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_ACCENT, 0.8);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_ACCENT, 1.0);

        // Header
        let title_font = if ui.is_brick { 32 } else { 26 };
        let sub_font = if ui.is_brick { 22 } else { 18 };
        let t_clip = clip_text(ui, &item.title, title_font, mw - ui.px(80));
        ui.text(mx + ui.px(32), my + ui.px(22), &t_clip, title_font, COLOR_ACCENT);

        let dev_str = if d.developer.is_empty() { "APKVision" } else { &d.developer };
        let ver_str = if item.version.is_empty() { "Mới nhất" } else { &item.version };
        let sub = format!("Phiên bản: {}   •   Phát triển: {}", ver_str, dev_str);
        ui.text(mx + ui.px(32), my + ui.px(62), &clip_text(ui, &sub, sub_font, mw - ui.px(80)), sub_font, COLOR_DIM);

        look::line_h(ui, mx + ui.px(24), my + ui.px(96), mw - ui.px(48), COLOR_RAISED);

        // Content: structured specs + installation guide + full description
        let mut full_text = String::new();
        full_text.push_str("[THÔNG TIN CHI TIẾT]\n");
        full_text.push_str(&format!("Phiên bản: {}\n", ver_str));
        full_text.push_str(&format!("Phát triển: {}\n", dev_str));
        if !d.category.is_empty() && !d.specs.iter().any(|(k, _)| k.eq_ignore_ascii_case("Category")) {
            full_text.push_str(&format!("Thể loại: {}\n", d.category));
        }
        for (k, v) in &d.specs {
            full_text.push_str(&format!("{}: {}\n", k, v));
        }
        full_text.push('\n');

        if let Some(n) = &d.note {
            if !n.is_empty() {
                full_text.push_str("[HƯỚNG DẪN CÀI ĐẶT & GHI CHÚ]\n");
                full_text.push_str(n);
                full_text.push_str("\n\n");
            }
        }
        if !d.description.is_empty() {
            full_text.push_str("[MÔ TẢ CHI TIẾT TRÒ CHƠI]\n");
            full_text.push_str(&d.description);
        } else {
            full_text.push_str("Không có thông tin mô tả chi tiết cho trò chơi này.");
        }

        let body_font = if ui.is_brick { 22 } else { 20 };
        let line_h = if ui.is_brick { ui.px(28) } else { ui.px(25) };
        let inner_w = mw - ui.px(76);
        let all_lines = wrap_text(ui, &full_text, body_font, inner_w, 1000);

        let content_y = my + ui.px(108);
        let bottom_bar_h = ui.px(54);
        let content_h = mh - (content_y - my) - bottom_bar_h;
        let visible_lines = (content_h / line_h).max(1) as usize;

        let max_scroll = all_lines.len().saturating_sub(visible_lines);
        let start = scroll_offset.min(max_scroll);

        let mut ly = content_y;
        for line in all_lines.iter().skip(start).take(visible_lines) {
            let color = if line.starts_with('[') && line.ends_with(']') {
                COLOR_YELLOW
            } else {
                COLOR_TEXT
            };
            ui.text(mx + ui.px(32), ly, line, body_font, color);
            ly += line_h;
        }

        // Scrollbar if needed
        if all_lines.len() > visible_lines {
            look::scrollbar(ui, mx + mw - ui.px(18), content_y, content_h, start, visible_lines, all_lines.len());
        }

        // Modal footer hints
        let bar_y = my + mh - bottom_bar_h;
        look::line_h(ui, mx, bar_y, mw, COLOR_RAISED);
        let cy = bar_y + bottom_bar_h / 2;

        let mut hx = mx + ui.px(32);
        let modal_hints = [("▲ ▼", "Cuộn trang"), ("B / Y / A", "Đóng mô tả")];
        for (k, l) in modal_hints {
            let kw = look::keycap(ui, hx, cy, k, 20);
            hx += kw + ui.px(8);
            ui.text(hx, cy - ui.px(22) * 52 / 100, l, 22, COLOR_DIM);
            hx += ui.measure(l, 22) + ui.px(24);
        }

        if all_lines.len() > visible_lines {
            let pct = format!("Dòng {}/{}", start + 1, all_lines.len());
            let pw = ui.measure(&pct, 18);
            ui.text(mx + mw - pw - ui.px(32), cy - ui.px(18) * 52 / 100, &pct, 18, COLOR_YELLOW);
        }
    }

    fn draw_fullscreen_screenshot(&self, ui: &mut Ui, item: &AppItem, d: &AppDetail, img_idx: usize) {
        let (w, h) = (ui.w(), ui.h());
        ui.background();

        let bar_h = ui.px(56);
        let view_h = h - bar_h;
        let num_shots = d.screenshots.len().min(4);

        if let Some(su) = d.screenshots.get(img_idx) {
            let full_key = format!("{}_full", su);
            if let Some(cached_shot) = self.images.get(&full_key).or_else(|| self.images.get(su)) {
                // Stretch to fit screen while strictly keeping aspect ratio, with analog zoom & pan
                ui.draw_image_fitted(cached_shot, 0, 0, w, view_h, self.view_zoom, self.view_pan_x, self.view_pan_y);
            } else {
                self.draw_loading_indicator(ui, w / 2, view_h / 2, "Đang tải ảnh chụp màn hình", COLOR_ACCENT);
            }
        }

        // Bottom control bar with pill button hints
        let zoom_badge = if self.view_zoom > 1.05 {
            format!("{:.1}x", self.view_zoom)
        } else {
            "1.0x".to_string()
        };
        let r_info = format!("Ảnh {}/{} • Zoom: {}", img_idx + 1, num_shots, zoom_badge);

        let hints = if self.view_zoom > 1.05 {
            vec![("▲ ▼ ◄ ►", "Di chuyển"), ("X / Y", "Zoom"), ("SELECT", "1.0x"), ("B", "Đóng")]
        } else {
            vec![("X", "Zoom"), ("◄ ►", "Đổi ảnh"), ("B / A", "Đóng")]
        };
        self.draw_footer_bar(ui, &hints, Some((&r_info, COLOR_ACCENT)));
    }

    fn draw_confirm_modal(&self, ui: &mut Ui, item_title: &str, option_title: &str, file_name: &str, size_str: &str) {
        let (w, h) = (ui.w(), ui.h());
        ui.shade(85);

        let mw = ui.px(820).min(w - ui.px(40));
        let title_font = 30;
        let body_font = 22;
        let line_h = ui.px(32);
        let inner_w = mw - ui.px(72);

        let mut rows: Vec<(String, Rgb)> = Vec::new();
        for l in wrap_text(ui, &format!("Ứng dụng: {}", item_title), body_font, inner_w, 2) {
            rows.push((l, COLOR_TEXT));
        }
        for l in wrap_text(ui, &format!("Bản tải: {}", option_title), body_font, inner_w, 2) {
            rows.push((l, COLOR_DIM));
        }
        for l in wrap_text(ui, &format!("Tên file: {}", file_name), body_font, inner_w, 2) {
            rows.push((l, COLOR_YELLOW));
        }
        let mode_lbl = if self.settings.max_concurrent_files <= 1 {
            "Hàng đợi".to_string()
        } else {
            format!("{} file song song", self.settings.max_concurrent_files)
        };
        rows.push((format!("Dung lượng: {}  •  {}, {} luồng/file", size_str, mode_lbl, self.settings.download_threads), COLOR_GREEN));
        for l in wrap_text(ui, &format!("Lưu vào: /mnt/SDCARD/Data/apk/{}", file_name), body_font - 2, inner_w, 2) {
            rows.push((l, COLOR_DIM));
        }

        let mh = (ui.px(164) + rows.len() as i32 * line_h).min(h - ui.px(40));
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_ACCENT, 0.7);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_ACCENT, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(26), "XÁC NHẬN TẢI VỀ MÁY TRIMUI", title_font, COLOR_ACCENT);

        let mut ly = my + ui.px(76);
        let max_ly = my + mh - ui.px(80);
        for (line, color) in rows {
            if ly + line_h > max_ly {
                break;
            }
            ui.text(mx + ui.px(36), ly, &line, body_font, color);
            ly += line_h;
        }

        // Action buttons with keycap pills
        let btn_y = my + mh - ui.px(68);
        let btn_h = ui.px(46);
        let btn_font = 22;

        let start_w = ui.px(270);
        look::round(ui, mx + ui.px(36), btn_y, start_w, btn_h, ui.px(8), COLOR_GREEN, 1.0);
        let cy_btn = btn_y + btn_h / 2;
        let kw_a = look::keycap(ui, mx + ui.px(54), cy_btn, "A", 18);
        ui.text(mx + ui.px(54) + kw_a + ui.px(12), cy_btn - ui.px(btn_font) * 52 / 100, "BẮT ĐẦU TẢI", btn_font, COLOR_INK);

        let cancel_w = ui.px(210);
        let cancel_x = mx + mw - ui.px(36) - cancel_w;
        look::round(ui, cancel_x, btn_y, cancel_w, btn_h, ui.px(8), COLOR_RAISED, 1.0);
        let kw_b = look::keycap(ui, cancel_x + ui.px(24), cy_btn, "B", 18);
        ui.text(cancel_x + ui.px(24) + kw_b + ui.px(12), cy_btn - ui.px(btn_font) * 52 / 100, "HỦY BỎ", btn_font, COLOR_TEXT);
    }

    fn draw_downloading_modal(&self, ui: &mut Ui, item_title: &str, file_name: &str, p: &DownloadProgress) {
        let (w, h) = (ui.w(), ui.h());
        ui.shade(85);

        let mw = ui.px(820).min(w - ui.px(40));
        let title_font = 30;
        let body_font = 22;
        let line_h = ui.px(30);
        let inner_w = mw - ui.px(72);

        let title_lines = wrap_text(ui, item_title, body_font, inner_w, 2);
        let file_lines = wrap_text(ui, file_name, body_font - 1, inner_w, 2);
        let text_rows = (title_lines.len() + file_lines.len()) as i32;

        let mh = (ui.px(240) + text_rows * line_h).min(h - ui.px(40));
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_GREEN, 0.6);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_GREEN, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(28), "ĐANG TẢI VỀ /mnt/SDCARD/Data/apk...", title_font, COLOR_GREEN);

        let mut ly = my + ui.px(76);
        for l in &title_lines {
            ui.text(mx + ui.px(36), ly, l, body_font, COLOR_TEXT);
            ly += line_h;
        }
        for l in &file_lines {
            ui.text(mx + ui.px(36), ly, l, body_font - 1, COLOR_DIM);
            ly += line_h;
        }

        // Progress Bar
        let pb_x = mx + ui.px(36);
        let pb_y = ly + ui.px(10);
        let pb_w = mw - ui.px(72);
        let pb_h = ui.px(28);

        look::round(ui, pb_x, pb_y, pb_w, pb_h, ui.px(6), COLOR_RAISED, 1.0);

        let fill_w = ((pb_w as f32) * p.percent).round() as i32;
        if fill_w > 0 {
            look::round(ui, pb_x, pb_y, fill_w, pb_h, ui.px(6), COLOR_GREEN, 1.0);
            look::glow_round(ui, pb_x, pb_y, fill_w, pb_h, ui.px(6), COLOR_GREEN, 0.8);
        }

        // Stats with exact human-readable units (KB, MB, GB)
        let dl_str = format_bytes(p.downloaded);
        let tot_str = if p.total > 0 { format_bytes(p.total) } else { "Đang tính...".into() };
        let speed_str = format!("{}/s", format_bytes(p.speed));

        let stats_str = if p.total > 0 {
            format!("{} / {} ({:.0}%)   •   {}   •   {} luồng", dl_str, tot_str, p.percent * 100.0, speed_str, self.settings.download_threads)
        } else {
            format!("{} đã tải   •   {}", dl_str, speed_str)
        };
        ui.text(mx + ui.px(36), pb_y + pb_h + ui.px(16), &stats_str, 22, COLOR_YELLOW);

        // Cancel hint using keycap pills
        let cy_hint = my + mh - ui.px(34);
        let lbl_font = 20;
        let kw_b = ui.measure("B", 18).max(ui.px(16)) + ui.px(22);
        let kw_m = ui.measure("MENU", 18).max(ui.px(16)) + ui.px(22);
        let total_hint_w = kw_b + ui.measure("/", lbl_font) + kw_m + ui.measure("Hủy tải về", lbl_font) + ui.px(28);
        let mut hx = (w - total_hint_w) / 2;
        hx += look::keycap(ui, hx, cy_hint, "B", 18) + ui.px(6);
        ui.text(hx, cy_hint - ui.px(lbl_font) * 52 / 100, "/", lbl_font, COLOR_DIM);
        hx += ui.measure("/", lbl_font) + ui.px(6);
        hx += look::keycap(ui, hx, cy_hint, "MENU", 18) + ui.px(10);
        ui.text(hx, cy_hint - ui.px(lbl_font) * 52 / 100, "Hủy tải về", lbl_font, COLOR_DIM);
    }

    fn draw_settings_modal(&self, ui: &mut Ui, sel_row: usize) {
        let (w, h) = (ui.w(), ui.h());
        ui.shade(85);

        let mw = ui.px(820).min(w - ui.px(40));
        let title_font = 30;
        let body_font = 22;
        let inner_w = mw - ui.px(72);

        let desc = "Thoát app vẫn tải nền và giữ máy chạy khi tắt màn cho đến khi tải xong hết.";
        let desc_lines = wrap_text(ui, desc, 20, inner_w, 3);
        let mh = ui.px(336) + desc_lines.len() as i32 * ui.px(28);
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_ACCENT, 0.7);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_ACCENT, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(26), "CÀI ĐẶT TẢI XUỐNG", title_font, COLOR_ACCENT);
        look::line_h(ui, mx + ui.px(28), my + ui.px(70), mw - ui.px(56), COLOR_RAISED);

        let row_x = mx + ui.px(36);
        let row_w = mw - ui.px(72);
        let row_h = ui.px(54);

        // Row 0: Concurrent files vs Queue
        let r0_y = my + ui.px(88);
        let r0_sel = sel_row == 0;
        look::round(ui, row_x, r0_y, row_w, row_h, ui.px(10), if r0_sel { COLOR_RAISED } else { COLOR_SURFACE }, 1.0);
        look::outline(ui, row_x, r0_y, row_w, row_h, ui.px(10), ui.px(if r0_sel { 2 } else { 1 }), if r0_sel { COLOR_GREEN } else { COLOR_RAISED }, 1.0);
        ui.text(row_x + ui.px(20), r0_y + (row_h - ui.px(body_font)) / 2, "Chế độ tải nhiều file", body_font, COLOR_TEXT);
        let mode_val = if self.settings.max_concurrent_files <= 1 {
            "◄  Theo hàng đợi (1)  ►".to_string()
        } else {
            format!("◄  Song song {} file  ►", self.settings.max_concurrent_files)
        };
        let mvw = ui.measure(&mode_val, body_font);
        ui.text(row_x + row_w - mvw - ui.px(20), r0_y + (row_h - ui.px(body_font)) / 2, &mode_val, body_font, if r0_sel { COLOR_GREEN } else { COLOR_DIM });

        // Row 1: Threads per file
        let r1_y = r0_y + row_h + ui.px(12);
        let r1_sel = sel_row == 1;
        look::round(ui, row_x, r1_y, row_w, row_h, ui.px(10), if r1_sel { COLOR_RAISED } else { COLOR_SURFACE }, 1.0);
        look::outline(ui, row_x, r1_y, row_w, row_h, ui.px(10), ui.px(if r1_sel { 2 } else { 1 }), if r1_sel { COLOR_GREEN } else { COLOR_RAISED }, 1.0);
        ui.text(row_x + ui.px(20), r1_y + (row_h - ui.px(body_font)) / 2, "Số luồng tăng tốc mỗi file", body_font, COLOR_TEXT);
        let thr_val = format!("◄  {} luồng  ►", self.settings.download_threads);
        let tvw = ui.measure(&thr_val, body_font);
        ui.text(row_x + row_w - tvw - ui.px(20), r1_y + (row_h - ui.px(body_font)) / 2, &thr_val, body_font, if r1_sel { COLOR_GREEN } else { COLOR_DIM });

        let mut ly = r1_y + row_h + ui.px(18);
        for l in desc_lines {
            ui.text(mx + ui.px(36), ly, &l, 20, COLOR_DIM);
            ly += ui.px(28);
        }

        // Modal footer bar
        let bar_h = ui.px(54);
        let bar_y = my + mh - bar_h;
        look::line_h(ui, mx, bar_y, mw, COLOR_RAISED);
        let cy = bar_y + bar_h / 2;
        let mut hx = mx + ui.px(36);
        for (k, lbl) in [("▲ ▼", "Chọn mục"), ("◄ ►", "Thay đổi"), ("A / B", "Lưu & Đóng")] {
            let kw = look::keycap(ui, hx, cy, k, 20);
            hx += kw + ui.px(8);
            ui.text(hx, cy - ui.px(22) * 52 / 100, lbl, 22, COLOR_DIM);
            hx += ui.measure(lbl, 22) + ui.px(22);
        }
    }

    fn draw_message_dialog(&self, ui: &mut Ui, title: &str, message: &str, is_error: bool) {
        let (w, h) = (ui.w(), ui.h());
        ui.shade(85);

        let mw = ui.px(780).min(w - ui.px(40));
        let title_font = 30;
        let body_font = 24;
        let line_h = ui.px(34);
        let inner_w = mw - ui.px(72);

        let wrapped_lines = wrap_text(ui, message, body_font, inner_w, 10);
        let mh = (ui.px(164) + wrapped_lines.len().max(1) as i32 * line_h).min(h - ui.px(48));
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        let border_c = if is_error { COLOR_RED } else { COLOR_GREEN };

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), border_c, 0.6);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), border_c, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(28), &clip_text(ui, title, title_font, inner_w), title_font, border_c);

        let mut line_y = my + ui.px(78);
        let max_y = my + mh - ui.px(78);
        for line in wrapped_lines {
            if line_y + line_h > max_y {
                break;
            }
            ui.text(mx + ui.px(36), line_y, &line, body_font, COLOR_TEXT);
            line_y += line_h;
        }

        let btn_y = my + mh - ui.px(66);
        let btn_w = ui.px(210);
        let btn_h = ui.px(46);
        let btn_x = mx + (mw - btn_w) / 2;
        look::round(ui, btn_x, btn_y, btn_w, btn_h, ui.px(8), border_c, 1.0);
        let cy_btn = btn_y + btn_h / 2;
        let kw = look::keycap(ui, btn_x + ui.px(36), cy_btn, "A", 18);
        ui.text(btn_x + ui.px(36) + kw + ui.px(14), cy_btn - ui.px(22) * 52 / 100, "ĐÓNG", 22, COLOR_INK);
    }

    fn draw_footer_bar(&self, ui: &mut Ui, hints: &[(&str, &str)], right_text: Option<(&str, Rgb)>) {
        let (w, h) = (ui.w(), ui.h());
        let bar_h = ui.px(56);
        let cy = h - bar_h / 2;

        look::round(ui, 0, h - bar_h, w, bar_h, 0, COLOR_SURFACE, 1.0);
        look::line_h(ui, 0, h - bar_h, w, COLOR_RAISED);

        let key_font = 20;
        let label_font = 22;

        let mut right_limit = w - ui.px(20);
        if let Some((r_text, r_color)) = right_text {
            let rw = ui.measure(r_text, 20);
            let rx = w - rw - ui.px(20);
            ui.text(rx, cy - ui.px(20) * 52 / 100, r_text, 20, r_color);
            right_limit = rx - ui.px(14);
        }

        let mut x = ui.px(20);
        for (key, label) in hints {
            let kw = if !key.is_empty() {
                look::keycap(ui, x, cy, key, key_font)
            } else {
                0
            };
            let lw = ui.measure(label, label_font);
            if x + kw + lw + ui.px(8) > right_limit {
                break;
            }
            if !key.is_empty() {
                x += kw + ui.px(8);
            }
            ui.text(x, cy - ui.px(label_font) * 52 / 100, label, label_font, COLOR_DIM);
            x += lw + ui.px(18);
        }
    }

    fn draw_footer(&self, ui: &mut Ui) {
        let toggle_label = self.source.next().name();

        let hints = match self.tab {
            CategoryTab::Downloads => {
                vec![
                    ("A", "Hủy/Thử lại"),
                    ("X", "Xóa"),
                    ("Y", "Dọn xong"),
                    ("START", "Cài đặt"),
                    ("B", "Thoát"),
                ]
            }
            CategoryTab::Downloaded => {
                vec![
                    ("A", "Chi tiết"),
                    ("START", "Cài đặt"),
                    ("L1/R1", "Tab"),
                    ("B", "Thoát"),
                ]
            }
            _ => {
                vec![
                    ("A", "Mở"),
                    ("X", "Tìm"),
                    ("SELECT", toggle_label),
                    ("START", "Cài đặt"),
                    ("L1/R1", "Tab"),
                    ("B", "Thoát"),
                ]
            }
        };

        let p_str = format!("{} mục (Tr.{}) • {}", self.items.len(), self.page, self.source.name());
        let right_color = self.source.color();
        let phase = (self.t0.elapsed().as_millis() / 33) as usize;
        let more_str = format!("Đang tải thêm trang{}", ".".repeat((phase / 12) % 4));
        let right_info = if self.loading_more {
            Some((more_str.as_str(), COLOR_YELLOW))
        } else if !self.items.is_empty() && !matches!(self.tab, CategoryTab::Downloaded | CategoryTab::Downloads) {
            Some((p_str.as_str(), right_color))
        } else {
            None
        };

        self.draw_footer_bar(ui, &hints, right_info);
    }

    fn draw_loading_indicator(&self, ui: &mut Ui, cx: i32, cy: i32, label: &str, color: Rgb) {
        let phase = (self.t0.elapsed().as_millis() / 33) as i32;
        let dots = ".".repeat(((phase / 12) % 4) as usize);
        let msg = format!("{}{}", label, dots);

        // Card container + animated progress slider inspired by apk-installer
        let box_w = (ui.measure(label, 24) + ui.px(120)).clamp(ui.px(380), ui.w() - ui.px(80));
        let box_h = ui.px(110);
        let bx = cx - box_w / 2;
        let by = cy - box_h / 2;

        look::round(ui, bx, by, box_w, box_h, ui.px(14), COLOR_SURFACE, 0.95);
        look::outline(ui, bx, by, box_w, box_h, ui.px(14), ui.px(1), color, 0.7);

        ui.text_center(cx, by + ui.px(24), &msg, 24, COLOR_TEXT);

        let bar_w = box_w - ui.px(64);
        let bar_h = ui.px(10);
        let bar_x = cx - bar_w / 2;
        let bar_y = by + ui.px(68);
        look::round(ui, bar_x, bar_y, bar_w, bar_h, ui.px(5), COLOR_RAISED, 1.0);

        let seg_w = (bar_w / 3).max(ui.px(48));
        let travel = (bar_w - seg_w).max(1);
        let t = ((phase % 60) as f32 / 30.0 - 1.0).abs(); // 0..1..0 ping-pong
        let seg_x = bar_x + ((travel as f32) * t).round() as i32;
        look::round(ui, seg_x, bar_y, seg_w, bar_h, ui.px(5), color, 1.0);
        look::glow_round(ui, seg_x, bar_y, seg_w, bar_h, ui.px(5), color, 0.75);
    }
}

fn clip_text(ui: &Ui, s: &str, size: i32, max_w: i32) -> String {
    if ui.measure(s, size) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        out.push(c);
        if ui.measure(&format!("{}...", out), size) > max_w {
            out.pop();
            break;
        }
    }
    format!("{}...", out)
}

fn wrap_text(ui: &Ui, s: &str, size: i32, max_w: i32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in s.lines() {
        let trimmed = paragraph.trim();
        if trimmed.is_empty() {
            if !lines.is_empty() && lines.len() < max_lines {
                lines.push(String::new());
            }
            continue;
        }
        let mut cur_line = String::new();
        for word in trimmed.split_whitespace() {
            let test = if cur_line.is_empty() { word.to_string() } else { format!("{} {}", cur_line, word) };
            if ui.measure(&test, size) <= max_w {
                cur_line = test;
            } else {
                if !cur_line.is_empty() {
                    lines.push(std::mem::take(&mut cur_line));
                    if lines.len() >= max_lines {
                        return lines;
                    }
                }
                cur_line = word.to_string();
            }
        }
        if !cur_line.is_empty() {
            lines.push(cur_line);
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    lines
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn write_ppm(screen: &Screen, path: &str) {
    let off = screen.channel_offsets();
    let mut data = format!("P6 {} {} 255\n", screen.width, screen.height).into_bytes();
    for p in &screen.canvas {
        data.extend_from_slice(&[(p >> off[0]) as u8, (p >> off[1]) as u8, (p >> off[2]) as u8]);
    }
    let _ = std::fs::write(path, data);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--daemon") {
        dl_manager::run_daemon();
        return;
    }
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());

    let preview_out = value("--preview");
    let preview_detail = value("--preview-detail");
    let generate_demo = value("--generate-demo");
    let preview_brick = args.iter().any(|a| a == "--brick");

    let inbox_path = value("--inbox")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if Path::new("/mnt/SDCARD/Data/apk").exists() || Path::new("/mnt/SDCARD").exists() {
                PathBuf::from("/mnt/SDCARD/Data/apk")
            } else {
                PathBuf::from("./Data/apk")
            }
        });

    let _ = std::fs::create_dir_all(&inbox_path);

    let screen = if preview_out.is_some() || preview_detail.is_some() || generate_demo.is_some() {
        if preview_brick {
            Screen::offscreen(1024, 768)
        } else {
            Screen::offscreen(1280, 720)
        }
    } else {
        match Screen::open() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Display fallback: {}", e);
                Screen::offscreen(1280, 720)
            }
        }
    };

    let mut ui = match Ui::new(screen) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("Failed to initialize Ui: {}", e);
            return;
        }
    };

    let (tx, rx) = channel();
    let mut pads = Pads::scan();
    let mut app = App::new(inbox_path, tx, rx);

    if let Some(out_path) = preview_out {
        app.items = vec![
            AppItem {
                id: "1".into(),
                title: "Darkwatch".into(),
                version: "v3.7".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/darkwatch-135941/".into(),
                icon_url: None,
            },
            AppItem {
                id: "2".into(),
                title: "Hollow Knight: Silksong".into(),
                version: "v1.2.0 + MOD Menu".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/hollow-knight-silksong-130787/".into(),
                icon_url: None,
            },
            AppItem {
                id: "3".into(),
                title: "GTA: San Andreas – Definitive".into(),
                version: "v1.84".into(),
                edition: "Original".into(),
                url: "https://apkvision.org/games/action/gta-san-andreas-definitive-115251/".into(),
                icon_url: None,
            },
            AppItem {
                id: "4".into(),
                title: "Hearts of Iron IV".into(),
                version: "v1.1".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/hearts-of-iron-iv-135872/".into(),
                icon_url: None,
            },
        ];
        app.draw(&mut ui);
        write_ppm(&ui.screen, &out_path);
        println!("Preview saved to {}", out_path);
        return;
    }

    if let Some(out_path) = preview_detail {
        let item = AppItem {
            id: "1".into(),
            title: "Darkwatch".into(),
            version: "v3.7".into(),
            edition: "Full Port".into(),
            url: "https://apkvision.org/games/action/darkwatch-135941/".into(),
            icon_url: None,
        };
        let detail = AppDetail {
            title: "Darkwatch".into(),
            version: "v3.7".into(),
            developer: "High Moon Studios".into(),
            category: "Android Port".into(),
            specs: vec![],
            description: "Darkwatch is a supernatural first-person shooter combining the Wild West with gothic horror and vampires.".into(),
            note: Some("Installation Guide: 1. Download & install Darkwatch APK. 2. Extract Data archive to get .iso (~7.83 GB). 3. Tap IMPORTAR JOGO in launcher.".into()),
            icon_url: None,
            screenshots: vec![
                "mock_shot_1".into(),
                "mock_shot_2".into(),
                "mock_shot_3".into(),
                "mock_shot_4".into(),
            ],
            options: vec![
                DownloadOption {
                    title: "Download APK v3.7 (Full)".into(),
                    kind: "APK".into(),
                    size: "51.91 MB".into(),
                    size_bytes: 54431662,
                    note: Some("Bản cài đặt APK chính thức v3.7, tương thích ARM64 và phím ảo màn hình cảm ứng.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-apk/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-v3.7.apk".into()),
                },
                DownloadOption {
                    title: "Download Game Data ISO Archive".into(),
                    kind: "DATA/OBB".into(),
                    size: "7.83 GB".into(),
                    size_bytes: 8407421747,
                    note: Some("Giải nén Darkwatch-Data.rar để lấy file .iso (~7.83 GB), mở game chọn IMPORTAR JOGO để nạp data.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-data/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-Data.rar".into()),
                },
                DownloadOption {
                    title: "Download Touch Controls Patch".into(),
                    kind: "MOD APK".into(),
                    size: "12.4 MB".into(),
                    size_bytes: 13002342,
                    note: Some("Bản vá bổ sung cấu hình tay cầm và tối ưu hóa nút bấm cho máy cầm tay Linux / TrimUI.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-mod/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-TouchFix.apk".into()),
                },
            ],
        };
        app.mode = ScreenMode::Detail {
            item,
            detail: Some(detail),
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: false,
            fullscreen_shot: false,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: false,
        };
        app.draw(&mut ui);
        write_ppm(&ui.screen, &out_path);
        println!("Detail preview saved to {}", out_path);
        return;
    }

    if let Some(demo_dir) = generate_demo {
        let _ = std::fs::create_dir_all(&demo_dir);
        let mut frame_idx = 0;

        let icon_img = crate::kit::png::decode(include_bytes!("../assets/icon.png"))
            .map(|im| im.resized(72, 72));
        if let Some(ic) = icon_img {
            app.images.insert("darkwatch_icon".into(), ic);
        }

        // Generate 4 mock screenshots with distinct colors & lighting
        for s in 1..=4 {
            let (w, h) = (960, 540);
            let mut rgba = vec![0u8; w * h * 4];
            for y in 0..h {
                let ty = y as f32 / h as f32;
                for x in 0..w {
                    let tx = x as f32 / w as f32;
                    let (r, g, b) = match s {
                        1 => ( (25.0 + 90.0 * (1.0 - ty) + 35.0 * tx) as u8, (15.0 + 20.0 * ty) as u8, (35.0 + 60.0 * ty) as u8 ),
                        2 => ( (45.0 + 130.0 * (1.0 - ty)) as u8, (25.0 + 30.0 * tx) as u8, 25 ),
                        3 => ( 25, (35.0 + 80.0 * ty) as u8, (70.0 + 90.0 * (1.0 - tx)) as u8 ),
                        _ => ( (80.0 * tx) as u8, (35.0 + 50.0 * ty) as u8, (90.0 + 50.0 * (1.0 - ty)) as u8 ),
                    };
                    let o = (y * w + x) * 4;
                    rgba[o] = r; rgba[o + 1] = g; rgba[o + 2] = b; rgba[o + 3] = 255;
                }
            }
            let full = Image { w, h, rgba };
            let thumb = full.resized(280, 158);
            app.images.insert(format!("shot_{}", s), full.clone());
            app.images.insert(format!("shot_{}_full", s), full);
            app.images.insert(format!("shot_{}_thumb", s), thumb);
        }

        let item = AppItem {
            id: "1".into(),
            title: "Darkwatch".into(),
            version: "v3.7".into(),
            edition: "Full Port".into(),
            url: "https://apkvision.org/games/action/darkwatch-135941/".into(),
            icon_url: Some("darkwatch_icon".into()),
        };
        let detail = AppDetail {
            title: "Darkwatch".into(),
            version: "v3.7".into(),
            developer: "High Moon Studios".into(),
            category: "Android Port".into(),
            specs: vec![],
            description: "Darkwatch is a supernatural first-person shooter combining the Wild West with gothic horror.".into(),
            note: Some("Installation Guide: 1. Download Darkwatch APK. 2. Extract Data ISO (~7.83 GB). 3. Import in-app to play.".into()),
            icon_url: Some("darkwatch_icon".into()),
            screenshots: vec!["shot_1".into(), "shot_2".into(), "shot_3".into(), "shot_4".into()],
            options: vec![
                DownloadOption {
                    title: "Download APK v3.7 (Full)".into(),
                    kind: "APK".into(),
                    size: "51.91 MB".into(),
                    size_bytes: 54431662,
                    note: Some("Bản cài đặt APK v3.7 hoàn chỉnh, tự động tối ưu hóa màn hình và cảm ứng.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-apk/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-Android-v3.7-full-apkvision.apk".into()),
                },
                DownloadOption {
                    title: "Download Game Data ISO Archive".into(),
                    kind: "DATA/OBB".into(),
                    size: "7.83 GB".into(),
                    size_bytes: 8407421747,
                    note: Some("Tải file nén chứa bộ game ISO đầy đủ, giải nén và nạp trực tiếp qua nút IMPORTAR JOGO.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-data/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-Data.rar".into()),
                },
                DownloadOption {
                    title: "Download Touch Controls Patch".into(),
                    kind: "MOD APK".into(),
                    size: "12.4 MB".into(),
                    size_bytes: 13002342,
                    note: Some("Bản vá điều khiển tùy chỉnh, hỗ trợ cấu hình mapping gamepad TrimUI mượt mà.".into()),
                    page_url: "https://apkvision.org/games/action/darkwatch-135941/download/v3.7-mod/".into(),
                    direct_url: None,
                    filename: Some("Darkwatch-TouchFix.apk".into()),
                },
            ],
        };

        app.items = vec![
            item.clone(),
            AppItem {
                id: "2".into(),
                title: "Hollow Knight: Silksong".into(),
                version: "v1.2.0 + MOD Menu".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/hollow-knight-silksong-130787/".into(),
                icon_url: None,
            },
            AppItem {
                id: "3".into(),
                title: "GTA: San Andreas – Definitive".into(),
                version: "v1.84".into(),
                edition: "Original".into(),
                url: "https://apkvision.org/games/action/gta-san-andreas-definitive-115251/".into(),
                icon_url: None,
            },
            AppItem {
                id: "4".into(),
                title: "Hearts of Iron IV".into(),
                version: "v1.1".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/hearts-of-iron-iv-135872/".into(),
                icon_url: None,
            },
        ];

        let mut save_frame = |app: &mut App, ui: &mut Ui, count: usize| {
            for _ in 0..count {
                app.draw(ui);
                let fp = format!("{}/frame_{:04}.ppm", demo_dir, frame_idx);
                write_ppm(&ui.screen, &fp);
                frame_idx += 1;
            }
        };

        // Scene 1: Catalog
        app.mode = ScreenMode::Catalog;
        app.tab = CategoryTab::Games;
        app.sel_idx = 0;
        app.page = 1;
        save_frame(&mut app, &mut ui, 10);

        app.sel_idx = 1;
        save_frame(&mut app, &mut ui, 6);

        app.sel_idx = 2;
        save_frame(&mut app, &mut ui, 6);

        app.sel_idx = 3;
        save_frame(&mut app, &mut ui, 6);

        // Lazy load next page demonstration:
        app.loading_more = true;
        save_frame(&mut app, &mut ui, 8);

        app.items.extend(vec![
            AppItem {
                id: "5".into(),
                title: "Dragon Ball: Raging Blast 2".into(),
                version: "v2.0".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/db-raging-blast-2/".into(),
                icon_url: None,
            },
            AppItem {
                id: "6".into(),
                title: "Midnight Club 3: DUB Edition".into(),
                version: "v1.0.4".into(),
                edition: "Remix".into(),
                url: "https://apkvision.org/ports/midnight-club-3-dub-edition-remix-132049/".into(),
                icon_url: None,
            },
            AppItem {
                id: "7".into(),
                title: "Sonic Adventure 2".into(),
                version: "v1.1".into(),
                edition: "Port".into(),
                url: "https://apkvision.org/ports/sonic-adventure-2/".into(),
                icon_url: None,
            },
            AppItem {
                id: "8".into(),
                title: "Need for Speed: Most Wanted".into(),
                version: "v1.3.128".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/racing/nfs-most-wanted/".into(),
                icon_url: None,
            },
        ]);
        app.page = 2;
        app.loading_more = false;
        app.sel_idx = 4;
        save_frame(&mut app, &mut ui, 12);

        // Scroll back to Darkwatch to enter detail
        app.sel_idx = 0;
        app.scroll_offset = 0;
        save_frame(&mut app, &mut ui, 8);

        // Scene 2: Detail View
        app.mode = ScreenMode::Detail {
            item: item.clone(),
            detail: Some(detail.clone()),
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: false,
            fullscreen_shot: false,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: false,
        };
        save_frame(&mut app, &mut ui, 16);

        // Scene 3: Screenshot Gallery
        if let ScreenMode::Detail { focus_shots, .. } = &mut app.mode {
            *focus_shots = true;
        }
        save_frame(&mut app, &mut ui, 8);

        if let ScreenMode::Detail { sel_screenshot, .. } = &mut app.mode {
            *sel_screenshot = 1;
        }
        save_frame(&mut app, &mut ui, 8);

        // Scene 4: Fullscreen Screenshot 1 (Default Fit Aspect Ratio)
        if let ScreenMode::Detail { fullscreen_shot, .. } = &mut app.mode {
            *fullscreen_shot = true;
        }
        app.view_zoom = 1.0;
        app.view_pan_x = 0.0;
        app.view_pan_y = 0.0;
        save_frame(&mut app, &mut ui, 10);

        // Analog Zoom in to 1.8x
        app.view_zoom = 1.8;
        save_frame(&mut app, &mut ui, 8);

        // Analog Pan left & right
        app.view_pan_x = 120.0;
        save_frame(&mut app, &mut ui, 6);
        app.view_pan_x = -120.0;
        save_frame(&mut app, &mut ui, 6);
        app.view_pan_x = 0.0;
        app.view_zoom = 1.0;

        // Fullscreen Screenshot 2
        if let ScreenMode::Detail { sel_screenshot, .. } = &mut app.mode {
            *sel_screenshot = 2;
        }
        save_frame(&mut app, &mut ui, 12);

        // Return to Detail
        if let ScreenMode::Detail { fullscreen_shot, focus_shots, .. } = &mut app.mode {
            *fullscreen_shot = false;
            *focus_shots = false;
        }
        save_frame(&mut app, &mut ui, 10);

        // Scene 5: Confirm Download Modal
        let opt0 = &detail.options[0];
        app.mode = ScreenMode::ConfirmDownload {
            item_title: item.title.clone(),
            option_title: opt0.title.clone(),
            direct_url: "https://dl.apkvision.org/darkwatch/Darkwatch-Android-v3.7-full-apkvision.apk".into(),
            file_name: opt0.filename.clone().unwrap(),
            size_str: opt0.size.clone(),
            size_bytes: opt0.size_bytes,
        };
        save_frame(&mut app, &mut ui, 20);

        // Scene 6: Live Download Progress
        let total_b = opt0.size_bytes;
        for pct in [0.08, 0.22, 0.45, 0.68, 0.88, 1.0] {
            let dl = (total_b as f64 * pct) as u64;
            app.mode = ScreenMode::Downloading {
                item_title: item.title.clone(),
                file_name: opt0.filename.clone().unwrap(),
                progress: DownloadProgress {
                    file_name: opt0.filename.clone().unwrap(),
                    downloaded: dl,
                    total: total_b,
                    speed: 3_800_000,
                    percent: pct as f32,
                    done: pct >= 1.0,
                    error: None,
                },
                stop_signal: Arc::new(AtomicBool::new(false)),
            };
            save_frame(&mut app, &mut ui, 8);
        }

        // Scene 7: Download Complete
        app.mode = ScreenMode::Message {
            title: "Tải thành công!".into(),
            message: format!("File đã được lưu vào:\n/mnt/SDCARD/Data/apk/{}\n\nBạn có thể mở ứng dụng 'APK Installer' để cài đặt.", opt0.filename.as_ref().unwrap()),
            is_error: false,
        };
        save_frame(&mut app, &mut ui, 20);

        // Scene 8: Downloaded Tab
        app.tab = CategoryTab::Downloaded;
        app.mode = ScreenMode::Catalog;
        app.downloaded_files = vec![
            DownloadedFile {
                name: "Darkwatch-Android-v3.7-full-apkvision.apk".into(),
                path: PathBuf::from("/mnt/SDCARD/Data/apk/Darkwatch-Android-v3.7-full-apkvision.apk"),
                bytes: 54431662,
            },
            DownloadedFile {
                name: "HollowKnight-v1.2.0.apk".into(),
                path: PathBuf::from("/mnt/SDCARD/Data/apk/HollowKnight-v1.2.0.apk"),
                bytes: 1986422374,
            },
            DownloadedFile {
                name: "GrandTheftAuto-v1.84.xapk".into(),
                path: PathBuf::from("/mnt/SDCARD/Data/apk/GrandTheftAuto-v1.84.xapk"),
                bytes: 2587600000,
            },
        ];
        app.sel_download_idx = 0;
        save_frame(&mut app, &mut ui, 22);

        // Scene 9: Virtual Keyboard
        app.mode = ScreenMode::Keyboard;
        app.kb.reset("");
        for ch in "DARKWATCH".chars() {
            app.kb.text.push(ch);
            save_frame(&mut app, &mut ui, 3);
        }
        save_frame(&mut app, &mut ui, 14);

        println!("Demo generated {} frames in {}", frame_idx, demo_dir);
        return;
    }

    app.load_catalog();

    let mut keys = Vec::with_capacity(32);

    loop {
        app.pump();

        keys.clear();
        pads.poll(&mut keys);
        app.update_analog(&pads.axes);

        let cols = ui.cols();
        let mut exit = false;
        for k in keys.drain(..) {
            if app.handle_key(k, cols) {
                exit = true;
                break;
            }
        }

        if exit {
            break;
        }

        app.draw(&mut ui);
        ui.screen.present();

        if Path::new("/tmp/apkvision_shot").exists() {
            let _ = std::fs::remove_file("/tmp/apkvision_shot");
            write_ppm(&ui.screen, "/tmp/apkvision_screen.ppm");
        }

        if Path::new("/tmp/apkvision_key").exists() {
            if let Ok(key_str) = std::fs::read_to_string("/tmp/apkvision_key") {
                let _ = std::fs::remove_file("/tmp/apkvision_key");
                if let Ok(code) = key_str.trim().parse::<u16>() {
                    let k = Key { code, down: true, repeat: false };
                    if app.handle_key(k, cols) {
                        break;
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_app() -> App {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new(PathBuf::from("/tmp"), tx, rx);
        for i in 0..10 {
            app.items.push(AppItem {
                id: format!("{}", i),
                title: format!("Game {}", i),
                version: "v1.0".into(),
                edition: "Full".into(),
                url: format!("https://example.com/{}", i),
                icon_url: None,
            });
        }
        app
    }

    #[test]
    fn test_brick_1col_nav_steps_by_one() {
        let mut app = make_test_app();
        assert_eq!(app.sel_idx, 0);

        // On Brick Pro (cols = 1): UP/DOWN must move by exactly 1 item!
        app.handle_catalog_nav(KEY_DOWN, 1);
        assert_eq!(app.sel_idx, 1, "Down on 1-col layout must move by 1 item, not 2");

        app.handle_catalog_nav(KEY_DOWN, 1);
        assert_eq!(app.sel_idx, 2, "Second Down must reach item 2");

        app.handle_catalog_nav(KEY_UP, 1);
        assert_eq!(app.sel_idx, 1, "Up must move back to item 1");

        app.handle_catalog_nav(KEY_UP, 1);
        assert_eq!(app.sel_idx, 0, "Second Up must reach item 0");

        app.handle_catalog_nav(KEY_UP, 1);
        assert_eq!(app.sel_idx, 0, "Up at top must not underflow");

        // LEFT / RIGHT on 1-col layout switch tabs
        let tab0 = app.tab;
        app.handle_catalog_nav(KEY_RIGHT, 1);
        assert_ne!(app.tab, tab0, "Right on 1-col layout switches to next tab");
    }

    #[test]
    fn test_smartpro_2col_nav_steps_by_two() {
        let mut app = make_test_app();
        assert_eq!(app.sel_idx, 0);

        // On Smart Pro (cols = 2): DOWN moves down 1 row (2 items), RIGHT moves 1 column
        app.handle_catalog_nav(KEY_RIGHT, 2);
        assert_eq!(app.sel_idx, 1, "Right on 2-col layout moves to column 1");

        app.handle_catalog_nav(KEY_DOWN, 2);
        assert_eq!(app.sel_idx, 3, "Down on 2-col layout moves down 1 row (to item 3)");

        app.handle_catalog_nav(KEY_LEFT, 2);
        assert_eq!(app.sel_idx, 2, "Left on 2-col layout moves back to column 0");

        app.handle_catalog_nav(KEY_UP, 2);
        assert_eq!(app.sel_idx, 0, "Up on 2-col layout moves up 1 row (to item 0)");
    }

    #[test]
    fn test_fullscreen_screenshot_zoom_and_pan() {
        let mut app = make_test_app();
        app.mode = ScreenMode::Detail {
            item: app.items[0].clone(),
            detail: Some(AppDetail {
                title: "Darkwatch".into(),
                version: "v3.7".into(),
                developer: "High Moon".into(),
                category: "Port".into(),
                specs: vec![],
                description: "Test".into(),
                note: None,
                icon_url: None,
                screenshots: vec!["shot1".into(), "shot2".into()],
                options: vec![],
            }),
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: true,
            fullscreen_shot: true,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: false,
        };

        assert_eq!(app.view_zoom, 1.0);
        assert_eq!(app.view_pan_x, 0.0);

        // Analog Right Stick UP: Zooms in
        let axes_zoom_in = crate::kit::input::AnalogAxes {
            left_x: 0.0,
            left_y: 0.0,
            right_x: 0.0,
            right_y: -0.8, // Pushed UP -> zoom in
        };
        app.update_analog(&axes_zoom_in);
        assert!(app.view_zoom > 1.0, "Right stick UP must increase zoom");

        // Analog Left Stick LEFT: Pans view
        let axes_pan_left = crate::kit::input::AnalogAxes {
            left_x: -0.8, // Pushed LEFT -> shift view
            left_y: 0.0,
            right_x: 0.0,
            right_y: 0.0,
        };
        app.update_analog(&axes_pan_left);
        assert!(app.view_pan_x > 0.0, "Left stick LEFT must shift view to reveal left area");

        // Button SELECT: Resets zoom and pan to 1.0x (0, 0)
        let key_select = Key { code: BTN_SELECT, down: true, repeat: false };
        app.handle_key(key_select, 1);
        assert_eq!(app.view_zoom, 1.0, "SELECT must reset zoom to 1.0x");
        assert_eq!(app.view_pan_x, 0.0, "SELECT must reset pan to 0");
    }

    #[test]
    fn test_viewport_icon_prefetching() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new(PathBuf::from("/tmp"), tx.clone(), rx);
        for i in 0..20 {
            app.items.push(AppItem {
                id: format!("{}", i),
                title: format!("Game {}", i),
                version: "v1.0".into(),
                edition: "Full".into(),
                url: format!("https://example.com/{}", i),
                icon_url: Some(format!("https://example.com/icon_{}.png", i)),
            });
        }

        // Initially at scroll_offset = 0 on 1-column layout (Brick)
        assert_eq!(app.pending_images.len(), 0);
        assert_eq!(app.images.len(), 0);

        app.prefetch_catalog_icons(1, 80);
        // MAX_CONCURRENT_FETCH is 4, so items 0, 1, 2, 3 should be queued immediately
        assert_eq!(app.pending_images.len(), 4);
        assert!(app.pending_images.contains("https://example.com/icon_0.png"));
        assert!(app.pending_images.contains("https://example.com/icon_1.png"));
        assert!(app.pending_images.contains("https://example.com/icon_2.png"));
        assert!(app.pending_images.contains("https://example.com/icon_3.png"));

        // Simulate item 0 finishing download
        tx.send(WorkerMsg::ImageLoaded(
            "https://example.com/icon_0.png".into(),
            crate::kit::png::Image { w: 80, h: 80, rgba: vec![0; 80 * 80 * 4] },
        )).unwrap();
        app.pump();

        assert_eq!(app.images.len(), 1);
        assert_eq!(app.pending_images.len(), 3);
        assert!(!app.pending_images.contains("https://example.com/icon_0.png"));

        // Next prefetch should fill the open slot with item 4
        app.prefetch_catalog_icons(1, 80);
        assert_eq!(app.pending_images.len(), 4);
        assert!(app.pending_images.contains("https://example.com/icon_4.png"));

        // Now simulate user scrolling down: scroll_offset = 5
        app.scroll_offset = 5;
        // Mark all current pending as done so slots are free
        for u in app.pending_images.clone() {
            tx.send(WorkerMsg::ImageLoaded(
                u,
                crate::kit::png::Image { w: 80, h: 80, rgba: vec![0; 80 * 80 * 4] },
            )).unwrap();
        }
        app.pump();
        assert_eq!(app.pending_images.len(), 0);

        // Prefetch should now prioritize visible items in new viewport (starting at index 5)
        app.prefetch_catalog_icons(1, 80);
        assert_eq!(app.pending_images.len(), 4);
        assert!(app.pending_images.contains("https://example.com/icon_5.png"));
        assert!(app.pending_images.contains("https://example.com/icon_6.png"));
        assert!(app.pending_images.contains("https://example.com/icon_7.png"));
        assert!(app.pending_images.contains("https://example.com/icon_8.png"));
    }

    #[test]
    fn test_detail_description_modal_toggle_and_scroll() {
        let mut app = make_test_app();
        app.mode = ScreenMode::Detail {
            item: app.items[0].clone(),
            detail: Some(AppDetail {
                title: "Darkwatch".into(),
                version: "v3.7".into(),
                developer: "High Moon".into(),
                category: "Port".into(),
                specs: vec![],
                description: "Long game description\nParagraph 2\nParagraph 3".into(),
                note: Some("Install guide".into()),
                icon_url: None,
                screenshots: vec![],
                options: vec![],
            }),
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: false,
            fullscreen_shot: false,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: false,
        };

        // Pressing Y opens description modal
        let k_y = Key { code: BTN_Y, down: true, repeat: false };
        app.handle_key(k_y, 1);
        if let ScreenMode::Detail { show_desc_modal, desc_scroll, .. } = &app.mode {
            assert!(*show_desc_modal, "Pressing Y must open description modal");
            assert_eq!(*desc_scroll, 0);
        } else {
            panic!("Expected ScreenMode::Detail");
        }

        // Down scrolls by 1
        let k_down = Key { code: KEY_DOWN, down: true, repeat: false };
        app.handle_key(k_down, 1);
        if let ScreenMode::Detail { desc_scroll, .. } = &app.mode {
            assert_eq!(*desc_scroll, 1, "Down must increment desc_scroll");
        }

        // R1 scrolls down by 5
        let k_r1 = Key { code: BTN_R1, down: true, repeat: false };
        app.handle_key(k_r1, 1);
        if let ScreenMode::Detail { desc_scroll, .. } = &app.mode {
            assert_eq!(*desc_scroll, 6, "R1 must add 5 to desc_scroll");
        }

        // L1 scrolls up by 5
        let k_l1 = Key { code: BTN_L1, down: true, repeat: false };
        app.handle_key(k_l1, 1);
        if let ScreenMode::Detail { desc_scroll, .. } = &app.mode {
            assert_eq!(*desc_scroll, 1, "L1 must subtract 5 from desc_scroll");
        }

        // Pressing B closes description modal
        let k_b = Key { code: BTN_B, down: true, repeat: false };
        app.handle_key(k_b, 1);
        if let ScreenMode::Detail { show_desc_modal, .. } = &app.mode {
            assert!(!*show_desc_modal, "Pressing B must close description modal");
        }
    }

    #[test]
    fn test_wrap_text_multiline_paragraphs() {
        let screen = Screen::offscreen(800, 600);
        let ui = Ui::new(screen).unwrap();
        let text = "First paragraph line.\n\nSecond paragraph line with several words that need wrapping.";
        let lines = wrap_text(&ui, text, 22, 200, 10);
        assert!(lines.len() >= 3, "Paragraphs with multiple lines should be preserved");
        assert_eq!(lines[0], "First paragraph line.");
        assert_eq!(lines[1], "");
        assert!(lines[2].contains("Second paragraph"));
    }

    #[test]
    fn test_downloaded_virtualized_scrolling() {
        let mut app = make_test_app();
        app.tab = CategoryTab::Downloaded;
        for i in 0..25 {
            app.downloaded_files.push(DownloadedFile {
                name: format!("app_{:02}.apk", i),
                path: PathBuf::from(format!("/tmp/app_{:02}.apk", i)),
                bytes: 1024 * 1024 * (i as u64 + 1),
            });
        }

        assert_eq!(app.sel_download_idx, 0);
        assert_eq!(app.download_scroll_offset, 0);

        // Move down past visible rows (cols = 1, visible_rows = 9)
        for _ in 0..12 {
            app.handle_downloaded_nav(KEY_DOWN, 1);
        }
        assert_eq!(app.sel_download_idx, 12);
        // With 9 visible rows, selecting item 12 must cause window to slide to offset 4 (12 + 1 - 9)
        assert_eq!(app.download_scroll_offset, 4, "Window must slide so item 12 is within the 9 visible rows");

        // Move back up
        for _ in 0..4 {
            app.handle_downloaded_nav(KEY_UP, 1);
        }
        assert_eq!(app.sel_download_idx, 8);
        assert_eq!(app.download_scroll_offset, 4, "Item 8 is still within [4..13], so offset stays 4");

        // Move up past top of window
        for _ in 0..3 {
            app.handle_downloaded_nav(KEY_UP, 1);
        }
        assert_eq!(app.sel_download_idx, 5);
        app.handle_downloaded_nav(KEY_UP, 1);
        assert_eq!(app.sel_download_idx, 4);
        app.handle_downloaded_nav(KEY_UP, 1);
        assert_eq!(app.sel_download_idx, 3);
        assert_eq!(app.download_scroll_offset, 3, "Window slides up to keep item 3 visible");
    }

    #[test]
    fn test_source_toggle_with_select() {
        let mut app = make_test_app();
        assert_eq!(app.source, StoreSource::ApkVision, "Default source must be APKVision");

        // Press SELECT in Catalog mode cycles APKVision -> APKPure -> APKAward -> APKVision
        let key_select = Key { code: BTN_SELECT, down: true, repeat: false };
        app.handle_key(key_select, 1);
        assert_eq!(app.source, StoreSource::ApkPure, "SELECT must toggle source to APKPure");

        app.handle_key(key_select, 1);
        assert_eq!(app.source, StoreSource::ApkAward, "SELECT must toggle source to APKAward");

        app.handle_key(key_select, 1);
        assert_eq!(app.source, StoreSource::ApkVision, "SELECT must toggle source back to APKVision");
    }

    #[test]
    fn test_apkpure_direct_download_instant_confirm() {
        let mut app = make_test_app();
        let opt = DownloadOption {
            title: "Bản mới nhất (v1.20.4)".into(),
            kind: "XAPK".into(),
            size: "24.5 MB".into(),
            size_bytes: 25075045,
            note: None,
            page_url: "https://data.winudf.com/XAPK/test.xapk".into(),
            direct_url: Some("https://data.winudf.com/XAPK/test.xapk".into()),
            filename: Some("PPSSPP-v1.20.4.xapk".into()),
        };

        app.resolve_and_confirm("PPSSPP".into(), opt);
        match &app.mode {
            ScreenMode::ConfirmDownload { item_title, file_name, direct_url, size_str, .. } => {
                assert_eq!(item_title, "PPSSPP");
                assert_eq!(file_name, "PPSSPP-v1.20.4.xapk");
                assert_eq!(direct_url, "https://data.winudf.com/XAPK/test.xapk");
                assert_eq!(size_str, "24.5 MB");
            }
            _ => panic!("Direct download option must immediately open ConfirmDownload modal"),
        }
    }

    #[test]
    fn test_popup_back_returns_to_detail() {
        let mut app = make_test_app();
        let item = AppItem {
            id: "1".into(),
            title: "Stardew Valley".into(),
            version: "1.6".into(),
            edition: "Mod".into(),
            url: "https://apkaward.com/stardew-valley".into(),
            icon_url: None,
        };
        let opt = DownloadOption {
            title: "Download".into(),
            kind: "APK".into(),
            size: "297 MB".into(),
            size_bytes: 311_427_072,
            note: None,
            page_url: "https://apkaward.com/2289/download/sv".into(),
            direct_url: Some("https://dl71.apkawards.com/sv.apk".into()),
            filename: Some("sv.apk".into()),
        };
        app.mode = ScreenMode::Detail {
            item: item.clone(),
            detail: Some(AppDetail {
                title: "Stardew Valley".into(),
                version: "1.6".into(),
                developer: "ConcernedApe".into(),
                category: "RPG".into(),
                specs: vec![],
                description: "Farm RPG".into(),
                note: None,
                icon_url: None,
                screenshots: vec![],
                options: vec![opt.clone()],
            }),
            sel_option: 0,
            sel_screenshot: 0,
            focus_shots: false,
            fullscreen_shot: false,
            show_desc_modal: false,
            desc_scroll: 0,
            loading: false,
        };

        app.resolve_and_confirm("Stardew Valley".into(), opt);
        assert!(matches!(app.mode, ScreenMode::ConfirmDownload { .. }));

        // Pressing B on ConfirmDownload must return to Detail, not Catalog
        app.handle_key(Key { code: BTN_B, down: true, repeat: false }, 2);
        assert!(matches!(app.mode, ScreenMode::Detail { .. }), "Back from ConfirmDownload must return to Detail");
    }

    #[test]
    fn test_home_b_exits_and_settings_threads() {
        let mut app = make_test_app();
        // START opens Settings
        let quit = app.handle_key(Key { code: BTN_START, down: true, repeat: false }, 2);
        assert!(!quit);
        assert!(matches!(app.mode, ScreenMode::Settings { sel_row: 0 }));

        // Row 0: max_concurrent_files (Queue vs Parallel)
        let initial_files = app.settings.max_concurrent_files;
        app.handle_key(Key { code: KEY_RIGHT, down: true, repeat: false }, 2);
        assert_ne!(app.settings.max_concurrent_files, initial_files);

        // Move to Row 1: download_threads
        app.handle_key(Key { code: KEY_DOWN, down: true, repeat: false }, 2);
        assert!(matches!(app.mode, ScreenMode::Settings { sel_row: 1 }));
        let initial_threads = app.settings.download_threads;
        app.handle_key(Key { code: KEY_RIGHT, down: true, repeat: false }, 2);
        assert_ne!(app.settings.download_threads, initial_threads);

        // B from Settings returns to Catalog (does not quit app)
        let quit = app.handle_key(Key { code: BTN_B, down: true, repeat: false }, 2);
        assert!(!quit);
        assert!(matches!(app.mode, ScreenMode::Catalog));

        // B from Catalog/Home quits app
        let quit = app.handle_key(Key { code: BTN_B, down: true, repeat: false }, 2);
        assert!(quit, "Pressing B on Home/Catalog must exit the app");
    }
}
