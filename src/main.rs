//! apkvision-store: TrimUI native client for browsing, searching,
//! and downloading APKs from APKVision directly into /mnt/SDCARD/Data/apk.
#![allow(dead_code, unused_imports, unused_variables)]

mod crawler;
mod kb;
mod kit;
mod look;
mod net;

use crawler::{AppDetail, AppItem, DownloadOption};
use kb::VirtualKeyboard;
use kit::input::{Key, Pads, BTN_A, BTN_B, BTN_MENU, BTN_X, BTN_Y, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP};
use kit::screen::Screen;
use kit::ui::{Rgb, Ui};
use net::DownloadProgress;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BTN_L1: u16 = 310;
const BTN_R1: u16 = 311;
const BTN_SELECT: u16 = 314;
const BTN_START: u16 = 315;

const COLOR_BG: Rgb = (14, 15, 19);
const COLOR_SURFACE: Rgb = (26, 28, 35);
const COLOR_RAISED: Rgb = (36, 39, 49);
const COLOR_ACCENT: Rgb = (92, 150, 255);
const COLOR_GREEN: Rgb = (61, 220, 151);
const COLOR_YELLOW: Rgb = (245, 196, 82);
const COLOR_RED: Rgb = (240, 88, 88);
const COLOR_TEXT: Rgb = (238, 240, 244);
const COLOR_DIM: Rgb = (148, 154, 168);
const COLOR_INK: Rgb = (12, 16, 20);

#[derive(Clone, Copy, PartialEq, Eq)]
enum CategoryTab {
    Games,
    Ports,
    Apps,
    Top100,
    Search,
    Downloaded,
}

impl CategoryTab {
    fn label(&self) -> &'static str {
        match self {
            CategoryTab::Games => "Trò chơi",
            CategoryTab::Ports => "Bản Port",
            CategoryTab::Apps => "Ứng dụng",
            CategoryTab::Top100 => "Top 100",
            CategoryTab::Search => "Tìm kiếm",
            CategoryTab::Downloaded => "Đã tải về",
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
            CategoryTab::Search => None,
            CategoryTab::Downloaded => None,
        }
    }
}

const TABS: &[CategoryTab] = &[
    CategoryTab::Games,
    CategoryTab::Ports,
    CategoryTab::Apps,
    CategoryTab::Top100,
    CategoryTab::Search,
    CategoryTab::Downloaded,
];

#[derive(Clone)]
struct DownloadedFile {
    name: String,
    path: PathBuf,
    size_mb: f64,
}

enum ScreenMode {
    Catalog,
    Detail {
        item: AppItem,
        detail: Option<AppDetail>,
        sel_option: usize,
        loading: bool,
    },
    ConfirmDownload {
        item_title: String,
        option_title: String,
        direct_url: String,
        file_name: String,
        size_str: String,
    },
    Downloading {
        item_title: String,
        file_name: String,
        progress: DownloadProgress,
        stop_signal: Arc<AtomicBool>,
    },
    Keyboard,
    Message {
        title: String,
        message: String,
        is_error: bool,
    },
}

enum WorkerMsg {
    CatalogLoaded(Result<Vec<AppItem>, String>),
    DetailLoaded(Result<AppDetail, String>),
    DirectResolved(Result<(String, String), String>),
    DownloadTick(DownloadProgress),
}

struct App {
    inbox: PathBuf,
    tab: CategoryTab,
    page: usize,
    items: Vec<AppItem>,
    sel_idx: usize,
    scroll_offset: usize,
    loading: bool,
    search_query: String,
    kb: VirtualKeyboard,
    downloaded_files: Vec<DownloadedFile>,
    sel_download_idx: usize,
    mode: ScreenMode,
    rx: Option<Receiver<WorkerMsg>>,
    status_toast: Option<(String, Instant)>,
}

