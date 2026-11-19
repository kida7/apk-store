//! Screen: an off-screen canvas presented on DRM/KMS (preferred) or /dev/fb0 (fallback, e.g. Brick Pro).
//! Draw into `canvas` (stride = width), then `present()` copies it to the display in one go, so a frame
//! that is being redrawn never shows half-finished.
use crate::kit::drm::Drm;
use crate::kit::fb::Fb;

enum Backend { Drm(Drm), Fb(Fb), Memory }

pub struct Screen {
    backend: Backend,
    pub width: usize, pub height: usize,
    pub canvas: Vec<u32>,
    off: [u32; 3],
    mm: (u32, u32),
}

impl Screen {
    pub fn open() -> Result<Screen, String> {
        let drm_err = match Drm::open("/dev/dri/card0") {
            Ok(d) => { let mm = d.mm; let mut s = Self::new(d.width as usize, d.height as usize, d.channel_offsets(), Backend::Drm(d)); s.mm = mm; return Ok(s) }
            Err(e) => e.to_string(),
        };
        match Fb::open("/dev/fb0") {
            // fb0 must be self-consistent: an emulation whose line length is shorter than its width is useless.
            Ok(f) if f.stride_px() >= f.width as usize => {
                Ok(Self::new(f.width as usize, f.height as usize, f.channel_offsets(), Backend::Fb(f)))
            }
            Ok(_) => Err(format!("{}; /dev/fb0 has an inconsistent line length", drm_err)),
            Err(e) => Err(format!("{}; fb0: {}", drm_err, e)),
        }
    }

    /// A canvas with no display behind it (previews and tests); XRGB8888 like DRM.
    pub fn offscreen(width: usize, height: usize) -> Screen { Self::new(width, height, [16, 8, 0], Backend::Memory) }

    fn new(width: usize, height: usize, off: [u32; 3], backend: Backend) -> Screen {
        Screen { backend, width, height, canvas: vec![0; width * height], off, mm: (0, 0) }
    }

    /// The panel's diagonal in inches, for drawing at the same physical size on every screen: the size the
    /// display reports, else KEELSON_SCREEN_INCHES, else the TrimUI panel of this resolution (the TrimUIs
    /// report none), else None.
    pub fn diagonal_inches(&self) -> Option<f32> {
        let (mw, mh) = (self.mm.0 as f32, self.mm.1 as f32);
        if mw > 20.0 && mh > 20.0 { return Some((mw * mw + mh * mh).sqrt() / 25.4); }
        if let Some(v) = std::env::var("KEELSON_SCREEN_INCHES").ok().and_then(|v| v.parse::<f32>().ok()) {
            if v > 1.0 { return Some(v); }
        }
        let (w, h) = (self.width.max(self.height), self.width.min(self.height));
        match (w, h) {
            (1280, 720) => Some(4.96),   // TrimUI Smart Pro, Smart Pro S
            (1024, 768) => Some(3.2),    // TrimUI Brick, Brick Pro
            _ => None,
        }
    }

    pub fn backend_name(&self) -> &'static str { match self.backend { Backend::Drm(_) => "drm", Backend::Fb(_) => "fb0", Backend::Memory => "memory" } }
    pub fn channel_offsets(&self) -> [u32; 3] { self.off }
    pub fn rgb(&self, r: u8, g: u8, b: u8) -> u32 {
        ((r as u32) << self.off[0]) | ((g as u32) << self.off[1]) | ((b as u32) << self.off[2])
    }

    pub fn present(&mut self) {
        let (w, h) = (self.width, self.height);
        match &mut self.backend {
            Backend::Drm(d) => {
                let sp = d.stride / 4;
                let dst = d.pixels();
                for y in 0..h { dst[y * sp..y * sp + w].copy_from_slice(&self.canvas[y * w..(y + 1) * w]); }
                d.flip();
            }
            Backend::Fb(f) => {
                let sp = f.stride_px();
                let dst = f.back();
                for y in 0..h { dst[y * sp..y * sp + w].copy_from_slice(&self.canvas[y * w..(y + 1) * w]); }
                f.flip();
            }
            Backend::Memory => {}
        }
    }
}
