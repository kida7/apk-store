//! The app's own drawing on top of the Keelson kit: rounded, anti-aliased shapes with opacity, for a
//! softer look than the kit's cut-corner plates. Everything is in screen pixels (callers use ui.px).
use crate::kit::ui::{Rgb, Ui};

pub const BG: Rgb = (11, 14, 20);
pub const SURFACE: Rgb = (19, 24, 34);
pub const RAISED: Rgb = (28, 36, 50);
pub const EDGE: Rgb = (35, 45, 63);
pub const EDGE_FOCUS: Rgb = (55, 70, 96);
pub const TEXT: Rgb = (241, 245, 249);
pub const DIM: Rgb = (148, 163, 184);
pub const GREEN: Rgb = (52, 211, 153);
pub const BLUE: Rgb = (14, 165, 233);
pub const SKY: Rgb = (56, 189, 248);
pub const RED: Rgb = (248, 113, 113);
pub const YELLOW: Rgb = (251, 191, 36);
/// text drawn on an accent fill
pub const INK: Rgb = (11, 14, 20);

/// The background: a dark vertical gradient
pub fn background(ui: &mut Ui) {
    let (w, h) = (ui.screen.width, ui.screen.height);
    for y in 0..h {
        let t = y as f32 / h as f32;
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
        let c = ui.screen.rgb(mix(BG.0, 18), mix(BG.1, 23), mix(BG.2, 34));
        ui.screen.canvas[y * w..(y + 1) * w].fill(c);
    }
}

/// blends C over the pixel at (x, y) with coverage A (0..1)
pub fn blend(ui: &mut Ui, x: i32, y: i32, c: Rgb, a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x >= ui.w() || y >= ui.h() { return; }
    let off = ui.screen.channel_offsets();
    let idx = y as usize * ui.screen.width + x as usize;
    let p = ui.screen.canvas[idx];
    let a = a.min(1.0);
    let mix = |o: u32, fg: u8| -> u32 { let bg = ((p >> o) & 0xFF) as f32; ((bg + (fg as f32 - bg) * a).round() as u32).min(255) };
    ui.screen.canvas[idx] = (mix(off[0], c.0) << off[0]) | (mix(off[1], c.1) << off[1]) | (mix(off[2], c.2) << off[2]);
}

