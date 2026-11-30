//! Platform-independent core of KawaiiDesk.
//!
//! Nothing in this crate calls Win32. Everything here is plain data and maths so it can be
//! unit-tested on any machine; the Windows adapters live in `src-tauri/src/stage`.

pub mod diagnostics;
pub mod geom;
pub mod monitors;
pub mod overlay;
pub mod sprite;
pub mod stats;
pub mod test_panda;

/// Size of a companion sprite at 100 % scaling, in device-independent pixels.
pub const BASE_SPRITE_DIP: u32 = 128;

/// Sprite edge length in physical pixels for a monitor with the given DPI.
pub fn sprite_px(dpi: u32) -> u32 {
    let dpi = if dpi == 0 { monitors::BASE_DPI } else { dpi };
    (BASE_SPRITE_DIP * dpi + monitors::BASE_DPI / 2) / monitors::BASE_DPI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_size_follows_monitor_scale() {
        assert_eq!(sprite_px(96), 128);
        assert_eq!(sprite_px(120), 160);
        assert_eq!(sprite_px(144), 192);
        assert_eq!(sprite_px(192), 256);
        assert_eq!(sprite_px(0), 128, "unknown DPI falls back to 100 %");
    }
}
