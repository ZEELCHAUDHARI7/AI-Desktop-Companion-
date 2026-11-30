//! Bao's rig: body parts as vector shapes, posed by a [`Pose`].
//!
//! Local coordinates: origin between the feet, x to the right (the way Bao faces), y down.
//! The frame is 256×256 with the origin at [`ORIGIN`].

use std::f32::consts::PI;

use kawaii_core::sprite::Rgba;
use kawaii_core::vector::{v2, Affine, Item, Shape, V2};

pub const ORIGIN: (f32, f32) = (128.0, 244.0);

const INK: Rgba = Rgba::hex(0x2E2A2B);
const INK_SOFT: Rgba = Rgba::hex(0x4A4345);
const FUR: Rgba = Rgba::hex(0xFFFDF8);
const EYE: Rgba = Rgba::hex(0x0F0C0D);
const SHINE: Rgba = Rgba::hex(0xFFFFFF);
const MOUTH: Rgba = Rgba::hex(0x7A2E3B);
const BLUSH: Rgba = Rgba::hex(0xFF9DB5);
const ZZZ: Rgba = Rgba::hex(0x6F92C6);
const STAR: Rgba = Rgba::hex(0xFFC53D);
const HEART: Rgba = Rgba::hex(0xFF6F91);
const SWEAT: Rgba = Rgba::hex(0x8CCBF5);

/// Horizontal offset of the face towards the facing direction (a slight three-quarter view).
const FACE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eyes {
    Open,
    Wide,
    Closed,
    Happy,
    Squeeze,
    Dizzy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    Smile,
    Small,
    Open,
    Yawn,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Offset of the whole character.
    pub dx: f32,
    pub dy: f32,
    /// Rotation of the whole character (about the feet, or the body centre when `spin`).
    pub rot: f32,
    pub spin: bool,
    /// Squash and stretch of the whole character.
    pub sx: f32,
    pub sy: f32,
    /// 0 = standing, 1 = sitting.
    pub sit: f32,
    /// Breathing.
    pub body_sy: f32,
    pub head_dx: f32,
    pub head_dy: f32,
    pub head_rot: f32,
    /// Limb rotations in radians: 0 hangs straight down, negative swings forwards and up.
    pub arm_back: f32,
    pub arm_front: f32,
    pub leg_back: f32,
    pub leg_front: f32,
    /// Arm length multiplier (stretching reaches further).
    pub reach: f32,
    /// 0..1: pulls arms and legs in (curled into a ball).
    pub tuck: f32,
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub blush: f32,
    pub zzz: Option<f32>,
    pub stars: Option<f32>,
    pub heart: Option<f32>,
    pub sweat: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            dx: 0.0,
            dy: 0.0,
            rot: 0.0,
            spin: false,
            sx: 1.0,
            sy: 1.0,
            sit: 0.0,
            body_sy: 1.0,
            head_dx: 0.0,
            head_dy: 0.0,
            head_rot: 0.0,
            arm_back: 0.0,
            arm_front: 0.0,
            leg_back: 0.0,
            leg_front: 0.0,
            reach: 1.0,
            tuck: 0.0,
            eyes: Eyes::Open,
            mouth: Mouth::Smile,
            blush: 0.6,
            zzz: None,
            stars: None,
            heart: None,
            sweat: false,
        }
    }
}

struct Canvas {
    items: Vec<Item>,
}

impl Canvas {
    fn add(&mut self, to_canvas: Affine, shape: Shape, color: Rgba) {
        self.items.push(Item {
            shape,
            to_canvas,
            color,
        });
    }
    fn ellipse(&mut self, xf: Affine, c: V2, rx: f32, ry: f32, color: Rgba) {
        self.add(xf, Shape::Ellipse { c, r: v2(rx, ry) }, color);
    }
    fn capsule(&mut self, xf: Affine, a: V2, b: V2, r: f32, color: Rgba) {
        self.add(xf, Shape::Capsule { a, b, r }, color);
    }
    fn arc(
        &mut self,
        xf: Affine,
        c: V2,
        r: f32,
        (start, end): (f32, f32),
        width: f32,
        color: Rgba,
    ) {
        self.add(
            xf,
            Shape::Arc {
                c,
                r,
                start,
                end,
                width,
            },
            color,
        );
    }
}

fn alpha(c: Rgba, a: f32) -> Rgba {
    c.with_alpha((c.a as f32 * a.clamp(0.0, 1.0)).round() as u8)
}

