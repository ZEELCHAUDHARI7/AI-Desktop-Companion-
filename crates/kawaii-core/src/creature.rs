//! A creature: physics (gravity, throwing, bouncing, walking) plus a simple wander brain
//! (stand, walk, turn, sit, sleep). Phase 5 replaces the wander brain with a personality- and
//! idle-aware one; the movement and animation contract stays the same.
//!
//! Time is in seconds (`f64`) on any monotonic clock; positions are physical pixels.

use std::collections::VecDeque;

use crate::anim::{Clip, ClipTable};
use crate::monitors::BASE_DPI;
use crate::rng::Rng;
use crate::world::World;

/// Fixed physics step (60 Hz).
pub const STEP: f64 = 1.0 / 60.0;
/// Speeds and accelerations in device-independent pixels; multiplied by the monitor scale.
const WALK_SPEED: f32 = 58.0;
const GRAVITY: f32 = 2600.0;
const TERMINAL_SPEED: f32 = 2400.0;
const MAX_THROW_SPEED: f32 = 3600.0;
/// Release faster than this (DIP/s) and the creature is thrown rather than dropped.
const THROW_THRESHOLD: f32 = 350.0;
/// Landing faster than this makes the creature dizzy.
const HARD_LANDING: f32 = 1500.0;
/// A thrown creature hitting the floor faster than this bounces.
const BOUNCE_SPEED: f32 = 1700.0;
const WALL_RESTITUTION: f32 = 0.45;
const DRAG_TRAIL: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    Left,
    Right,
}

impl Facing {
    pub fn sign(self) -> f32 {
        match self {
            Facing::Left => -1.0,
            Facing::Right => 1.0,
        }
    }

    pub fn flipped(self) -> Facing {
        match self {
            Facing::Left => Facing::Right,
            Facing::Right => Facing::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Stand {
        until: f64,
    },
    Walk {
        target_x: f32,
    },
    /// Turns around (facing flips halfway through), then optionally walks.
    Turn {
        then_walk_to: Option<f32>,
        flipped: bool,
    },
    SitDown,
    Sit {
        until: f64,
    },
    StandUp,
    Sleep {
        until: f64,
    },
    Wake,
    Air {
        thrown: bool,
    },
    Land {
        hard: bool,
    },
    Dizzy {
        until: f64,
    },
    Grabbed,
    Poke,
}

impl Mode {
    pub fn name(&self) -> &'static str {
        match self {
            Mode::Stand { .. } => "standing",
            Mode::Walk { .. } => "walking",
            Mode::Turn { .. } => "turning",
            Mode::SitDown => "sitting down",
            Mode::Sit { .. } => "sitting",
            Mode::StandUp => "standing up",
            Mode::Sleep { .. } => "sleeping",
            Mode::Wake => "waking up",
            Mode::Air { thrown: false } => "falling",
            Mode::Air { thrown: true } => "flying",
            Mode::Land { .. } => "landing",
            Mode::Dizzy { .. } => "dizzy",
            Mode::Grabbed => "held",
            Mode::Poke => "giggling",
        }
    }

    fn grounded(&self) -> bool {
        !matches!(self, Mode::Air { .. } | Mode::Grabbed)
    }
}

/// Body size in device-independent pixels (from the pack).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub width: f32,
    pub height: f32,
}

/// What to draw right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub clip: Clip,
    pub frame: u32,
    pub facing: Facing,
}

#[derive(Clone, Debug)]
pub struct Creature {
    foot: (f32, f32),
    vel: (f32, f32),
    facing: Facing,
    mode: Mode,
    mode_started: f64,
    physics_time: f64,
    trail: VecDeque<(f64, (f32, f32))>,
    rng: Rng,
    clips: ClipTable,
    body: Body,
}

impl Creature {
    pub fn new(clips: ClipTable, body: Body, seed: u64) -> Self {
        Self {
            foot: (0.0, 0.0),
            vel: (0.0, 0.0),
            facing: Facing::Right,
            mode: Mode::Air { thrown: false },
            mode_started: 0.0,
            physics_time: 0.0,
            trail: VecDeque::new(),
            rng: Rng::new(seed),
            clips,
            body,
        }
    }

