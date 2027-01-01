//! Things that stand beside the road and fly when a kart runs into them: cones, straw bales, crates, tyres.
//! They never slow a kart down. Once a lap they are put back, when nobody is there to see it.

use crate::physics::HALF_LENGTH;
use crate::rng::Rng;
use crate::terrain::Terrain;
use crate::track::{wrap, Track, SHOULDER_DROP};
use crate::world::{Event, Kart};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::TAU;

const GRAVITY: f32 = 20.0;
/// Seconds on the ground before a thing may be put back, and how far everyone must be
const AWAY: f32 = 15.0;
const UNSEEN: f32 = 120.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sort {
    Cone,
    Bale,
    Crate,
    Tyre,
}
impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Cone, Sort::Bale, Sort::Crate, Sort::Tyre];
    /// Half of the size of each side
    pub fn half(self) -> Vec3 {
        match self {
            Sort::Cone => Vec3::new(0.21, 0.36, 0.21),
            Sort::Bale => Vec3::new(0.50, 0.23, 0.26),
            Sort::Crate => Vec3::new(0.30, 0.30, 0.30),
            Sort::Tyre => Vec3::new(0.33, 0.12, 0.33),
        }
    }
    fn reach(self) -> f32 {
        match self {
            Sort::Cone => 0.28,
            Sort::Bale => 0.42,
            Sort::Crate => 0.38,
            Sort::Tyre => 0.34,
        }
    }
    /// Share of the speed of the kart it takes, and how much it is thrown upwards: light things fly, heavy ones slide
    fn throw(self) -> (f32, f32) {
        match self {
            Sort::Cone => (1.15, 0.34),
            Sort::Bale => (0.72, 0.16),
            Sort::Crate => (0.95, 0.24),
            Sort::Tyre => (0.90, 0.26),
        }
    }
    /// Places of its surface that touch the ground
    fn corners(self) -> Vec<Vec3> {
        let h = self.half();
        let ring = |y: f32, n: usize| (0..n).map(move |k| k as f32 / n as f32 * TAU).map(move |a| Vec3::new(a.cos() * h.x, y, a.sin() * h.z));
        match self {
            Sort::Tyre => ring(h.y, 12).chain(ring(-h.y, 12)).collect(),
            Sort::Cone => [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, z)| Vec3::new(h.x * x, -h.y, h.z * z)).into_iter().chain([(0.05, 0.0), (-0.05, 0.0)].map(|(x, z)| Vec3::new(x, h.y, z))).collect(),
            _ => (0..8).map(|k| h * Vec3::new((k & 1) as f32 * 2.0 - 1.0, (k >> 1 & 1) as f32 * 2.0 - 1.0, (k >> 2 & 1) as f32 * 2.0 - 1.0)).collect(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub sort: Sort,
    /// Its middle
    pub pos: Vec3,
    pub rot: Quat,
    pub prev: (Vec3, Quat),
    vel: Vec3,
    spin: Vec3,
    home: (Vec3, Quat),
    /// Things piled up together wake together
    pile: u32,
    t: f32,
    awake: bool,
    /// Since it was hit, and since it stopped moving
    age: f32,
    still: f32,
}
impl Thing {
    fn new(sort: Sort, pos: Vec3, rot: Quat, pile: u32, t: f32) -> Self {
        Self { sort, pos, rot, prev: (pos, rot), vel: Vec3::ZERO, spin: Vec3::ZERO, home: (pos, rot), pile, t, awake: false, age: 0.0, still: 0.0 }
    }
    pub fn awake(&self) -> bool {
        self.awake
    }
    fn wake(&mut self) {
        if !self.awake {
            (self.awake, self.age, self.still) = (true, 0.0, 0.0);
        }
    }
}

/// Height of what a thing falls on
fn floor(track: &Track, terrain: &Terrain, t: f32, p: Vec3) -> f32 {
    let f = track.frame(t);
    let d = p - f.pos;
    let edge = d.dot(f.left).abs() - track.width() / 2.0;
    let slope = f.tangent.y / f.tangent.xz().length().max(0.1);
    let road = f.pos.y + slope * d.xz().dot(f.heading.xz());
    let shoulder = track.shoulder(t);
    if edge <= 0.0 || track.on_street(t) || track.walled(t) {
        road
    } else if edge <= shoulder {
        road - 0.04 - SHOULDER_DROP * edge / shoulder
    } else {
        terrain.ground(track, p.x, p.z)
    }
}

#[derive(Clone, Debug)]
pub struct Loose {
    pub things: Vec<Thing>,
    rng: Rng,
}

impl Loose {
    pub fn plan(track: &Track, terrain: &Terrain, seed: u32) -> Self {
        let mut rng = Rng::phase(seed, "loose");
        let mut out = Loose { things: vec![], rng: Rng::phase(seed, "knocks") };
        if track.arena {
            return out;
        }
        let half = track.width() / 2.0;
        let free = |t: f32| {
            // Not on the grid, and where the shoulder is open
            // (along a cliff or the sea the crash barrier stands behind them)
            let from_line = wrap(t).min(1.0 - wrap(t)) * track.length;
            from_line > 34.0 && track.shoulder(t) > 1.0 && track.street_level(t) < 0.05 && track.barrier(t).is_none_or(|b| b > 1.9)
        };
        let mut pile = 0;
        let mut put = |out: &mut Loose, rng: &mut Rng, sort: Sort, d: f32, lateral: f32, lift: f32, turn: f32, same: bool| {
            let t = wrap(d / track.length);
            if !free(t) {
                return;
            }
            let f = track.frame(t);
            let mut p = f.pos + f.left * lateral;
            p.y = floor(track, terrain, t, p) + lift + sort.half().y;
            if !same {
                pile += 1;
            }
            let yaw = f.heading.x.atan2(f.heading.z) + turn + rng.centered() * 0.24;
            out.things.push(Thing::new(sort, p, Quat::from_rotation_y(yaw), pile, t));
        };
        // Bends: how much the road turns over thirty metres, and where it turns most
        let step = 4.0;
        let n = (track.length / step) as usize;
        let turn: Vec<f32> = (0..n)
            .map(|k| {
                let d = k as f32 * step;
                let (a, b) = (track.frame(wrap((d - 15.0) / track.length)), track.frame(wrap((d + 15.0) / track.length)));
                a.left.dot(b.heading).clamp(-1.0, 1.0).asin()
            })
            .collect();
        let mut bends: Vec<(f32, f32)> = vec![];
        for k in 0..n {
            let peak = (1..=8).all(|i| turn[k].abs() >= turn[(k + i) % n].abs() && turn[k].abs() > turn[(k + n - i) % n].abs());
            if peak && turn[k].abs() > 0.28 {
                bends.push((k as f32 * step, turn[k]));
            }
        }
        for (i, (d, turn)) in bends.iter().enumerate() {
            // On the outside, a little after the middle: where a late braking ends
            let side = -turn.signum();
            let edge = side * (half + 1.02);
            match (i + seed as usize) % 3 {
                0 => {
                    // A wall of straw, two bales high at one end
                    for k in 0..7 {
                        let at = d + 1.0 + k as f32 * 1.22;
                        put(&mut out, &mut rng, Sort::Bale, at, edge, 0.0, TAU / 4.0, false);
                        if k % 3 != 2 {
                            put(&mut out, &mut rng, Sort::Bale, at + 0.12, edge, 0.46, TAU / 4.0, true);
                        }
                    }
                }
                1 => {
                    for k in 0..5 {
                        let (at, tall) = (d + 1.0 + k as f32 * 1.35, 2 + rng.below(3));
                        for level in 0..tall {
                            let shift = rng.centered() * 0.05;
                            put(&mut out, &mut rng, Sort::Tyre, at + shift, edge + shift, level as f32 * 0.24, 0.0, level > 0);
                        }
                    }
                }
                _ => {
                    for k in 0..7 {
                        put(&mut out, &mut rng, Sort::Cone, d - 7.0 + k as f32 * 2.4, side * (half + 0.55), 0.0, 0.0, false);
                    }
                }
            }
            // and a few cones on the inside, that say where to turn
            for k in 0..3 {
                put(&mut out, &mut rng, Sort::Cone, d - 2.5 + k as f32 * 2.5, -side * (half + 0.45), 0.0, 0.0, false);
            }
        }
        // Crates left at both ends of a street, and now and then along the straight stretches
        let mut heaps: Vec<(f32, f32)> = vec![];
        for s in &track.streets {
            heaps.extend([(s.start * track.length - 7.0, 1.0), ((s.start + s.len) * track.length + 7.0, -1.0)]);
        }
        let mut d = 44.0 + rng.f() * 20.0;
        while d < track.length - 44.0 {
            let k = (d / step) as usize % n;
            let near = bends.iter().any(|b| (b.0 - d).abs() < 22.0);
            if turn[k].abs() < 0.22 && !near {
                heaps.push((d, rng.sign()));
            }
            d += if track.length < 900.0 { rng.range(38.0, 64.0) } else { rng.range(75.0, 140.0) };
        }
        // Where the place is taken, a little further or a little before
        let spot = |d: f32| (0..26).map(|k| d + if k % 2 == 0 { 1.6 } else { -1.6 } * k as f32).find(|d| [0.0, 1.0, 2.4].iter().all(|x| free(wrap((d + x) / track.length))));
        let mut taken: Vec<f32> = vec![];
        for (d, side) in heaps {
            let Some(d) = spot(d).filter(|d| taken.iter().all(|t| (t - d).abs() > 16.0)) else { continue };
            let k = taken.len() + seed as usize;
            taken.push(d);
            let edge = side * (half + 1.08);
            if k % 3 == 0 {
                put(&mut out, &mut rng, Sort::Crate, d, edge, 0.0, 0.1, false);
                put(&mut out, &mut rng, Sort::Crate, d + 0.70, edge, 0.0, -0.2, true);
                put(&mut out, &mut rng, Sort::Crate, d + 0.34, edge, 0.60, 0.5, true);
                put(&mut out, &mut rng, Sort::Crate, d + 1.9, edge + side * 0.1, 0.0, 0.7, false);
            } else if k % 3 == 1 {
                for (i, tall) in [3, 2, 1].into_iter().enumerate() {
                    for level in 0..tall {
                        let shift = rng.centered() * 0.05;
                        put(&mut out, &mut rng, Sort::Tyre, d + i as f32 * 0.78 + shift, edge + shift, level as f32 * 0.24, 0.0, level > 0);
                    }
                }
            } else {
                put(&mut out, &mut rng, Sort::Bale, d, edge, 0.0, 0.3, false);
                put(&mut out, &mut rng, Sort::Bale, d + 1.25, edge, 0.0, 1.4, false);
                put(&mut out, &mut rng, Sort::Cone, d + 2.4, edge - side * 0.4, 0.0, 0.0, false);
            }
        }
        out
    }

    /// What the karts touch takes off. Nothing comes back to them: the race does not know about it
    fn hit(&mut self, karts: &[Kart], events: &mut Vec<Event>) {
        for i in 0..self.things.len() {
            for (k, kart) in karts.iter().enumerate() {
                let b = &kart.body;
                let o = &self.things[i];
                let d = o.pos - b.pos;
                if kart.out || b.falling || d.xz().length_squared() > 9.0 || d.y.abs() > 2.5 {
                    continue;
                }
                let spec = b.spec();
                let half = Vec3::new(spec.half_width, spec.height * 0.38, HALF_LENGTH);
                let local = b.rot.inverse() * (d - Vec3::Y * half.y);
                let out = local - local.clamp(-half, half);
                let (reach, gap) = (o.sort.reach(), out.length());
                if gap >= reach {
                    continue;
                }
                let ahead = Vec3::new(b.vel.x, 0.0, b.vel.z).normalize_or(b.rot * Vec3::Z);
                let away = b.rot * out;
                // Mostly the way it was touched, a little the way the kart goes
                let n = if gap < 0.02 { ahead } else { (Vec3::new(away.x, 0.0, away.z).normalize_or(ahead) + ahead * 0.35).normalize() };
                let closing = (b.vel - o.vel).dot(n);
                let pile = o.pile;
                let (give, lift) = o.sort.throw();
                let (sort, point) = (o.sort, o.pos);
                let r = [self.rng.centered(), self.rng.centered(), self.rng.centered()];
                let o = &mut self.things[i];
                o.pos += n * (reach - gap).min(0.25);
                if closing > 0.3 {
                    o.wake();
                    o.still = 0.0;
                    o.vel += n * closing * give * (1.0 + r[0] * 0.3);
                    o.vel.y += closing * lift * (1.0 + r[1] * 0.7);
                    o.vel += Vec3::new(r[1], 0.0, r[2]) * closing * 0.16;
                    o.spin += Vec3::Y.cross(n) * closing * 0.55 + Vec3::new(r[2], r[0], r[1]) * closing * 0.75;
                    o.spin = o.spin.clamp_length_max(26.0);
                    if closing > 2.5 {
                        events.push(Event::Knock { point, vel: o.vel, sort, strength: (closing / 24.0).min(1.0), player: k == 0 });
                    }
                    self.things.iter_mut().filter(|o| o.pile == pile).for_each(|o| o.wake());
                }
            }
        }
    }

    pub fn step(&mut self, track: &Track, terrain: &Terrain, karts: &[Kart], events: &mut Vec<Event>, dt: f32) {
        for o in &mut self.things {
            o.prev = (o.pos, o.rot);
        }
        self.hit(karts, events);
        for o in &mut self.things {
            if !o.awake {
                if o.still > 0.0 {
                    o.still += dt;
                    let far = |p: Vec3| karts.iter().all(|k| k.body.pos.distance_squared(p) > UNSEEN * UNSEEN);
                    if o.still > AWAY && far(o.pos) && far(o.home.0) {
                        (o.pos, o.rot) = o.home;
                        o.prev = o.home;
                        o.t = track.closest(o.pos.x, o.pos.z).0;
                        o.still = 0.0;
                    }
                }
                continue;
            }
            fall(o, track, terrain, dt);
        }
        // They push each other aside; those of a pile only once they have come apart
        for i in 0..self.things.len() {
            if !self.things[i].awake {
                continue;
            }
            for j in 0..self.things.len() {
                let (a, b) = (&self.things[i], &self.things[j]);
                if i == j || (b.awake && j < i) || (a.pile == b.pile && a.age < 0.6) {
                    continue;
                }
                let d = b.pos - a.pos;
                let room = (a.sort.reach() + b.sort.reach()) * 0.92;
                let far = d.length_squared();
                if far > room * room || far < 1e-6 {
                    continue;
                }
                let n = d / far.sqrt();
                let closing = (a.vel - b.vel).dot(n);
                let push = (room - far.sqrt()) * 0.18;
                if b.awake || closing > 1.2 {
                    let pile = b.pile;
                    let pulse = n * closing.max(0.0) * 0.6;
                    self.things[i].vel -= pulse;
                    self.things[i].pos -= n * push;
                    self.things[j].vel += pulse;
                    self.things[j].pos += n * push;
                    self.things.iter_mut().filter(|o| o.pile == pile).for_each(|o| o.wake());
                } else {
                    self.things[i].vel -= n * closing.max(0.0);
                    self.things[i].pos -= n * push;
                }
            }
        }
    }
}

/// One step of a body in the air or on the ground
fn fall(o: &mut Thing, track: &Track, terrain: &Terrain, dt: f32) {
    o.age += dt;
    o.vel.y -= GRAVITY * dt;
    o.vel *= 1.0 - 0.18 * dt;
    o.pos += o.vel * dt;
    o.rot = (Quat::from_scaled_axis(o.spin * dt) * o.rot).normalize();
    o.t = track.progress(o.pos, o.t);
    // Walls and houses hold it in
    let f = track.frame(o.t);
    if let Some(beyond) = track.barrier(o.t) {
        let limit = track.width() / 2.0 + beyond - o.sort.reach();
        let lateral = (o.pos - f.pos).dot(f.left);
        if lateral.abs() > limit {
            let side = lateral.signum();
            o.pos -= f.left * ((lateral.abs() - limit) * side);
            let out = o.vel.dot(f.left) * side;
            if out > 0.0 {
                o.vel -= f.left * (side * out * 1.35);
            }
        }
    }
    let here = floor(track, terrain, o.t, o.pos);
    let reach = o.sort.half().length();
    if o.pos.y - here > reach + 0.1 {
        return;
    }
    let e = 0.25;
    let high = |dx: f32, dz: f32| floor(track, terrain, o.t, o.pos + Vec3::new(dx, 0.0, dz));
    let slope = Vec2::new(high(e, 0.0) - high(-e, 0.0), high(0.0, e) - high(0.0, -e)) / (2.0 * e);
    // (a step of the ground is not a slope)
    let slope = slope.clamp_length_max(0.8);
    let n = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
    let inertia = 0.42 * reach * reach;
    let mut deepest = 0.0f32;
    let corners: Vec<Vec3> = o.sort.corners().into_iter().map(|c| o.rot * c).collect();
    for round in 0..3 {
        for r in &corners {
            let depth = here + slope.dot(r.xz()) - (o.pos.y + r.y);
            if depth <= 0.0 {
                continue;
            }
            deepest = deepest.max(depth);
            let v = o.vel + o.spin.cross(*r);
            let into = v.dot(n);
            let mass = |way: Vec3| 1.0 / (1.0 + r.cross(way).length_squared() / inertia);
            if into < 0.0 {
                let bounce = if round == 0 && into < -1.6 { 0.34 } else { 0.0 };
                let pulse = n * (-into * (1.0 + bounce) * mass(n));
                o.vel += pulse;
                o.spin += r.cross(pulse) / inertia;
                let along = v - n * into;
                let speed = along.length();
                if speed > 1e-4 {
                    let way = along / speed;
                    let pulse = -way * (speed * mass(way)).min(0.55 * pulse.length() + 0.004);
                    o.vel += pulse;
                    o.spin += r.cross(pulse) / inertia;
                }
            }
        }
    }
    if deepest > 0.0 {
        o.pos.y += (deepest - 0.004).max(0.0) * 0.5;
        o.spin *= 1.0 - 1.6 * dt;
        o.vel *= 1.0 - 0.5 * dt;
        let calm = o.vel.length_squared() < 0.10 && o.spin.length_squared() < 0.30;
        o.still = if calm { o.still + dt } else { 0.0 };
        // (whatever rocks on a stone for ever is stopped too)
        if o.still > 0.35 || o.age > 14.0 {
            (o.awake, o.vel, o.spin, o.still) = (false, Vec3::ZERO, Vec3::ZERO, 0.01);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{LevelKind, LevelSpec};

    fn place(number: u32) -> (Track, Terrain, Loose) {
        let track = Track::build(LevelSpec { number, kind: LevelKind::Circuit, seed: 11, style: None });
        let terrain = Terrain::build(&track);
        let loose = Loose::plan(&track, &terrain, 11);
        (track, terrain, loose)
    }

    #[test]
    fn every_circuit_has_its_things_beside_the_road() {
        for number in 1..=9 {
            let (track, _, loose) = place(number);
            let n = 200;
            let share = |f: &dyn Fn(f32) -> bool| (0..n).filter(|k| f(*k as f32 / n as f32)).count() * 100 / n;
            println!("circuit {number}: {:.0} m, walled {} %, street {} %, barrier {} %", track.length, share(&|t| track.walled(t)), share(&|t| track.street_level(t) > 0.05), share(&|t| track.barrier(t).is_some()));
            let sorts = Sort::ALL.map(|s| loose.things.iter().filter(|o| o.sort == s).count());
            println!("circuit {number}: {sorts:?}");
            assert!(loose.things.len() as f32 > 14.0 && (loose.things.len() as f32) < 20.0 + track.length * 0.13, "circuit {number}: {}", loose.things.len());
            assert!(sorts.iter().filter(|n| **n > 0).count() >= 3, "circuit {number}: always the same things");
            for o in &loose.things {
                let (_, lateral) = track.locate(o.pos.x, o.pos.z);
                assert!(lateral.abs() > track.width() / 2.0 + 0.1, "circuit {number}: {:?} on the road ({lateral})", o.sort);
            }
        }
    }

    #[test]
    fn what_is_hit_flies_then_lies_on_the_ground() {
        for number in [1, 4, 8] {
            let (track, terrain, mut loose) = place(number);
            let from: Vec<Vec3> = loose.things.iter().map(|o| o.pos).collect();
            let mut rng = Rng::new(3);
            for o in &mut loose.things {
                o.wake();
                o.vel = Vec3::new(rng.centered() * 24.0, 5.0, rng.centered() * 24.0);
                o.spin = Vec3::new(rng.centered(), rng.centered(), rng.centered()) * 30.0;
            }
            let mut events = vec![];
            for _ in 0..(13.0 * 120.0) as usize {
                loose.step(&track, &terrain, &[], &mut events, 1.0 / 120.0);
                for o in &loose.things {
                    assert!(o.pos.is_finite() && o.vel.length() < 60.0 && o.spin.length() < 120.0, "{:?} {:?} {:?}", o.sort, o.vel, o.spin);
                }
            }
            let moving = loose.things.iter().filter(|o| o.awake).count();
            assert!(moving * 12 <= loose.things.len(), "circuit {number}: {moving} of {} still move", loose.things.len());
            for (o, from) in loose.things.iter().zip(from) {
                let under = floor(&track, &terrain, o.t, o.pos) - o.pos.y;
                assert!(under < 0.02, "circuit {number}: {:?} is {under} m under the ground, {from}", o.sort);
                assert!(under > -1.3, "circuit {number}: {:?} hangs {} m high", o.sort, -under);
            }
        }
    }
}