/// Builds the shapes for one frame, back to front.
pub fn draw(p: &Pose) -> Vec<Item> {
    let mut cv = Canvas {
        items: Vec::with_capacity(64),
    };

    let base = Affine::translate(ORIGIN.0 + p.dx, ORIGIN.1 + p.dy);
    let pivot = if p.spin {
        v2(0.0, -116.0)
    } else {
        v2(0.0, 0.0)
    };
    let root = base.then(Affine::about(pivot, p.rot, p.sx, p.sy));
    let sit_drop = 12.0 * p.sit;
    let body = root
        .then(Affine::translate(0.0, sit_drop))
        .then(Affine::about(v2(0.0, -12.0), 0.0, 1.0, p.body_sy));
    let tuck = 1.0 - 0.38 * p.tuck;
    let limbs = root.then(Affine::about(v2(0.0, -70.0), 0.0, tuck, tuck));
    let head = body
        .then(Affine::translate(p.head_dx, p.head_dy))
        .then(Affine::about(v2(0.0, -82.0), p.head_rot, 1.0, 1.0));

    // Sitting swings the legs forward so the feet stick out in front.
    let leg = |cv: &mut Canvas, hip_x: f32, angle: f32, sit_angle: f32| {
        let xf = limbs
            .then(Affine::translate(hip_x, -34.0 + sit_drop))
            .then(Affine::rotate(angle - sit_angle * p.sit - 0.9 * p.tuck));
        cv.ellipse(xf, v2(0.0, 16.0), 14.5, 18.0, INK);
        cv.ellipse(xf, v2(0.0, 27.0), 7.5, 4.5, INK_SOFT); // paw pad hint
    };
    let arm = |cv: &mut Canvas, shoulder_x: f32, angle: f32, r: f32| {
        let xf = limbs
            .then(Affine::translate(0.0, sit_drop))
            .then(Affine::translate(shoulder_x, -76.0))
            .then(Affine::rotate(angle - 1.2 * p.tuck));
        cv.capsule(xf, v2(0.0, 0.0), v2(3.0 * p.reach, 28.0 * p.reach), r, INK);
    };

    leg(&mut cv, -15.0, p.leg_back, 1.15);
    arm(&mut cv, -29.0, p.arm_back, 11.0);

    // Body.
    cv.ellipse(body, v2(0.0, -54.0), 46.0, 42.0, INK);
    cv.ellipse(body, v2(0.0, -54.0), 41.5, 37.5, FUR);
    cv.capsule(body, v2(-29.0, -79.0), v2(29.0, -79.0), 13.0, INK); // shoulder band

    leg(&mut cv, 15.0, p.leg_front, 1.35);
    arm(&mut cv, 29.0, p.arm_front, 12.0);

    draw_head(&mut cv, head, p);
    draw_extras(&mut cv, base, head, p);
    cv.items
}

fn draw_head(cv: &mut Canvas, h: Affine, p: &Pose) {
    // Ears.
    for x in [-44.0, 44.0] {
        cv.ellipse(h, v2(x, -176.0), 21.0, 21.0, INK);
        cv.ellipse(h, v2(x, -175.0), 10.0, 10.0, INK_SOFT);
    }
    cv.ellipse(h, v2(0.0, -128.0), 70.0, 60.0, INK);
    cv.ellipse(h, v2(0.0, -128.0), 65.5, 55.5, FUR);

    // Eye patches, drooping outward.
    let patch = |cv: &mut Canvas, x: f32, rot: f32| {
        let xf = h.then(Affine::about(v2(x + FACE, -126.0), rot, 1.0, 1.0));
        cv.ellipse(xf, v2(x + FACE, -126.0), 16.5, 21.5, INK);
    };
    patch(cv, -23.0, 0.45);
    patch(cv, 25.0, -0.45);

    for (i, x) in [-21.0f32, 23.0].into_iter().enumerate() {
        let e = v2(x + FACE, -129.0);
        let mirror = if i == 0 { 1.0 } else { -1.0 };
        match p.eyes {
            Eyes::Open => {
                cv.ellipse(h, e, 8.0, 9.0, EYE);
                cv.ellipse(h, v2(e.x + 2.6, e.y - 3.2), 3.4, 3.4, SHINE);
                cv.ellipse(h, v2(e.x - 2.6, e.y + 3.4), 1.5, 1.5, SHINE);
            }
            Eyes::Wide => {
                cv.ellipse(h, e, 9.5, 10.0, FUR);
                cv.ellipse(h, v2(e.x + 1.5, e.y + 0.5), 5.2, 5.6, EYE);
                cv.ellipse(h, v2(e.x + 3.0, e.y - 1.5), 1.8, 1.8, SHINE);
            }
            Eyes::Closed => cv.arc(h, v2(e.x, e.y - 3.0), 7.0, (0.35, PI - 0.35), 3.2, FUR),
            Eyes::Happy => cv.arc(
                h,
                v2(e.x, e.y + 4.0),
                7.0,
                (PI + 0.4, 2.0 * PI - 0.4),
                3.4,
                FUR,
            ),
            Eyes::Squeeze => {
                let (a, m, b) = (
                    v2(e.x - 6.0 * mirror, e.y - 6.0),
                    v2(e.x + 5.0 * mirror, e.y),
                    v2(e.x - 6.0 * mirror, e.y + 6.0),
                );
                cv.capsule(h, a, m, 1.7, FUR);
                cv.capsule(h, m, b, 1.7, FUR);
            }
            Eyes::Dizzy => {
                cv.capsule(
                    h,
                    v2(e.x - 6.0, e.y - 6.0),
                    v2(e.x + 6.0, e.y + 6.0),
                    1.8,
                    FUR,
                );
                cv.capsule(
                    h,
                    v2(e.x - 6.0, e.y + 6.0),
                    v2(e.x + 6.0, e.y - 6.0),
                    1.8,
                    FUR,
                );
            }
        }
    }

    // Nose and mouth.
    let nose = v2(2.0 + FACE, -109.0);
    cv.ellipse(h, nose, 8.5, 5.8, INK);
    cv.ellipse(
        h,
        v2(nose.x - 2.0, nose.y - 2.0),
        2.6,
        1.5,
        alpha(SHINE, 0.7),
    );
    let m = v2(nose.x, nose.y + 6.0);
    match p.mouth {
        Mouth::Smile => {
            cv.arc(h, v2(m.x - 4.6, m.y), 4.6, (0.25, PI - 0.1), 2.4, INK);
            cv.arc(h, v2(m.x + 4.6, m.y), 4.6, (0.1, PI - 0.25), 2.4, INK);
        }
        Mouth::Small => {
            cv.ellipse(h, v2(m.x, m.y + 4.0), 4.6, 5.0, INK);
            cv.ellipse(h, v2(m.x, m.y + 4.4), 2.9, 3.2, MOUTH);
        }
        Mouth::Open => {
            cv.ellipse(h, v2(m.x, m.y + 5.5), 7.6, 8.6, INK);
            cv.ellipse(h, v2(m.x, m.y + 6.0), 5.8, 6.8, MOUTH);
        }
        Mouth::Yawn => {
            cv.ellipse(h, v2(m.x, m.y + 7.0), 9.8, 11.5, INK);
            cv.ellipse(h, v2(m.x, m.y + 7.5), 8.0, 9.7, MOUTH);
        }
    }

    // Cheeks.
    for x in [-40.0, 42.0] {
        cv.ellipse(
            h,
            v2(x + FACE, -105.0),
            10.0,
            6.0,
            alpha(BLUSH, p.blush * 0.75),
        );
    }
}

