//! evdev: scans /dev/input/event*, picks the devices with BTN_SOUTH/BTN_EAST (304/305), reads without blocking.
use crate::kit::sys::*;

pub const BTN_B: u16 = 304; // labeled B on the device (Linux: BTN_SOUTH)
pub const BTN_A: u16 = 305; // labeled A (BTN_EAST)
pub const BTN_Y: u16 = 307; // labeled Y (BTN_NORTH)
pub const BTN_X: u16 = 308; // labeled X (BTN_WEST)
pub const BTN_L1: u16 = 310;
pub const BTN_R1: u16 = 311;
pub const BTN_L2: u16 = 312;
pub const BTN_R2: u16 = 313;
pub const BTN_SELECT: u16 = 314;
pub const BTN_START: u16 = 315;
pub const BTN_MENU: u16 = 316;
pub const BTN_L3: u16 = 317;
pub const BTN_R3: u16 = 318;

pub const KEY_UP: u16 = 103;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;

pub const ABS_X: u16 = 0;
pub const ABS_Y: u16 = 1;
pub const ABS_Z: u16 = 2;
pub const ABS_RX: u16 = 3;
pub const ABS_RY: u16 = 4;
pub const ABS_RZ: u16 = 5;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const ABS_HAT0X: u16 = 16;
const ABS_HAT0Y: u16 = 17;

#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent { sec: i64, usec: i64, type_: u16, code: u16, value: i32 } // 24 bytes on aarch64

#[derive(Debug, Clone, Copy)]
pub struct Key { pub code: u16, pub down: bool, pub repeat: bool }

#[derive(Debug, Clone, Copy, Default)]
pub struct AnalogAxes {
    pub left_x: f32,
    pub left_y: f32,
    pub right_x: f32,
    pub right_y: f32,
}

pub struct Pads {
    fds: Vec<i32>,
    pub axes: AnalogAxes,
}

fn test_bit(buf: &[u8], bit: usize) -> bool { buf.get(bit / 8).map_or(false, |b| b & (1 << (bit % 8)) != 0) }

impl Pads {
    pub fn scan() -> Pads {
        let mut fds = Vec::new();
        for i in 0..16 {
            let path = c_path(&format!("/dev/input/event{}", i));
            unsafe {
                let fd = open(path.as_ptr(), O_RDONLY | O_NONBLOCK);
                if fd < 0 { continue; }
                // EVIOCGBIT(EV_KEY, 96 bytes): enough for bit 767
                let mut bits = [0u8; 96];
                let req = ioc(2, b'E', 0x20 + EV_KEY as u32, bits.len() as u32);
                let ok = ioctl(fd, req, bits.as_mut_ptr()) >= 0;
                // Keep devices with gamepad buttons (304/305) or the MENU button (316) so no secondary button is missed.
                if ok && (test_bit(&bits, 304) || test_bit(&bits, 305) || test_bit(&bits, 316)) { fds.push(fd); } else { close(fd); }
            }
        }
        Pads { fds, axes: AnalogAxes::default() }
    }
    pub fn count(&self) -> usize { self.fds.len() }
    /// Drains the queue (until EAGAIN); updates analog axes and maps hat to 103/108/105/106.
    pub fn poll(&mut self, out: &mut Vec<Key>) {
        let sz = std::mem::size_of::<InputEvent>();
        let mut buf = [InputEvent { sec: 0, usec: 0, type_: 0, code: 0, value: 0 }; 64];
        for &fd in &self.fds {
            loop {
                let n = unsafe { read(fd, buf.as_mut_ptr() as *mut _, sz * buf.len()) };
                if n <= 0 { break; }
                for e in &buf[..(n as usize / sz)] {
                    match e.type_ {
                        EV_KEY => out.push(Key { code: e.code, down: e.value != 0, repeat: e.value == 2 }),
                        EV_ABS => {
                            match e.code {
                                ABS_X => self.axes.left_x = (e.value as f32 / 32767.0).clamp(-1.0, 1.0),
                                ABS_Y => self.axes.left_y = (e.value as f32 / 32767.0).clamp(-1.0, 1.0),
                                ABS_RX => self.axes.right_x = (e.value as f32 / 32767.0).clamp(-1.0, 1.0),
                                ABS_RY => self.axes.right_y = (e.value as f32 / 32767.0).clamp(-1.0, 1.0),
                                ABS_Z if self.axes.right_x.abs() < 0.05 => {
                                    if e.value < -256 || e.value > 256 {
                                        self.axes.right_x = (e.value as f32 / 32767.0).clamp(-1.0, 1.0);
                                    }
                                }
                                ABS_RZ if self.axes.right_y.abs() < 0.05 => {
                                    if e.value < -256 || e.value > 256 {
                                        self.axes.right_y = (e.value as f32 / 32767.0).clamp(-1.0, 1.0);
                                    }
                                }
                                ABS_HAT0X => {
                                    out.push(Key { code: KEY_LEFT, down: e.value < 0, repeat: false });
                                    out.push(Key { code: KEY_RIGHT, down: e.value > 0, repeat: false });
                                }
                                ABS_HAT0Y => {
                                    out.push(Key { code: KEY_UP, down: e.value < 0, repeat: false });
                                    out.push(Key { code: KEY_DOWN, down: e.value > 0, repeat: false });
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
impl Drop for Pads { fn drop(&mut self) { for &fd in &self.fds { unsafe { close(fd); } } } }
