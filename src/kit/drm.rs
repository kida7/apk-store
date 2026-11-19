//! DRM/KMS output: one XRGB8888 dumb buffer on the connected connector's CRTC, at the CRTC's current mode.
//! Needed where /dev/fb0 is only an emulation that does not match the panel (Smart Pro S: fb0 says 1280x720
//! but its line length is 720 px, because the DSI panel is 720x1280 and the display engine rotates it).
//! Needs DRM master: open it after MainUI has exited (apps launched from MainUI already are).
use crate::kit::sys::*;
use std::fmt;

#[repr(C)]
#[derive(Default)]
struct CardRes {
    fb_id_ptr: u64, crtc_id_ptr: u64, connector_id_ptr: u64, encoder_id_ptr: u64,
    count_fbs: u32, count_crtcs: u32, count_connectors: u32, count_encoders: u32,
    min_width: u32, max_width: u32, min_height: u32, max_height: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16, hsync_start: u16, hsync_end: u16, htotal: u16, hskew: u16,
    vdisplay: u16, vsync_start: u16, vsync_end: u16, vtotal: u16, vscan: u16,
    vrefresh: u32, flags: u32, type_: u32, name: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct GetConnector {
    encoders_ptr: u64, modes_ptr: u64, props_ptr: u64, prop_values_ptr: u64,
    count_modes: u32, count_props: u32, count_encoders: u32, encoder_id: u32,
    connector_id: u32, connector_type: u32, connector_type_id: u32, connection: u32,
    mm_width: u32, mm_height: u32, subpixel: u32, pad: u32,
}

#[repr(C)]
#[derive(Default)]
struct GetEncoder { encoder_id: u32, encoder_type: u32, crtc_id: u32, possible_crtcs: u32, possible_clones: u32 }

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Crtc {
    set_connectors_ptr: u64, count_connectors: u32, crtc_id: u32, fb_id: u32, x: u32, y: u32,
    gamma_size: u32, mode_valid: u32, mode: ModeInfo,
}

#[repr(C)]
#[derive(Default)]
struct CreateDumb { height: u32, width: u32, bpp: u32, flags: u32, handle: u32, pitch: u32, size: u64 }

#[repr(C)]
#[derive(Default)]
struct MapDumb { handle: u32, pad: u32, offset: u64 }

#[repr(C)]
#[derive(Default)]
struct FbCmd { fb_id: u32, width: u32, height: u32, pitch: u32, bpp: u32, depth: u32, handle: u32 }

const fn iowr(nr: u32, size: usize) -> i32 { ioc(3, b'd', nr, size as u32) }
const GETRESOURCES: i32 = iowr(0xA0, std::mem::size_of::<CardRes>());
const GETCRTC: i32 = iowr(0xA1, std::mem::size_of::<Crtc>());
const SETCRTC: i32 = iowr(0xA2, std::mem::size_of::<Crtc>());
const GETENCODER: i32 = iowr(0xA6, std::mem::size_of::<GetEncoder>());
const GETCONNECTOR: i32 = iowr(0xA7, std::mem::size_of::<GetConnector>());
const ADDFB: i32 = iowr(0xAE, std::mem::size_of::<FbCmd>());
const RMFB: i32 = iowr(0xAF, 4);
const CREATE_DUMB: i32 = iowr(0xB2, std::mem::size_of::<CreateDumb>());
const MAP_DUMB: i32 = iowr(0xB3, std::mem::size_of::<MapDumb>());
const DESTROY_DUMB: i32 = iowr(0xB4, 4);
const CONNECTED: u32 = 1;

#[derive(Debug)]
pub struct DrmError(pub String);
impl fmt::Display for DrmError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "DRM: {}", self.0) }
}
fn err<T>(m: &str) -> Result<T, DrmError> { Err(DrmError(m.to_string())) }

struct Buf { handle: u32, fb_id: u32, map: *mut u8 }

pub struct Drm {
    fd: i32, bufs: Vec<Buf>, back: usize, reported: bool, size: usize, saved: Crtc, connector: u32, mode: ModeInfo,
    pub width: u32, pub height: u32, pub stride: usize, // stride in bytes
    /// the panel's size in millimetres as the connector reports it (0 x 0: not reported, as on the TrimUIs)
    pub mm: (u32, u32),
}

#[repr(C)]
#[derive(Default)]
struct PageFlip { crtc_id: u32, fb_id: u32, flags: u32, reserved: u32, user_data: u64 }

#[repr(C)]
#[derive(Default)]
struct DirtyFb { fb_id: u32, flags: u32, color: u32, num_clips: u32, clips_ptr: u64 }

const PAGE_FLIP: i32 = iowr(0xB0, std::mem::size_of::<PageFlip>());
const DIRTYFB: i32 = iowr(0xB1, std::mem::size_of::<DirtyFb>());