fn draw_extras(cv: &mut Canvas, base: Affine, head: Affine, p: &Pose) {
    if let Some(phase) = p.zzz {
        for k in 0..3 {
            let t = (phase + k as f32 / 3.0).fract();
            let c = v2(54.0 + 22.0 * t, -186.0 - 50.0 * t);
            let s = 5.5 + 6.0 * t;
            let col = alpha(ZZZ, (PI * t).sin() * 1.2);
            let w = 1.5 + 0.12 * s;
            cv.capsule(base, v2(c.x - s, c.y - s), v2(c.x + s, c.y - s), w, col);
            cv.capsule(base, v2(c.x + s, c.y - s), v2(c.x - s, c.y + s), w, col);
            cv.capsule(base, v2(c.x - s, c.y + s), v2(c.x + s, c.y + s), w, col);
        }
    }
    if let Some(phase) = p.stars {
        for k in 0..3 {
            let a = 2.0 * PI * (phase + k as f32 / 3.0);
            let c = v2(FACE + 46.0 * a.cos(), -204.0 + 9.0 * a.sin());
            let xf = head.then(Affine::about(c, a, 1.0, 1.0));
            cv.ellipse(xf, c, 8.0, 2.4, STAR);
            cv.ellipse(xf, c, 2.4, 8.0, STAR);
        }
    }
    if let Some(t) = p.heart {
        let c = v2(48.0, -194.0 - 24.0 * t);
        let col = alpha(HEART, 1.0 - 0.6 * t);
        let s = 0.8 + 0.3 * (PI * t).sin();
        let xf = base.then(Affine::about(c, 0.0, s, s));
        cv.ellipse(xf, v2(c.x - 5.0, c.y), 6.2, 6.2, col);
        cv.ellipse(xf, v2(c.x + 5.0, c.y), 6.2, 6.2, col);
        let diamond = xf.then(Affine::about(v2(c.x, c.y + 4.2), PI / 4.0, 1.0, 1.0));
        cv.add(
            diamond,
            Shape::RoundBox {
                c: v2(c.x, c.y + 4.2),
                half: v2(6.4, 6.4),
                r: 1.5,
            },
            col,
        );
    }
    if p.sweat {
        let c = v2(-62.0, -162.0);
        cv.ellipse(head, c, 5.0, 7.0, SWEAT);
        cv.ellipse(head, v2(c.x - 1.5, c.y - 2.0), 1.4, 2.2, alpha(SHINE, 0.8));
    }
}
