//! Bakes the built-in characters into character packs (pack.json + PNG sprite sheets).
//!
//! ```text
//! cargo run --release -p art-baker -- <output-dir> [--preview <contact-sheet.png>]
//! ```
//! The app embeds the result from `packs/<character>/`; re-run this after changing the art.

mod bao;
mod rig;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kawaii_core::anim::Clip;
use kawaii_core::geom::Rect;
use kawaii_core::pack::{
    AnimSpec, BodySpec, FrameSpec, Manifest, Pack, Personality, FORMAT_VERSION, MANIFEST_FILE,
};
use kawaii_core::sprite::{encode_png, Bitmap, Rgba};

/// Frame size of the built-in packs: 256 px tall frames shown at 128 DIP (crisp up to 200 %).
pub const FRAME: u32 = 256;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut out_dir: Option<PathBuf> = None;
    let mut preview: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--preview" => preview = args.next().map(PathBuf::from),
            _ => out_dir = Some(PathBuf::from(arg)),
        }
    }
    let out_dir = out_dir.unwrap_or_else(|| PathBuf::from("packs/panda"));
    if let Err(e) = bake_panda(&out_dir, preview.as_deref()) {
        eprintln!("art-baker: {e}");
        std::process::exit(1);
    }
}

fn bake_panda(out_dir: &Path, preview: Option<&Path>) -> Result<(), String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    let mut animations = BTreeMap::new();
    let mut strips: Vec<(Clip, Bitmap)> = Vec::new();

    for clip in Clip::ALL {
        let spec = bao::timing(clip);
        let mut sheet = Bitmap::new(FRAME * spec.frames, FRAME);
        for i in 0..spec.frames {
            let pose = bao::pose(clip, i, spec.frames);
            let frame = kawaii_core::vector::rasterize(&rig::draw(&pose), FRAME, FRAME);
            sheet.draw_over(&frame, (i * FRAME) as i32, 0);
        }
        let file = format!("{}.png", clip.name());
        write(out_dir, &file, &encode_png(&sheet)?)?;
        animations.insert(
            clip.name().to_string(),
            AnimSpec {
                sheet: file,
                frames: spec.frames,
                fps: spec.fps,
                looping: spec.looping,
            },
        );
        strips.push((clip, sheet));
    }

    let manifest = Manifest {
        format: FORMAT_VERSION,
        id: "kawaiidesk.panda".into(),
        name: "Bao".into(),
        species: "panda".into(),
        version: "1.0.0".into(),
        author: "KawaiiDesk".into(),
        license: "Original artwork made for KawaiiDesk".into(),
        base_size_dip: 128,
        frame: FrameSpec {
            width: FRAME,
            height: FRAME,
            anchor: [rig::ORIGIN.0 as u32, rig::ORIGIN.1 as u32],
        },
        body: BodySpec {
            width: 112,
            height: 196,
        },
        personality: Personality {
            energy: 0.35,
            curiosity: 0.5,
            playfulness: 0.6,
            sociability: 0.7,
            laziness: 0.85,
        },
        animations,
    };
    let json = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    write(out_dir, MANIFEST_FILE, &json)?;

    // Load it back through the real loader so a broken pack can never be committed.
    let pack = Pack::load(&json, |name| std::fs::read(out_dir.join(name)).ok())
        .map_err(|e| e.to_string())?;
    println!(
        "baked '{}' with {} clips into {}",
        pack.manifest().name,
        Clip::COUNT,
        out_dir.display()
    );

    if let Some(path) = preview {
        let sheet = contact_sheet(&strips);
        std::fs::write(path, encode_png(&sheet)?).map_err(|e| e.to_string())?;
        println!("preview written to {}", path.display());
    }
    Ok(())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(dir.join(name), bytes).map_err(|e| format!("cannot write {name}: {e}"))
}

/// All clips as rows at half size on a soft background, for reviewing the art.
fn contact_sheet(strips: &[(Clip, Bitmap)]) -> Bitmap {
    let cell = FRAME / 2;
    let cols = strips
        .iter()
        .map(|(_, s)| s.width() / FRAME)
        .max()
        .unwrap_or(1);
    let mut out = Bitmap::new(cols * cell, strips.len() as u32 * cell);
    out.fill_rect(
        Rect::new(0, 0, out.width() as i32, out.height() as i32),
        Rgba::hex(0x8FA7C4),
    );
    for (row, (_, strip)) in strips.iter().enumerate() {
        let y = row as i32 * cell as i32;
        out.fill_rect(
            Rect::new(0, y + cell as i32 - 3, out.width() as i32, y + cell as i32),
            Rgba::hex(0x6E86A3),
        );
        let small = strip.resized(strip.width() / 2, cell);
        out.draw_over(&small, 0, y);
    }
    out
}
