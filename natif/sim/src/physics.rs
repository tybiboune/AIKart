//! Kart physics shared by the player and the AI drivers: only the inputs differ.
//! Grip and slides, drifts with a charged mini-turbo, hops over crests, a sprung body, walls, falls.
use super::rng::Rng;
use super::terrain::Terrain;
use super::track::{KERB_FRACTION, SHOULDER_DROP, TUNNEL_CENTRE, TUNNEL_RADIUS, Track};
use super::vehicle::{VehicleKind, VehicleSpec};
use glam::{Quat, Vec3};
use std::f32::consts::FRAC_PI_6;

pub const ACCELERATION: f32 = 16.0;
pub const BRAKING: f32 = 30.0;
pub const MAX_SPEED: f32 = 26.0;
pub const MAX_REVERSE: f32 = 8.0;
pub const DRAG: f32 = 0.45;
pub const SIDE_DRAG: f32 = 8.5;
pub const STEER_ACCEL: f32 = 11.0;
pub const MAX_STEER: f32 = 1.9;
/// From the middle of a vehicle to its bumpers
pub const HALF_LENGTH: f32 = 1.7;
const OFF_ROAD_DRAG: f32 = 5.0;
const OFF_ROAD_SIDE_DRAG: f32 = 2.0;
const MAX_WHEEL_ANGLE: f32 = FRAC_PI_6;
/// A little heavier than real: hops stay short and karts feel planted
const GRAVITY: f32 = 22.0;
pub const DRIFT_MIN_SPEED: f32 = 10.0;
/// Share of the full lock a drift turns by itself, and what the wheel adds or takes away
pub const DRIFT_TURN: f32 = 0.56;
pub const DRIFT_RANGE: f32 = 0.42;
/// Seconds of drifting for the blue, orange and purple sparks
const DRIFT_LEVELS: [f32; 3] = [0.8, 1.7, 2.8];
const MINI_TURBO_TIME: [f32; 3] = [0.6, 1.05, 1.6];
const MINI_TURBO_ACCEL: f32 = 19.0;
/// A figure performed in the air lasts this long
pub const TRICK_TIME: f32 = 0.55;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Road,
    Shoulder,
    Air,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub throttle: f32,
    pub brake: f32,
    /// > 0: left
    pub steer: f32,
    pub drift: bool,
    pub max_speed: f32,
    pub acceleration: f32,
    pub boost: f32,
    pub grip: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Suspension {
    pub pitch: f32,
    pub pitch_v: f32,
    pub roll: f32,
    pub roll_v: f32,
    pub heave: f32,
    pub heave_v: f32,
}

/// Scrape against a wall during the step (for the sparks)
#[derive(Clone, Copy, Debug)]
pub struct Scrape {
    pub point: Vec3,
    pub away: Vec3,
    pub strength: f32,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub pos: Vec3,
    pub rot: Quat,
    pub vel: Vec3,
    pub vehicle: VehicleKind,
    pub steer_rate: f32,
    pub spin: f32,
    pub forward: f32,
    pub lateral_speed: f32,
    pub vy: f32,
    pub airborne: bool,
    pub air_time: f32,
    pub ground_y: f32,
    pub t: f32,
    pub lateral: f32,
    pub surface: Surface,
    pub kerb: bool,
    pub puddle: f32,
    pub walled: bool,
    pub off_road: bool,
    pub falling: bool,
    fall_timer: f32,
    tumble: f32,
    roll: f32,
    ceiling: f32,
    /// Direction of the drift (0: none)
    pub drift: f32,
    pub drift_charge: f32,
    pub drift_level: usize,
    pub mini_turbo: f32,
    pub mini_turbo_level: usize,
    pub coin_rush: f32,
    /// 0..1, for the tyre marks and the smoke
    pub slide: f32,
    pub landing: f32,
    pub impact: f32,
    pub scrape: Option<Scrape>,
    pub susp: Suspension,
    prev_forward: f32,
    pub normal: Vec3,
    /// More slippery than the weather (a rain cloud over this kart only)
    pub extra_slip: f32,
    pub shield: f32,
    pub magnet: f32,
    pub coins: u32,
    /// 0..1: how long it has been in the wake of another kart
    pub draft: f32,
    /// In the air because the driver hopped, not because the road fell away
    pub hopped: bool,
    drift_held: bool,
    /// Seconds left of the figure under way, and which one (-2..2)
    pub trick: f32,
    pub trick_kind: i32,
    /// A figure was performed since the wheels left the road: pays a turbo on landing
    pub tricked: bool,
    // Animation
    pub tilt: Quat,
    pub wheel_angle: f32,
    pub wheel_spin: f32,
    pub braking: bool,
    /// Extra angle of the bodywork in a drift
    pub swing: f32,
}

