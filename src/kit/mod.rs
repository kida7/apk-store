//! Drawing/input kit: a copy of the Keelson SDK modules this app needs (DRM/fb output, evdev input,
//! text with the embedded Be Vietnam Pro font, PNG decode, panel helpers). Copied so this repo stays
//! independent of keelson; MIT, see LICENSE-keelson. Font: OFL (assets/OFL.txt).
#![allow(dead_code)]
pub mod drm;
pub mod fb;
pub mod input;
pub mod png;
pub mod screen;
pub mod sys;
pub mod text;
pub mod ui;