/// A rounded rectangle filled with C at opacity ALPHA (0..1), radius R, edges anti-aliased
pub fn round(ui: &mut Ui, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb, alpha: f32) {
    if w <= 0 || h <= 0 { return; }
    let r = r.min(w / 2).min(h / 2).max(0) as f32;
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + w).min(ui.w()), (y + h).min(ui.h()));
    if x0 >= x1 || y0 >= y1 { return; }   // wholly off the screen: the row slices below would be reversed
    for py in y0..y1 {
        let fy = py as f32 + 0.5 - y as f32;
        let dy = if fy < r { r - fy } else if fy > h as f32 - r { fy - (h as f32 - r) } else { 0.0 };
        if dy == 0.0 && alpha >= 1.0 {   // a straight row: one fill
            let color = ui.screen.rgb(c.0, c.1, c.2);
            let o = py as usize * ui.screen.width;
            ui.screen.canvas[o + x0 as usize..o + x1 as usize].fill(color);
            continue;
        }
        for px in x0..x1 {
            let fx = px as f32 + 0.5 - x as f32;
            let dx = if fx < r { r - fx } else if fx > w as f32 - r { fx - (w as f32 - r) } else { 0.0 };
            let cover = if dx > 0.0 && dy > 0.0 { (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            blend(ui, px, py, c, cover * alpha);
        }
    }
}

/// A rounded rectangle with vertical gradient from c_top to c_bot
pub fn round_gradient(ui: &mut Ui, x: i32, y: i32, w: i32, h: i32, r: i32, c_top: Rgb, c_bot: Rgb, alpha: f32) {
    if w <= 0 || h <= 0 { return; }
    let r = r.min(w / 2).min(h / 2).max(0) as f32;
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + w).min(ui.w()), (y + h).min(ui.h()));
    if x0 >= x1 || y0 >= y1 { return; }   // wholly off the screen: the row slices below would be reversed
    for py in y0..y1 {
        let fy = py as f32 + 0.5 - y as f32;
        let t = (fy / h as f32).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        let c = (mix(c_top.0, c_bot.0), mix(c_top.1, c_bot.1), mix(c_top.2, c_bot.2));
        let dy = if fy < r { r - fy } else if fy > h as f32 - r { fy - (h as f32 - r) } else { 0.0 };
        if dy == 0.0 && alpha >= 1.0 {
            let color = ui.screen.rgb(c.0, c.1, c.2);
            let o = py as usize * ui.screen.width;
            ui.screen.canvas[o + x0 as usize..o + x1 as usize].fill(color);
            continue;
        }
        for px in x0..x1 {
            let fx = px as f32 + 0.5 - x as f32;
            let dx = if fx < r { r - fx } else if fx > w as f32 - r { fx - (w as f32 - r) } else { 0.0 };
            let cover = if dx > 0.0 && dy > 0.0 { (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            blend(ui, px, py, c, cover * alpha);
        }
    }
}

/// A filled circle centered at (cx, cy) with radius R, anti-aliased
pub fn circle(ui: &mut Ui, cx: i32, cy: i32, r: i32, c: Rgb, alpha: f32) {
    if r <= 0 { return; }
    let rf = r as f32;
    let (x0, y0) = ((cx - r - 1).max(0), (cy - r - 1).max(0));
    let (x1, y1) = ((cx + r + 2).min(ui.w()), (cy + r + 2).min(ui.h()));
    for py in y0..y1 {
        let dy = py as f32 + 0.5 - cy as f32;
        let dy2 = dy * dy;
        if dy2 > (rf + 0.5) * (rf + 0.5) { continue; }
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx as f32;
            let d = (dx * dx + dy2).sqrt();
            let cover = (rf + 0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 { blend(ui, px, py, c, cover * alpha); }
        }
    }
}

/// A circle outline T pixels wide centered at (cx, cy) with radius R, anti-aliased
pub fn circle_outline(ui: &mut Ui, cx: i32, cy: i32, r: i32, t: i32, c: Rgb, alpha: f32) {
    if r <= 0 || t <= 0 { return; }
    let rf = r as f32;
    let tf = t as f32;
    let (x0, y0) = ((cx - r - t - 1).max(0), (cy - r - t - 1).max(0));
    let (x1, y1) = ((cx + r + t + 2).min(ui.w()), (cy + r + t + 2).min(ui.h()));
    for py in y0..y1 {
        let dy = py as f32 + 0.5 - cy as f32;
        let dy2 = dy * dy;
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx as f32;
            let d = (dx * dx + dy2).sqrt();
            let dist_to_ring = (d - rf).abs();
            let cover = (tf * 0.5 + 0.5 - dist_to_ring).clamp(0.0, 1.0);
            if cover > 0.0 { blend(ui, px, py, c, cover * alpha); }
        }
    }
}

