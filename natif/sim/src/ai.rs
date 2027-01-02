//! The opponents. Each drives with the same physics as the player: a driver only works out where to be on the
//! road and how fast, then steers at a point ahead on that line and works the throttle and the brake.
use super::features::{COIN_SPEED, Features};
use super::physics::{ACCELERATION, Body, DRIFT_RANGE, DRIFT_TURN, Input, MAX_STEER, Surface};
use super::rng::Rng;
use super::track::{Track, wrap};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

const BASE_SPEED: f32 = 20.0;
const LOOK_AHEAD: f32 = 0.01;
const AVOID_RADIUS: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Personality {
    pub aggression: f32,
    pub caution: f32,
    pub mistakes: f32,
}
const fn person(aggression: f32, caution: f32, mistakes: f32) -> Personality {
    Personality { aggression, caution, mistakes }
}
pub const PERSONALITIES: [Personality; 7] = [
    person(0.9, 0.1, 0.6),
    person(0.1, 0.9, 0.2),
    person(0.35, 0.45, 0.25),
    person(0.6, 0.2, 0.9),
    person(0.75, 0.5, 0.35),
    person(0.2, 0.6, 1.0),
    person(0.45, 0.3, 0.1),
];

#[derive(Clone, Copy, Debug)]
enum Mistake {
    Wide(f32),
    Wobble(f32, f32),
}
#[derive(Clone, Debug)]
pub struct Driver {
    pub personality: Personality,
    speed_mult: f32,
    offset_range: f32,
    weave: f32,
    mistake: Option<Mistake>,
    drifting: bool,
    stunned: f32,
    /// Coming about after a spin: direction (0: not), seconds of reverse left
    turn: f32,
    reversing: f32,
    pub boost_cooldown: f32,
}
/// What the others look like at the start of the step
#[derive(Clone, Copy)]
pub struct Rival {
    pub pos: Vec3,
    pub progress: f32,
    pub out: bool,
}
pub struct Situation<'a> {
    pub track: &'a Track,
    pub features: &'a Features,
    pub karts: &'a [Rival],
    pub me: usize,
    /// Opponents' level (1 = normal)
    pub skill: f32,
    pub slip: f32,
    pub wants_item: bool,
    pub boosting: bool,
    pub recovering: bool,
}
pub struct Decision {
    pub input: Input,
    pub straight: bool,
    /// Wants to fire its own small boost now
    pub boost: bool,
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(x: f32, a: f32, b: f32) -> f32 {
    super::noise::smoothstep(a, b, x)
}

impl Driver {
    pub fn new(rng: &mut Rng, personality: Personality, extra_speed: f32) -> Self {
        Self {
            personality,
            speed_mult: rng.range(0.88, 1.18) * (1.0 + extra_speed),
            offset_range: super::track::TRACK_WIDTH * 0.28 * rng.range(0.8, 1.2),
            weave: rng.f() * TAU,
            mistake: None,
            drifting: false,
            stunned: 0.0,
            turn: 0.0,
            reversing: 0.0,
            boost_cooldown: rng.f() * 25.0,
        }
    }
    pub fn reset(&mut self) {
        self.mistake = None;
        self.drifting = false;
        self.turn = 0.0;
        self.reversing = 0.0;
    }

    pub fn drive(&mut self, body: &Body, s: &Situation, dt: f32, rng: &mut Rng) -> Decision {
        let spec = body.spec();
        let track = s.track;
        let length = track.length;
        let expert = ((s.skill - 1.0) / 0.8).clamp(0.0, 1.0);
        let racing_line = ((s.skill - 0.85) / 0.5).clamp(0.0, 1.0);
        // In a tunnel the road is dry, and it thinks of the way out before it comes
        let exposed = track.exposed(body.t).max(track.exposed(wrap(body.t + body.forward.max(0.0) * 0.8 / length)));
        let slippery = (s.slip * exposed * spec.wet_slip + (1.0 - spec.grip).max(0.0) * 0.6).min(1.0);
        let t = body.t;
        let speed = body.forward;
        let p = self.personality;

        // --- Where the road goes; on a slippery road it looks much further ahead ---
        let here = track.frame(t);
        let ahead = track.frame(t + LOOK_AHEAD);
        let angle = here.tangent.angle_between(ahead.tangent);
        let look = LOOK_AHEAD * length;
        let braking_look = 8.0 + speed.abs() * (0.6 + 1.2 * slippery);
        let far = track.frame(t + braking_look / length);
        let angle_far = ahead.tangent.angle_between(far.tangent) * look / (braking_look - look).max(1.0);
        let bend = angle.max(angle_far * 0.9);
        let straight = angle < 0.06;
        let progress = s.karts[s.me].progress;
        let player_gap = s.karts[0].progress - progress; // laps, > 0: the player is ahead

        // --- Its own small boost: at random for a weak field, on the straights for a skilled one ---
        self.boost_cooldown -= dt;
        let mut boost = false;
        if !s.boosting && s.wants_item && self.boost_cooldown <= 0.0 {
            let chance = 0.05 * s.skill.min(1.0) * (1.0 - expert) + 0.05 * expert * if straight { 4.0 } else { 0.1 };
            if rng.chance(chance * dt) {
                boost = true;
                self.boost_cooldown = rng.range(10.0, 25.0);
            }
        }

        // --- Mistakes: now and then it runs wide into a bend or gets out of shape ---
        match &mut self.mistake {
            Some(Mistake::Wide(left) | Mistake::Wobble(left, _)) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.mistake = None;
                }
            }
            None => {
                if rng.chance(p.mistakes * (0.025 + 0.12 * slippery) * (1.0 - 0.75 * racing_line) * dt) {
                    self.mistake = Some(if rng.chance(0.55) {
                        Mistake::Wide(1.4)
                    } else {
                        Mistake::Wobble(0.9, rng.f() * 6.0)
                    });
                }
            }
        }

