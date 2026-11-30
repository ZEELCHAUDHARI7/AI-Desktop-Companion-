//! Character packs (format v1): a `pack.json` manifest plus one PNG sprite sheet per clip.
//!
//! A sheet is a horizontal strip of equal-size frames. Frames face **right**; the app mirrors
//! them for left-facing movement. See `docs/PACK_FORMAT.md` for the full description.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::anim::{Clip, ClipInfo, ClipTable};
use crate::sprite::{decode_png, png_dimensions, Bitmap};

pub const FORMAT_VERSION: u32 = 1;
pub const MANIFEST_FILE: &str = "pack.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub species: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    /// On-screen height of one frame at 100 % scaling, in device-independent pixels.
    pub base_size_dip: u32,
    pub frame: FrameSpec,
    pub body: BodySpec,
    #[serde(default)]
    pub personality: Personality,
    pub animations: BTreeMap<String, AnimSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameSpec {
    pub width: u32,
    pub height: u32,
    /// The point between the feet, in frame pixels. It sits on the floor.
    pub anchor: [u32; 2],
}

/// Collision box (centred on the anchor, extending upwards), in frame pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodySpec {
    pub width: u32,
    pub height: u32,
}

/// Behaviour tendencies, each 0..=1. Used by the behaviour brain from Phase 5.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personality {
    pub energy: f32,
    pub curiosity: f32,
    pub playfulness: f32,
    pub sociability: f32,
    pub laziness: f32,
}