/// Anti-aliased line segment from (x0, y0) to (x1, y1) with thickness T
pub fn line(ui: &mut Ui, x0: i32, y0: i32, x1: i32, y1: i32, t: i32, c: Rgb, alpha: f32) {
    let (p0x, p0y) = (x0 as f32, y0 as f32);
    let (p1x, p1y) = (x1 as f32, y1 as f32);
    let (dx, dy) = (p1x - p0x, p1y - p0y);
    let len_sq = dx * dx + dy * dy;
    let tf = t.max(1) as f32;
    let pad = (tf / 2.0 + 1.5) as i32;
    let min_x = (x0.min(x1) - pad).max(0);
    let max_x = (x0.max(x1) + pad + 1).min(ui.w());
    let min_y = (y0.min(y1) - pad).max(0);
    let max_y = (y0.max(y1) + pad + 1).min(ui.h());
    if len_sq == 0.0 {
        circle(ui, x0, y0, t / 2, c, alpha);
        return;
    }
    for py in min_y..max_y {
        let fpy = py as f32 + 0.5;
        for px in min_x..max_x {
            let fpx = px as f32 + 0.5;
            let u = (((fpx - p0x) * dx + (fpy - p0y) * dy) / len_sq).clamp(0.0, 1.0);
            let nx = p0x + u * dx;
            let ny = p0y + u * dy;
            let dist = ((fpx - nx).powi(2) + (fpy - ny).powi(2)).sqrt();
            let cover = (tf * 0.5 + 0.5 - dist).clamp(0.0, 1.0);
            if cover > 0.0 { blend(ui, px, py, c, cover * alpha); }
        }
    }
}

/// A rounded outline T pixels wide
pub fn outline(ui: &mut Ui, x: i32, y: i32, w: i32, h: i32, r: i32, t: i32, c: Rgb, alpha: f32) {
    let r = r.min(w / 2).min(h / 2).max(0) as f32;
    let t = t.max(1) as f32;
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    for py in y.max(0)..(y + h).min(ui.h()) {
        let fy = (py as f32 + 0.5 - y as f32 - hh).abs() - (hh - r);
        for px in x.max(0)..(x + w).min(ui.w()) {
            if (px - x) as f32 > t + r && ((x + w - px) as f32) > t + r && (py - y) as f32 > t + r && ((y + h - py) as f32) > t + r { continue; }
            let fx = (px as f32 + 0.5 - x as f32 - hw).abs() - (hw - r);
            // signed distance to the rounded box: negative inside
            let d = (fx.max(0.0).powi(2) + fy.max(0.0).powi(2)).sqrt() + fx.max(fy).min(0.0) - r;
            let inside = -d;
            let cover = (inside + 0.5).clamp(0.0, 1.0) * (t - inside + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 { blend(ui, px, py, c, cover * alpha); }
        }
    }
}

/// Subtle glow outline around a rounded rectangle
pub fn glow_round(ui: &mut Ui, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb, alpha: f32) {
    outline(ui, x - 2, y - 2, w + 4, h + 4, r + 2, 2, c, alpha * 0.35);
    outline(ui, x, y, w, h, r, 2, c, alpha);
}

/// A key cap for the hints: a pill with the key's name
pub fn keycap(ui: &mut Ui, x: i32, cy: i32, key: &str, size: i32) -> i32 {
    let kw = ui.measure(key, size).max(ui.px(16)) + ui.px(22);
    let kh = ui.px(size + 12);
    round(ui, x, cy - kh / 2, kw, kh, kh / 2, RAISED, 1.0);
    outline(ui, x, cy - kh / 2, kw, kh, kh / 2, ui.px(1), EDGE_FOCUS, 0.8);
    ui.text_center(x + kw / 2, cy - ui.px(size) * 56 / 100, key, size, TEXT);
    kw
}

/// A vertical scroll bar for a list showing VISIBLE of TOTAL rows from FIRST, along (x, y, h)
pub fn scrollbar(ui: &mut Ui, x: i32, y: i32, h: i32, first: usize, visible: usize, total: usize) {
    if total <= visible || h <= 0 { return; }
    let w = ui.px(5).max(2);
    round(ui, x, y, w, h, w / 2, EDGE, 0.6);
    let th = ((h as usize * visible / total) as i32).max(ui.px(28));
    let ty = y + ((h - th) as usize * first / (total - visible)) as i32;
    round(ui, x, ty, w, th, w / 2, DIM, 1.0);
}

pub fn line_h(ui: &mut Ui, x: i32, y: i32, w: i32, c: Rgb) {
    ui.rect(x, y, w, 1, c);
}