        // --- How fast: slows for the bends, more on a slippery road ---
        let min_factor = 0.6 * (1.0 + 0.25 * expert) * (1.0 - 0.3 * slippery);
        let curve_factor = 1.3 / s.skill.powf(1.6);
        let reduction = (1.0 - bend * curve_factor * (1.0 + 1.3 * slippery)).max(min_factor);
        let pack = lerp(self.speed_mult, self.speed_mult.max(1.1), expert * 0.7);
        let mut target = BASE_SPEED * pack * reduction * (1.0 + (s.skill - 1.0) * 0.5).min(1.12);
        target *= (1.0 - here.tangent.y * 1.2).clamp(0.7, 1.35);
        target *= 1.0 - (0.15 + 0.12 * p.caution) * slippery;
        if matches!(self.mistake, Some(Mistake::Wide(_))) && !straight {
            target *= 1.18;
        }
        if s.boosting {
            target += 8.0 * pack;
        }
        // Karts far behind the player push harder, karts far ahead ease off
        target *= 1.0 + (player_gap * 0.5).clamp(-0.08 * (1.0 - 0.75 * expert), 0.18 + 0.08 * expert);
        if s.recovering {
            target *= 0.6;
        }

        // --- Where on the road: weave or racing line, item boxes, other karts ---
        let walls = track.in_tunnel(t) || track.on_bridge(t);
        let width = track.width();
        let max_offset =
            if walls { (width * 0.32).min(width / 2.0 - spec.half_width - 0.5) } else { width * 0.36 };
        let inside = ahead.tangent.dot(here.left);
        let apex = if inside < 0.0 { -1.0 } else { 1.0 } * smooth(angle, 0.04, 0.25) * max_offset * 0.85;
        let weave = (t * PI * 8.0 + self.weave).sin() * self.offset_range;
        let mut base = weave * (1.0 - 0.6 * racing_line) + apex * racing_line;
        if s.wants_item {
            let next = s
                .features
                .boxes
                .iter()
                .filter(|b| b.timer <= 0.0)
                .map(|b| (here.tangent.dot(b.pos - here.pos), (b.pos - here.pos).dot(here.left)))
                .filter(|(a, l)| (2.0..30.0).contains(a) && l.abs() <= max_offset + 0.5)
                .min_by(|a, b| (a.0, (a.1 - body.lateral).abs()).partial_cmp(&(b.0, (b.1 - body.lateral).abs())).unwrap());
            if let Some((distance, lateral)) = next {
                base = lerp(base, lateral, (0.35 + 0.65 * racing_line) * (1.0 - smooth(distance, 12.0, 30.0)));
            }
        }
        let mut avoid = 0.0;
        for (i, other) in s.karts.iter().enumerate() {
            if i == s.me || other.out {
                continue;
            }
            let to = other.pos - body.pos;
            let distance = to.length();
            if distance >= AVOID_RADIUS * 2.5 {
                continue;
            }
            let along = here.tangent.dot(to);
            let gap = to.dot(here.left);
            if i == 0 && p.aggression > 0.3 {
                // Leans on the player alongside, moves across to block from just ahead
                let lean = if along.abs() < 2.5 && gap.abs() < 3.5 {
                    0.45
                } else if along < -1.0 && along > -10.0 {
                    0.55
                } else {
                    0.0
                };
                if lean > 0.0 {
                    base = lerp(base, body.lateral + gap, lean * p.aggression);
                    continue;
                }
            }
            if distance < AVOID_RADIUS && along > -0.5 {
                avoid -= if gap < 0.0 { -1.0 } else { 1.0 } * (1.0 - distance / AVOID_RADIUS) * 3.2;
            }
        }
        // Keeps further from the edges on a slippery road; sliding towards one, it aims back in and lifts off
        let room = max_offset * (1.0 - 0.35 * slippery);
        let mut offset = (base + avoid).clamp(-room, room);
        let outward = body.vel.dot(here.left) * body.lateral.signum();
        let danger = ((body.lateral.abs() - (width / 2.0 - 2.2)) / 2.0).clamp(0.0, 1.0) * (outward / 3.0).clamp(0.0, 1.0);
        if danger > 0.0 {
            offset = lerp(offset, -body.lateral.signum() * room * 0.5, danger);
            target *= 1.0 - 0.4 * danger;
        }

