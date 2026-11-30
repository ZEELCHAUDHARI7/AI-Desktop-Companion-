//! Platform-independent core of KawaiiDesk.
//!
//! Nothing in this crate calls Win32. Everything here is plain data and maths so it can be
//! unit-tested on any machine; the Windows adapters live in `src-tauri/src/stage`.

pub mod anim;
pub mod creature;
pub mod diagnostics;
pub mod geom;
pub mod monitors;
pub mod overlay;
pub mod pack;
pub mod rng;
pub mod sprite;
pub mod stats;
pub mod vector;
pub mod world;
