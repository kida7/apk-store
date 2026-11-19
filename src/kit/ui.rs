//! Drawing kit shared by the Keelson apps (installer, APK Installer): panels, text, dots, the K mark.
//! Layout is designed at 1280x720 and scaled by height (1024x768 Brick Pro gets the same look).
use crate::kit::screen::Screen;
use crate::kit::text::Text;

pub type Rgb = (u8, u8, u8);
pub const BG_TOP: Rgb = (14, 12, 18);
pub const BG_BOTTOM: Rgb = (26, 20, 30);
pub const PANEL: Rgb = (30, 26, 36);
pub const LINE: Rgb = (58, 50, 66);
pub const TEXT: Rgb = (240, 236, 232);
pub const DIM: Rgb = (150, 142, 156);
pub const ACCENT: Rgb = (255, 140, 30);
pub const OK: Rgb = (90, 205, 120);
pub const WARN: Rgb = (240, 190, 80);
pub const BAD: Rgb = (235, 70, 70);
pub const OFF: Rgb = (95, 88, 100);

pub struct Ui { pub screen: Screen, text: Text, pub s: f32, pub wide: bool }

impl Ui {
    pub fn new(screen: Screen) -> Result<Ui, String> {
        let text = Text::new(screen.channel_offsets())?;
        // Landscape screens use the 1280x720 design; portrait/narrow ones a 720-wide stacked one.
        let (w, h) = (screen.width as f32, screen.height as f32);
        let mut wide = w >= h * 1.3;
        let mut s = if wide { (h / 720.0).min(w / 1280.0) } else { (w / 720.0).min(h / 1280.0) };
        // With the panel's size known, a design pixel has the same physical size everywhere: the size it has
        // on the Smart Pro (1280x720 on 4.96", 296 dpi), at least 560 design pixels tall; the two-column
        // design when that leaves it 1100 wide (a 3.2" 1024x768 Brick: one column, larger than by resolution).
        if w >= h {
            if let Some(inches) = screen.diagonal_inches() {
                let dpi = (w * w + h * h).sqrt() / inches;
                s = (dpi / 296.0).min(h / 560.0).max(0.5);
                wide = w / s >= 1100.0;
            }
        }
        Ok(Ui { screen, text, s, wide })
    }
    pub fn w(&self) -> i32 { self.screen.width as i32 }
    pub fn h(&self) -> i32 { self.screen.height as i32 }
    /// A design-space length (1280x720) in screen pixels.
    pub fn px(&self, v: i32) -> i32 { (v as f32 * self.s).round() as i32 }