/// Height added by the jump ramps: (height, slope) at a point of the road
pub trait Ramps {
    fn at(&self, t: f32, lateral: f32) -> Option<(f32, f32)>;
}

pub struct Ground<'a> {
    pub track: &'a Track,
    pub terrain: &'a Terrain,
    pub ramps: &'a dyn Ramps,
    /// 0..1: slipperiness from the weather
    pub slip: f32,
    /// 0..1: how full the puddles are
    pub puddles: f32,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Body {
    pub fn new(vehicle: VehicleKind) -> Self {
        Self {
            pos: Vec3::ZERO,
            rot: Quat::IDENTITY,
            vel: Vec3::ZERO,
            vehicle,
            steer_rate: 0.0,
            spin: 0.0,
            forward: 0.0,
            lateral_speed: 0.0,
            vy: 0.0,
            airborne: false,
            air_time: 0.0,
            ground_y: 0.0,
            t: 0.0,
            lateral: 0.0,
            surface: Surface::Road,
            kerb: false,
            puddle: 0.0,
            walled: false,
            off_road: false,
            falling: false,
            fall_timer: 0.0,
            tumble: 0.0,
            roll: 0.0,
            ceiling: f32::INFINITY,
            drift: 0.0,
            drift_charge: 0.0,
            drift_level: 0,
            mini_turbo: 0.0,
            mini_turbo_level: 0,
            coin_rush: 0.0,
            slide: 0.0,
            landing: 0.0,
            impact: 0.0,
            scrape: None,
            susp: Suspension::default(),
            prev_forward: 0.0,
            normal: Vec3::Y,
            extra_slip: 0.0,
            shield: 0.0,
            magnet: 0.0,
            coins: 0,
            draft: 0.0,
            hopped: false,
            drift_held: false,
            trick: 0.0,
            trick_kind: 0,
            tricked: false,
            tilt: Quat::IDENTITY,
            wheel_angle: 0.0,
            wheel_spin: 0.0,
            braking: false,
            swing: 0.0,
        }
    }
    pub fn spec(&self) -> &'static VehicleSpec {
        self.vehicle.spec()
    }
    pub fn heading(&self) -> Vec3 {
        self.rot * Vec3::Z
    }
    pub fn boosted(&self) -> bool {
        self.mini_turbo > 0.0 || self.coin_rush > 0.0
    }

    /// Puts the kart on the road, standing still
    pub fn place(&mut self, track: &Track, t: f32, lateral: f32) {
        let (coins, shield, magnet, slip) = (self.coins, self.shield, self.magnet, self.extra_slip);
        *self = Body { coins, shield, magnet, extra_slip: slip, ..Body::new(self.vehicle) };
        let f = track.frame(t);
        self.t = super::track::wrap(t);
        self.lateral = lateral;
        self.pos = f.pos + f.left * lateral;
        self.ground_y = self.pos.y;
        self.rot = Quat::from_rotation_y(f.heading.x.atan2(f.heading.z));
    }

    /// A push of the turbo; never shortens the one under way
    pub fn push(&mut self, seconds: f32, level: usize) {
        if self.mini_turbo < seconds {
            self.mini_turbo = seconds;
            self.mini_turbo_level = level;
        }
    }
    /// Starts a figure if the kart has left the road for good
    pub fn start_trick(&mut self, rng: &mut Rng) -> bool {
        let ready = self.airborne && !self.hopped && !self.tricked && !self.falling && (0.06..0.7).contains(&self.air_time);
        if ready {
            self.tricked = true;
            self.trick = TRICK_TIME;
            self.trick_kind = if rng.chance(0.5) { 1 } else { 2 } * rng.sign() as i32;
        }
        ready
    }

    /// Hit by something: spins round and loses most of its speed
    pub fn spin_out(&mut self, strength: f32, rng: &mut Rng) -> bool {
        if self.shield > 0.0 || self.falling {
            return false;
        }
        let resist = self.spec().spin_resist;
        self.spin += rng.sign() * (6.0 + 3.0 * strength) * (1.0 - resist);
        let kept = 0.3 + 0.5 * resist;
        self.vel.x *= kept;
        self.vel.z *= kept;
        self.stop_drift();
        self.mini_turbo = 0.0;
        self.impact = self.impact.max(4.0 + 4.0 * strength);
        true
    }
    fn stop_drift(&mut self) {
        self.drift = 0.0;
        self.drift_charge = 0.0;
        self.drift_level = 0;
    }

    /// Where the kart is on the road and what is under it; in tunnels and on bridges the walls keep it in.
    fn probe(&mut self, g: &Ground, dt: f32, rng: &mut Rng) -> f32 {
        let spec = self.spec();
        self.t = g.track.progress(self.pos, self.t);
        let t = self.t;
        let f = g.track.frame(t);
        let half = g.track.width() / 2.0;
        let mut lateral = (self.pos - f.pos).dot(f.left);
        self.walled = g.track.walled(t);
        self.scrape = None;
        let barrier = g.track.barrier(t);
        if let Some(beyond) = barrier {
            // A wall takes the speed going into it, with a small bounce, and turns the nose along itself
            let limit = half + beyond - spec.half_width - 0.1;
            if lateral.abs() > limit {
                let sign = lateral.signum();
                self.pos += f.left * ((limit - lateral.abs()) * sign);
                lateral = limit * sign;
                let outward = self.vel.dot(f.left) * sign;
                let along = self.vel.dot(f.heading).abs();
                if outward > 1.0 || (along > 6.0 && rng.chance(0.3)) {
                    let mut point = self.pos + f.left * (sign * spec.half_width);
                    point.y += 0.35;
                    let strength = if outward > 1.0 { outward / 8.0 } else { 0.05 };
                    self.scrape = Some(Scrape { point, away: f.left * -sign, strength });
                }
                if outward > 0.0 {
                    self.vel -= f.left * (sign * outward * 1.25);
                    let loss = (outward * 0.025 / spec.mass).min(0.25);
                    self.vel.x *= 1.0 - loss;
                    self.vel.z *= 1.0 - loss;
                    self.impact = self.impact.max(outward);
                }
                let nose = self.heading().dot(f.left) * sign;
                if nose > 0.02 && self.forward > 2.0 && !self.airborne {
                    let turn = nose.min((2.2 + 0.25 * outward.max(0.0)) * dt);
                    self.rot *= Quat::from_rotation_y(-sign * turn);
                    self.spin *= 0.6;
                }
            }
        }
        self.lateral = lateral;
        let road = f.pos.y;
        self.ceiling = if !g.track.arena && g.track.in_tunnel(t) {
            road + TUNNEL_CENTRE + (TUNNEL_RADIUS * TUNNEL_RADIUS - lateral * lateral).max(0.0).sqrt() - spec.height
        } else {
            f32::INFINITY
        };
        let edge = lateral.abs() - half;
        let shoulder = g.track.shoulder(t);
        let mut normal = f.tangent.cross(f.left).normalize_or(Vec3::Y);
        if normal.y < 0.0 {
            normal = -normal;
        }
        self.kerb = false;
        self.puddle = 0.0;
        if edge <= 0.0 {
            self.surface = Surface::Road;
            self.kerb = !g.track.arena && edge > -(KERB_FRACTION * half * 2.0 + 0.8);
            if g.puddles > 0.0 && !g.track.in_tunnel(t) {
                self.puddle = g.track.puddle(t, lateral) * g.puddles;
            }
            if let Some((height, slope)) = g.ramps.at(t, lateral) {
                self.normal = (normal - f.heading * slope).normalize();
                return road + height;
            }
            self.normal = normal;
            return road;
        }
        if g.track.on_street(t) {
            // The pavement of a street
            self.surface = Surface::Road;
            self.normal = normal;
            return road;
        }
        if edge <= shoulder {
            self.surface = Surface::Shoulder;
            // A drifting wheel is caught before the drop; only a real mistake goes over it
            let sign = lateral.signum();
            let outward = self.vel.dot(f.left) * sign;
            if !self.airborne && (0.0..8.0).contains(&outward) {
                let depth = (edge / shoulder - 0.25).max(0.0) / 0.75;
                self.vel -= f.left * (sign * outward * (14.0 * depth * dt).min(1.0));
                let nose = self.heading().dot(f.left) * sign;
                if nose > 0.0 && self.forward > 2.0 {
                    self.rot *= Quat::from_rotation_y(-sign * nose.min(2.6 * depth * dt));
                }
            }
            self.normal = (normal + f.left * (lateral.signum() * SHOULDER_DROP / shoulder)).normalize();
            return road - 0.04 - SHOULDER_DROP * edge / shoulder;
        }
        self.surface = Surface::Air;
        self.normal = Vec3::Y;
        g.terrain.ground(g.track, self.pos.x, self.pos.z)
    }

    /// One step. Returns true once a kart that went over the edge should be put back on the road.
    pub fn step(&mut self, g: &Ground, input: &Input, dt: f32, rng: &mut Rng) -> bool {
        self.impact = 0.0;
        self.landing = 0.0;
        self.shield = (self.shield - dt).max(0.0);
        if self.falling {
            return self.step_falling(g, dt);
        }
        let ground_y = self.probe(g, dt, rng);
        if self.surface == Surface::Air {
            // Over the edge: tumbles down the embankment
            self.falling = true;
            self.fall_timer = 1.15;
            self.tumble = rng.centered() * 3.0 + self.steer_rate * 0.5;
            self.roll = self.lateral.signum() * rng.range(1.5, 3.5);
            self.vy = self.vy.max(1.0);
            self.stop_drift();
            self.mini_turbo = 0.0;
            return false;
        }
        let spec = self.spec();
        let gravity = GRAVITY * spec.gravity;

        // --- Grip of what is under the tyres ---
        let slippery = (g.slip * g.track.exposed(self.t) * spec.wet_slip + self.extra_slip).min(1.0);
        let on_shoulder = self.surface != Surface::Road;
        let grass = if on_shoulder { 1.0 - spec.off_road } else { 0.0 };
        let puddle = self.puddle;
        let (mut traction, mut brake_grip, mut grip) = (
            (1.0 - 0.4 * slippery) * (1.0 - 0.3 * grass) * (1.0 - 0.6 * puddle),
            (1.0 - 0.55 * slippery) * (1.0 - 0.25 * grass) * (1.0 - 0.6 * puddle),
            SIDE_DRAG * (1.0 - 0.8 * slippery) / (1.0 + (OFF_ROAD_SIDE_DRAG - 1.0) * grass)
                * (1.0 - 0.75 * puddle)
                * input.grip,
        );
        if self.airborne {
            (traction, brake_grip, grip) = (0.0, 0.0, 0.0);
        }

        // --- Speed along the kart ---
        let mut fwd = self.vel.dot(self.rot * Vec3::Z);
        let mut side = self.vel.dot(self.rot * Vec3::X);
        let mut top = input.max_speed;
        if input.throttle > 0.0 {
            let force = if fwd < 0.0 { BRAKING * brake_grip } else { input.acceleration * traction };
            fwd += force * input.throttle * dt;
        }
        if input.brake > 0.0 {
            let force = if fwd > 0.5 { BRAKING * brake_grip } else { input.acceleration * 0.6 * traction };
            fwd -= force * input.brake * dt;
        }
        if input.throttle == 0.0 && input.brake == 0.0 && !self.airborne {
            fwd -= fwd.signum() * fwd.abs().min(3.0 * dt);
        }
        fwd += input.boost * dt;
        if self.coin_rush > 0.0 {
            self.coin_rush -= dt;
            fwd += 9.0 * traction * dt;
            top = top.max(input.max_speed * 1.22);
        }
        if self.mini_turbo > 0.0 {
            self.mini_turbo -= dt;
            fwd += MINI_TURBO_ACCEL * dt;
            top = top.max(input.max_speed * (1.15 + 0.05 * self.mini_turbo_level as f32));
        }
        // Climbs slow the kart down, descents speed it up
        if !self.airborne {
            let slope = self.normal.dot(self.rot * Vec3::Z);
            fwd += 9.8 * 0.75 * slope * dt;
            top += slope.max(0.0) * 25.0;
        }
        fwd -= fwd * DRAG * if on_shoulder { 1.0 + (OFF_ROAD_DRAG * 0.6 - 1.0) * grass } else { 1.0 } * dt;
        if fwd > top {
            fwd = top.max(fwd - 20.0 * dt);
        }
        fwd = fwd.max(-MAX_REVERSE);

        // --- Drift: the kart hops, swings its tail out and slides round the bend ---
        let steer = input.steer.clamp(-1.0, 1.0);
        let pressed = input.drift && !self.drift_held;
        self.drift_held = input.drift;
        if pressed && !self.airborne && fwd > 4.0 {
            self.vy += 3.3 * spec.gravity.sqrt();
            self.airborne = true;
            self.hopped = true;
        } else if pressed {
            self.start_trick(rng);
        }
        if input.drift && self.drift == 0.0 && (!self.airborne || self.hopped) && steer.abs() > 0.25 && fwd > DRIFT_MIN_SPEED {
            self.drift = steer.signum();
            self.drift_charge = 0.0;
            self.drift_level = 0;
        }
        if self.drift != 0.0 && (!input.drift || fwd < DRIFT_MIN_SPEED * 0.7 || on_shoulder) {
            if !input.drift && self.drift_level > 0 && !on_shoulder {
                self.push(MINI_TURBO_TIME[self.drift_level - 1], self.drift_level);
            }
            self.stop_drift();
        }
        if self.drift != 0.0 && !self.airborne {
            self.drift_charge += dt * (0.75 + 0.5 * (steer * self.drift).max(0.0)) * spec.drift_rate;
            self.drift_level = DRIFT_LEVELS.iter().filter(|l| self.drift_charge >= **l).count();
        }

        // --- Steering: only turns when moving, reversed when going backwards ---
        let speed_factor = (fwd / 7.0).clamp(-1.0, 1.0);
        let mut target = if self.drift != 0.0 {
            self.drift * MAX_STEER * (DRIFT_TURN + DRIFT_RANGE * steer * self.drift)
        } else {
            steer * MAX_STEER * (1.0 - (fwd.abs() / 80.0).min(0.3))
        };
        if self.airborne {
            target *= if self.hopped { 0.9 } else { 0.45 };
        }
        // The nose answers at once, and comes back straight even faster
        let back = target * self.steer_rate < 0.0 || target.abs() < self.steer_rate.abs();
        let response = STEER_ACCEL * if back { 1.5 } else { 1.0 } * (1.0 - 0.6 * slippery) * if self.airborne && !self.hopped { 0.5 } else { 1.0 };
        self.steer_rate = lerp(self.steer_rate, target, (response * dt).min(1.0));
        // Catching a slide: the nose follows it a little unless the driver already counter-steers
        let mut assist = 0.0;
        if self.drift == 0.0 && !self.airborne && fwd.abs() > 4.0 {
            let slip = side.atan2(fwd.abs());
            if slip.abs() > 0.12 && steer * slip >= -0.05 {
                assist = slip * 1.6;
            }
        }
        let fade = if self.airborne { 0.5 } else { 2.5 * (1.0 - 0.5 * slippery) };
        self.spin *= (-fade * dt).exp();
        let yaw_rate = self.steer_rate * speed_factor + assist * fwd.signum() + self.spin;
        self.rot = (self.rot * Quat::from_rotation_y(yaw_rate * dt)).normalize();

        // --- Sideways: turning at speed throws the kart outwards, grip pulls it back ---
        side -= self.steer_rate
            * speed_factor
            * fwd.abs()
            * 0.35
            * (1.0 + slippery)
            * if self.drift != 0.0 { 1.6 } else { 1.0 }
            * dt;
        let grip_rate = grip * if self.drift != 0.0 { 0.38 } else { 1.0 };
        let max_force = 30.0 * (1.0 - 0.5 * slippery) * (1.0 - 0.4 * grass);
        let reduction = (side - side * (-grip_rate * dt).exp()).abs().min(max_force * dt);
        side -= side.signum() * reduction;

        self.vel = self.rot * Vec3::Z * fwd + self.rot * Vec3::X * side;
        self.forward = fwd;
        self.lateral_speed = side;

        // --- Move, with hops: the kart leaves the road where it drops away faster than gravity pulls ---
        self.pos.x += self.vel.x * dt;
        self.pos.z += self.vel.z * dt;
        let n = self.normal;
        let ground_vy =
            if n.y > 0.2 { (-(n.x * self.vel.x + n.z * self.vel.z) / n.y).clamp(-15.0, 15.0) } else { 0.0 };
        let ahead = ground_y + ground_vy * dt;
        let next_y = self.pos.y + self.vy * dt - 0.5 * gravity * dt * dt;
        let next_vy = self.vy - gravity * dt;
        let stick = if self.airborne { 0.0 } else { 0.5 * gravity * dt * dt + 0.01 };
        if next_y <= ahead + stick {
            if self.airborne && self.air_time > 0.05 {
                self.landing = (ground_vy - next_vy).max(0.0);
            }
            self.pos.y = ahead;
            self.vy = ground_vy;
            if self.tricked {
                self.push(0.55 + 0.6 * self.air_time.min(1.0), 2);
            }
            self.tricked = false;
            self.trick = 0.0;
            self.hopped = false;
            self.airborne = false;
            self.air_time = 0.0;
        } else {
            self.pos.y = next_y;
            self.vy = next_vy;
            self.airborne = true;
            self.air_time += dt;
            if self.pos.y > self.ceiling {
                self.pos.y = self.ceiling;
                self.vy = self.vy.min(0.0);
            }
        }
        self.ground_y = ground_y;
        self.vel.y = self.vy;

        self.step_suspension(fwd, yaw_rate, grass, on_shoulder, dt, rng);
        let slide_mark = ((side.abs() - 1.3) / 2.5).clamp(0.0, 1.0);
        let brake_mark = if input.brake > 0.0 && fwd > 6.0 { 0.3 + ((fwd - 6.0) / 15.0).clamp(0.0, 0.7) } else { 0.0 };
        self.slide = if self.airborne {
            0.0
        } else {
            slide_mark.max(brake_mark).max(if self.drift != 0.0 { 0.7 } else { 0.0 })
        };
        self.braking = input.brake > 0.3;
        self.animate(steer, dt);
        false
    }

    /// Sprung body: squats when accelerating, dives when braking, rolls out of bends, sinks on landing
    fn step_suspension(&mut self, fwd: f32, yaw_rate: f32, grass: f32, on_shoulder: bool, dt: f32, rng: &mut Rng) {
        let spec = self.spec();
        let accel = ((fwd - self.prev_forward) / dt).clamp(-40.0, 40.0);
        self.prev_forward = fwd;
        let (k, c, travel) = (spec.spring, spec.damping, spec.travel);
        let s = &mut self.susp;
        let (mut pitch, mut roll) = (0.0, 0.0);
        if !self.airborne {
            pitch = (-accel * 0.0032).clamp(-0.07, 0.1) * travel;
            roll = (fwd * yaw_rate * 0.0022).clamp(-0.11, 0.11) * if self.drift != 0.0 { 1.3 } else { 1.0 } * travel;
        }
        s.pitch_v += (130.0 * k * (pitch - s.pitch) - 13.0 * c * s.pitch_v) * dt;
        s.roll_v += (110.0 * k * (roll - s.roll) - 12.0 * c * s.roll_v) * dt;
        s.heave_v -= self.landing.min(12.0) * 0.09 * travel;
        // Shakes are scaled to the step so they feel the same at any rate (tuned at 60 Hz)
        let shake = (dt * 60.0).sqrt();
        if self.kerb && fwd.abs() > 3.0 {
            s.heave_v += rng.centered() * (fwd.abs() / 20.0).min(1.0) * 0.35 * travel * shake;
        }
        self.off_road = on_shoulder && !self.airborne;
        if self.off_road && fwd.abs() > 2.0 {
            let rough = (fwd.abs() / 16.0).min(1.0) * shake;
            s.heave_v += rng.centered() * rough * 0.9 * travel;
            s.pitch_v += rng.centered() * rough * 1.6 * travel;
            s.roll_v += rng.centered() * rough * 2.2 * travel;
            self.spin += rng.centered() * rough * 0.5 * (0.3 + 0.7 * grass);
        }
        s.heave_v += (-160.0 * k * s.heave - 11.0 * c * s.heave_v) * dt;
        s.pitch = (s.pitch + s.pitch_v * dt).clamp(-0.35, 0.35);
        s.roll = (s.roll + s.roll_v * dt).clamp(-0.4, 0.4);
        s.heave = (s.heave + s.heave_v * dt).clamp(-0.45, 0.45);
    }

    fn animate(&mut self, steer: f32, dt: f32) {
        self.trick = (self.trick - dt).max(0.0);
        let swing = self.drift * (0.2 + 0.1 * steer * self.drift);
        self.swing = lerp(self.swing, swing, (if self.drift != 0.0 { 6.0 } else { 9.0 } * dt).min(1.0));
        let up = self.rot.inverse() * if self.airborne { Vec3::Y } else { self.normal };
        let rate = if self.airborne { 3.0 } else { 10.0 };
        self.tilt = self.tilt.slerp(Quat::from_rotation_arc(Vec3::Y, up), (rate * dt).min(1.0));
        // In a drift the front wheels counter-steer against the slide
        let target = if self.drift != 0.0 {
            (-self.drift * 0.45 + steer * 0.25) * MAX_WHEEL_ANGLE
        } else {
            steer * MAX_WHEEL_ANGLE * 0.8
        };
        self.wheel_angle = lerp(self.wheel_angle, target, (12.0 * dt).min(1.0));
        self.wheel_spin = (self.wheel_spin + self.forward / self.spec().wheel_radius * dt)
            .rem_euclid(std::f32::consts::TAU);
    }

    fn step_falling(&mut self, g: &Ground, dt: f32) -> bool {
        self.fall_timer -= dt;
        self.vy -= GRAVITY * dt;
        self.vel.y = self.vy;
        self.pos += self.vel * dt;
        let ground = g.terrain.ground(g.track, self.pos.x, self.pos.z);
        if self.pos.y <= ground {
            self.pos.y = ground;
            self.vy = if self.vy.abs() > 4.0 { -self.vy * 0.25 } else { 0.0 };
            let scrub = (-2.5 * dt).exp();
            self.vel.x *= scrub;
            self.vel.z *= scrub;
            self.tumble *= (-4.0 * dt).exp();
            self.roll *= (-4.0 * dt).exp();
        }
        self.rot = (self.rot * Quat::from_rotation_y(self.tumble * dt) * Quat::from_rotation_z(-self.roll * dt))
            .normalize();
        self.slide = 0.0;
        self.fall_timer <= 0.0
    }
}