impl App {
    fn new(inbox: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&inbox);
        Self {
            inbox,
            tab: CategoryTab::Games,
            page: 1,
            items: Vec::new(),
            sel_idx: 0,
            scroll_offset: 0,
            loading: false,
            search_query: String::new(),
            kb: VirtualKeyboard::new(),
            downloaded_files: Vec::new(),
            sel_download_idx: 0,
            mode: ScreenMode::Catalog,
            rx: None,
            status_toast: None,
        }
    }

    fn toast(&mut self, text: &str) {
        self.status_toast = Some((text.to_string(), Instant::now()));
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
                        let size_mb = path.metadata().map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
                        list.push(DownloadedFile { name, path, size_mb });
                    }
                }
            }
        }
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.downloaded_files = list;
        if self.sel_download_idx >= self.downloaded_files.len() {
            self.sel_download_idx = self.downloaded_files.len().saturating_sub(1);
        }
    }

    fn load_catalog(&mut self) {
        if self.tab == CategoryTab::Downloaded {
            self.refresh_downloaded();
            return;
        }

        let url = if self.tab == CategoryTab::Search {
            if self.search_query.is_empty() {
                self.items.clear();
                return;
            }
            format!("https://apkvision.org/?s={}", url_encode(&self.search_query))
        } else {
            match self.tab.url(self.page) {
                Some(u) => u,
                None => return,
            }
        };

        let (tx, rx) = channel();
        self.loading = true;
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let res = net::fetch_html(&url).map(|html| crawler::parse_catalog(&html));
            let _ = tx.send(WorkerMsg::CatalogLoaded(res));
        });
    }

    fn load_detail(&mut self, item: AppItem) {
        let url = item.url.clone();
        let (tx, rx) = channel();
        self.mode = ScreenMode::Detail {
            item,
            detail: None,
            sel_option: 0,
            loading: true,
        };
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let res = net::fetch_html(&url).map(|html| crawler::parse_detail(&html, &url));
            let _ = tx.send(WorkerMsg::DetailLoaded(res));
        });
    }

    fn resolve_and_confirm(&mut self, _item_title: String, opt: DownloadOption) {
        let page_url = opt.page_url.clone();
        let (tx, rx) = channel();
        self.toast("Đang lấy link tải trực tiếp...");
        self.rx = Some(rx);

        std::thread::spawn(move || {
            let res = net::fetch_html(&page_url).and_then(|html| {
                crawler::parse_direct_download(&html).ok_or_else(|| "Không tìm thấy link tải trực tiếp".to_string())
            });
            let _ = tx.send(WorkerMsg::DirectResolved(res));
        });
    }

    fn start_download(&mut self, item_title: String, direct_url: String, file_name: String) {
        let target_path = self.inbox.join(&file_name);
        let stop_signal = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_signal.clone();

        let (tx, rx) = channel();
        self.rx = Some(rx);

        let initial_progress = DownloadProgress {
            file_name: file_name.clone(),
            downloaded: 0,
            total: 0,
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

        std::thread::spawn(move || {
            let (p_tx, p_rx) = channel();
            let p_tx_worker = p_tx.clone();

            std::thread::spawn(move || {
                net::start_download(&direct_url, &target_path, p_tx_worker, stop_clone);
            });

            while let Ok(prog) = p_rx.recv() {
                let is_term = prog.done || prog.error.is_some();
                let _ = tx.send(WorkerMsg::DownloadTick(prog));
                if is_term { break; }
            }
        });
    }

    fn pump(&mut self) {
        let mut msgs = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(m) => msgs.push(m),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.rx = None;
        }

        for msg in msgs {
            match msg {
                WorkerMsg::CatalogLoaded(res) => {
                    self.loading = false;
                    match res {
                        Ok(items) => {
                            self.items = items;
                            self.sel_idx = 0;
                            self.scroll_offset = 0;
                            if self.items.is_empty() {
                                self.toast("Không tìm thấy kết quả nào.");
                            }
                        }
                        Err(e) => {
                            self.toast(&format!("Lỗi kết nối: {}", e));
                        }
                    }
                }
                WorkerMsg::DetailLoaded(res) => {
                    if let ScreenMode::Detail { detail, loading, .. } = &mut self.mode {
                        *loading = false;
                        match res {
                            Ok(d) => *detail = Some(d),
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
                        Ok((direct_url, file_name)) => {
                            if let ScreenMode::Detail { item, detail, sel_option, .. } = &self.mode {
                                let opt = detail.as_ref().and_then(|d| d.options.get(*sel_option));
                                let size_str = opt.map(|o| o.size.clone()).unwrap_or_else(|| "N/A".into());
                                let opt_title = opt.map(|o| o.title.clone()).unwrap_or_else(|| "APK".into());
                                self.mode = ScreenMode::ConfirmDownload {
                                    item_title: item.title.clone(),
                                    option_title: opt_title,
                                    direct_url,
                                    file_name,
                                    size_str,
                                };
                            }
                        }
                        Err(e) => {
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
            }
        }
    }

    fn handle_key(&mut self, key: Key) -> bool {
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

            ScreenMode::Message { .. } => {
                if key.code == BTN_A || key.code == BTN_B || key.code == BTN_START {
                    self.mode = ScreenMode::Catalog;
                }
                return false;
            }

            ScreenMode::ConfirmDownload { item_title, direct_url, file_name, .. } => {
                if key.code == BTN_A || key.code == BTN_START {
                    let it = item_title.clone();
                    let du = direct_url.clone();
                    let fn_str = file_name.clone();
                    self.start_download(it, du, fn_str);
                } else if key.code == BTN_B {
                    self.mode = ScreenMode::Catalog;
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

            ScreenMode::Detail { item, detail, sel_option, loading } => {
                if *loading {
                    if key.code == BTN_B { self.mode = ScreenMode::Catalog; }
                    return false;
                }
                if let Some(d) = detail {
                    let num_opts = d.options.len();
                    match key.code {
                        KEY_UP => {
                            if *sel_option > 0 { *sel_option -= 1; }
                        }
                        KEY_DOWN => {
                            if num_opts > 0 && *sel_option + 1 < num_opts { *sel_option += 1; }
                        }
                        BTN_A => {
                            if let Some(opt) = d.options.get(*sel_option).cloned() {
                                let it = item.title.clone();
                                self.resolve_and_confirm(it, opt);
                            }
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
                    BTN_MENU => return true, // Exit app cleanly
                    BTN_L1 => {
                        self.switch_tab_prev();
                    }
                    BTN_R1 => {
                        self.switch_tab_next();
                    }
                    BTN_X => {
                        // Open search keyboard
                        self.kb.reset(&self.search_query);
                        self.mode = ScreenMode::Keyboard;
                    }
                    BTN_Y => {
                        // Refresh
                        self.load_catalog();
                    }
                    _ => {
                        if self.tab == CategoryTab::Downloaded {
                            self.handle_downloaded_nav(key.code);
                        } else {
                            self.handle_catalog_nav(key.code);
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
        self.load_catalog();
    }

    fn switch_tab_prev(&mut self) {
        let cur_idx = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        let prev_idx = if cur_idx == 0 { TABS.len() - 1 } else { cur_idx - 1 };
        self.tab = TABS[prev_idx];
        self.page = 1;
        self.sel_idx = 0;
        self.scroll_offset = 0;
        self.load_catalog();
    }

    fn handle_catalog_nav(&mut self, code: u16) {
        let n = self.items.len();
        if n == 0 { return; }

        match code {
            KEY_UP => {
                if self.sel_idx >= 2 {
                    self.sel_idx -= 2;
                }
            }
            KEY_DOWN => {
                if self.sel_idx + 2 < n {
                    self.sel_idx += 2;
                } else if self.sel_idx + 1 < n {
                    self.sel_idx = n - 1;
                }
            }
            KEY_LEFT => {
                if self.sel_idx > 0 { self.sel_idx -= 1; }
            }
            KEY_RIGHT => {
                if self.sel_idx + 1 < n { self.sel_idx += 1; }
            }
            BTN_A => {
                if let Some(item) = self.items.get(self.sel_idx).cloned() {
                    self.load_detail(item);
                }
            }
            BTN_SELECT => {
                // Next page
                self.page += 1;
                self.load_catalog();
            }
            _ => {}
        }

        // Adjust scroll offset (visible rows: 4 rows = 8 cards)
        let row = self.sel_idx / 2;
        if row < self.scroll_offset {
            self.scroll_offset = row;
        } else if row >= self.scroll_offset + 3 {
            self.scroll_offset = row - 2;
        }
    }

    fn handle_downloaded_nav(&mut self, code: u16) {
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
                self.mode = ScreenMode::Message {
                    title: "Thông tin file".into(),
                    message: format!("Tên: {}\nDung lượng: {:.1} MB\nĐường dẫn: {}\n\nBạn có thể cài đặt bằng APK Installer.", file.name, file.size_mb, file.path.display()),
                    is_error: false,
                };
            }
            _ => {}
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        look::background(ui);

        match &self.mode {
            ScreenMode::Catalog => {
                self.draw_header(ui);
                if self.tab == CategoryTab::Downloaded {
                    self.draw_downloaded_list(ui);
                } else {
                    self.draw_catalog_grid(ui);
                }
                self.draw_footer(ui);
            }
            ScreenMode::Detail { item, detail, sel_option, loading } => {
                self.draw_header(ui);
                self.draw_detail_view(ui, item, detail.as_ref(), *sel_option, *loading);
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
                self.kb.draw(ui, "TÌM KIẾM TRÊN APKVISION");
            }
            ScreenMode::Message { title, message, is_error } => {
                self.draw_header(ui);
                self.draw_message_dialog(ui, title, message, *is_error);
            }
        }

        // Draw toast message if active (within 3 seconds)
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
        let (w, _h) = (ui.w(), ui.h());

        // Header bar background
        look::round(ui, 0, 0, w, ui.px(64), 0, COLOR_SURFACE, 1.0);
        look::line_h(ui, 0, ui.px(64), w, COLOR_RAISED);

        // Logo
        ui.text(ui.px(24), ui.px(18), "APKVision", 26, COLOR_ACCENT);
        ui.text(ui.px(150), ui.px(22), "Store", 22, COLOR_TEXT);

        // Category Tabs
        let mut tab_x = ui.px(260);
        for tab in TABS {
            let is_sel = *tab == self.tab;
            let tw = ui.measure(tab.label(), 20) + ui.px(24);
            let tab_y = ui.px(14);
            let tab_h = ui.px(36);

            if is_sel {
                look::round(ui, tab_x, tab_y, tw, tab_h, ui.px(8), COLOR_ACCENT, 1.0);
                ui.text_center(tab_x + tw / 2, tab_y + ui.px(7), tab.label(), 20, COLOR_INK);
            } else {
                look::round(ui, tab_x, tab_y, tw, tab_h, ui.px(8), COLOR_RAISED, 0.6);
                ui.text_center(tab_x + tw / 2, tab_y + ui.px(7), tab.label(), 20, COLOR_DIM);
            }
            tab_x += tw + ui.px(10);
        }

        // Search pill indication on right
        if !self.search_query.is_empty() && self.tab == CategoryTab::Search {
            let q_str = format!("\"{}\"", self.search_query);
            let qw = ui.measure(&q_str, 18) + ui.px(20);
            let qx = w - qw - ui.px(24);
            look::round(ui, qx, ui.px(16), qw, ui.px(32), ui.px(6), COLOR_RAISED, 0.9);
            ui.text(qx + ui.px(10), ui.px(21), &q_str, 18, COLOR_YELLOW);
        }
    }

    fn draw_catalog_grid(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(76);
        let bottom_y = h - ui.px(54);

        if self.loading {
            let load_txt = "Đang tải dữ liệu từ APKVision...";
            ui.text_center(w / 2, h / 2 - ui.px(20), load_txt, 24, COLOR_TEXT);
            return;
        }

        if self.items.is_empty() {
            let empty_txt = if self.tab == CategoryTab::Search {
                "Nhấn [X] để mở bàn phím và tìm kiếm game / app"
            } else {
                "Không có ứng dụng nào để hiển thị. Nhấn [Y] để tải lại."
            };
            ui.text_center(w / 2, h / 2 - ui.px(20), empty_txt, 22, COLOR_DIM);
            return;
        }

        let margin_x = ui.px(30);
        let col_w = (w - margin_x * 2 - ui.px(20)) / 2;
        let card_h = ui.px(98);
        let gap_y = ui.px(12);

        let start_row = self.scroll_offset;
        let rows_to_draw = 4; // 4 rows fit on screen

        for r in 0..rows_to_draw {
            let row_idx = start_row + r;
            let cy = top_y + r as i32 * (card_h + gap_y);
            if cy + card_h > bottom_y { break; }

            for c in 0..2 {
                let item_idx = row_idx * 2 + c;
                if item_idx >= self.items.len() { break; }

                let item = &self.items[item_idx];
                let cx = margin_x + c as i32 * (col_w + ui.px(20));
                let is_sel = item_idx == self.sel_idx;

                // Card background
                let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };
                look::round(ui, cx, cy, col_w, card_h, ui.px(10), fill, 1.0);

                if is_sel {
                    look::glow_round(ui, cx, cy, col_w, card_h, ui.px(10), COLOR_ACCENT, 0.85);
                    look::outline(ui, cx, cy, col_w, card_h, ui.px(10), ui.px(2), COLOR_ACCENT, 1.0);
                } else {
                    look::outline(ui, cx, cy, col_w, card_h, ui.px(10), ui.px(1), COLOR_RAISED, 0.8);
                }

                // App Title
                let title_w = col_w - ui.px(36);
                let title_clipped = clip_text(ui, &item.title, 22, title_w);
                let title_c = if is_sel { COLOR_ACCENT } else { COLOR_TEXT };
                ui.text(cx + ui.px(18), cy + ui.px(16), &title_clipped, 22, title_c);

                // Version & Edition badge
                let ver_txt = if item.version.is_empty() { "Phiên bản mới nhất" } else { &item.version };
                ui.text(cx + ui.px(18), cy + ui.px(54), ver_txt, 18, COLOR_DIM);

                if !item.edition.is_empty() {
                    let ew = ui.measure(&item.edition, 16) + ui.px(16);
                    let ex = cx + col_w - ew - ui.px(18);
                    let ey = cy + ui.px(52);
                    look::round(ui, ex, ey, ew, ui.px(24), ui.px(4), COLOR_SURFACE, 1.0);
                    look::outline(ui, ex, ey, ew, ui.px(24), ui.px(4), ui.px(1), COLOR_GREEN, 0.8);
                    ui.text_center(ex + ew / 2, ey + ui.px(3), &item.edition, 16, COLOR_GREEN);
                }
            }
        }
    }

    fn draw_downloaded_list(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(80);
        let bottom_y = h - ui.px(60);

        if self.downloaded_files.is_empty() {
            let empty_msg = format!("Chưa có file nào trong thư mục:\n{}", self.inbox.display());
            ui.text_center(w / 2, h / 2 - ui.px(20), &empty_msg, 22, COLOR_DIM);
            return;
        }

        let margin_x = ui.px(40);
        let row_w = w - margin_x * 2;
        let row_h = ui.px(52);
        let gap = ui.px(8);

        for (i, file) in self.downloaded_files.iter().enumerate().take(8) {
            let ry = top_y + i as i32 * (row_h + gap);
            if ry + row_h > bottom_y { break; }
            let is_sel = i == self.sel_download_idx;

            let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };
            look::round(ui, margin_x, ry, row_w, row_h, ui.px(8), fill, 1.0);
            if is_sel {
                look::glow_round(ui, margin_x, ry, row_w, row_h, ui.px(8), COLOR_ACCENT, 0.8);
                look::outline(ui, margin_x, ry, row_w, row_h, ui.px(8), ui.px(2), COLOR_ACCENT, 1.0);
            }

            // File icon / bullet
            ui.text(margin_x + ui.px(18), ry + ui.px(14), "APK", 18, COLOR_GREEN);
            let name_clipped = clip_text(ui, &file.name, 20, row_w - ui.px(220));
            ui.text(margin_x + ui.px(70), ry + ui.px(14), &name_clipped, 20, if is_sel { COLOR_TEXT } else { COLOR_DIM });

            let size_str = format!("{:.1} MB", file.size_mb);
            ui.text(margin_x + row_w - ui.px(120), ry + ui.px(14), &size_str, 18, COLOR_YELLOW);
        }
    }

    fn draw_detail_view(&self, ui: &mut Ui, item: &AppItem, detail: Option<&AppDetail>, sel_option: usize, loading: bool) {
        let (w, h) = (ui.w(), ui.h());
        let top_y = ui.px(76);

        // Header Title Card
        let card_w = w - ui.px(60);
        let card_x = ui.px(30);
        look::round(ui, card_x, top_y, card_w, ui.px(88), ui.px(12), COLOR_SURFACE, 1.0);
        look::outline(ui, card_x, top_y, card_w, ui.px(88), ui.px(12), ui.px(1), COLOR_RAISED, 0.9);

        ui.text(card_x + ui.px(24), top_y + ui.px(16), &item.title, 26, COLOR_ACCENT);
        let sub = format!("{}  •  {}", item.edition, if item.version.is_empty() { "Latest" } else { &item.version });
        ui.text(card_x + ui.px(24), top_y + ui.px(52), &sub, 20, COLOR_DIM);

        if loading {
            ui.text_center(w / 2, h / 2, "Đang tải các tùy chọn tải về từ APKVision...", 22, COLOR_TEXT);
            return;
        }

        let Some(d) = detail else {
            ui.text_center(w / 2, h / 2, "Không có dữ liệu chi tiết.", 22, COLOR_DIM);
            return;
        };

        // Download Options List
        let opts_y = top_y + ui.px(104);
        ui.text(card_x + ui.px(8), opts_y, "CÁC BẢN TẢI VỀ CÓ SẴN (Nhấn [A] để tải vào /mnt/SDCARD/Data/apk):", 20, COLOR_TEXT);

        let mut cur_y = opts_y + ui.px(34);
        let opt_h = ui.px(62);

        for (idx, opt) in d.options.iter().enumerate() {
            let is_sel = idx == sel_option;
            let fill = if is_sel { COLOR_RAISED } else { COLOR_SURFACE };

            look::round(ui, card_x, cur_y, card_w, opt_h, ui.px(8), fill, 1.0);
            if is_sel {
                look::glow_round(ui, card_x, cur_y, card_w, opt_h, ui.px(8), COLOR_GREEN, 0.85);
                look::outline(ui, card_x, cur_y, card_w, opt_h, ui.px(8), ui.px(2), COLOR_GREEN, 1.0);
            } else {
                look::outline(ui, card_x, cur_y, card_w, opt_h, ui.px(8), ui.px(1), COLOR_RAISED, 0.8);
            }

            // Kind badge
            let kw = ui.measure(&opt.kind, 18) + ui.px(20);
            look::round(ui, card_x + ui.px(16), cur_y + ui.px(14), kw, ui.px(34), ui.px(6), COLOR_SURFACE, 1.0);
            look::outline(ui, card_x + ui.px(16), cur_y + ui.px(14), kw, ui.px(34), ui.px(6), ui.px(1), COLOR_ACCENT, 0.8);
            ui.text_center(card_x + ui.px(16) + kw / 2, cur_y + ui.px(20), &opt.kind, 18, COLOR_ACCENT);

            // Option title
            let opt_text = clip_text(ui, &opt.title, 20, card_w - kw - ui.px(180));
            ui.text(card_x + ui.px(26) + kw, cur_y + ui.px(20), &opt_text, 20, COLOR_TEXT);

            // Size badge
            let sw = ui.measure(&opt.size, 18) + ui.px(20);
            let sx = card_x + card_w - sw - ui.px(18);
            look::round(ui, sx, cur_y + ui.px(14), sw, ui.px(34), ui.px(6), COLOR_SURFACE, 1.0);
            ui.text_center(sx + sw / 2, cur_y + ui.px(20), &opt.size, 18, COLOR_YELLOW);

            cur_y += opt_h + ui.px(10);
        }

        // Footer Hint
        let foot_y = h - ui.px(42);
        ui.text(ui.px(30), foot_y, "[D-pad Lên/Xuống] Chọn bản tải   [A] Xác nhận tải   [B] Quay lại", 18, COLOR_DIM);
    }

    fn draw_confirm_modal(&self, ui: &mut Ui, item_title: &str, option_title: &str, file_name: &str, size_str: &str) {
        let (w, h) = (ui.w(), ui.h());

        let mw = ui.px(780);
        let mh = ui.px(380);
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_ACCENT, 0.7);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_ACCENT, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(30), "XÁC NHẬN TẢI VỀ MÁY TRIMUI", 24, COLOR_ACCENT);

        let app_line = format!("Ứng dụng: {}", clip_text(ui, item_title, 22, mw - ui.px(80)));
        let opt_line = format!("Bản tải: {}", clip_text(ui, option_title, 20, mw - ui.px(80)));
        let fn_line = format!("Tên file: {}", file_name);
        let sz_line = format!("Dung lượng: {}", size_str);
        let path_line = format!("Lưu vào: /mnt/SDCARD/Data/apk/{}", file_name);

        ui.text(mx + ui.px(36), my + ui.px(80), &app_line, 22, COLOR_TEXT);
        ui.text(mx + ui.px(36), my + ui.px(120), &opt_line, 20, COLOR_DIM);
        ui.text(mx + ui.px(36), my + ui.px(160), &fn_line, 20, COLOR_YELLOW);
        ui.text(mx + ui.px(36), my + ui.px(200), &sz_line, 20, COLOR_GREEN);
        ui.text(mx + ui.px(36), my + ui.px(240), &path_line, 19, COLOR_DIM);

        // Buttons
        let btn_y = my + mh - ui.px(64);
        look::round(ui, mx + ui.px(36), btn_y, ui.px(280), ui.px(42), ui.px(8), COLOR_GREEN, 1.0);
        ui.text_center(mx + ui.px(36) + ui.px(140), btn_y + ui.px(10), "[A] BẮT ĐẦU TẢI VỀ", 20, COLOR_INK);

        look::round(ui, mx + mw - ui.px(256), btn_y, ui.px(220), ui.px(42), ui.px(8), COLOR_RAISED, 1.0);
        ui.text_center(mx + mw - ui.px(256) + ui.px(110), btn_y + ui.px(10), "[B] HỦY BỎ", 20, COLOR_TEXT);
    }

    fn draw_downloading_modal(&self, ui: &mut Ui, item_title: &str, file_name: &str, p: &DownloadProgress) {
        let (w, h) = (ui.w(), ui.h());

        let mw = ui.px(820);
        let mh = ui.px(360);
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), COLOR_GREEN, 0.6);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), COLOR_GREEN, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(32), "ĐANG TẢI VỀ /mnt/SDCARD/Data/apk...", 24, COLOR_GREEN);

        let t_clip = clip_text(ui, item_title, 22, mw - ui.px(80));
        ui.text(mx + ui.px(36), my + ui.px(76), &t_clip, 22, COLOR_TEXT);
        ui.text(mx + ui.px(36), my + ui.px(112), file_name, 19, COLOR_DIM);

        // Progress Bar
        let pb_x = mx + ui.px(36);
        let pb_y = my + ui.px(156);
        let pb_w = mw - ui.px(72);
        let pb_h = ui.px(26);

        look::round(ui, pb_x, pb_y, pb_w, pb_h, ui.px(6), COLOR_RAISED, 1.0);

        let fill_w = ((pb_w as f32) * p.percent).round() as i32;
        if fill_w > 0 {
            look::round(ui, pb_x, pb_y, fill_w, pb_h, ui.px(6), COLOR_GREEN, 1.0);
            look::glow_round(ui, pb_x, pb_y, fill_w, pb_h, ui.px(6), COLOR_GREEN, 0.8);
        }

        // Stats
        let dl_mb = p.downloaded as f64 / 1_048_576.0;
        let tot_mb = p.total as f64 / 1_048_576.0;
        let speed_mb = p.speed as f64 / 1_048_576.0;

        let stats_str = if p.total > 0 {
            format!("{:.1} MB / {:.1} MB ({:.0}%)   •   {:.2} MB/s", dl_mb, tot_mb, p.percent * 100.0, speed_mb)
        } else {
            format!("{:.1} MB đã tải   •   {:.2} MB/s", dl_mb, speed_mb)
        };
        ui.text(mx + ui.px(36), my + ui.px(200), &stats_str, 20, COLOR_YELLOW);

        // Cancel button hint
        ui.text_center(w / 2, my + mh - ui.px(42), "Nhấn [B] hoặc [MENU] để hủy tải về", 19, COLOR_DIM);
    }

    fn draw_message_dialog(&self, ui: &mut Ui, title: &str, message: &str, is_error: bool) {
        let (w, h) = (ui.w(), ui.h());

        let mw = ui.px(740);
        let mh = ui.px(340);
        let mx = (w - mw) / 2;
        let my = (h - mh) / 2;

        let border_c = if is_error { COLOR_RED } else { COLOR_GREEN };

        look::round(ui, mx, my, mw, mh, ui.px(16), COLOR_SURFACE, 0.98);
        look::glow_round(ui, mx, my, mw, mh, ui.px(16), border_c, 0.6);
        look::outline(ui, mx, my, mw, mh, ui.px(16), ui.px(2), border_c, 1.0);

        ui.text(mx + ui.px(36), my + ui.px(32), title, 24, border_c);

        let mut line_y = my + ui.px(80);
        for line in message.lines() {
            ui.text(mx + ui.px(36), line_y, line, 20, COLOR_TEXT);
            line_y += ui.px(30);
        }

        let btn_y = my + mh - ui.px(60);
        look::round(ui, mx + mw / 2 - ui.px(100), btn_y, ui.px(200), ui.px(40), ui.px(8), border_c, 1.0);
        ui.text_center(mx + mw / 2, btn_y + ui.px(9), "[A] ĐÓNG", 20, COLOR_INK);
    }

    fn draw_footer(&self, ui: &mut Ui) {
        let (w, h) = (ui.w(), ui.h());
        let fy = h - ui.px(42);

        let hint = match self.tab {
            CategoryTab::Downloaded => {
                "[D-pad] Di chuyển   [A] Xem chi tiết   [L1/R1] Chuyển mục   [MENU] Thoát"
            }
            _ => {
                "[D-pad] Di chuyển   [A] Xem & Tải về   [X] Tìm kiếm   [Y] Tải lại   [L1/R1] Mục khác   [MENU] Thoát"
            }
        };

        look::line_h(ui, 0, h - ui.px(54), w, COLOR_RAISED);
        ui.text(ui.px(30), fy, hint, 18, COLOR_DIM);

        if self.page > 1 {
            let p_str = format!("Trang {}", self.page);
            ui.text(w - ui.px(120), fy, &p_str, 18, COLOR_ACCENT);
        }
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
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());

    let preview_out = value("--preview");

    // Resolve inbox destination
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

    let screen = if preview_out.is_some() {
        Screen::offscreen(1280, 720)
    } else {
        match Screen::open() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Failed to open display (DRM / /dev/fb0): {}", e);
                eprintln!("Falling back to 1280x720 offscreen memory mode");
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

    let mut pads = Pads::scan();
    let mut app = App::new(inbox_path);

    // If preview mode, populate mock data and render once to file
    if let Some(out_path) = preview_out {
        app.items = vec![
            AppItem {
                id: "1".into(),
                title: "Darkwatch".into(),
                version: "v3.7".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/darkwatch-135941/".into(),
            },
            AppItem {
                id: "2".into(),
                title: "Hollow Knight: Silksong".into(),
                version: "v1.2.0 + MOD Menu".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/action/hollow-knight-silksong-130787/".into(),
            },
            AppItem {
                id: "3".into(),
                title: "GTA: San Andreas – Definitive".into(),
                version: "v1.84".into(),
                edition: "Original".into(),
                url: "https://apkvision.org/games/action/gta-san-andreas-definitive-115251/".into(),
            },
            AppItem {
                id: "4".into(),
                title: "Minecraft PE".into(),
                version: "v1.21.0".into(),
                edition: "Full".into(),
                url: "https://apkvision.org/games/arcade/minecraft-pe-apk-55409/".into(),
            },
        ];
        app.draw(&mut ui);
        write_ppm(&ui.screen, &out_path);
        println!("Preview saved to {}", out_path);
        return;
    }

    // Initial load
    app.load_catalog();

    let mut keys = Vec::with_capacity(32);

    loop {
        // Pump background tasks
        app.pump();

        // Poll inputs
        keys.clear();
        pads.poll(&mut keys);

        let mut exit = false;
        for k in keys.drain(..) {
            if app.handle_key(k) {
                exit = true;
                break;
            }
        }

        if exit {
            break;
        }

        // Render frame
        app.draw(&mut ui);
        ui.screen.present();

        std::thread::sleep(Duration::from_millis(16)); // ~60 FPS
    }
}