        // --- Steering: pure pursuit of a point ahead on its line ---
        let reach = 5.0 + 0.32 * speed.abs();
        let aim = track.road_point(wrap(t + reach / length), offset);
        let flat = Vec3::new(body.vel.x, 0.0, body.vel.z);
        let nose = body.heading();
        let forward = if flat.length() > 3.0 && speed > 0.0 { flat } else { Vec3::new(nose.x, 0.0, nose.z) }
            .normalize_or(here.heading);
        let left = super::curve::left_of(forward);
        let to = aim - body.pos;
        let aim_angle = to.dot(left).atan2(to.dot(forward));
        let wanted = 2.0 * aim_angle.sin() * speed.abs().max(4.0) / reach;
        let can = MAX_STEER * (1.0 - (speed.abs() / 80.0).min(0.3)) * (speed.abs() / 7.0).clamp(0.3, 1.0);
        let mut steer = if body.drift != 0.0 && !body.airborne {
            // In a drift the kart turns by itself: the wheel only opens or closes the curve
            let turn = body.drift * wanted / MAX_STEER;
            body.drift * ((turn - DRIFT_TURN) / DRIFT_RANGE).clamp(-1.0, 1.0)
        } else {
            (wanted / can).clamp(-1.0, 1.0)
        };
        if let Some(Mistake::Wobble(left, phase)) = self.mistake {
            steer = (steer + (left * 9.0 + phase).sin() * 0.7).clamp(-1.0, 1.0);
        }

        let (mut throttle, mut brake) = (0.35, 0.0);
        if speed < target - 0.3 {
            throttle = 1.0;
        } else if speed > target + 1.0 {
            throttle = 0.0;
            brake = ((speed - target) / 6.0).clamp(0.2, 1.0);
        }

        // Turned round by a knock: comes about in the width of the road, in two or three moves if need be
        let facing = nose.dot(here.heading);
        let backwards = facing < 0.35;
        if backwards {
            let toward_edge = nose.dot(here.left) * body.lateral.signum();
            if body.lateral.abs() > width / 2.0 - 1.9 && toward_edge > 0.15 && self.reversing <= 0.0 {
                self.reversing = 1.1;
            }
            // Turns towards the side with more room, and keeps turning that way when reversing
            if self.turn == 0.0 {
                self.turn = if facing > -0.4 { -nose.dot(here.left).signum() } else { body.lateral.signum() };
            }
            steer = self.turn;
            (throttle, brake) = if speed > 5.0 { (0.0, 0.9) } else { (0.6, 0.0) };
            if self.reversing > 0.0 {
                self.reversing -= dt;
                (throttle, brake) = (0.0, 1.0);
                steer = if speed < 0.0 { -self.turn } else { self.turn };
            }
        } else {
            self.turn = 0.0;
            self.reversing = 0.0;
        }

        // --- Drift: a skilled driver drifts through the sharp bends for the mini-turbo ---
        let minded = if spec.drift_rate > 1.0 { 0.25 } else { 0.0 };
        let sharp = angle > if minded > 0.0 { 0.1 } else { 0.13 } && speed > 14.0 && !walls && slippery < 0.6;
        let bend_side = inside.signum();
        // Worth it only if the bend lasts long enough to charge the turbo
        let later = track.frame(wrap(t + speed * 1.2 / length));
        let lasting = later.tangent.dot(here.left) * bend_side > 0.45;
        if !self.drifting && !backwards && sharp && racing_line + minded > 0.35 && wanted * bend_side > 0.2 * MAX_STEER && lasting && danger == 0.0 {
            self.drifting = rng.chance((racing_line + minded) * 5.0 * dt);
            if self.drifting {
                steer = bend_side * steer.abs().max(0.4);
            }
        }
        if self.drifting && (angle < 0.06 || body.drift != 0.0 && wanted * body.drift < -0.6 || body.surface != Surface::Road) {
            self.drifting = false;
        }

        // Knocked hard by another kart: caught out for a moment
        if body.impact > 3.0 {
            self.stunned = (0.25 + body.impact * 0.04).min(0.7);
        }
        if self.stunned > 0.0 {
            self.stunned -= dt;
            steer *= 0.25;
            throttle = 0.0;
            brake = 0.0;
        }
        let input = Input {
            throttle,
            brake,
            steer,
            drift: self.drifting,
            max_speed: (target.max(6.0) + 0.5)
                * (1.0 + COIN_SPEED * body.coins as f32)
                * if body.magnet > 0.0 { 1.2 } else { 1.0 }
                * spec.top,
            acceleration: ACCELERATION * (0.75 + 0.15 * s.skill.min(1.4)) * spec.accel,
            boost: if s.boosting { 14.0 } else { 0.0 },
            grip: (1.0 + 0.12 * racing_line) * spec.grip,
        };
        Decision { input, straight, boost }
    }
}