impl Default for Personality {
    fn default() -> Self {
        Self {
            energy: 0.5,
            curiosity: 0.5,
            playfulness: 0.5,
            sociability: 0.5,
            laziness: 0.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimSpec {
    pub sheet: String,
    pub frames: u32,
    pub fps: f32,
    #[serde(rename = "loop", default)]
    pub looping: bool,
}

/// Every problem found while loading a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackError(pub Vec<String>);

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid character pack: {}", self.0.join("; "))
    }
}

impl std::error::Error for PackError {}

/// A validated pack with its sheets kept as compressed PNG bytes; frames are decoded on demand.
#[derive(Clone, Debug)]
pub struct Pack {
    manifest: Manifest,
    clips: ClipTable,
    sheets: HashMap<Clip, Vec<u8>>,
}

impl Pack {
    /// Parses and validates a pack. `read` returns the bytes of a file inside the pack.
    pub fn load(
        manifest_json: &[u8],
        mut read: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Pack, PackError> {
        let manifest: Manifest = serde_json::from_slice(manifest_json)
            .map_err(|e| PackError(vec![format!("{MANIFEST_FILE}: {e}")]))?;
        let mut problems = validate_manifest(&manifest);
        let mut sheets = HashMap::new();
        let mut infos = [ClipInfo {
            frames: 1,
            fps: 1.0,
            looping: true,
        }; Clip::COUNT];

        for clip in Clip::ALL {
            let Some(spec) = manifest.animations.get(clip.name()) else {
                continue;
            };
            infos[clip.index()] = ClipInfo {
                frames: spec.frames.max(1),
                fps: spec.fps.max(0.5),
                looping: spec.looping,
            };
            if !safe_file_name(&spec.sheet) {
                continue; // already reported by validate_manifest
            }
            match read(&spec.sheet) {
                None => problems.push(format!(
                    "{}: sheet '{}' is missing",
                    clip.name(),
                    spec.sheet
                )),
                Some(bytes) => match png_dimensions(&bytes) {
                    Err(e) => problems.push(format!("{}: '{}' {e}", clip.name(), spec.sheet)),
                    Ok((w, h)) => {
                        let expected = (spec.frames * manifest.frame.width, manifest.frame.height);
                        if (w, h) != expected {
                            problems.push(format!(
                                "{}: '{}' is {w}×{h} px but {} frames of {}×{} need {}×{}",
                                clip.name(),
                                spec.sheet,
                                spec.frames,
                                manifest.frame.width,
                                manifest.frame.height,
                                expected.0,
                                expected.1
                            ));
                        } else {
                            sheets.insert(clip, bytes);
                        }
                    }
                },
            }
        }

        if problems.is_empty() {
            Ok(Pack {
                manifest,
                clips: ClipTable::new(infos),
                sheets,
            })
        } else {
            Err(PackError(problems))
        }
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn clips(&self) -> &ClipTable {
        &self.clips
    }

    /// Frames of `clip`, scaled so a frame is `height_px` tall. Decoding happens here, so callers
    /// cache the result.
    pub fn frames(&self, clip: Clip, height_px: u32) -> Result<Vec<Bitmap>, String> {
        let bytes = self
            .sheets
            .get(&clip)
            .ok_or_else(|| format!("clip '{}' has no sheet", clip.name()))?;
        let sheet = decode_png(bytes)?;
        let f = self.manifest.frame;
        let width_px = ((f.width as u64 * height_px as u64 + f.height as u64 / 2) / f.height as u64)
            .max(1) as u32;
        Ok((0..self.clips.get(clip).frames)
            .map(|i| {
                let mut frame = sheet
                    .crop(i * f.width, 0, f.width, f.height)
                    .resized(width_px, height_px);
                frame.clear_alpha_below(10);
                frame
            })
            .collect())
    }

    /// Frame height in physical pixels for a monitor at `dpi`.
    pub fn frame_px(&self, dpi: u32) -> u32 {
        let dpi = if dpi == 0 {
            crate::monitors::BASE_DPI
        } else {
            dpi
        };
        ((self.manifest.base_size_dip * dpi + crate::monitors::BASE_DPI / 2)
            / crate::monitors::BASE_DPI)
            .max(1)
    }

    /// Converts a length in frame pixels to device-independent pixels.
    pub fn frame_to_dip(&self, v: u32) -> f32 {
        v as f32 * self.manifest.base_size_dip as f32 / self.manifest.frame.height as f32
    }
}

/// Plain file names only: no folders, no `..`, PNG extension.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.to_ascii_lowercase().ends_with(".png")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !name.starts_with('.')
}

fn validate_manifest(m: &Manifest) -> Vec<String> {
    let mut p = Vec::new();
    if m.format != FORMAT_VERSION {
        p.push(format!(
            "format {} is not supported (expected {FORMAT_VERSION})",
            m.format
        ));
    }
    if m.id.trim().is_empty() {
        p.push("id is empty".into());
    }
    if m.name.trim().is_empty() {
        p.push("name is empty".into());
    }
    if !(16..=512).contains(&m.base_size_dip) {
        p.push(format!(
            "base_size_dip {} must be between 16 and 512",
            m.base_size_dip
        ));
    }
    let f = m.frame;
    if !(8..=1024).contains(&f.width) || !(8..=1024).contains(&f.height) {
        p.push(format!(
            "frame size {}×{} must be between 8 and 1024 px",
            f.width, f.height
        ));
    }
    if f.anchor[0] > f.width || f.anchor[1] > f.height {
        p.push(format!(
            "anchor {:?} is outside the {}×{} frame",
            f.anchor, f.width, f.height
        ));
    }
    if m.body.width == 0 || m.body.height == 0 || m.body.width > f.width || m.body.height > f.height
    {
        p.push(format!(
            "body {}×{} must fit inside the frame",
            m.body.width, m.body.height
        ));
    }
    for clip in Clip::ALL {
        match m.animations.get(clip.name()) {
            None => p.push(format!("animation '{}' is required", clip.name())),
            Some(a) => {
                if !(1..=64).contains(&a.frames) {
                    p.push(format!(
                        "{}: frames {} must be between 1 and 64",
                        clip.name(),
                        a.frames
                    ));
                }
                if !(a.fps.is_finite() && (0.5..=60.0).contains(&a.fps)) {
                    p.push(format!(
                        "{}: fps {} must be between 0.5 and 60",
                        clip.name(),
                        a.fps
                    ));
                }
                if !safe_file_name(&a.sheet) {
                    p.push(format!(
                        "{}: sheet '{}' must be a plain .png file name",
                        clip.name(),
                        a.sheet
                    ));
                }
            }
        }
    }
    p
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use crate::sprite::{encode_png, Rgba};

    /// A tiny but complete pack held in memory: 16×16 frames, a solid square body.
    pub fn files() -> HashMap<String, Vec<u8>> {
        let mut files = HashMap::new();
        let mut animations = BTreeMap::new();
        for clip in Clip::ALL {
            let frames = 2;
            let mut sheet = Bitmap::new(16 * frames, 16);
            for i in 0..frames {
                sheet.fill_rect(
                    crate::geom::Rect::new(i as i32 * 16 + 4, 4, i as i32 * 16 + 12, 16),
                    Rgba::rgb(0, 0, 0),
                );
            }
            let name = format!("{}.png", clip.name());
            files.insert(name.clone(), encode_png(&sheet).unwrap());
            animations.insert(
                clip.name().to_string(),
                AnimSpec {
                    sheet: name,
                    frames,
                    fps: 8.0,
                    looping: !matches!(clip, Clip::Land | Clip::Turn),
                },
            );
        }
        let manifest = Manifest {
            format: 1,
            id: "test.square".into(),
            name: "Square".into(),
            species: "square".into(),
            version: "1.0.0".into(),
            author: String::new(),
            license: String::new(),
            base_size_dip: 32,
            frame: FrameSpec {
                width: 16,
                height: 16,
                anchor: [8, 16],
            },
            body: BodySpec {
                width: 8,
                height: 12,
            },
            personality: Personality::default(),
            animations,
        };
        files.insert(MANIFEST_FILE.into(), serde_json::to_vec(&manifest).unwrap());
        files
    }

    pub fn load(files: &HashMap<String, Vec<u8>>) -> Result<Pack, PackError> {
        Pack::load(&files[MANIFEST_FILE], |name| files.get(name).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    fn edit_manifest(files: &mut HashMap<String, Vec<u8>>, f: impl FnOnce(&mut Manifest)) {
        let mut m: Manifest = serde_json::from_slice(&files[MANIFEST_FILE]).unwrap();
        f(&mut m);
        files.insert(MANIFEST_FILE.into(), serde_json::to_vec(&m).unwrap());
    }

    #[test]
    fn valid_pack_loads_and_decodes_frames() {
        let pack = load(&files()).unwrap();
        assert_eq!(pack.manifest().name, "Square");
        assert_eq!(pack.clips().get(Clip::Walk).frames, 2);
        assert!(!pack.clips().get(Clip::Land).looping);
        let frames = pack.frames(Clip::Walk, 32).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!((frames[0].width(), frames[0].height()), (32, 32));
        assert_eq!(frames[0].alpha(16, 20), 255);
        assert_eq!(frames[0].alpha(1, 1), 0);
        assert_eq!(pack.frame_px(144), 48);
        assert!((pack.frame_to_dip(8) - 16.0).abs() < 1e-6);
    }

    #[test]
    fn every_problem_is_reported_at_once() {
        let mut f = files();
        edit_manifest(&mut f, |m| {
            m.format = 9;
            m.animations.remove("sleep");
            m.animations.get_mut("walk").unwrap().fps = 0.0;
            m.animations.get_mut("idle").unwrap().sheet = "../evil.png".into();
            m.frame.anchor = [99, 1];
        });
        let err = load(&f).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("format 9"));
        assert!(text.contains("'sleep' is required"));
        assert!(text.contains("walk: fps 0"));
        assert!(text.contains("plain .png file name"));
        assert!(text.contains("anchor"));
    }

    #[test]
    fn missing_or_wrong_sized_sheets_are_rejected() {
        let mut f = files();
        f.remove("poke.png");
        let bad = crate::sprite::encode_png(&Bitmap::new(10, 10)).unwrap();
        f.insert("land.png".into(), bad);
        let text = load(&f).unwrap_err().to_string();
        assert!(text.contains("poke: sheet 'poke.png' is missing"));
        assert!(text.contains("land: 'land.png' is 10×10 px"));
    }

    #[test]
    fn broken_json_is_reported_with_the_file_name() {
        let err = Pack::load(b"{ not json", |_| None).unwrap_err();
        assert!(err.to_string().contains("pack.json"));
    }

    #[test]
    fn unsafe_names_are_refused() {
        assert!(safe_file_name("walk.png"));
        assert!(safe_file_name("Walk-2_b.PNG"));
        for bad in [
            "",
            "../x.png",
            "a/b.png",
            "c:\\x.png",
            ".hidden.png",
            "walk.gif",
        ] {
            assert!(!safe_file_name(bad), "{bad}");
        }
    }
}
