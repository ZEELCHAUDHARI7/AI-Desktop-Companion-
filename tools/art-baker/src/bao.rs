//! Bao the panda: timing and poses for every clip.

use std::f32::consts::{PI, TAU};

use kawaii_core::anim::Clip;

use crate::rig::{Eyes, Mouth, Pose};

pub struct Timing {
    pub frames: u32,
    pub fps: f32,
    pub looping: bool,
}

const fn t(frames: u32, fps: f32, looping: bool) -> Timing {
    Timing {
        frames,
        fps,
        looping,
    }
}

pub fn timing(clip: Clip) -> Timing {
    match clip {
        Clip::Idle => t(8, 6.0, true),
        Clip::Walk => t(8, 10.0, true),
        Clip::Turn => t(6, 18.0, false),
        Clip::SitDown => t(5, 12.0, false),
        Clip::Sit => t(8, 5.0, true),
        Clip::Sleep => t(8, 4.0, true),
        Clip::Wake => t(8, 10.0, false),
        Clip::Fall => t(4, 12.0, true),
        Clip::Land => t(4, 16.0, false),
        Clip::Grabbed => t(6, 8.0, true),
        Clip::Thrown => t(8, 16.0, true),
        Clip::Poke => t(8, 14.0, false),
        Clip::Dizzy => t(8, 10.0, true),
    }
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Pose for frame `i` of `n` in `clip`.
pub fn pose(clip: Clip, i: u32, n: u32) -> Pose {
    // `cycle` covers a loop without repeating the first frame; `u` runs 0..=1 for one-shots.
    let cycle = i as f32 / n as f32;
    let u = if n > 1 {
        i as f32 / (n - 1) as f32
    } else {
        0.0
    };
    let wave = (TAU * cycle).sin();
    let d = Pose::default();
    match clip {
        Clip::Idle => Pose {
            body_sy: 1.0 + 0.025 * wave,
            head_dy: -1.5 * wave,
            arm_back: 0.06 * wave,
            arm_front: -0.06 * wave,
            eyes: if i == 5 { Eyes::Closed } else { Eyes::Open },
            ..d
        },
        Clip::Walk => Pose {
            dy: -3.5 * (TAU * cycle * 2.0).cos().mul_add(0.5, 0.5),
            leg_front: 0.5 * wave,
            leg_back: -0.5 * wave,
            arm_front: -0.4 * wave,
            arm_back: 0.4 * wave,
            head_rot: 0.035 * wave,
            ..d
        },
        Clip::Turn => Pose {
            sx: 1.0 - 0.5 * (PI * (i as f32 + 0.5) / n as f32).sin(),
            ..d
        },
        Clip::SitDown => {
            let s = smooth(u);
            Pose {
                sit: s,
                sy: 1.0 - 0.06 * (PI * u).sin(),
                head_dy: 2.0 * s,
                ..d
            }
        }
        Clip::Sit => Pose {
            sit: 1.0,
            body_sy: 1.0 + 0.02 * wave,
            head_dy: 2.0 - 1.2 * wave,
            head_rot: 0.07 * (TAU * cycle * 0.5).sin(),
            arm_front: -0.25,
            arm_back: 0.1,
            eyes: if i == 6 { Eyes::Closed } else { Eyes::Open },
            ..d
        },
        Clip::Sleep => Pose {
            sit: 1.0,
            body_sy: 1.0 + 0.03 * wave,
            head_dy: 6.0 - 1.5 * wave,
            head_rot: 0.2,
            arm_front: -0.2,
            arm_back: 0.15,
            eyes: Eyes::Closed,
            mouth: Mouth::Small,
            blush: 0.9,
            zzz: Some(cycle),
            ..d
        },
        Clip::Wake => {
            let stretch = (PI * smooth(u)).sin();
            Pose {
                sit: 1.0 - smooth((u - 0.45) / 0.55),
                arm_front: -2.05 * stretch,
                arm_back: 2.05 * stretch,
                reach: 1.0 + 0.4 * stretch,
                sy: 1.0 + 0.06 * stretch,
                head_rot: -0.08 * stretch,
                eyes: if u < 0.45 { Eyes::Closed } else { Eyes::Open },
                mouth: if (0.15..0.65).contains(&u) {
                    Mouth::Yawn
                } else {
                    Mouth::Smile
                },
                ..d
            }
        }
        Clip::Fall => Pose {
            arm_front: -1.95 + 0.35 * wave,
            arm_back: 1.95 + 0.35 * wave,
            reach: 1.2,
            leg_front: -0.35 + 0.25 * wave,
            leg_back: 0.35 - 0.25 * wave,
            sy: 1.04,
            eyes: Eyes::Wide,
            mouth: Mouth::Open,
            sweat: true,
            ..d
        },
        Clip::Land => {
            let (sx, sy) = [(1.22, 0.76), (1.1, 0.9), (0.96, 1.05), (1.0, 1.0)][i.min(3) as usize];
            Pose {
                sx,
                sy,
                arm_front: -0.9 * (1.0 - u),
                arm_back: -0.7 * (1.0 - u),
                eyes: if i == 0 { Eyes::Squeeze } else { Eyes::Open },
                ..d
            }
        }
        Clip::Grabbed => Pose {
            rot: 0.06 * wave,
            sy: 1.06,
            leg_front: 0.3 * wave,
            leg_back: -0.3 * wave,
            arm_front: -0.7 + 0.2 * wave,
            arm_back: 0.7 + 0.2 * wave,
            eyes: Eyes::Squeeze,
            mouth: Mouth::Small,
            sweat: true,
            ..d
        },
        Clip::Thrown => Pose {
            spin: true,
            rot: TAU * cycle,
            sx: 0.9,
            sy: 0.9,
            tuck: 1.0,
            eyes: Eyes::Squeeze,
            mouth: Mouth::Small,
            ..d
        },
        Clip::Poke => {
            let hop = (PI * u).sin();
            Pose {
                dy: -18.0 * hop,
                sy: 1.0 + 0.06 * hop - 0.08 * (1.0 - hop) * (1.0 - u),
                arm_front: -1.9 * hop,
                arm_back: 1.9 * hop,
                reach: 1.0 + 0.25 * hop,
                eyes: Eyes::Happy,
                blush: 1.0,
                heart: Some(u),
                ..d
            }
        }
        Clip::Dizzy => Pose {
            rot: 0.07 * (TAU * cycle * 2.0).sin(),
            head_rot: 0.12 * wave,
            arm_front: 0.25 * wave,
            arm_back: -0.25 * wave,
            eyes: Eyes::Dizzy,
            mouth: Mouth::Small,
            stars: Some(cycle),
            ..d
        },
    }
}
