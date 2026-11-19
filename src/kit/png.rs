//! Minimal PNG decoder for app icons: 8-bit greyscale, grey+alpha, RGB, RGBA and palette (with tRNS),
//! non-interlaced. Output is straight (non-premultiplied) RGBA. Anything else returns None.
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

#[derive(Clone)]
pub struct Image { pub w: usize, pub h: usize, pub rgba: Vec<u8> }

fn be32(b: &[u8]) -> u32 { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }

pub fn decode(data: &[u8]) -> Option<Image> {
    if data.len() < 8 || &data[..8] != b"\x89PNG\r\n\x1a\n" { return None; }
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut idat = Vec::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut i = 8;
    while i + 8 <= data.len() {
        let len = be32(&data[i..]) as usize;
        let kind = &data[i + 4..i + 8];
        let body = data.get(i + 8..i + 8 + len)?;
        match kind {
            b"IHDR" if len >= 13 => {
                w = be32(body) as usize; h = be32(&body[4..]) as usize;
                depth = body[8]; ctype = body[9]; interlace = body[12];
            }
            b"PLTE" => palette = body.chunks(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
            b"tRNS" if ctype == 3 => for (k, &a) in body.iter().enumerate() { if let Some(p) = palette.get_mut(k) { p[3] = a; } },
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        i += 12 + len;
    }
    if w == 0 || h == 0 || w > 4096 || h > 4096 || depth != 8 || interlace != 0 { return None; }
    let channels = match ctype { 0 => 1, 2 => 3, 3 => 1, 4 => 2, 6 => 4, _ => return None };
    let stride = w * channels;
    let raw = decompress_to_vec_zlib_with_limit(&idat, (stride + 1) * h).ok()?;
    if raw.len() < (stride + 1) * h { return None; }
    // undo the per-row filters
    let mut pix = vec![0u8; stride * h];
    for y in 0..h {
        let filter = raw[y * (stride + 1)];
        let src = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        for x in 0..stride {
            let a = if x >= channels { pix[y * stride + x - channels] as i32 } else { 0 };
            let b = if y > 0 { pix[(y - 1) * stride + x] as i32 } else { 0 };
            let c = if x >= channels && y > 0 { pix[(y - 1) * stride + x - channels] as i32 } else { 0 };
            let pred = match filter {
                0 => 0, 1 => a, 2 => b, 3 => (a + b) / 2,
                4 => { let p = a + b - c; let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                       if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c } }
                _ => return None,
            };
            pix[y * stride + x] = (src[x] as i32 + pred) as u8;
        }
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for p in pix.chunks(channels) {
        match ctype {
            0 => rgba.extend_from_slice(&[p[0], p[0], p[0], 255]),
            2 => rgba.extend_from_slice(&[p[0], p[1], p[2], 255]),
            3 => rgba.extend_from_slice(palette.get(p[0] as usize).unwrap_or(&[0, 0, 0, 0])),
            4 => rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
            _ => rgba.extend_from_slice(p),
        }
    }
    Some(Image { w, h, rgba })
}

impl Image {
    /// The image cut down to its visible pixels (icons often carry wide transparent margins).
    pub fn cropped_to_alpha(&self) -> Image {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for y in 0..self.h { for x in 0..self.w {
            if self.rgba[(y * self.w + x) * 4 + 3] > 8 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1); }
        } }
        if x0 >= x1 || y0 >= y1 { return Image { w: self.w, h: self.h, rgba: self.rgba.clone() }; }
        let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 { rgba.extend_from_slice(&self.rgba[(y * self.w + x0) * 4..(y * self.w + x1) * 4]); }
        Image { w: x1 - x0, h: y1 - y0, rgba }
    }

    /// Box-filtered resize (good for the large downscales icons need), alpha-weighted so edges stay clean.
    pub fn resized(&self, nw: usize, nh: usize) -> Image {
        let mut out = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            let (y0, y1) = (y * self.h / nh, ((y + 1) * self.h / nh).max(y * self.h / nh + 1));
            for x in 0..nw {
                let (x0, x1) = (x * self.w / nw, ((x + 1) * self.w / nw).max(x * self.w / nw + 1));
                let (mut r, mut g, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
                for sy in y0..y1.min(self.h) {
                    for sx in x0..x1.min(self.w) {
                        let p = &self.rgba[(sy * self.w + sx) * 4..];
                        let pa = p[3] as u64;
                        r += p[0] as u64 * pa; g += p[1] as u64 * pa; b += p[2] as u64 * pa; a += pa; n += 1;
                    }
                }
                let o = (y * nw + x) * 4;
                if a > 0 { out[o] = (r / a) as u8; out[o + 1] = (g / a) as u8; out[o + 2] = (b / a) as u8; }
                out[o + 3] = (a / n.max(1)) as u8;
            }
        }
        Image { w: nw, h: nh, rgba: out }
    }
}
