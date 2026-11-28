//! On-screen QWERTY virtual keyboard for TrimUI: enables typing and searching
//! using D-pad, face buttons (A, B, X, Y), shoulder buttons (L1/R1), and Start.

use crate::kit::ui::{Rgb, Ui};
use crate::look;

pub const KEY_BG: Rgb = (36, 39, 49);
pub const KEY_SEL: Rgb = (92, 150, 255);
pub const KEY_LIT: Rgb = (45, 65, 105);
pub const KEY_TEXT: Rgb = (238, 240, 244);
pub const KEY_DIM: Rgb = (148, 154, 168);
pub const KEY_INK: Rgb = (12, 16, 20);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Char(char, char), // (lower, upper)
    Caps,
    Page,
    Space,
    Backspace,
    Search,
    Clear,
}

pub struct KeyDef {
    pub label: &'static str,
    pub kind: KeyKind,
    pub weight: f32, // width ratio relative to standard key
}

pub struct VirtualKeyboard {
    pub text: String,
    pub row: usize,
    pub col: usize,
    pub page: usize, // 0 = Letters, 1 = Symbols
    pub caps: bool,
}

impl VirtualKeyboard {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            row: 0,
            col: 0,
            page: 0,
            caps: false,
        }
    }

    pub fn reset(&mut self, initial_text: &str) {
        self.text = initial_text.to_string();
        self.row = 1;
        self.col = 0;
    }

    fn rows(&self) -> Vec<Vec<KeyDef>> {
        if self.page == 0 {
            vec![
                vec![
                    k('1', '!'), k('2', '@'), k('3', '#'), k('4', '$'), k('5', '%'),
                    k('6', '^'), k('7', '&'), k('8', '*'), k('9', '('), k('0', ')'),
                ],
                vec![
                    k('q', 'Q'), k('w', 'W'), k('e', 'E'), k('r', 'R'), k('t', 'T'),
                    k('y', 'Y'), k('u', 'U'), k('i', 'I'), k('o', 'O'), k('p', 'P'),
                ],
                vec![
                    k('a', 'A'), k('s', 'S'), k('d', 'D'), k('f', 'F'), k('g', 'G'),
                    k('h', 'H'), k('j', 'J'), k('k', 'K'), k('l', 'L'), k('-', '_'),
                ],
                vec![
                    KeyDef { label: "CAPS", kind: KeyKind::Caps, weight: 1.5 },
                    k('z', 'Z'), k('x', 'X'), k('c', 'C'), k('v', 'V'),
                    k('b', 'B'), k('n', 'N'), k('m', 'M'),
                    KeyDef { label: "XÓA", kind: KeyKind::Backspace, weight: 1.5 },
                ],
                vec![
                    KeyDef { label: "?123", kind: KeyKind::Page, weight: 1.5 },
                    KeyDef { label: "DẤU CÁCH", kind: KeyKind::Space, weight: 4.0 },
                    KeyDef { label: "TÌM KIẾM", kind: KeyKind::Search, weight: 2.5 },
                    KeyDef { label: "XOÁ HẾT", kind: KeyKind::Clear, weight: 1.5 },
                ],
            ]
        } else {
            vec![
                vec![
                    k('!', '1'), k('@', '2'), k('#', '3'), k('$', '4'), k('%', '5'),
                    k('^', '6'), k('&', '7'), k('*', '8'), k('(', '9'), k(')', '0'),
                ],
                vec![
                    k('+', '+'), k('=', '='), k('{', '{'), k('}', '}'), k('[', '['),
                    k(']', ']'), k('|', '|'), k('\\', '\\'), k('/', '/'), k('~', '~'),
                ],
                vec![
                    k(':', ':'), k(';', ';'), k('"', '"'), k('\'', '\''), k('<', '<'),
                    k('>', '>'), k('?', '?'), k(',', ','), k('.', '.'), k('_', '_'),
                ],
                vec![
                    KeyDef { label: "ABC", kind: KeyKind::Page, weight: 1.5 },
                    k('-', '-'), k('`', '`'), k('@', '@'), k('.', '.'),
                    k('/', '/'), k(':', ':'), k('$', '$'),
                    KeyDef { label: "XÓA", kind: KeyKind::Backspace, weight: 1.5 },
                ],
                vec![
                    KeyDef { label: "ABC", kind: KeyKind::Page, weight: 1.5 },
                    KeyDef { label: "DẤU CÁCH", kind: KeyKind::Space, weight: 4.0 },
                    KeyDef { label: "TÌM KIẾM", kind: KeyKind::Search, weight: 2.5 },
                    KeyDef { label: "XOÁ HẾT", kind: KeyKind::Clear, weight: 1.5 },
                ],
            ]
        }
    }

    pub fn move_up(&mut self) {
        if self.row > 0 {
            self.row -= 1;
            let n = self.rows()[self.row].len();
            if self.col >= n { self.col = n - 1; }
        }
    }

    pub fn move_down(&mut self) {
        let max_r = self.rows().len() - 1;
        if self.row < max_r {
            self.row += 1;
            let n = self.rows()[self.row].len();
            if self.col >= n { self.col = n - 1; }
        }
    }

    pub fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else {
            let n = self.rows()[self.row].len();
            self.col = n - 1;
        }
    }

    pub fn move_right(&mut self) {
        let n = self.rows()[self.row].len();
        if self.col + 1 < n {
            self.col += 1;
        } else {
            self.col = 0;
        }
    }

    pub fn type_selected(&mut self) -> Option<String> {
        let rows = self.rows();
        let key = &rows[self.row][self.col];
        match key.kind {
            KeyKind::Char(lo, up) => {
                let c = if self.caps { up } else { lo };
                self.text.push(c);
                None
            }
            KeyKind::Caps => {
                self.caps = !self.caps;
                None
            }
            KeyKind::Page => {
                self.page = if self.page == 0 { 1 } else { 0 };
                let n = self.rows()[self.row].len();
                if self.col >= n { self.col = n - 1; }
                None
            }
            KeyKind::Space => {
                self.text.push(' ');
                None
            }
            KeyKind::Backspace => {
                self.text.pop();
                None
            }
            KeyKind::Search => {
                Some(self.text.trim().to_string())
            }
            KeyKind::Clear => {
                self.text.clear();
                None
            }
        }
    }

    pub fn backspace(&mut self) {
        self.text.pop();
    }

    pub fn space(&mut self) {
        self.text.push(' ');
    }

    pub fn toggle_caps(&mut self) {
        self.caps = !self.caps;
    }

    pub fn toggle_page(&mut self) {
        self.page = if self.page == 0 { 1 } else { 0 };
        let n = self.rows()[self.row].len();
        if self.col >= n { self.col = n - 1; }
    }

    pub fn draw(&self, ui: &mut Ui, title: &str) {
        let (w, h) = (ui.w(), ui.h());

        // Background dim
        look::round(ui, ui.px(40), ui.px(30), w - ui.px(80), h - ui.px(60), ui.px(16), look::SURFACE, 0.95);
        look::outline(ui, ui.px(40), ui.px(30), w - ui.px(80), h - ui.px(60), ui.px(16), ui.px(1), look::EDGE, 0.8);

        // Header Title
        ui.text(ui.px(70), ui.px(50), title, 24, look::TEXT);

        // Search Input Box
        let box_x = ui.px(70);
        let box_y = ui.px(86);
        let box_w = w - ui.px(140);
        let box_h = ui.px(50);
        look::round(ui, box_x, box_y, box_w, box_h, ui.px(10), look::RAISED, 1.0);
        look::glow_round(ui, box_x, box_y, box_w, box_h, ui.px(10), KEY_SEL, 0.6);

        let display_text = if self.text.is_empty() {
            "Nhập tên game hoặc ứng dụng cần tìm... |".to_string()
        } else {
            format!("{}|", self.text)
        };
        let text_color = if self.text.is_empty() { KEY_DIM } else { look::TEXT };
        ui.text(box_x + ui.px(18), box_y + ui.px(12), &display_text, 22, text_color);

        // Keyboard layout
        let kb_y = ui.px(150);
        let rows = self.rows();
        let total_kb_w = box_w;
        let row_h = ui.px(46);
        let gap = ui.px(6);

        for (r_idx, row) in rows.iter().enumerate() {
            let total_weights: f32 = row.iter().map(|k| k.weight).sum();
            let unit_w = (total_kb_w as f32 - (row.len() as f32 - 1.0) * gap as f32) / total_weights;
            let mut cur_x = box_x as f32;
            let cur_y = kb_y + r_idx as i32 * (row_h + gap);

            for (c_idx, key) in row.iter().enumerate() {
                let kw = (unit_w * key.weight).round() as i32;
                let is_sel = r_idx == self.row && c_idx == self.col;
                let is_lit = (key.kind == KeyKind::Caps && self.caps) || key.kind == KeyKind::Search;

                let fill = if is_sel {
                    KEY_SEL
                } else if is_lit {
                    KEY_LIT
                } else {
                    KEY_BG
                };

                look::round(ui, cur_x as i32, cur_y, kw, row_h, ui.px(8), fill, 1.0);
                if is_sel {
                    look::glow_round(ui, cur_x as i32, cur_y, kw, row_h, ui.px(8), KEY_SEL, 0.9);
                }

                let label_text = match key.kind {
                    KeyKind::Char(lo, up) => (if self.caps { up } else { lo }).to_string(),
                    _ => key.label.to_string(),
                };

                let font_size = if matches!(key.kind, KeyKind::Char(_, _)) { 22 } else { 16 };
                let text_c = if is_sel { KEY_INK } else { KEY_TEXT };
                ui.text_center(cur_x as i32 + kw / 2, cur_y + ui.px(11), &label_text, font_size, text_c);

                cur_x += kw as f32 + gap as f32;
            }
        }

        // Footer Hints with unified keycap pills
        let cy = h - ui.px(52);
        let hints = [
            ("▲ ▼ ◄ ►", "Di chuyển"),
            ("A", "Chọn"),
            ("B", "Xóa"),
            ("X", "Cách"),
            ("Y", "Hoa"),
            ("START", "Tìm"),
            ("MENU", "Đóng"),
        ];
        let max_x = w - ui.px(60);
        let mut hx = ui.px(70);
        for (k, lbl) in hints {
            let kw = look::keycap(ui, hx, cy, k, 18);
            let lw = ui.measure(lbl, 19);
            if hx + kw + lw + ui.px(10) > max_x {
                break;
            }
            hx += kw + ui.px(8);
            ui.text(hx, cy - ui.px(19) * 52 / 100, lbl, 19, KEY_DIM);
            hx += lw + ui.px(18);
        }
    }
}

fn k(lo: char, up: char) -> KeyDef {
    KeyDef {
        label: "",
        kind: KeyKind::Char(lo, up),
        weight: 1.0,
    }
}