unsafe fn io<T>(fd: i32, req: i32, arg: &mut T) -> bool { ioctl(fd, req, arg as *mut T) == 0 }

impl Drm {
    pub fn open(path: &str) -> Result<Drm, DrmError> {
        unsafe {
            let p = c_path(path);
            let fd = open(p.as_ptr(), O_RDWR);
            if fd < 0 { return err(&format!("cannot open {}", path)); }
            match Self::setup(fd) {
                Ok(d) => Ok(d),
                Err(e) => { close(fd); Err(e) }
            }
        }
    }

    unsafe fn setup(fd: i32) -> Result<Drm, DrmError> {
        let mut res = CardRes::default();
        if !io(fd, GETRESOURCES, &mut res) { return err("GETRESOURCES failed"); }
        let mut conns = vec![0u32; res.count_connectors as usize];
        let mut crtcs = vec![0u32; res.count_crtcs as usize];
        let mut encs = vec![0u32; res.count_encoders as usize];
        let (nc, nr, ne) = (res.count_connectors, res.count_crtcs, res.count_encoders);
        res = CardRes { connector_id_ptr: conns.as_mut_ptr() as u64, crtc_id_ptr: crtcs.as_mut_ptr() as u64,
                        encoder_id_ptr: encs.as_mut_ptr() as u64, count_connectors: nc, count_crtcs: nr,
                        count_encoders: ne, ..Default::default() };
        if !io(fd, GETRESOURCES, &mut res) { return err("GETRESOURCES (lists) failed"); }

        for &cid in &conns {
            let mut c = GetConnector { connector_id: cid, ..Default::default() };
            if !io(fd, GETCONNECTOR, &mut c) || c.connection != CONNECTED || c.count_modes == 0 { continue; }
            let mut modes = vec![ModeInfo::default(); c.count_modes as usize];
            let mut cencs = vec![0u32; c.count_encoders as usize];
            let mut c2 = GetConnector { connector_id: cid, modes_ptr: modes.as_mut_ptr() as u64, count_modes: c.count_modes,
                                        encoders_ptr: cencs.as_mut_ptr() as u64, count_encoders: c.count_encoders,
                                        ..Default::default() };
            if !io(fd, GETCONNECTOR, &mut c2) { continue; }
            // CRTC: the one the connector's encoder drives now, else the first one the encoder can use.
            let mut crtc_id = 0;
            for &eid in std::iter::once(&c2.encoder_id).chain(cencs.iter()) {
                if eid == 0 { continue; }
                let mut e = GetEncoder { encoder_id: eid, ..Default::default() };
                if !io(fd, GETENCODER, &mut e) { continue; }
                if e.crtc_id != 0 { crtc_id = e.crtc_id; break; }
                if let Some((i, _)) = crtcs.iter().enumerate().find(|(i, _)| e.possible_crtcs & (1 << i) != 0) {
                    crtc_id = crtcs[i]; break;
                }
            }
            if crtc_id == 0 { continue; }
            let mut saved = Crtc { crtc_id, ..Default::default() };
            let _ = io(fd, GETCRTC, &mut saved);
            // Keep the mode the CRTC already runs (the menu's orientation), else the connector's preferred one.
            let mode = if saved.mode_valid != 0 { saved.mode } else { modes[0] };
            return Self::start(fd, cid, saved, mode).map(|mut d| { d.mm = (c2.mm_width, c2.mm_height); d });
        }
        err("no connected display")
    }

    unsafe fn start(fd: i32, connector: u32, saved: Crtc, mode: ModeInfo) -> Result<Drm, DrmError> {
        let (w, h) = (mode.hdisplay as u32, mode.vdisplay as u32);
        let mut d = Drm { fd, bufs: Vec::new(), back: 1, reported: false, size: 0, saved, connector, mode, width: w, height: h, stride: 0, mm: (0, 0) };
        // Two scanout buffers, flipped like SDL/MainUI do: some panels only refresh on a flip or a dirty call.
        for _ in 0..2 {
            let mut cd = CreateDumb { width: w, height: h, bpp: 32, ..Default::default() };
            if !io(fd, CREATE_DUMB, &mut cd) { return err("CREATE_DUMB failed"); }
            d.size = cd.size as usize; d.stride = cd.pitch as usize;
            let mut fb = FbCmd { width: w, height: h, pitch: cd.pitch, bpp: 32, depth: 24, handle: cd.handle, ..Default::default() };
            if !io(fd, ADDFB, &mut fb) { d.bufs.push(Buf { handle: cd.handle, fb_id: 0, map: std::ptr::null_mut() }); return err("ADDFB failed"); }
            let mut md = MapDumb { handle: cd.handle, ..Default::default() };
            let m = if io(fd, MAP_DUMB, &mut md) { mmap(std::ptr::null_mut(), d.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, md.offset as _) } else { -1isize as *mut _ };
            if m as isize == -1 { d.bufs.push(Buf { handle: cd.handle, fb_id: fb.fb_id, map: std::ptr::null_mut() }); return err("mmap failed"); }
            std::ptr::write_bytes(m as *mut u8, 0, d.size);
            d.bufs.push(Buf { handle: cd.handle, fb_id: fb.fb_id, map: m as *mut u8 });
        }
        if !d.set_crtc(d.bufs[0].fb_id) { return err("SETCRTC failed (another program holds the display?)"); }
        Ok(d)
    }