    pub fn background(&mut self) {
        let (w, h) = (self.screen.width, self.screen.height);
        for y in 0..h {
            let t = y as f32 / h as f32;
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
            let c = self.screen.rgb(mix(BG_TOP.0, BG_BOTTOM.0), mix(BG_TOP.1, BG_BOTTOM.1), mix(BG_TOP.2, BG_BOTTOM.2));
            self.screen.canvas[y * w..(y + 1) * w].fill(c);
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        let color = self.screen.rgb(c.0, c.1, c.2);
        let (sw, sh) = (self.screen.width as i32, self.screen.height as i32);
        let (x0, y0, x1, y1) = (x.max(0), y.max(0), (x + w).min(sw), (y + h).min(sh));
        if x0 >= x1 || y0 >= y1 { return; }
        for row in y0..y1 {
            let o = row as usize * self.screen.width;
            self.screen.canvas[o + x0 as usize..o + x1 as usize].fill(color);
        }
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Rgb) {
        self.rect(x, y, w, t, c); self.rect(x, y + h - t, w, t, c);
        self.rect(x, y, t, h, c); self.rect(x + w - t, y, t, h, c);
    }

    /// A panel with cut corners (the icon's plate shape), filled and outlined.
    pub fn plate(&mut self, x: i32, y: i32, w: i32, h: i32, fill: Rgb, edge: Rgb) {
        let cut = self.px(14).min(h / 4);
        let t = self.px(2).max(1);
        for i in 0..h {
            let inset = if i < cut { cut - i } else if i >= h - cut { i - (h - cut) + 1 } else { 0 };
            self.rect(x + inset, y + i, w - 2 * inset, 1, fill);
            self.rect(x + inset, y + i, t, 1, edge);
            self.rect(x + w - inset - t, y + i, t, 1, edge);
        }
        self.rect(x + cut, y, w - 2 * cut, t, edge);
        self.rect(x + cut, y + h - t, w - 2 * cut, t, edge);
    }

    pub fn text(&mut self, x: i32, y: i32, s: &str, size: i32, c: Rgb) {
        let size = self.px(size).max(8) as u32;
        let (w, h) = (self.screen.width, self.screen.height);
        self.text.draw(&mut self.screen.canvas, w, w, h, x, y, s, size, c);
    }

    pub fn measure(&self, s: &str, size: i32) -> i32 { self.text.measure(s, self.px(size).max(8) as u32).ceil() as i32 }

    pub fn text_center(&mut self, cx: i32, y: i32, s: &str, size: i32, c: Rgb) {
        let w = self.measure(s, size);
        self.text(cx - w / 2, y, s, size, c);
    }

    /// Cuts `s` with "..." at the front so it fits `max` pixels (file paths keep their end).
    pub fn fit_left(&self, s: &str, size: i32, max: i32) -> String {
        if self.measure(s, size) <= max { return s.to_string(); }
        let chars: Vec<char> = s.chars().collect();
        for start in 1..chars.len() {
            let t: String = std::iter::once('…').chain(chars[start..].iter().copied()).collect();
            if self.measure(&t, size) <= max { return t; }
        }
        String::new()
    }

    /// Splits `s` into lines no wider than `max` pixels.
    pub fn wrap(&self, s: &str, size: i32, max: i32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in s.split_whitespace() {
            let t = if cur.is_empty() { word.to_string() } else { format!("{} {}", cur, word) };
            if self.measure(&t, size) > max && !cur.is_empty() { lines.push(std::mem::take(&mut cur)); cur = word.to_string(); } else { cur = t; }
        }
        if !cur.is_empty() { lines.push(cur); }
        lines
    }

    pub fn dot(&mut self, cx: i32, cy: i32, r: i32, c: Rgb) {
        for dy in -r..=r {
            let half = ((r * r - dy * dy) as f32).sqrt() as i32;
            self.rect(cx - half, cy + dy, 2 * half + 1, 1, c);
        }
    }

    /// The blade-K mark from the app icon, `size` high, top-left at (x, y).
    pub fn mark(&mut self, x: i32, y: i32, size: i32, c: Rgb) {
        let u = |v: i32| v * size / 110;
        // spine
        for i in 0..u(110) { let tw = u(20) - (i * u(4) / u(110).max(1)); self.rect(x, y + i, tw.max(1), 1, c); }
        // upper blade: from mid-spine up to the top right, tapering
        let (ux0, uy0, ux1, uy1) = (x + u(24), y + u(56), x + u(88), y);
        let steps = u(64).max(1);
        for i in 0..steps {
            let px = ux0 + (ux1 - ux0) * i / steps; let py = uy0 + (uy1 - uy0) * i / steps;
            let t = u(14) - u(10) * i / steps; self.rect(px, py, t.max(2), t.max(2), c);
        }
        // lower blade: from mid-spine down to the bottom right
        let (lx0, ly0, lx1, ly1) = (x + u(24), y + u(58), x + u(92), y + u(110));
        let steps = u(68).max(1);
        for i in 0..steps {
            let px = lx0 + (lx1 - lx0) * i / steps; let py = ly0 + (ly1 - ly0) * i / steps;
            let t = u(14) - u(8) * i / steps; self.rect(px, py, t.max(2), t.max(2), c);
        }
    }

    /// A band of diagonal hazard stripes in `c` across (x, y, w, h), shifted right by `phase` pixels.
    pub fn hazard(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, phase: i32) {
        let period = self.px(28).max(4);
        for row in 0..h {
            let mut col = (h - row) + phase.rem_euclid(period) - 2 * period;
            while col < w {
                let a = (x + col).max(x); let b = (x + col + period / 2).min(x + w);
                if b > a { self.rect(a, y + row, b - a, 1, c); }
                col += period;
            }
        }
    }

    /// Darkens everything drawn so far to `keep`/256 of its brightness (backdrop for dialogs).
    pub fn shade(&mut self, keep: u32) {
        let off = self.screen.channel_offsets();
        for p in self.screen.canvas.iter_mut() {
            let ch = |o: u32| (((*p >> o) & 0xFF) * keep / 256) << o;
            *p = ch(off[0]) | ch(off[1]) | ch(off[2]);
        }
    }

    /// Alpha-blends an RGBA image (already at its final size) with its top-left at (x, y).
    pub fn image(&mut self, x: i32, y: i32, img: &crate::kit::png::Image) {
        let (sw, sh) = (self.screen.width as i32, self.screen.height as i32);
        let off = self.screen.channel_offsets();
        for row in 0..img.h as i32 {
            let py = y + row;
            if py < 0 || py >= sh { continue; }
            for col in 0..img.w as i32 {
                let px = x + col;
                if px < 0 || px >= sw { continue; }
                let p = &img.rgba[((row as usize) * img.w + col as usize) * 4..];
                let a = p[3] as u32;
                if a == 0 { continue; }
                let dst = &mut self.screen.canvas[py as usize * self.screen.width + px as usize];
                let mix = |ch: u32, fg: u8| -> u32 { (((*dst >> ch) & 0xFF) * (255 - a) + fg as u32 * a) / 255 };
                *dst = (mix(off[0], p[0]) << off[0]) | (mix(off[1], p[1]) << off[1]) | (mix(off[2], p[2]) << off[2]);
            }
        }
    }

    pub fn present(&mut self) { self.screen.present(); }
}
