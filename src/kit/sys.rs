//! Hand-written declarations of libc functions (static musl, already linked by std) so the `libc` crate is not needed.
use std::os::raw::{c_char, c_int, c_long, c_ulong, c_void};

pub const O_RDWR: c_int = 2;
pub const O_RDONLY: c_int = 0;
pub const O_NONBLOCK: c_int = 0o4000; // aarch64
pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const MAP_SHARED: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGTERM: c_int = 15;

extern "C" {
    pub fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn read(fd: c_int, buf: *mut c_void, n: usize) -> isize;
    pub fn ioctl(fd: c_int, req: c_int, ...) -> c_int;
    pub fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: c_long) -> *mut c_void;
    pub fn munmap(addr: *mut c_void, len: usize) -> c_int;
    pub fn signal(sig: c_int, handler: usize) -> usize;
}

/// Builds an _IOC-style ioctl code (aarch64). dir: 1=write, 2=read.
pub const fn ioc(dir: u32, ty: u8, nr: u32, size: u32) -> c_int {
    ((dir << 30) | (size << 16) | ((ty as u32) << 8) | nr) as c_int
}

pub fn c_path(s: &str) -> Vec<c_char> {
    let mut v: Vec<c_char> = s.bytes().map(|b| b as c_char).collect();
    v.push(0);
    v
}

#[allow(dead_code)]
pub type CUlong = c_ulong;
