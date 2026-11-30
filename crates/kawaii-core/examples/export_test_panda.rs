//! Writes the Phase 2 test panda as raw straight-alpha RGBA bytes to stdout.
//!
//! Used to regenerate the app icons and preview images:
//! `cargo run -p kawaii-core --example export_test_panda -- 512 > panda.rgba`

use std::io::Write;

fn main() {
    let mut args = std::env::args().skip(1);
    let size: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(512);
    let squash: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let bitmap = kawaii_core::test_panda::render_test_panda(size, squash);
    std::io::stdout()
        .write_all(&bitmap.to_straight_rgba())
        .expect("failed to write RGBA to stdout");
}