    unsafe fn set_crtc(&self, fb_id: u32) -> bool {
        let mut conn = self.connector;
        let mut set = Crtc { set_connectors_ptr: &mut conn as *mut u32 as u64, count_connectors: 1,
                             crtc_id: self.saved.crtc_id, fb_id, mode_valid: 1, mode: self.mode, ..Default::default() };
        io(self.fd, SETCRTC, &mut set)
    }

    /// Shows the back buffer: page flip (retried while the previous one is pending), SETCRTC if flips
    /// are not supported, then a dirty call for panels that refresh only on request.
    pub fn flip(&mut self) {
        let fb_id = self.bufs[self.back].fb_id;
        unsafe {
            let mut shown = false;
            for _ in 0..20 {
                let mut pf = PageFlip { crtc_id: self.saved.crtc_id, fb_id, ..Default::default() };
                if io(self.fd, PAGE_FLIP, &mut pf) { shown = true; break; }
                if std::io::Error::last_os_error().raw_os_error() != Some(16) { break; } // EBUSY: a flip is pending
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let flipped = shown;
            if !shown { shown = self.set_crtc(fb_id); }
            let mut dirty = DirtyFb { fb_id, ..Default::default() };
            let dirty_ok = io(self.fd, DIRTYFB, &mut dirty);
            if !self.reported {
                self.reported = true;
                eprintln!("drm: first frame via {}, dirtyfb {}", if flipped { "page flip" } else if shown { "SETCRTC" } else { "nothing (failed)" },
                          if dirty_ok { "ok" } else { "unsupported" });
            }
            if shown { self.back ^= 1; }
        }
    }

    /// XRGB8888 channel offsets (R, G, B).
    pub fn channel_offsets(&self) -> [u32; 3] { [16, 8, 0] }

    /// The buffer that is not on screen; draw (or copy) a whole frame, then `flip()`.
    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bufs[self.back].map as *mut u32, self.size / 4) }
    }
}