    pub fn foot(&self) -> (f32, f32) {
        self.foot
    }

    pub fn facing(&self) -> Facing {
        self.facing
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Places the creature at `foot` and lets it fall from there.
    pub fn drop_at(&mut self, foot: (f32, f32), now: f64) {
        self.foot = foot;
        self.vel = (0.0, 0.0);
        self.set_mode(Mode::Air { thrown: false }, now);
    }

    pub fn view(&self, now: f64) -> View {
        let clip = self.clip();
        let frame = self
            .clips
            .get(clip)
            .frame_at(now - self.mode_started, self.mode == Mode::StandUp);
        View {
            clip,
            frame,
            facing: self.facing,
        }
    }

    fn clip(&self) -> Clip {
        match self.mode {
            Mode::Stand { .. } => Clip::Idle,
            Mode::Walk { .. } => Clip::Walk,
            Mode::Turn { .. } => Clip::Turn,
            Mode::SitDown | Mode::StandUp => Clip::SitDown,
            Mode::Sit { .. } => Clip::Sit,
            Mode::Sleep { .. } => Clip::Sleep,
            Mode::Wake => Clip::Wake,
            Mode::Air { thrown: false } => Clip::Fall,
            Mode::Air { thrown: true } => Clip::Thrown,
            Mode::Land { .. } => Clip::Land,
            Mode::Dizzy { .. } => Clip::Dizzy,
            Mode::Grabbed => Clip::Grabbed,
            Mode::Poke => Clip::Poke,
        }
    }

    fn needs_physics(&self) -> bool {
        matches!(self.mode, Mode::Walk { .. } | Mode::Air { .. })
    }

    /// When the creature next needs `update` (absolute time). `f64::INFINITY` = only on input.
    pub fn next_deadline(&self, now: f64) -> f64 {
        let mut next = f64::INFINITY;
        if self.needs_physics() {
            next = next.min(self.physics_time + STEP);
        }
        let elapsed = now - self.mode_started;
        let info = self.clips.get(self.clip());
        if let Some(change) = info.next_change(elapsed) {
            next = next.min(self.mode_started + change);
        }
        let end = match self.mode {
            Mode::Stand { until }
            | Mode::Sit { until }
            | Mode::Sleep { until }
            | Mode::Dizzy { until } => Some(until),
            Mode::Turn { flipped: false, .. } => Some(self.mode_started + info.duration() / 2.0),
            Mode::Turn { .. }
            | Mode::SitDown
            | Mode::StandUp
            | Mode::Wake
            | Mode::Land { .. }
            | Mode::Poke => Some(self.mode_started + info.duration()),
            Mode::Walk { .. } | Mode::Air { .. } | Mode::Grabbed => None,
        };
        if let Some(end) = end {
            next = next.min(end);
        }
        next
    }

    /// Advances physics and behaviour to `now`.
    pub fn update(&mut self, now: f64, world: &World) {
        if world.is_empty() {
            return;
        }
        let mut steps = 0;
        while self.needs_physics() && self.physics_time + STEP <= now {
            self.physics_time += STEP;
            self.step(self.physics_time, world);
            steps += 1;
            if steps >= 8 {
                // Fell far behind (e.g. the PC was asleep): drop the backlog instead of fast-forwarding.
                self.physics_time = now;
                break;
            }
        }
        if !self.needs_physics() {
            self.physics_time = now;
        }
        self.advance(now, world);
    }

    // ----- input -------------------------------------------------------------------------

    pub fn grab(&mut self, now: f64) {
        self.vel = (0.0, 0.0);
        self.trail.clear();
        self.trail.push_back((now, self.foot));
        self.set_mode(Mode::Grabbed, now);
    }

    pub fn drag_to(&mut self, foot: (f32, f32), now: f64) {
        if self.mode != Mode::Grabbed {
            return;
        }
        self.foot = foot;
        self.trail.push_back((now, foot));
        while self.trail.len() > 2
            && self
                .trail
                .front()
                .is_some_and(|(t, _)| now - t > DRAG_TRAIL)
        {
            self.trail.pop_front();
        }
    }

    /// Lets go: a fast flick throws the creature, a slow release drops it.
    pub fn release(&mut self, now: f64, world: &World) {
        if self.mode != Mode::Grabbed {
            return;
        }
        let scale = self.scale(world);
        // Speed over the last moments before letting go; holding still first means no throw.
        let newest = (now, self.foot);
        let oldest = self
            .trail
            .iter()
            .copied()
            .find(|(t, _)| *t >= now - DRAG_TRAIL)
            .unwrap_or(newest);
        let velocity = if newest.0 - oldest.0 > 0.01 {
            let dt = (newest.0 - oldest.0) as f32;
            (
                (newest.1 .0 - oldest.1 .0) / dt,
                (newest.1 .1 - oldest.1 .1) / dt,
            )
        } else {
            (0.0, 0.0)
        };
        self.trail.clear();
        let (w, h) = self.body_px(scale);
        if let Some(p) = world.clamp_into_work_area(self.foot, w, h) {
            self.foot = p;
        }
        let speed = (velocity.0.hypot(velocity.1)) / scale;
        if speed > THROW_THRESHOLD {
            let k = (MAX_THROW_SPEED / speed).min(1.0);
            self.vel = (velocity.0 * k, velocity.1 * k);
            if self.vel.0.abs() > 1.0 {
                self.facing = if self.vel.0 > 0.0 {
                    Facing::Right
                } else {
                    Facing::Left
                };
            }
            self.set_mode(Mode::Air { thrown: true }, now);
        } else {
            self.vel = (0.0, 0.0);
            self.set_mode(Mode::Air { thrown: false }, now);
        }
        self.physics_time = now;
    }

    /// A click (no drag).
    pub fn poke(&mut self, now: f64) {
        match self.mode {
            Mode::Stand { .. } | Mode::Walk { .. } | Mode::Sit { .. } | Mode::Turn { .. } => {
                self.set_mode(Mode::Poke, now)
            }
            Mode::Sleep { .. } => self.set_mode(Mode::Wake, now),
            _ => {}
        }
    }

    /// Call after monitors or work areas change.
    pub fn world_changed(&mut self, now: f64, world: &World) {
        if world.is_empty() || self.mode == Mode::Grabbed {
            return;
        }
        let (_, h) = self.body_px(self.scale(world));
        if !world.in_play(self.foot, h) {
            self.respawn(now, world);
        } else if self.mode.grounded() && !world.supports(self.foot.0, self.foot.1) {
            self.vel = (0.0, 0.0);
            self.set_mode(Mode::Air { thrown: false }, now);
            self.physics_time = now;
        } else if let Mode::Walk { target_x } = self.mode {
            if world.floor_span(target_x, self.foot.1).is_none() {
                self.set_mode(Mode::Stand { until: now + 1.0 }, now);
            }
        }
    }

    // ----- internals ---------------------------------------------------------------------

    fn scale(&self, world: &World) -> f32 {
        world.dpi_at(self.foot) as f32 / BASE_DPI as f32
    }

    fn body_px(&self, scale: f32) -> (f32, f32) {
        (self.body.width * scale, self.body.height * scale)
    }

    fn set_mode(&mut self, mode: Mode, now: f64) {
        self.mode = mode;
        self.mode_started = now;
    }

    fn respawn(&mut self, now: f64, world: &World) {
        let (_, h) = self.body_px(self.scale(world));
        if let Some(p) = world
            .spawn_point(Some(self.foot), h)
            .or_else(|| world.spawn_point(None, h))
        {
            self.drop_at(p, now);
            self.physics_time = now;
        }
    }

    /// One fixed physics step at time `t`.
    fn step(&mut self, t: f64, world: &World) {
        let dt = STEP as f32;
        let scale = self.scale(world);
        let (w, h) = self.body_px(scale);
        let half = w / 2.0;
        match self.mode {
            Mode::Walk { target_x } => {
                let dir = self.facing.sign();
                let (x0, y) = self.foot;
                let mut x1 = x0 + dir * WALK_SPEED * scale * dt;
                let arrived = (dir > 0.0 && x1 >= target_x) || (dir < 0.0 && x1 <= target_x);
                if arrived {
                    x1 = target_x;
                }
                let wall = if dir > 0.0 {
                    world
                        .wall_right_crossed(x0 + half, x1 + half, y - h, y)
                        .map(|wx| wx - half - 0.5)
                } else {
                    world
                        .wall_left_crossed(x0 - half, x1 - half, y - h, y)
                        .map(|wx| wx + half + 0.5)
                };
                let wall = wall.or_else(|| world.push_out_of_walls(x1, y - h, y, half));
                if let Some(stop) = wall {
                    self.foot.0 = stop;
                    let until = t + self.rng.range(1.0, 3.0) as f64;
                    self.set_mode(Mode::Stand { until }, t);
                } else if !world.supports(x1, y) {
                    // Walked off an edge.
                    self.foot.0 = x1;
                    self.vel = (dir * WALK_SPEED * scale, 0.0);
                    self.set_mode(Mode::Air { thrown: false }, t);
                } else {
                    self.foot.0 = x1;
                    if arrived {
                        let until = t + self.rng.range(1.5, 5.0) as f64;
                        self.set_mode(Mode::Stand { until }, t);
                    }
                }
            }
            Mode::Air { thrown } => {
                let (x0, y0) = self.foot;
                let (mut vx, mut vy) = self.vel;
                vy = (vy + GRAVITY * scale * dt).min(TERMINAL_SPEED * scale);
                vx *= if thrown { 0.995 } else { 0.99 };
                let mut x1 = x0 + vx * dt;
                let mut y1 = y0 + vy * dt;

                if vx > 0.0 {
                    if let Some(wx) = world.wall_right_crossed(x0 + half, x1 + half, y1 - h, y1) {
                        x1 = wx - half - 0.5;
                        vx = if thrown { -vx * WALL_RESTITUTION } else { 0.0 };
                    }
                } else if vx < 0.0 {
                    if let Some(wx) = world.wall_left_crossed(x0 - half, x1 - half, y1 - h, y1) {
                        x1 = wx + half + 0.5;
                        vx = if thrown { -vx * WALL_RESTITUTION } else { 0.0 };
                    }
                }
                // A body straddling a screen edge can sink into a wall without crossing it.
                if let Some(fixed) = world.push_out_of_walls(x1, y1 - h, y1, half) {
                    if thrown && (fixed - x1) * vx < 0.0 {
                        vx = -vx * WALL_RESTITUTION;
                    } else if (fixed - x1) * vx < 0.0 {
                        vx = 0.0;
                    }
                    x1 = fixed;
                }
                if vy < 0.0 {
                    if let Some(cy) = world.ceiling_crossed(x1, y0 - h, y1 - h) {
                        y1 = cy + h + 0.5;
                        vy = vy.abs() * 0.3;
                    }
                }
                let mut landed = None;
                if vy > 0.0 {
                    if let Some(fy) = world.floor_crossed(x1, y0, y1) {
                        y1 = fy;
                        let impact = vy / scale;
                        if thrown && impact > BOUNCE_SPEED {
                            vy = -vy * 0.32;
                            vx *= 0.7;
                        } else {
                            landed = Some(impact > HARD_LANDING);
                        }
                    }
                }
                if vx.abs() > 1.0 {
                    self.facing = if vx > 0.0 {
                        Facing::Right
                    } else {
                        Facing::Left
                    };
                }
                self.foot = (x1, y1);
                self.vel = (vx, vy);
                if let Some(hard) = landed {
                    self.vel = (0.0, 0.0);
                    self.set_mode(Mode::Land { hard }, t);
                } else if !world.in_play(self.foot, h * 4.0) {
                    self.respawn(t, world);
                }
            }
            _ => {}
        }
    }

    /// Time-based behaviour changes.
    fn advance(&mut self, now: f64, world: &World) {
        let elapsed = now - self.mode_started;
        let info = self.clips.get(self.clip());
        match self.mode {
            Mode::Stand { until } if now >= until => self.decide(now, world),
            Mode::Turn {
                then_walk_to,
                flipped,
            } => {
                if !flipped && elapsed >= info.duration() / 2.0 {
                    self.facing = self.facing.flipped();
                    self.mode = Mode::Turn {
                        then_walk_to,
                        flipped: true,
                    };
                }
                if info.finished(elapsed) {
                    match then_walk_to {
                        Some(target_x) => {
                            self.set_mode(Mode::Walk { target_x }, now);
                            self.physics_time = now;
                        }
                        None => self.stand(now, 1.0, 3.0),
                    }
                }
            }
            Mode::SitDown if info.finished(elapsed) => {
                let until = now + self.rng.range(6.0, 14.0) as f64;
                self.set_mode(Mode::Sit { until }, now);
            }
            Mode::Sit { until } if now >= until => {
                if self.rng.chance(0.45) {
                    let until = now + self.rng.range(12.0, 30.0) as f64;
                    self.set_mode(Mode::Sleep { until }, now);
                } else {
                    self.set_mode(Mode::StandUp, now);
                }
            }
            Mode::Sleep { until } if now >= until => self.set_mode(Mode::Wake, now),
            Mode::StandUp | Mode::Wake | Mode::Poke if info.finished(elapsed) => {
                self.stand(now, 1.5, 4.0)
            }
            Mode::Land { hard } if info.finished(elapsed) => {
                if hard {
                    self.set_mode(Mode::Dizzy { until: now + 1.6 }, now);
                } else {
                    self.stand(now, 1.0, 3.0);
                }
            }
            Mode::Dizzy { until } if now >= until => self.stand(now, 1.0, 2.5),
            _ => {}
        }
    }

    fn stand(&mut self, now: f64, min: f32, max: f32) {
        let until = now + self.rng.range(min, max) as f64;
        self.set_mode(Mode::Stand { until }, now);
    }

    /// Wander brain: what to do after standing around.
    fn decide(&mut self, now: f64, world: &World) {
        #[derive(Clone, Copy)]
        enum Next {
            Walk,
            Sit,
            Stand,
            Turn,
        }
        let scale = self.scale(world);
        let Some(span) = world.floor_span(self.foot.0, self.foot.1) else {
            self.set_mode(Mode::Air { thrown: false }, now);
            self.physics_time = now;
            return;
        };
        match self.rng.weighted(&[
            (Next::Walk, 0.45),
            (Next::Sit, 0.25),
            (Next::Stand, 0.15),
            (Next::Turn, 0.15),
        ]) {
            Some(Next::Walk) => {
                let margin = self.body.width * scale / 2.0 + 6.0;
                let (lo, hi) = (span.0 + margin, span.1 - margin);
                let forward = self.rng.chance(0.7);
                let dir = if forward {
                    self.facing.sign()
                } else {
                    -self.facing.sign()
                };
                let target =
                    (self.foot.0 + dir * self.rng.range(60.0, 320.0) * scale).clamp(lo, hi.max(lo));
                if (target - self.foot.0).abs() < 12.0 * scale {
                    self.stand(now, 1.0, 3.0);
                } else if (target > self.foot.0) == (self.facing == Facing::Right) {
                    self.set_mode(Mode::Walk { target_x: target }, now);
                    self.physics_time = now;
                } else {
                    self.set_mode(
                        Mode::Turn {
                            then_walk_to: Some(target),
                            flipped: false,
                        },
                        now,
                    );
                }
            }
            Some(Next::Sit) => self.set_mode(Mode::SitDown, now),
            Some(Next::Turn) => self.set_mode(
                Mode::Turn {
                    then_walk_to: None,
                    flipped: false,
                },
                now,
            ),
            Some(Next::Stand) | None => self.stand(now, 2.0, 5.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::fixtures::two_monitors;

    const BODY: Body = Body {
        width: 56.0,
        height: 100.0,
    };

    fn creature(seed: u64) -> Creature {
        Creature::new(ClipTable::uniform(4, 10.0), BODY, seed)
    }

    /// Runs the creature like the stage does: wake at each deadline (capped), update.
    fn run_until(c: &mut Creature, world: &World, now: &mut f64, end: f64) {
        while *now < end {
            let next = c.next_deadline(*now).min(*now + 0.5).min(end);
            *now = next.max(*now + 1e-4);
            c.update(*now, world);
        }
    }

    #[test]
    fn dropped_creature_falls_and_lands_on_the_taskbar() {
        let world = two_monitors();
        let mut c = creature(1);
        let mut now = 0.0;
        c.drop_at((800.0, 300.0), now);
        run_until(&mut c, &world, &mut now, 3.0);
        assert_eq!(c.foot().1, 1040.0);
        assert!(c.mode().grounded(), "{:?}", c.mode());
    }

    #[test]
    fn long_falls_make_it_dizzy() {
        let world = two_monitors();
        let mut c = creature(2);
        let mut now = 0.0;
        c.drop_at((800.0, 101.0), now);
        let mut saw_dizzy = false;
        while now < 4.0 {
            let end = now + 0.05;
            run_until(&mut c, &world, &mut now, end);
            saw_dizzy |= matches!(c.mode(), Mode::Dizzy { .. });
        }
        assert!(saw_dizzy);
    }

    #[test]
    fn a_flick_throws_and_walls_bounce_it_back() {
        let world = two_monitors();
        let mut c = creature(3);
        let mut now = 0.0;
        c.drop_at((300.0, 1040.0), now);
        c.update(0.01, &world);
        c.grab(1.0);
        // Lift it up slowly, then flick left at 1800 px/s.
        for i in 1..=40 {
            c.drag_to((300.0, 1040.0 - i as f32 * 11.0), 1.0 + i as f64 * 0.025);
        }
        for i in 1..=6 {
            c.drag_to((300.0 - i as f32 * 15.0, 600.0), 2.0 + i as f64 * 0.008333);
        }
        c.release(2.05, &world);
        assert_eq!(c.mode(), Mode::Air { thrown: true });
        assert_eq!(c.facing(), Facing::Left);
        now = 2.05;
        let mut hit_wall = false;
        while now < 6.0 {
            let end = now + 0.02;
            run_until(&mut c, &world, &mut now, end);
            if c.facing() == Facing::Right {
                hit_wall = true;
            }
            assert!(c.foot().0 >= BODY.width / 2.0, "never passes the left wall");
        }
        assert!(hit_wall, "bounced off the left screen edge");
        assert_eq!(c.foot().1, 1040.0);
    }

    #[test]
    fn a_slow_release_just_drops_it() {
        let world = two_monitors();
        let mut c = creature(4);
        c.drop_at((500.0, 1040.0), 0.0);
        c.update(0.01, &world);
        c.grab(1.0);
        // Carried up quickly, then held still for a moment before letting go.
        for i in 1..=10 {
            c.drag_to((500.0, 1040.0 - i as f32 * 34.0), 1.0 + i as f64 * 0.016);
        }
        c.release(1.5, &world);
        assert_eq!(c.mode(), Mode::Air { thrown: false });
    }

    #[test]
    fn released_over_the_taskbar_is_pulled_into_the_work_area() {
        let world = two_monitors();
        let mut c = creature(5);
        c.drop_at((500.0, 1040.0), 0.0);
        c.update(0.01, &world);
        c.grab(1.0);
        c.drag_to((500.0, 1075.0), 1.5);
        c.release(1.5, &world);
        assert_eq!(c.foot().1, 1040.0);
        let mut now = 1.5;
        run_until(&mut c, &world, &mut now, 2.5);
        assert!(c.mode().grounded());
    }

    #[test]
    fn falling_into_a_gap_respawns_on_a_screen() {
        let world = two_monitors();
        let mut c = creature(6);
        // Below the laptop, beside the lower monitor: nothing to land on.
        c.drop_at((1000.0, 1200.0), 0.0);
        let mut now = 0.0;
        run_until(&mut c, &world, &mut now, 6.0);
        assert!(
            world.supports(c.foot().0, c.foot().1),
            "ended on a floor: {:?}",
            c.foot()
        );
    }

    #[test]
    fn poking_wakes_a_sleeper_and_makes_others_giggle() {
        let world = two_monitors();
        let mut c = creature(7);
        c.drop_at((500.0, 1040.0), 0.0);
        c.update(0.01, &world);
        c.set_mode(Mode::Sleep { until: 100.0 }, 1.0);
        c.poke(2.0);
        assert_eq!(c.mode(), Mode::Wake);
        c.set_mode(Mode::Stand { until: 100.0 }, 3.0);
        c.poke(4.0);
        assert_eq!(c.mode(), Mode::Poke);
        c.set_mode(Mode::Air { thrown: false }, 5.0);
        c.poke(5.5);
        assert_eq!(c.mode(), Mode::Air { thrown: false }, "can't poke mid-air");
    }

    #[test]
    fn sleeping_needs_few_wakeups() {
        let world = two_monitors();
        let mut c = Creature::new(ClipTable::uniform(8, 4.0), BODY, 8);
        c.drop_at((500.0, 1040.0), 0.0);
        c.update(0.01, &world);
        c.set_mode(Mode::Sleep { until: 1000.0 }, 1.0);
        let mut now = 1.0;
        let mut wakeups = 0;
        while now < 61.0 {
            now = c.next_deadline(now);
            c.update(now, &world);
            wakeups += 1;
        }
        assert!(
            wakeups <= 4 * 60 + 2,
            "only frame changes wake it: {wakeups}"
        );
    }

    #[test]
    fn display_change_drops_creatures_that_lost_their_floor() {
        let mut c = creature(9);
        let world = two_monitors();
        c.drop_at((500.0, 1040.0), 0.0);
        c.update(0.01, &world);
        // Taskbar auto-hidden: the floor moves down to the screen edge.
        let laptop = crate::monitors::fixtures::monitor(
            crate::geom::Rect::new(0, 0, 1920, 1080),
            crate::geom::Rect::new(0, 0, 1920, 1080),
            96,
            true,
        );
        let world2 = World::from_monitors(&crate::monitors::MonitorMap::new(vec![laptop]));
        c.world_changed(1.0, &world2);
        assert_eq!(c.mode(), Mode::Air { thrown: false });
        let mut now = 1.0;
        run_until(&mut c, &world2, &mut now, 3.0);
        assert_eq!(c.foot().1, 1080.0);
    }

    /// Long randomised run: the creature must never escape, get stuck mid-air or float.
    #[test]
    fn half_an_hour_of_wandering_and_throwing_keeps_every_invariant() {
        let world = two_monitors();
        for seed in 0..6 {
            let mut c = creature(seed);
            let mut chaos = Rng::new(1000 + seed);
            let mut now = 0.0;
            c.drop_at(world.spawn_point(None, BODY.height).unwrap(), now);
            let mut air_since: Option<f64> = None;
            let mut seen = std::collections::HashSet::new();
            while now < 1800.0 {
                let next = c
                    .next_deadline(now)
                    .min(now + chaos.range(0.01, 2.0) as f64);
                now = next.max(now + 1e-4);
                c.update(now, &world);
                let (x, y) = c.foot();
                assert!(x.is_finite() && y.is_finite());
                assert!(
                    world.in_play((x, y), 200.0),
                    "escaped to {x},{y} (seed {seed})"
                );
                seen.insert(c.mode().name());
                if c.mode().grounded() {
                    assert!(
                        world.supports(x, y),
                        "floating at {x},{y} while {} (seed {seed})",
                        c.mode().name()
                    );
                    air_since = None;
                } else if matches!(c.mode(), Mode::Air { .. }) {
                    let since = *air_since.get_or_insert(now);
                    assert!(now - since < 8.0, "stuck in the air (seed {seed})");
                }
                // Occasionally pick it up and fling it somewhere.
                if chaos.chance(0.002) && c.mode().grounded() {
                    c.grab(now);
                    let to = (chaos.range(-100.0, 4600.0), chaos.range(-100.0, 1800.0));
                    c.drag_to(to, now + 0.05);
                    c.drag_to(
                        (
                            to.0 + chaos.range(-120.0, 120.0),
                            to.1 + chaos.range(-120.0, 60.0),
                        ),
                        now + 0.1,
                    );
                    now += 0.1;
                    c.release(now, &world);
                } else if chaos.chance(0.005) {
                    c.poke(now);
                }
            }
            for expected in ["walking", "sitting", "standing", "landing"] {
                assert!(
                    seen.contains(expected),
                    "never {expected} (seed {seed}): {seen:?}"
                );
            }
        }
    }
}
