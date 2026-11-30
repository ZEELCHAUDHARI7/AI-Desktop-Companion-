//! Built-in character packs, embedded in the executable.
//!
//! The files come from `packs/` at the repository root, produced by `tools/art-baker`.

use kawaii_core::pack::{Pack, PackError, MANIFEST_FILE};

macro_rules! embed_pack {
    ($dir:literal: $($file:literal),* $(,)?) => {
        &[$(($file, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../packs/", $dir, "/", $file)) as &[u8])),*]
    };
}

const PANDA: &[(&str, &[u8])] = embed_pack!("panda":
    "pack.json", "idle.png", "walk.png", "turn.png", "sit_down.png", "sit.png", "sleep.png", "wake.png",
    "fall.png", "land.png", "grabbed.png", "thrown.png", "poke.png", "dizzy.png",
);

fn load(files: &[(&str, &[u8])]) -> Result<Pack, PackError> {
    let get = |name: &str| {
        files
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, bytes)| bytes.to_vec())
    };
    let manifest =
        get(MANIFEST_FILE).ok_or_else(|| PackError(vec!["pack.json is missing".into()]))?;
    Pack::load(&manifest, get)
}

/// Bao the panda.
pub fn panda() -> Result<Pack, PackError> {
    load(PANDA)
}