impl Drop for Drm {
    fn drop(&mut self) {
        unsafe {
            // Give the CRTC back its previous framebuffer if it still exists (MainUI sets its own when it starts).
            if self.saved.fb_id != 0 {
                let mut conn = self.connector;
                let mut c = self.saved;
                c.set_connectors_ptr = &mut conn as *mut u32 as u64; c.count_connectors = 1;
                let _ = io(self.fd, SETCRTC, &mut c);
            }
            for b in &self.bufs {
                if !b.map.is_null() { munmap(b.map as *mut _, self.size); }
                if b.fb_id != 0 { let mut id = b.fb_id; let _ = io(self.fd, RMFB, &mut id); }
                let mut h = b.handle; let _ = io(self.fd, DESTROY_DUMB, &mut h);
            }
            close(self.fd);
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct PlaneRes { plane_id_ptr: u64, count_planes: u32, pad: u32 }

#[repr(C)]
#[derive(Default)]
struct GetPlane { plane_id: u32, crtc_id: u32, fb_id: u32, possible_crtcs: u32, gamma_size: u32, count_format_types: u32, format_type_ptr: u64 }

#[repr(C)]
#[derive(Default)]
struct PrimeHandle { handle: u32, flags: u32, fd: i32 }

const GETFB: i32 = iowr(0xAD, std::mem::size_of::<FbCmd>());
const GETPLANERESOURCES: i32 = iowr(0xB5, std::mem::size_of::<PlaneRes>());
const GETPLANE: i32 = iowr(0xB6, std::mem::size_of::<GetPlane>());
const PRIME_HANDLE_TO_FD: i32 = iowr(0x2D, std::mem::size_of::<PrimeHandle>());

/// Diagnostics: one line per plane with its framebuffer and what its pixels hold (alpha coverage, mean colour).
/// Shows whether another process's overlay covers the screen. Needs root.
pub fn plane_report(path: &str, dump: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let p = c_path(path);
        let fd = open(p.as_ptr(), O_RDWR);
        if fd < 0 { return vec![format!("cannot open {}", path)]; }
        let mut r = PlaneRes::default();
        let _ = io(fd, GETPLANERESOURCES, &mut r);
        let mut ids = vec![0u32; r.count_planes as usize];
        r = PlaneRes { plane_id_ptr: ids.as_mut_ptr() as u64, count_planes: ids.len() as u32, pad: 0 };
        if !io(fd, GETPLANERESOURCES, &mut r) { close(fd); return vec!["GETPLANERESOURCES failed (client caps?)".into()]; }
        // CRTCs too: their scanout fb is what the panel shows when no plane covers it
        let mut res = CardRes::default();
        let _ = io(fd, GETRESOURCES, &mut res);
        let mut crtcs = vec![0u32; res.count_crtcs as usize];
        res = CardRes { crtc_id_ptr: crtcs.as_mut_ptr() as u64, count_crtcs: crtcs.len() as u32, ..Default::default() };
        let _ = io(fd, GETRESOURCES, &mut res);
        let mut targets: Vec<(String, u32, u32)> = crtcs.iter().map(|&c| {
            let mut cr = Crtc { crtc_id: c, ..Default::default() }; let _ = io(fd, GETCRTC, &mut cr);
            (format!("crtc {}", c), c, cr.fb_id)
        }).collect();
        for &id in &ids {
            let mut pl = GetPlane { plane_id: id, ..Default::default() };
            if !io(fd, GETPLANE, &mut pl) { out.push(format!("plane {}: GETPLANE failed", id)); continue; }
            targets.push((format!("plane {}", id), pl.crtc_id, pl.fb_id));
        }
        for (name, crtc, fb_id) in targets {
            let (id, pl) = (name, GetPlane { crtc_id: crtc, fb_id, ..Default::default() });
            if pl.fb_id == 0 { out.push(format!("{}: off", id)); continue; }
            let mut fb = FbCmd { fb_id: pl.fb_id, ..Default::default() };
            if !io(fd, GETFB, &mut fb) { out.push(format!("{} crtc {} fb {}: GETFB failed", id, pl.crtc_id, pl.fb_id)); continue; }
            let mut line = format!("{} crtc {} fb {} {}x{} pitch {} bpp {} depth {}", id, pl.crtc_id, pl.fb_id, fb.width, fb.height, fb.pitch, fb.bpp, fb.depth);
            let size = fb.pitch as usize * fb.height as usize;
            let mut map = std::ptr::null_mut();
            let mut ph = PrimeHandle { handle: fb.handle, flags: 0, fd: -1 };
            let mut mfd = -1;
            if fb.handle != 0 && io(fd, PRIME_HANDLE_TO_FD, &mut ph) && ph.fd >= 0 {
                mfd = ph.fd;
                map = mmap(std::ptr::null_mut(), size, PROT_READ, MAP_SHARED, mfd, 0);
            }
            if fb.handle == 0 { line.push_str(" (no handle)"); }
            else if map.is_null() || map as isize == -1 {
                let mut md = MapDumb { handle: fb.handle, ..Default::default() };
                if io(fd, MAP_DUMB, &mut md) { map = mmap(std::ptr::null_mut(), size, PROT_READ, MAP_SHARED, fd, md.offset as _); }
            }
            if !map.is_null() && map as isize != -1 && fb.bpp == 32 {
                let px = std::slice::from_raw_parts(map as *const u32, size / 4);
                if let Some(dir) = dump {
                    let mut data = format!("P6 {} {} 255\n", fb.width, fb.height).into_bytes();
                    for y in 0..fb.height as usize { for x in 0..fb.width as usize {
                        let p = px[y * fb.pitch as usize / 4 + x]; data.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
                    } }
                    let _ = std::fs::write(format!("{}/{}.ppm", dir, id.replace(' ', "_")), data);
                }
                let (mut n, mut opaque, mut vis, mut sum) = (0u64, 0u64, 0u64, [0u64; 3]);
                for y in (0..fb.height as usize).step_by(8) {
                    for x in (0..fb.width as usize).step_by(8) {
                        let v = px[y * fb.pitch as usize / 4 + x];
                        let a = v >> 24;
                        n += 1; if a == 255 { opaque += 1; } if a > 0 { vis += 1; }
                        sum[0] += ((v >> 16) & 255) as u64; sum[1] += ((v >> 8) & 255) as u64; sum[2] += (v & 255) as u64;
                    }
                }
                line.push_str(&format!(" | alpha>0 {}% opaque {}% mean rgb {},{},{}", vis * 100 / n.max(1), opaque * 100 / n.max(1), sum[0] / n.max(1), sum[1] / n.max(1), sum[2] / n.max(1)));
                munmap(map, size);
            } else { line.push_str(" | pixels not readable"); }
            if mfd >= 0 { close(mfd); }
            out.push(line);
        }
        close(fd);
    }
    out
}
