//! Animation clips and frame timing.

/// Every animation a character pack must provide (pack format v1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Clip {
    Idle,
    Walk,
    Turn,
    SitDown,
    Sit,
    Sleep,
    Wake,
    Fall,
    Land,
    Grabbed,
    Thrown,
    Poke,
    Dizzy,
}

impl Clip {
    pub const COUNT: usize = 13;
    pub const ALL: [Clip; Clip::COUNT] = [
        Clip::Idle,
        Clip::Walk,
        Clip::Turn,
        Clip::SitDown,
        Clip::Sit,
        Clip::Sleep,
        Clip::Wake,
        Clip::Fall,
        Clip::Land,
        Clip::Grabbed,
        Clip::Thrown,
        Clip::Poke,
        Clip::Dizzy,
    ];

    /// Name used in `pack.json`.
    pub const fn name(self) -> &'static str {
        match self {
            Clip::Idle => "idle",
            Clip::Walk => "walk",
            Clip::Turn => "turn",
            Clip::SitDown => "sit_down",
            Clip::Sit => "sit",
            Clip::Sleep => "sleep",
            Clip::Wake => "wake",
            Clip::Fall => "fall",
            Clip::Land => "land",
            Clip::Grabbed => "grabbed",
            Clip::Thrown => "thrown",
            Clip::Poke => "poke",
            Clip::Dizzy => "dizzy",
        }
    }

    pub fn from_name(name: &str) -> Option<Clip> {
        Clip::ALL.into_iter().find(|c| c.name() == name)
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Timing of one clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipInfo {
    pub frames: u32,
    pub fps: f32,
    pub looping: bool,
}

impl ClipInfo {
    /// Length of one pass through the clip, in seconds.
    pub fn duration(&self) -> f64 {
        self.frames.max(1) as f64 / self.fps.max(0.01) as f64
    }

    /// Frame shown `elapsed` seconds after the clip started. One-shot clips hold their last frame.
    /// `reverse` plays the clip backwards (e.g. standing up = sitting down reversed).
    pub fn frame_at(&self, elapsed: f64, reverse: bool) -> u32 {
        let n = self.frames.max(1) as u64;
        let raw = (elapsed.max(0.0) * self.fps as f64).floor() as u64;
        let idx = if self.looping {
            raw % n
        } else {
            raw.min(n - 1)
        } as u32;
        if reverse {
            n as u32 - 1 - idx
        } else {
            idx
        }
    }

    /// True once a one-shot clip has played through. Looping clips never finish.
    pub fn finished(&self, elapsed: f64) -> bool {
        !self.looping && elapsed >= self.duration()
    }

    /// Time since clip start at which the displayed frame next changes, if it will.
    pub fn next_change(&self, elapsed: f64) -> Option<f64> {
        if self.frames <= 1 {
            return None;
        }
        let next = ((elapsed.max(0.0) * self.fps as f64).floor() + 1.0) / self.fps as f64;
        if !self.looping && next >= self.duration() - 1e-9 {
            None
        } else {
            Some(next)
        }
    }
}

/// Timing for all clips of one pack, indexed by [`Clip`].
#[derive(Clone, Debug, PartialEq)]
pub struct ClipTable([ClipInfo; Clip::COUNT]);

impl ClipTable {
    pub fn new(infos: [ClipInfo; Clip::COUNT]) -> Self {
        Self(infos)
    }

    /// Same timing for every clip — handy in tests.
    pub fn uniform(frames: u32, fps: f32) -> Self {
        let mut infos = [ClipInfo {
            frames,
            fps,
            looping: true,
        }; Clip::COUNT];
        for clip in [
            Clip::Turn,
            Clip::SitDown,
            Clip::Wake,
            Clip::Land,
            Clip::Poke,
        ] {
            infos[clip.index()].looping = false;
        }
        Self(infos)
    }

    pub fn get(&self, clip: Clip) -> ClipInfo {
        self.0[clip.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOP: ClipInfo = ClipInfo {
        frames: 4,
        fps: 10.0,
        looping: true,
    };
    const ONCE: ClipInfo = ClipInfo {
        frames: 4,
        fps: 10.0,
        looping: false,
    };

    #[test]
    fn names_round_trip() {
        for clip in Clip::ALL {
            assert_eq!(Clip::from_name(clip.name()), Some(clip));
            assert_eq!(Clip::ALL[clip.index()], clip);
        }
        assert_eq!(Clip::from_name("moonwalk"), None);
    }

    #[test]
    fn looping_clips_wrap() {
        assert_eq!(LOOP.frame_at(0.0, false), 0);
        assert_eq!(LOOP.frame_at(0.15, false), 1);
        assert_eq!(LOOP.frame_at(0.45, false), 0);
        assert!(!LOOP.finished(100.0));
    }

    #[test]
    fn one_shot_clips_hold_last_frame_and_finish() {
        assert_eq!(ONCE.frame_at(0.35, false), 3);
        assert_eq!(ONCE.frame_at(9.0, false), 3);
        assert!(!ONCE.finished(0.39));
        assert!(ONCE.finished(0.4));
        assert_eq!(ONCE.frame_at(0.0, true), 3, "reverse starts at the end");
        assert_eq!(ONCE.frame_at(9.0, true), 0);
    }

    #[test]
    fn next_change_points_at_the_next_frame() {
        assert!((LOOP.next_change(0.0).unwrap() - 0.1).abs() < 1e-9);
        assert!((LOOP.next_change(0.25).unwrap() - 0.3).abs() < 1e-9);
        assert!((ONCE.next_change(0.25).unwrap() - 0.3).abs() < 1e-9);
        assert_eq!(
            ONCE.next_change(0.31),
            None,
            "no change after the last frame starts"
        );
        assert_eq!(
            ClipInfo {
                frames: 1,
                fps: 5.0,
                looping: true
            }
            .next_change(0.0),
            None
        );
    }
}
