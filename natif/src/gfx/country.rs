//! Life around the circuit: a railway and its steam train, a country lane and its cars, sailing boats,
//! herds in the meadows, birds that take off when a kart goes by.

use super::air::Halo;
use super::masonry::*;
use super::materials::BuildingMaterial;
use super::shape::Shape;
use super::site::Site;
use super::village::Chimney;
use crate::game::{Level, Race};
use aikart_sim::noise::lerp;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{Track, SHOULDER_WIDTH};
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

// ---- Lines across the land ----

/// A line across the land that can be travelled at a steady pace
#[derive(Clone, Default)]
pub struct Path {
    pub points: Vec<Vec3>,
    lengths: Vec<f32>,
}
impl Path {
    fn new(points: Vec<Vec3>) -> Self {
        let mut lengths = vec![0.0];
        for w in points.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + w[0].distance(w[1]));
        }
        Self { points, lengths }
    }
    pub fn total(&self) -> f32 {
        self.lengths.last().copied().unwrap_or(0.0)
    }
    pub fn at(&self, s: f32) -> Vec3 {
        let s = s.clamp(0.0, self.total());
        let k = self.lengths.partition_point(|l| *l <= s).clamp(1, self.points.len() - 1);
        let f = (s - self.lengths[k - 1]) / (self.lengths[k] - self.lengths[k - 1]).max(1e-4);
        self.points[k - 1].lerp(self.points[k], f)
    }
    /// Something `long` metres long standing on the line, its front towards the end of the line
    fn pose(&self, s: f32, long: f32) -> Transform {
        let (a, b) = (self.at(s - long * 0.35), self.at(s + long * 0.35));
        Transform::from_translation((a + b) / 2.0).looking_to(a - b, Vec3::Y)
    }
}

/// Finds a line that runs beside the circuit without ever crossing it, as close as possible to be seen from it
fn corridor(track: &Track, terrain: &Terrain, site: &Site, room: f32, other: Option<&Path>, rng: &mut Rng, steepest: f32, spread: usize) -> Option<Path> {
    let size = track.size();
    let half = size / 2.0 - 8.0;
    let mut best: Option<(f32, Path)> = None;
    for attempt in 0..260 {
        if attempt > 180 && best.is_some() {
            break;
        }
        let angle = rng.f() * PI;
        let dir = Vec2::from_angle(angle);
        let across = dir.perp();
        let reach = (0..120).map(|i| track.frame(i as f32 / 120.0).pos.xz().dot(across));
        let (lo, hi) = reach.fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let margin = room + rng.range(4.0, 45.0) + 8.0;
        let offset = if rng.chance(0.5) { hi + margin } else { lo - margin };
        let (bend, phase) = (rng.range(-0.03, 0.03) * size, rng.f() * PI);
        let mut line: Vec<Vec2> = vec![];
        let mut score = 0.0;
        let mut good = true;
        let mut s = -size;
        while s <= size {
            let p = dir * s + across * (offset + bend * (s / size * PI * 1.5 + phase).sin());
            s += 8.0;
            if p.abs().max_element() > half {
                if line.is_empty() { continue } else { break }
            }
            let away = track.closest(p.x, p.y).1;
            let blocked = away < room
                || site.plots.iter().any(|o| o.at.translation.xz().distance(p) < 17.0)
                || site.clear.iter().any(|c| c.0.distance(p) < c.1 + 5.0)
                || other.is_some_and(|o| o.points.iter().any(|q| q.xz().distance(p) < 14.0));
            if blocked {
                good = false;
                break;
            }
            score += away.min(140.0);
            line.push(p);
        }
        if !good || line.len() < 40 {
            continue;
        }
        // Height: the ground smoothed out, above the water, never buried in a hill
        let ground: Vec<f32> = (0..line.len())
            .map(|i| {
                let d = (line[(i + 1).min(line.len() - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec2::X).perp();
                [-2.6f32, 0.0, 2.6].iter().map(|k| terrain.height(line[i].x + d.x * k, line[i].y + d.y * k)).fold(f32::MIN, f32::max)
            })
            .collect();
        let wet = ground.iter().filter(|h| **h < WATER_LEVEL).count() as f32 / ground.len() as f32;
        if wet > if attempt < 150 { 0.08 } else { 0.35 } {
            continue;
        }
        let n = ground.len();
        let mut y = ground.clone();
        level(&mut y, steepest * 8.0, spread);
        // The less earth to move the better
        let work = y.iter().zip(&ground).map(|(a, b)| ((a - b).abs() - 3.0).max(0.0)).sum::<f32>() / n as f32;
        let score = score / n as f32 + wet * 200.0 + work * 9.0;
        if best.as_ref().is_none_or(|b| score < b.0) {
            // Eased between the points, or the train would turn by jerks
            let raw: Vec<Vec3> = line.iter().zip(&y).map(|(p, y)| Vec3::new(p.x, *y, p.y)).collect();
            let mut points = vec![];
            for i in 0..n - 1 {
                let p = [i.saturating_sub(1), i, i + 1, (i + 2).min(n - 1)].map(|k| raw[k]);
                for k in 0..4 {
                    let f = k as f32 / 4.0;
                    let v = (p[1] * 2.0 + (p[2] - p[0]) * f + (p[0] * 2.0 - p[1] * 5.0 + p[2] * 4.0 - p[3]) * f * f + (p[1] * 3.0 - p[0] - p[2] * 3.0 + p[3]) * f * f * f) * 0.5;
                    points.push(v);
                }
            }
            best = Some((score, Path::new(points)));
        }
    }
    best.map(|b| b.1)
}

/// How the line meets the land at each of its points
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bed {
    Open,
    Viaduct,
    Tunnel,
}
/// A railway climbs very little: its line is levelled, and goes over the hollows and through the hills
fn level(line: &mut [f32], steepest: f32, spread: usize) {
    let n = line.len();
    let old = line.to_vec();
    for i in 0..n {
        let (a, b) = (i.saturating_sub(spread), (i + spread).min(n - 1));
        let (mut sum, mut total) = (0.0, 0.0);
        for (k, v) in old.iter().enumerate().take(b + 1).skip(a) {
            let w = 1.0 - (k as f32 - i as f32).abs() / (spread + 1) as f32;
            sum += v * w;
            total += w;
        }
        line[i] = (sum / total).max(WATER_LEVEL + 1.8);
    }
    for _ in 0..60 {
        let mut calm = true;
        for i in 1..n {
            let d = line[i] - line[i - 1];
            if d.abs() > steepest {
                let k = (d - steepest * d.signum()) * 0.5;
                line[i - 1] += k;
                line[i] -= k;
                calm = false;
            }
        }
        if calm {
            break;
        }
    }
}
/// Cuts, banks, viaducts and tunnels of a line; the land is graded where it stays in the open
fn lay(track: &Track, terrain: &mut Terrain, path: &Path, flat: f32, tunnels: bool) -> Vec<Bed> {
    let over: Vec<f32> = path.points.iter().map(|p| p.y - terrain.height(p.x, p.z)).collect();
    let n = over.len();
    let mut bed: Vec<Bed> = over.iter().map(|d| if *d > 6.0 { Bed::Viaduct } else if tunnels && *d < -7.5 { Bed::Tunnel } else { Bed::Open }).collect();
    // Each work goes on until the land is close enough, and short ones are not worth building
    for (kind, reach) in [(Bed::Viaduct, 2.6), (Bed::Tunnel, -5.8)] {
        for way in [false, true] {
            for j in 1..n {
                let (i, before) = if way { (n - 1 - j, n - j) } else { (j, j - 1) };
                if bed[before] == kind && bed[i] == Bed::Open && if kind == Bed::Viaduct { over[i] > reach } else { over[i] < reach } {
                    bed[i] = kind;
                }
            }
        }
        let mut i = 0;
        while i < n {
            let start = i;
            while i < n && bed[i] == kind {
                i += 1;
            }
            if i > start && i - start < 10 {
                bed[start..i].fill(Bed::Open);
            }
            i += 1;
        }
    }
    let line: Vec<(Vec3, bool, bool)> = path.points.iter().zip(&bed).map(|(p, b)| (*p - Vec3::Y * 0.12, *b != Bed::Tunnel, *b == Bed::Open)).collect();
    terrain.grade(track, &line, flat);
    bed
}

/// Runs of the same kind along a line: first and last points
fn stretches(bed: &[Bed], kind: Bed) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    while i < bed.len() {
        let start = i;
        while i < bed.len() && bed[i] == kind {
            i += 1;
        }
        if i > start + 1 {
            out.push((start, i - 1));
        }
        i += 1;
    }
    out
}

/// Arches of stone under a stretch of line
fn viaduct(path: &Path, first: usize, last: usize, half: f32, terrain: &Terrain) -> Vec<(Vec3, Shape)> {
    let (stone, light) = (hex(0xc9bda6, STONE), hex(0xd8cfbd, STONE));
    let (from, to) = (path.lengths[first], path.lengths[last]);
    let bays = ((to - from) / 9.5).round().max(1.0) as usize;
    let span = (to - from) / bays as f32;
    let radius = span / 2.0 - 0.8;
    (0..bays)
        .map(|k| {
            let s0 = from + k as f32 * span;
            let middle = path.at(s0 + span / 2.0);
            let mut s = Shape::default();
            // A place along the bay (metres from its start), across it, and above the track
            let place = |a: f32, x: f32, y: f32| {
                let p = path.at(s0 + a);
                let d = path.at(s0 + a + 0.5) - path.at(s0 + a - 0.5);
                let left = Vec3::new(d.z, 0.0, -d.x).normalize_or(Vec3::X);
                p + left * x + Vec3::Y * y - middle
            };
            // Underside of the arch, measured from the track
            let crown = -0.95;
            let arch = |a: f32| crown - radius + (radius * radius - (a - span / 2.0).powi(2)).max(0.0).sqrt();
            let parts = 12;
            for i in 0..parts {
                let f = |i: usize| 0.8 + radius * (1.0 - (i as f32 / parts as f32 * PI).cos());
                let (a, b) = (f(i), f(i + 1));
                for side in [1.0f32, -1.0] {
                    let x = half * side;
                    let q = [place(a, x, arch(a)), place(b, x, arch(b)), place(b, x, 0.1), place(a, x, 0.1)];
                    s.board(if side > 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, stone);
                }
                s.board([place(a, half, arch(a)), place(a, -half, arch(a)), place(b, -half, arch(b)), place(b, half, arch(b))], stone);
            }
            for (a0, a1) in [(0.0, 0.8), (span - 0.8, span)] {
                let foot = |a: f32, x: f32| {
                    let p = place(a, x, 0.0) + middle;
                    terrain.height(p.x, p.z) - 1.2 - p.y
                };
                for side in [1.0f32, -1.0] {
                    let x = half * side;
                    let q = [place(a0, x, foot(a0, x)), place(a1, x, foot(a1, x)), place(a1, x, 0.1), place(a0, x, 0.1)];
                    s.board(if side > 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, stone);
                }
                let a = if a0 == 0.0 { a1 } else { a0 };
                let q = [place(a, half, foot(a, half)), place(a, -half, foot(a, -half)), place(a, -half, arch(a)), place(a, half, arch(a))];
                s.board(if a0 == 0.0 { [q[1], q[0], q[3], q[2]] } else { q }, stone);
            }
            // String course and parapet
            for side in [1.0f32, -1.0] {
                for (x, y, w, h) in [(half + 0.06, 0.0, 0.3, 0.2), (half - 0.04, 0.5, 0.26, 0.8), (half - 0.04, 0.95, 0.36, 0.12)] {
                    let (p, q) = (place(0.0, x * side, y), place(span, x * side, y));
                    s.beam(Vec3::new(w, h, p.distance(q) + 0.05), Transform::from_translation((p + q) / 2.0).looking_to(q - p, Vec3::Y), light);
                }
            }
            (middle, s)
        })
        .collect()
}

/// Mouth of a tunnel, turned towards +z, its floor at zero
fn portal() -> Shape {
    let (stone, light, dark) = (hex(0xb9ad98, STONE), hex(0xd4c9b4, STONE), hex(0x020202, MATT));
    let (half, spring, wall, top) = (2.35, 3.1, 7.6, 7.4);
    let mut s = Shape::default();
    let parts = 14;
    let arc = |i: usize| {
        let a = PI - i as f32 / parts as f32 * PI;
        Vec2::new(a.cos() * half, spring + a.sin() * half)
    };
    let at_ = |p: Vec2, z: f32| p.extend(z);
    for side in [-1.0f32, 1.0] {
        let (a, b) = if side < 0.0 { (-wall, -half) } else { (half, wall) };
        s.board([Vec3::new(a, -2.0, 0.0), Vec3::new(b, -2.0, 0.0), Vec3::new(b, top, 0.0), Vec3::new(a, top, 0.0)], stone);
        // Wings that hold back the sides of the cutting
        let (n, f) = (wall * side, (wall + 2.6) * side);
        let q = [Vec3::new(half * 1.9 * side, -2.0, 0.0), Vec3::new(half * 2.3 * side, -2.0, 5.0), Vec3::new(half * 2.3 * side, 1.4, 5.0), Vec3::new(half * 1.9 * side, top - 1.0, 0.0)];
        let _ = (n, f);
        s.board(if side < 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, stone);
    }
    for i in 0..parts {
        let (a, b) = (arc(i), arc(i + 1));
        s.board([at_(a, 0.0), at_(b, 0.0), Vec3::new(b.x, top, 0.0), Vec3::new(a.x, top, 0.0)], stone);
        // Ring of cut stones, standing proud
        let m = (a + b) / 2.0;
        let out = (m - Vec2::new(0.0, spring)).normalize();
        s.block(Vec3::new(a.distance(b) * 1.06, 0.55, 0.3), Transform::from_translation((m + out * 0.26).extend(0.06)).with_rotation(Quat::from_rotation_z(out.y.atan2(out.x) - FRAC_PI_2)), light);
        s.board([at_(b, 0.0), at_(a, 0.0), at_(a, -1.3), at_(b, -1.3)], stone);
    }
    s.block(Vec3::new(wall * 2.0 + 0.5, 0.4, 0.7), at(0.0, top + 0.1, 0.0), light);
    s.block(Vec3::new(wall * 2.0 + 0.1, 0.55, 0.45), at(0.0, top + 0.5, -0.05), stone);
    // The dark inside
    s.board([Vec3::new(-half - 0.3, -1.0, -1.25), Vec3::new(half + 0.3, -1.0, -1.25), Vec3::new(half + 0.3, spring + half + 0.3, -1.25), Vec3::new(-half - 0.3, spring + half + 0.3, -1.25)], dark);
    for side in [-1.0f32, 1.0] {
        let q = [Vec3::new(half * side, -1.0, 0.0), Vec3::new(half * side, -1.0, -1.3), Vec3::new(half * side, spring, -1.3), Vec3::new(half * side, spring, 0.0)];
        s.board(if side < 0.0 { q } else { [q[1], q[0], q[3], q[2]] }, stone);
    }
    s
}

/// Railway and lane of a circuit, and the room they take. The land is graded along them.
pub fn plan(track: &Track, terrain: &mut Terrain, site: &mut Site) {
    let mut rng = Rng::phase(track.spec.look(), "country");
    let near = track.width() / 2.0 + SHOULDER_WIDTH;
    site.rail = corridor(track, terrain, site, near + 14.0, None, &mut rng, 0.035, 16);
    if let Some(path) = &site.rail {
        site.rail_bed = lay(track, terrain, path, 2.5, true);
    }
    site.lane = corridor(track, terrain, site, near + 11.0, site.rail.as_ref(), &mut rng, 0.1, 6);
    if let Some(path) = &site.lane {
        site.lane_bed = lay(track, terrain, path, 3.3, false);
    }
    for (path, wide) in [(&site.rail, 2.6), (&site.lane, 3.3)] {
        let Some(path) = path else { continue };
        for (i, p) in path.points.iter().enumerate() {
            site.bare.push((p.xz(), wide));
            if i % 2 == 0 {
                site.clear.push((p.xz(), 4.5));
            }
        }
    }
    // Meadows where the herds graze
    let edge = near + 9.0;
    for _ in 0..900 {
        if site.herds.len() >= 8 {
            break;
        }
        let f = track.frame(rng.f());
        let p = f.pos + f.left * rng.sign() * rng.range(18.0, 60.0);
        let home = Vec3::new(p.x, terrain.height(p.x, p.z), p.z);
        let clear = track.closest(p.x, p.z).1 > edge + 8.0
            && home.y > WATER_LEVEL + 1.5
            // Gentle grass all around, not only in the middle of the meadow
            && (0..17).all(|k| {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let q = p.xz() + Vec2::from_angle(a) * [0.0, 7.0, 14.0][(k + 7) / 8];
                let s = terrain.splat_at(q.x, q.y);
                terrain.normal(q.x, q.y).y > 0.93 && s.x + s.y > 0.6
            })
            && site.plots.iter().all(|o| o.at.translation.xz().distance(p.xz()) > 24.0)
            && site.clear.iter().all(|c| c.0.distance(p.xz()) > c.1 + 9.0)
            && site.herds.iter().all(|h| h.distance(home) > 40.0);
        if clear {
            site.herds.push(home);
        }
    }
    for h in &site.herds {
        site.clear.push((h.xz(), 9.0));
        site.lawn.push((h.xz(), 16.0));
    }
}

// ---- What moves ----

#[derive(Component)]
pub(crate) struct Carriage {
    index: usize,
    long: f32,
    /// Distance from the front of the train to the middle of this vehicle
    behind: f32,
}
/// A wheel turning with its axle
#[derive(Component)]
pub(crate) struct Wheel(f32);
#[derive(Component)]
pub(crate) struct Rod(f32);
#[derive(Component)]
pub(crate) struct Funnel;
#[derive(Component)]
pub(crate) struct Car {
    s: f32,
    way: f32,
    speed: f32,
}
#[derive(Component)]
pub(crate) struct Boat {
    heading: f32,
    speed: f32,
    turn: f32,
    phase: f32,
    check: f32,
    ahead: bool,
    near: bool,
}
#[derive(Component)]
pub(crate) struct Animal {
    home: Vec3,
    target: Option<Vec3>,
    wait: f32,
    graze: f32,
    yaw: f32,
    pace: f32,
    phase: f32,
}
#[derive(Component)]
pub(crate) struct Neck;
#[derive(Component)]
pub(crate) struct Bird {
    home: Vec3,
    centre: Vec3,
    vel: Vec3,
    yaw: f32,
    phase: f32,
    /// Seconds since it took off (negative: about to)
    flying: Option<f32>,
}
/// Birds that cross the sky, in formation
#[derive(Component)]
pub(crate) struct Glider {
    centre: Vec3,
    radius: f32,
    phase: f32,
    place: Vec2,
}
#[derive(Component)]
pub(crate) struct Wing(f32);

/// The lines of the level, and where the train is
#[derive(Resource)]
pub struct Traffic {
    /// Points of the railway that are underground
    hidden: Vec<bool>,
    rail: Option<Path>,
    lane: Option<Path>,
    s: f32,
    way: f32,
    wait: f32,
    long: f32,
    pub rng: Rng,
}
const TRAIN_SPEED: f32 = 17.0;

// ---- Models ----

/// Gives a tint and a height above the ground (for the dirt) to a shape
fn dressed(mut s: Shape, c: Vec4) -> Shape {
    for v in &mut s.vertices {
        v.color = c;
        v.uv = Vec2::new(v.pos.x + v.pos.z, v.pos.y);
    }
    s
}
fn round(radius: f32, y: f32, z: [f32; 2], c: Vec4) -> Shape {
    dressed(Shape::loft(&[(z[0], radius, y - radius, y + radius, 2.0), (z[1], radius, y - radius, y + radius, 2.0)], 24), c)
}
fn pane(s: &mut Shape, t: Transform, w: f32, h: f32, room: f32) {
    let q = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y): (f32, f32)| Vec2::new(x, y) * 0.5);
    s.face(q.map(|p| t.transform_point(p.extend(0.0))), q, Vec4::new(room, 1.0, 0.0, GLASS));
}
fn disc_wheel(radius: f32, width: f32, spokes: usize, c: Vec4) -> Shape {
    // The axle runs along x
    let mut s = dressed(Shape::torus(radius - 0.05, 0.055, 28, 6).moved(Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 1.0))), hex(0xb8bcc2, METAL));
    s.add(&dressed(Shape::lathe_x(&[(-width, 0.0), (-width, radius * 0.24), (width, radius * 0.24), (width, 0.0)], 16).smooth(0.5), c), Transform::IDENTITY);
    for k in 0..spokes {
        let t = Transform::from_rotation(Quat::from_rotation_x(k as f32 / spokes as f32 * TAU));
        s.beam(Vec3::new(width * 0.7, radius * 0.86, 0.07), t * at(0.0, radius * 0.5, 0.0), c);
    }
    s
}

const DRIVE: f32 = 0.74;
const AXLES: [f32; 3] = [-2.0, -0.35, 1.3];

/// Steam engine, +z ahead, standing on the rails at y = 0
fn engine() -> Shape {
    let green = hex(0x1c5a3c, LACQUER);
    let black = hex(0x17181b, LACQUER);
    let red = hex(0xb3202a, LACQUER);
    let brass = hex(0xd9a441, METAL);
    let steel = hex(0xb8bcc2, METAL);
    let mut s = Shape::default();
    s.beam(Vec3::new(1.5, 0.4, 8.6), at(0.0, 1.05, 0.0), black);
    s.beam(Vec3::new(2.5, 0.07, 6.4), at(0.0, 1.62, 1.0), black);
    for x in [-1.25f32, 1.25] {
        s.beam(Vec3::new(0.04, 0.16, 6.4), at(x, 1.58, 1.0), red);
    }
    s.add(&round(0.8, 2.42, [-1.7, 2.7], green), Transform::IDENTITY);
    s.add(&round(0.83, 2.42, [2.7, 4.05], black), Transform::IDENTITY);
    for z in [-0.6, 0.5, 1.6, 2.66] {
        s.add(&round(0.825, 2.42, [z - 0.035, z + 0.035], brass), Transform::IDENTITY);
    }
    // Door of the smokebox
    s.add(&round(0.62, 2.42, [4.05, 4.13], black), Transform::IDENTITY);
    s.add(&round(0.1, 2.42, [4.1, 4.24], brass), Transform::IDENTITY);
    for (z, profile, c) in [
        (3.45, vec![(0.0, 0.3), (0.12, 0.23), (0.95, 0.2), (1.0, 0.3), (1.12, 0.33), (1.16, 0.26), (0.9, 0.17)], black),
        (1.1, vec![(0.0, 0.42), (0.12, 0.36), (0.42, 0.34), (0.62, 0.22), (0.7, 0.0)], brass),
        (-0.4, vec![(0.0, 0.34), (0.1, 0.28), (0.36, 0.28), (0.5, 0.18), (0.56, 0.0)], green),
    ] {
        s.add(&dressed(Shape::lathe_y(&profile, 20).smooth(0.8), c), at(0.0, 3.12, z));
    }
    // Cab: open sides, a curved roof
    for x in [-1.28f32, 1.28] {
        s.beam(Vec3::new(0.06, 1.2, 1.9), at(x, 2.1, -2.75), green);
        s.beam(Vec3::new(0.065, 0.06, 1.9), at(x, 2.72, -2.75), brass);
        for z in [-3.65, -1.85] {
            s.beam(Vec3::new(0.09, 2.3, 0.1), at(x, 2.65, z), green);
        }
        s.beam(Vec3::new(0.5, 0.95, 0.05), at(x * 0.78, 3.2, -1.83), green);
        s.beam(Vec3::new(0.42, 0.05, 0.5), at(x, 0.75, -3.3), black);
        // Cylinders, handrails, buffers
        s.add(&round(0.27, 0.85, [2.3, 3.35], green), at(x * 0.86, 0.0, 0.0));
        s.add(&round(0.29, 0.85, [3.3, 3.42], brass), at(x * 0.86, 0.0, 0.0));
        s.add(&dressed(Shape::tube(&[Vec3::new(x * 0.7, 2.75, -1.6), Vec3::new(x * 0.7, 2.75, 3.6)], |_| 0.022, 6), steel), Transform::IDENTITY);
        s.add(&round(0.09, 1.1, [4.3, 4.75], steel), at(x * 0.62, 0.0, 0.0));
        s.add(&round(0.24, 1.1, [4.75, 4.82], steel), at(x * 0.62, 0.0, 0.0));
        s.add(&round(0.15, 1.72, [4.26, 4.44], hex(0xffe2a8, LAMP)), at(x * 0.62, 0.0, 0.0));
    }
    s.beam(Vec3::new(2.5, 0.42, 0.14), at(0.0, 1.1, 4.3), red);
    s.beam(Vec3::new(2.5, 0.42, 0.14), at(0.0, 1.1, -4.25), black);
    s.beam(Vec3::new(2.4, 1.6, 0.06), at(0.0, 2.3, -1.86), green);
    s.add(&dressed(Shape::loft(&[(-4.0, 1.46, 3.68, 4.02, 2.6), (-1.55, 1.46, 3.68, 4.02, 2.6)], 28), black), Transform::IDENTITY);
    // The driver at the window
    s.add(&Shape::sphere(0.17, 10).tinted(hex(0xe8b48c, MATT)), at(0.72, 3.18, -2.5));
    s.add(&dressed(Shape::lathe_y(&[(0.0, 0.2), (0.12, 0.19), (0.16, 0.0)], 12), hex(0x1f3d6b, MATT)), at(0.72, 3.27, -2.5));
    s.add(&dressed(Shape::lathe_y(&[(0.0, 0.26), (0.55, 0.2), (0.62, 0.08)], 10).smooth(1.0), hex(0x2a4f86, MATT)), at(0.72, 2.45, -2.5));
    for z in [2.95, 3.95] {
        for x in [-0.9, 0.9] {
            s.add(&disc_wheel(0.4, 0.05, 6, red), at(x, 0.4, z));
        }
    }
    s
}

fn tender() -> Shape {
    let green = hex(0x1c5a3c, LACQUER);
    let black = hex(0x17181b, LACQUER);
    let mut s = Shape::default();
    s.beam(Vec3::new(2.3, 0.35, 4.6), at(0.0, 1.0, 0.0), black);
    s.block(Vec3::new(2.5, 1.45, 4.4), at(0.0, 1.9, 0.0), green);
    s.beam(Vec3::new(2.56, 0.06, 4.46), at(0.0, 2.5, 0.0), hex(0xd9a441, METAL));
    let mut rng = Rng::new(4);
    for _ in 0..70 {
        let p = Vec3::new(rng.centered() * 1.9, 2.62, rng.centered() * 3.6);
        let high = 0.32 * (1.0 - (p.z / 2.2).powi(2));
        s.add(&Shape::sphere(rng.range(0.16, 0.3), 6).tinted(hex(0x101114, LACQUER)), Transform::from_translation(p + Vec3::Y * high * rng.f()));
    }
    for z in [-1.5, 0.0, 1.5] {
        for x in [-0.9, 0.9] {
            s.add(&disc_wheel(0.45, 0.05, 8, hex(0xb3202a, LACQUER)), at(x, 0.45, z));
        }
    }
    s
}

const COACH: f32 = 11.4;
fn coach(seed: u32, tint: u32) -> Shape {
    let mut rng = Rng::new(seed + 40);
    let (low, high) = (hex(tint, LACQUER), hex(0xefe3c6, LACQUER));
    let (black, brass) = (hex(0x1b1c1f, LACQUER), hex(0xd9a441, METAL));
    let half = COACH / 2.0 - 0.35;
    let mut s = Shape::default();
    s.beam(Vec3::new(2.6, 0.22, half * 2.0), at(0.0, 1.05, 0.0), black);
    for (y0, y1, c) in [(1.12, 2.02, low), (2.02, 3.2, high)] {
        s.block(Vec3::new(2.74, y1 - y0, half * 2.0), at(0.0, (y0 + y1) / 2.0, 0.0), c);
    }
    s.beam(Vec3::new(2.78, 0.05, half * 2.0 + 0.03), at(0.0, 2.02, 0.0), brass);
    s.add(&dressed(Shape::loft(&[(-half - 0.2, 1.48, 2.78, 3.72, 2.4), (half + 0.2, 1.48, 2.78, 3.72, 2.4)], 28), hex(0x54585e, LACQUER)), Transform::IDENTITY);
    for side in [1.0f32, -1.0] {
        for k in 0..7 {
            let z = (k as f32 - 3.0) * 1.42;
            let t = at(side * 1.378, 2.58, z) * yaw(side * FRAC_PI_2);
            pane(&mut s, t, 1.06, 0.78, rng.f());
            for (w, h, x, y) in [(1.16, 0.05, 0.0, 0.41), (1.16, 0.05, 0.0, -0.41), (0.05, 0.86, 0.555, 0.0), (0.05, 0.86, -0.555, 0.0)] {
                s.beam(Vec3::new(w, h, 0.035), t * at(x, y, 0.005), low);
            }
        }
        for z in [-half + 0.25, half - 0.25] {
            s.beam(Vec3::new(0.05, 0.9, 0.05), at(side * 1.42, 2.0, z), brass);
        }
    }
    for z in [-3.7f32, 3.7] {
        s.beam(Vec3::new(1.9, 0.3, 2.5), at(0.0, 0.62, z), black);
        for dz in [-0.8, 0.8] {
            for x in [-0.9, 0.9] {
                s.add(&disc_wheel(0.42, 0.05, 0, black), at(x, 0.42, z + dz));
            }
        }
    }
    for z in [-1.0f32, 1.0] {
        s.beam(Vec3::new(1.1, 2.0, 0.5), at(0.0, 2.1, z * (half + 0.2)), black);
        s.beam(Vec3::new(0.2, 0.2, 0.5), at(0.0, 0.95, z * (half + 0.3)), black);
    }
    s
}

/// A family car, +z ahead; `van` is the one of the baker
fn car(tint: u32, van: bool) -> Shape {
    let body = hex(tint, LACQUER);
    let (dark, black) = (hex(0x0b0e12, LACQUER), hex(0x141416, MATT));
    let mut s = Shape::default();
    let hull = if van {
        vec![(-2.1, 0.74, 0.42, 1.8, 7.0), (-2.02, 0.84, 0.3, 1.95, 7.0), (0.7, 0.86, 0.28, 1.95, 7.0), (1.15, 0.85, 0.28, 1.2, 6.0), (1.9, 0.8, 0.3, 0.95, 5.0), (2.1, 0.68, 0.42, 0.8, 4.0)]
    } else {
        vec![(-2.05, 0.68, 0.45, 0.82, 4.0), (-1.92, 0.8, 0.32, 0.96, 5.0), (-0.9, 0.85, 0.27, 1.0, 6.0), (0.8, 0.85, 0.27, 0.96, 6.0), (1.7, 0.8, 0.3, 0.84, 5.0), (2.02, 0.68, 0.42, 0.7, 4.0)]
    };
    s.add(&dressed(Shape::loft(&hull, 28), body), Transform::IDENTITY);
    if van {
        s.add(&dressed(Shape::loft(&[(0.62, 0.8, 1.15, 1.86, 6.0), (0.82, 0.78, 1.12, 1.8, 6.0), (1.3, 0.76, 1.1, 1.2, 5.0)], 24), dark), Transform::IDENTITY);
    } else {
        s.add(&dressed(Shape::loft(&[(-1.62, 0.66, 0.9, 1.0, 5.0), (-1.05, 0.68, 0.9, 1.4, 5.0), (0.15, 0.69, 0.9, 1.45, 5.0), (0.98, 0.72, 0.88, 0.96, 5.0)], 24), dark), Transform::IDENTITY);
        s.add(&dressed(Shape::loft(&[(-1.1, 0.6, 1.36, 1.44, 5.0), (-0.95, 0.63, 1.36, 1.47, 5.0), (0.05, 0.63, 1.38, 1.51, 5.0), (0.22, 0.6, 1.38, 1.47, 5.0)], 20), body), Transform::IDENTITY);
    }
    for x in [-1.0f32, 1.0] {
        s.block(Vec3::new(0.34, 0.16, 0.12), at(x * 0.56, 0.66, 1.95), hex(0xfff0cf, LAMP));
        s.block(Vec3::new(0.3, 0.14, 0.1), at(x * 0.58, 0.72, -2.0), hex(0xff1c10, TAIL));
        for z in [-1.28, 1.25] {
            let tyre = dressed(Shape::lathe_x(&[(-0.11, 0.0), (-0.11, 0.27), (-0.07, 0.32), (0.07, 0.32), (0.11, 0.27), (0.11, 0.0)], 20).smooth(0.7), black);
            s.add(&tyre, at(x * 0.78, 0.32, z));
            s.add(&dressed(Shape::lathe_x(&[(-0.12, 0.0), (-0.12, 0.17), (0.12, 0.17), (0.12, 0.0)], 14), hex(0xc4c8ce, METAL)), at(x * 0.785, 0.32, z));
        }
    }
    s
}

fn sail_boat(tint: u32) -> Shape {
    let mut s = Shape::default();
    let hull = [(-2.9, 0.75, -0.2, 0.72, 3.0), (-2.4, 0.95, -0.45, 0.72, 2.8), (-0.6, 1.15, -0.6, 0.7, 2.6), (1.2, 0.95, -0.55, 0.78, 2.4), (2.6, 0.42, -0.35, 0.92, 2.2), (3.3, 0.05, 0.1, 1.0, 2.0)];
    s.add(&dressed(Shape::loft(&hull, 28), hex(0xf4f2ea, LACQUER)), Transform::IDENTITY);
    let band = hull.map(|(z, w, _, y1, _)| (z, w * 1.02 + 0.01, y1 - 0.42, y1 - 0.2, 2.2));
    s.add(&dressed(Shape::loft(&band, 28), hex(tint, LACQUER)), Transform::IDENTITY);
    let deck = hull.map(|(z, w, _, y1, _)| (z, w * 0.86, y1 - 0.06, y1 + 0.03, 6.0));
    s.add(&dressed(Shape::loft(&deck, 20), hex(0xb98a56, WOOD)), Transform::IDENTITY);
    s.block(Vec3::new(1.1, 0.5, 1.7), at(0.0, 0.92, 0.35), hex(0xf4f2ea, LACQUER));
    for x in [-1.0f32, 1.0] {
        s.block(Vec3::new(0.03, 0.18, 1.1), at(x * 0.55, 0.98, 0.35), hex(0x0b0e12, LACQUER));
    }
    let wood = hex(0xa87845, WOOD);
    s.add(&Shape::tube(&[Vec3::new(0.0, 0.6, 1.25), Vec3::new(0.0, 8.6, 1.05)], |f| 0.075 - f * 0.035, 8).tinted(wood), Transform::IDENTITY);
    s.add(&Shape::tube(&[Vec3::new(0.0, 1.65, 1.2), Vec3::new(0.35, 1.6, -2.3)], |_| 0.05, 8).tinted(wood), Transform::IDENTITY);
    // Sails full of wind: the foot, the leech and the luff, bellied to one side
    let cloth = |s: &mut Shape, foot: [Vec3; 2], head: Vec3, belly: f32, c: Vec4| {
        let rows: Vec<Vec<Vec3>> = (0..=10)
            .map(|j| {
                let v = j as f32 / 10.0;
                (0..=8)
                    .map(|i| {
                        let u = i as f32 / 8.0;
                        let p = foot[0].lerp(head, v).lerp(foot[1].lerp(head, v), u);
                        p + Vec3::X * belly * (u * PI).sin() * (v * PI * 0.85 + 0.35).sin() * (1.0 - v * 0.5)
                    })
                    .collect()
            })
            .collect();
        let sheet = dressed(Shape::grid(&rows, false).smooth(2.0), c);
        s.add(&sheet, Transform::IDENTITY);
        s.add(&sheet.flipped().smooth(2.0), Transform::from_translation(Vec3::X * 0.006));
    };
    cloth(&mut s, [Vec3::new(0.0, 1.75, 1.1), Vec3::new(0.35, 1.75, -2.2)], Vec3::new(0.0, 8.3, 1.0), 0.55, hex(0xf6f1e2, MATT));
    cloth(&mut s, [Vec3::new(0.3, 1.25, 1.35), Vec3::new(0.0, 1.05, 3.2)], Vec3::new(0.0, 7.2, 1.15), 0.4, hex(tint, MATT));
    s
}

fn leg(s: &mut Shape, x: f32, z: f32, top: f32, thick: f32, c: Vec4, hoof: Vec4) {
    let path = [Vec3::new(x, top, z), Vec3::new(x, top * 0.5, z + 0.03), Vec3::new(x, 0.08, z)];
    s.add(&dressed(Shape::tube(&path, |f| thick * (1.0 - f * 0.45), 8), c), Transform::IDENTITY);
    s.add(&dressed(Shape::lathe_y(&[(-0.05, thick * 0.75), (0.1, thick * 0.6), (0.1, 0.0)], 8), hoof), at(x, 0.0, z));
}
/// Body and head of a cow; the head hangs from the withers
fn cow(seed: u32) -> (Shape, Shape) {
    let kind = [PATCH_BLACK, PATCH_BROWN, MATT][seed as usize % 3];
    let coat = hex(if kind == MATT { 0x8a4f2a } else { 0xf0ece2 }, kind);
    let shift = seed as f32 * 1.7;
    let hoof = hex(0x2a2420, MATT);
    let mut s = dressed(
        Shape::loft(&[(-1.12, 0.14, 1.12, 1.42, 2.0), (-1.02, 0.34, 0.82, 1.54, 2.4), (-0.55, 0.43, 0.66, 1.53, 2.5), (0.1, 0.45, 0.6, 1.47, 2.5), (0.65, 0.38, 0.68, 1.52, 2.4), (0.98, 0.26, 0.86, 1.56, 2.2), (1.1, 0.12, 1.1, 1.48, 2.0)], 24),
        coat,
    );
    for x in [-0.24f32, 0.24] {
        leg(&mut s, x, -0.82, 1.0, 0.13, coat, hoof);
        leg(&mut s, x, 0.68, 0.95, 0.115, coat, hoof);
    }
    s.add(&dressed(Shape::sphere(0.2, 12), hex(0xe3a79a, MATT)), at(0.0, 0.66, -0.55));
    s.add(&dressed(Shape::tube(&[Vec3::new(0.0, 1.45, -1.08), Vec3::new(0.0, 1.2, -1.26), Vec3::new(0.02, 0.62, -1.24)], |f| 0.035 - f * 0.012, 6), coat), Transform::IDENTITY);
    s.add(&dressed(Shape::sphere(0.08, 8), hoof).moved(Transform::from_scale(Vec3::new(0.8, 1.6, 0.8))), at(0.02, 0.55, -1.24));
    let mut head = dressed(Shape::tube(&[Vec3::new(0.0, -0.05, -0.25), Vec3::new(0.0, 0.08, 0.15), Vec3::new(0.0, 0.16, 0.42)], |f| 0.27 - f * 0.1, 12), coat);
    head.add(&dressed(Shape::loft(&[(0.3, 0.12, 0.02, 0.32, 2.2), (0.42, 0.17, -0.06, 0.34, 2.4), (0.72, 0.125, -0.1, 0.2, 2.4), (0.92, 0.12, -0.12, 0.1, 2.3)], 16), coat), Transform::IDENTITY);
    head.add(&dressed(Shape::loft(&[(0.86, 0.125, -0.13, 0.1, 2.4), (0.99, 0.1, -0.1, 0.06, 2.2)], 14), hex(0xd9a197, MATT)), Transform::IDENTITY);
    for x in [-1.0f32, 1.0] {
        head.add(&dressed(Shape::sphere(0.1, 8), coat).moved(Transform::from_scale(Vec3::new(1.5, 0.6, 0.35))), at(x * 0.27, 0.22, 0.42));
        head.add(&dressed(Shape::tube(&[Vec3::new(x * 0.1, 0.3, 0.4), Vec3::new(x * 0.24, 0.4, 0.42), Vec3::new(x * 0.26, 0.52, 0.48)], |f| 0.036 - f * 0.028, 6), hex(0xe4dac0, MATT)), Transform::IDENTITY);
        head.add(&dressed(Shape::sphere(0.032, 8), hex(0x0c0a09, LACQUER)), at(x * 0.155, 0.17, 0.55));
    }
    for part in [&mut s, &mut head] {
        for v in &mut part.vertices {
            v.uv = Vec2::new(v.pos.z * 0.8 + shift, v.pos.y * 0.8 + v.pos.x * 0.7 + shift * 0.6);
            // Shoulders and ribs under the coat, and the shade of the belly
            let n = v.normal.normalize_or(Vec3::Y);
            let hair = aikart_sim::noise::fbm(v.pos.z * 2.6 + shift, v.pos.y * 3.2 + v.pos.x, 23, 3);
            let shade = aikart_sim::noise::lerp(0.42, 1.0, aikart_sim::noise::smoothstep(-0.75, 0.35, n.y)) * (0.86 + 0.42 * hair);
            v.color = (v.color.truncate() * shade).extend(v.color.w);
        }
    }
    (s, head)
}
fn sheep(seed: u32) -> (Shape, Shape) {
    let wool = hex(if seed % 9 == 0 { 0x4a4039 } else { 0xc4bba6 }, MATT);
    let skin = hex(if seed % 2 == 0 { 0x211c1a } else { 0xcbb9a2 }, MATT);
    let fleece = |r: Vec3, segments: usize| {
        let mut b = Shape::sphere(1.0, segments);
        for v in &mut b.vertices {
            let p = v.pos * r * 8.0;
            let curl = (p.x * 2.3 + (p.y * 1.7).sin()).sin() * (p.y * 2.1 + p.z).sin() + (p.z * 2.4 + (p.x * 1.9).cos()).sin() * 0.7;
            v.pos *= r * (1.0 + curl * 0.055);
        }
        dressed(b.smooth(3.0), wool)
    };
    let mut s = fleece(Vec3::new(0.36, 0.35, 0.58), 28).moved(at(0.0, 0.72, 0.0));
    for x in [-0.17f32, 0.17] {
        for z in [-0.32, 0.32] {
            leg(&mut s, x, z, 0.5, 0.062, skin, hex(0x14110f, MATT));
        }
    }
    s.add(&fleece(Vec3::new(0.07, 0.13, 0.07), 10), at(0.0, 0.74, -0.6));
    let mut head = fleece(Vec3::new(0.17, 0.17, 0.2), 16).moved(at(0.0, 0.06, 0.05));
    head.add(&dressed(Shape::loft(&[(0.1, 0.08, 0.0, 0.18, 2.2), (0.2, 0.1, -0.05, 0.18, 2.4), (0.42, 0.06, -0.08, 0.06, 2.2)], 14), skin), Transform::IDENTITY);
    head.add(&fleece(Vec3::new(0.09, 0.06, 0.09), 10), at(0.0, 0.19, 0.16));
    for x in [-1.0f32, 1.0] {
        head.add(&dressed(Shape::sphere(0.06, 8), skin).moved(Transform::from_scale(Vec3::new(1.7, 0.55, 0.5))), at(x * 0.15, 0.1, 0.16));
        head.add(&dressed(Shape::sphere(0.02, 6), hex(0x0c0a09, LACQUER)), at(x * 0.085, 0.1, 0.27));
    }
    (s, head)
}
/// Body of a bird, and its left wing (towards +x)
fn bird(c: u32, tips: u32) -> (Shape, Shape) {
    let (coat, tip) = (hex(c, MATT), hex(tips, MATT));
    let mut s = dressed(Shape::loft(&[(-0.3, 0.05, 0.08, 0.1, 2.5), (-0.16, 0.045, 0.06, 0.13, 2.0), (0.0, 0.07, 0.03, 0.17, 2.0), (0.1, 0.05, 0.07, 0.18, 2.0)], 10), coat);
    s.add(&dressed(Shape::sphere(0.045, 8), coat), at(0.0, 0.17, 0.14));
    s.add(&dressed(Shape::lathe_y(&[(0.0, 0.014), (0.07, 0.0)], 6), hex(0xe09a2c, MATT)), at(0.0, 0.165, 0.18) * Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    let mut w = Shape::default();
    let (a, b, c2) = ([Vec3::new(0.02, 0.0, 0.08), Vec3::new(0.02, 0.0, -0.09)], [Vec3::new(0.24, 0.02, 0.1), Vec3::new(0.22, 0.02, -0.09)], [Vec3::new(0.46, 0.0, 0.01), Vec3::new(0.44, 0.0, -0.06)]);
    for (p, q, c) in [(a, b, coat), (b, c2, tip)] {
        w.board([p[0], q[0], q[1], p[1]], c);
        w.board([p[1], q[1], q[0], p[0]], c);
    }
    (s, w)
}

/// A flat strip along a line, between two distances from its middle (positive: left)
fn strip(path: &[Vec3], from: (f32, f32), to: (f32, f32), c: Vec4) -> Shape {
    let mut s = Shape::default();
    let mut along = 0.0;
    for i in 0..path.len() {
        let d = path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)];
        let left = Vec3::new(d.z, 0.0, -d.x).normalize_or(Vec3::X);
        if i > 0 {
            along += path[i].distance(path[i - 1]);
        }
        for (x, y) in [from, to] {
            s.vertex(path[i] + left * x + Vec3::Y * y, Vec3::Y, Vec2::new(x + y, along), c);
        }
        if i > 0 {
            let k = i as u32 * 2;
            s.quad(k - 2, k - 1, k + 1, k);
        }
    }
    let up = (s.vertices[1].pos - s.vertices[0].pos).cross(s.vertices[2].pos - s.vertices[0].pos).y;
    if up > 0.0 { s.flipped().smooth(0.6) } else { s.smooth(0.6) }
}

pub fn spawn(commands: &mut Commands, race: &Race, site: &Site, meshes: &mut Assets<Mesh>, material: &Handle<BuildingMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut rng = Rng::phase(track.spec.look(), "country life");
    let seen = |far: f32| VisibilityRange { start_margin: 0.0..0.0, end_margin: far * 0.92..far, use_aabb: false };
    let mut long = 0.0;

    if let Some(path) = &site.rail {
        let ballast = hex(0xd6cfc4, GRAVEL);
        for part in path.points.chunks(24).enumerate() {
            let (k, _) = part;
            let points = &path.points[k * 24..(k * 24 + 25).min(path.points.len())];
            if points.len() < 2 {
                continue;
            }
            // Meshes around their own middle, so that their distance to the eye can be measured
            let middle = points[points.len() / 2];
            let local: Vec<Vec3> = points.iter().map(|p| *p - middle).collect();
            let here = Transform::from_translation(middle);
            let mut bank = strip(&local, (1.75, 0.0), (-1.75, 0.0), ballast);
            bank.add(&strip(&local, (2.35, -0.42), (1.74, 0.01), ballast), Transform::IDENTITY);
            bank.add(&strip(&local, (-1.74, 0.01), (-2.35, -0.42), ballast), Transform::IDENTITY);
            commands.spawn((Level, here, Mesh3d(meshes.add(bank.textured())), MeshMaterial3d(material.clone())));
            let mut rails = Shape::default();
            let steel = hex(0xa9adb3, METAL);
            for x in [0.74f32, -0.74] {
                rails.add(&strip(&local, (x + 0.035, 0.22), (x - 0.035, 0.22), steel), Transform::IDENTITY);
                for s in [1.0f32, -1.0] {
                    let side = strip(&local, (x + s * 0.035, 0.22), (x + s * 0.07, 0.02), hex(0x6a4a38, MATT));
                    rails.add(&side, Transform::IDENTITY);
                }
            }
            commands.spawn((Level, here, Mesh3d(meshes.add(rails.textured())), MeshMaterial3d(material.clone()), seen(420.0), NotShadowCaster));
            let mut ties = Shape::default();
            let line = Path::new(local);
            let count = (line.total() / 0.68) as usize;
            for j in 0..count {
                let t = line.pose((j as f32 + 0.5) * 0.68, 1.0);
                ties.beam(Vec3::new(2.35, 0.16, 0.25), t * at(0.0, 0.0, 0.0), hex(0x8a6f58, WOOD));
            }
            commands.spawn((Level, here, Mesh3d(meshes.add(ties.textured())), MeshMaterial3d(material.clone()), seen(150.0), NotShadowCaster));
            // Telegraph poles and their wires, in the open
            let reach = &site.rail_bed[k * 24..(k * 24 + 25).min(site.rail_bed.len())];
            if points.len() == 25 && reach.iter().all(|b| *b == Bed::Open) {
                let mut post = Shape::default();
                let wood = hex(0x7d6450, WOOD);
                let foot = |p: Vec3, q: Vec3| {
                    let left = Vec3::new((q - p).z, 0.0, -(q - p).x).normalize_or(Vec3::X);
                    let f = p + left * 4.2;
                    (Vec3::new(f.x, terrain.height(f.x, f.z), f.z), left)
                };
                let (a, left) = foot(points[0], points[1]);
                let last = (k * 24 + 24).min(path.points.len() - 2);
                let (b, left_b) = foot(path.points[last], path.points[last + 1]);
                let turn = Quat::from_rotation_y(-left.z.atan2(left.x));
                let place = Transform::from_translation(a - middle).with_rotation(turn);
                post.add(&dressed(Shape::tube(&[Vec3::Y * -1.0, Vec3::Y * 7.4], |f| 0.13 - f * 0.05, 8), wood), place);
                for (y, w) in [(7.0, 1.7), (6.4, 1.3)] {
                    post.beam(Vec3::new(w, 0.1, 0.09), place * at(0.0, y, 0.0), wood);
                }
                for (x, y) in [(0.75f32, 7.1f32), (-0.75, 7.1), (0.55, 6.5), (-0.55, 6.5)] {
                    post.add(&dressed(Shape::sphere(0.06, 8), hex(0xe8efe9, LACQUER)), place * at(x, y, 0.0));
                    let (p, q) = (a + left * x + Vec3::Y * y, b + left_b * x + Vec3::Y * y);
                    let wire: Vec<Vec3> = (0..=10).map(|k| {
                        let f = k as f32 / 10.0;
                        p.lerp(q, f) - middle - Vec3::Y * (f * (1.0 - f) * 4.0 * 0.9)
                    }).collect();
                    post.add(&dressed(Shape::tube(&wire, |_| 0.013, 3), hex(0x202022, MATT)), Transform::IDENTITY);
                }
                commands.spawn((Level, here, Mesh3d(meshes.add(post.textured())), MeshMaterial3d(material.clone()), seen(260.0)));
            }
        }
        for (a, b) in stretches(&site.rail_bed, Bed::Viaduct) {
            for (middle, s) in viaduct(path, a, b, 2.15, terrain) {
                commands.spawn((Level, Transform::from_translation(middle), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
            }
        }
        let mouth = meshes.add(portal().textured());
        for (a, b) in stretches(&site.rail_bed, Bed::Tunnel) {
            for (i, inside) in [(a, a + 1), (b, b - 1)] {
                // None where the line leaves the map inside a hill
                if i == 0 || i == path.points.len() - 1 {
                    continue;
                }
                let out = (path.points[i] - path.points[inside]).with_y(0.0).normalize_or(Vec3::Z);
                let foot = path.points[i] + out * 1.9;
                commands.spawn((Level, Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(out.x.atan2(out.z))), Mesh3d(mouth.clone()), MeshMaterial3d(material.clone())));
            }
        }
        // The train
        let mut units: Vec<(f32, Shape)> = vec![(9.6, engine()), (5.2, tender())];
        for k in 0..5u32 {
            units.push((COACH, coach(track.spec.look().wrapping_mul(7).wrapping_add(k), [0x8e1f2b, 0x8e1f2b, 0x1f4d78][(track.spec.look() as usize + k as usize / 4) % 3])));
        }
        for (index, (size, shape)) in units.into_iter().enumerate() {
            let mut e = commands.spawn((Level, Carriage { index, long: size, behind: long + size / 2.0 }, Transform::default(), Visibility::Hidden, Mesh3d(meshes.add(shape.textured())), MeshMaterial3d(material.clone())));
            if index == 0 && race.daylight.night > 0.5 {
                e.with_children(|c| {
                    for side in [-0.79f32, 0.79] {
                        c.spawn((at(side, 1.72, 4.5), Visibility::default(), Halo { radius: 0.9, strength: 1.0, hue: Vec3::new(1.0, 0.70, 0.36) }));
                    }
                });
            }
            if index == 0 {
                let red = hex(0xb3202a, LACQUER);
                let wheel = meshes.add(disc_wheel(DRIVE, 0.06, 12, red).textured());
                let mut bar = Shape::default();
                bar.beam(Vec3::new(0.05, 0.13, AXLES[2] - AXLES[0] + 0.3), at(0.0, 0.0, (AXLES[0] + AXLES[2]) / 2.0), hex(0xb8bcc2, METAL));
                let bar = meshes.add(bar.textured());
                e.with_children(|c| {
                    for side in [-1.0f32, 1.0] {
                        let quarter = if side > 0.0 { 0.0 } else { FRAC_PI_2 };
                        for z in AXLES {
                            c.spawn((Wheel(quarter), at(side * 0.94, DRIVE, z), Mesh3d(wheel.clone()), MeshMaterial3d(material.clone())));
                        }
                        c.spawn((Rod(quarter), at(side * 1.05, DRIVE, 0.0), Mesh3d(bar.clone()), MeshMaterial3d(material.clone())));
                    }
                });
            }
            long += size + 0.35;
        }
        commands.spawn((Level, Funnel, Chimney { owed: 0.0, rate: 0.0, size: 1.0 }, Transform::from_xyz(0.0, -500.0, 0.0)));
    }

    if let Some(path) = &site.lane {
        let (tar, verge) = (hex(0xc9c6c2, ASPHALT), hex(0xb9ab8c, GRAVEL));
        for k in 0..path.points.len().div_ceil(24) {
            let points = &path.points[k * 24..(k * 24 + 25).min(path.points.len())];
            if points.len() < 2 {
                continue;
            }
            let middle = points[points.len() / 2];
            let local: Vec<Vec3> = points.iter().map(|p| *p - middle).collect();
            let here = Transform::from_translation(middle);
            let mut s = strip(&local, (2.45, 0.05), (-2.45, 0.05), tar);
            s.add(&strip(&local, (3.1, 0.0), (2.4, 0.045), verge), Transform::IDENTITY);
            s.add(&strip(&local, (-2.4, 0.045), (-3.1, 0.0), verge), Transform::IDENTITY);
            s.add(&strip(&local, (3.6, -0.4), (3.09, 0.01), verge), Transform::IDENTITY);
            s.add(&strip(&local, (-3.09, 0.01), (-3.6, -0.4), verge), Transform::IDENTITY);
            commands.spawn((Level, here, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
            let mut dashes = Shape::default();
            let line = Path::new(local);
            for j in 0..(line.total() / 7.0) as usize {
                let t = line.pose(j as f32 * 7.0 + 2.0, 2.6);
                dashes.beam(Vec3::new(0.12, 0.012, 2.6), t * at(0.0, 0.062, 0.0), hex(0xdedbd2, MATT));
            }
            commands.spawn((Level, here, Mesh3d(meshes.add(dashes.textured())), MeshMaterial3d(material.clone()), seen(170.0), NotShadowCaster));
        }
        for (a, b) in stretches(&site.lane_bed, Bed::Viaduct) {
            for (middle, s) in viaduct(path, a, b, 3.35, terrain) {
                commands.spawn((Level, Transform::from_translation(middle), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
            }
        }
        for k in 0..8 {
            let tint = [0xc3272bu32, 0x2c5f9e, 0xeeeae0, 0x23262b, 0xe0b21c, 0x3f7f5a, 0x9a9da3, 0xe7e2d4][k];
            let mut e = commands.spawn((
                Level,
                Car { s: rng.f() * path.total(), way: rng.sign(), speed: rng.range(12.0, 19.0) },
                Transform::default(),
                Mesh3d(meshes.add(car(tint, k == 2 || k == 5).textured())),
                MeshMaterial3d(material.clone()),
            ));
            if race.daylight.night > 0.5 {
                e.with_children(|c| {
                    for side in [-0.57f32, 0.57] {
                        c.spawn((at(side, 0.66, 2.05), Visibility::default(), Halo { radius: 0.7, strength: 0.9, hue: Vec3::new(1.0, 0.86, 0.62) }));
                        c.spawn((at(side, 0.72, -2.08), Visibility::default(), Halo::TAIL));
                    }
                });
            }
        }
    }

    // Boats, on the water closest to the circuit
    let mut water: Vec<(f32, Vec3)> = vec![];
    let half = track.size() / 2.0 - 30.0;
    let steps = (half * 2.0 / 12.0) as i32;
    for i in 0..steps {
        for j in 0..steps {
            let (x, z) = (i as f32 * 12.0 - half, j as f32 * 12.0 - half);
            let deep = [(0.0, 0.0), (7.0, 0.0), (-7.0, 0.0), (0.0, 7.0), (0.0, -7.0)].iter().all(|(a, b)| terrain.height(x + a, z + b) < WATER_LEVEL - 1.2);
            let away = track.closest(x, z).1;
            if deep && away > 24.0 {
                water.push((away.min(300.0) + rng.f() * 30.0, Vec3::new(x, WATER_LEVEL, z)));
            }
        }
    }
    water.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut moored: Vec<Vec3> = vec![];
    for (_, p) in &water {
        if moored.len() < 7 && moored.iter().all(|q| q.distance(*p) > 34.0) {
            moored.push(*p);
        }
    }
    for (k, p) in moored.into_iter().enumerate() {
        let tint = [0xc3272bu32, 0x1f4d78, 0xe08a1e, 0x1f6b52][k % 4];
        let boat = Boat { heading: rng.f() * TAU, speed: rng.range(1.6, 2.8), turn: 0.0, phase: rng.f() * TAU, check: rng.f() * 0.3, ahead: false, near: false };
        commands.spawn((Level, boat, Transform::from_translation(p), Mesh3d(meshes.add(sail_boat(tint).textured())), MeshMaterial3d(material.clone())));
    }

    // Herds
    let models = |make: fn(u32) -> (Shape, Shape), meshes: &mut Assets<Mesh>| -> Vec<(Handle<Mesh>, Handle<Mesh>)> {
        (0..6).map(|k| make(k)).map(|(a, b)| (meshes.add(a.textured()), meshes.add(b.textured()))).collect()
    };
    let (cows, flock) = (models(cow, meshes), models(sheep, meshes));
    for (k, home) in site.herds.iter().enumerate() {
        let cattle = k % 2 == 0;
        for _ in 0..if cattle { 5 } else { 9 } {
            let p = *home + Vec3::new(rng.centered(), 0.0, rng.centered()) * 17.0;
            let set = if cattle { &cows } else { &flock };
            let (body, head) = set[rng.below(set.len())].clone();
            let size = rng.range(0.9, 1.08);
            let animal = Animal { home: *home, target: None, wait: rng.f() * 9.0, graze: rng.f(), yaw: rng.f() * TAU, pace: if cattle { 0.6 } else { 0.8 }, phase: rng.f() * TAU };
            commands
                .spawn((Level, animal, Transform::from_xyz(p.x, terrain.height(p.x, p.z), p.z).with_scale(Vec3::splat(size)), Mesh3d(body), MeshMaterial3d(material.clone()), seen(330.0)))
                .with_child((Neck, if cattle { at(0.0, 1.36, 0.95) } else { at(0.0, 0.86, 0.5) }, Mesh3d(head), MeshMaterial3d(material.clone()), seen(200.0)));
        }
    }

    // Birds on the ground beside the road, and others across the sky
    let (body, wing) = bird(0x4a4440, 0x25211f);
    let ground = (meshes.add(body.textured()), meshes.add(wing.textured()));
    let (body, wing) = bird(0xf2f0ea, 0x55585c);
    let gull = (meshes.add(body.textured()), meshes.add(wing.textured()));
    let hatch = |commands: &mut Commands, what: (Handle<Mesh>, Handle<Mesh>), at_: Transform, far: f32| {
        commands
            .spawn((Level, at_, Mesh3d(what.0), MeshMaterial3d(material.clone()), seen(far), NotShadowCaster))
            .with_children(|c| {
                for side in [1.0f32, -1.0] {
                    c.spawn((Wing(side), Transform::from_xyz(side * 0.03, 0.13, 0.0), Mesh3d(what.1.clone()), MeshMaterial3d(material.clone()), seen(far), NotShadowCaster));
                }
            })
            .id()
    };
    let mut spots: Vec<Vec3> = vec![];
    for _ in 0..600 {
        let t = rng.f();
        let f = track.frame(t);
        let p = f.pos + f.left * rng.sign() * (track.width() / 2.0 + SHOULDER_WIDTH + rng.range(1.5, 8.0));
        let y = terrain.ground(track, p.x, p.z);
        if spots.len() < 10 && !track.walled(t) && track.street_level(t) <= 0.0 && y > WATER_LEVEL + 0.5 && (y - f.pos.y).abs() < 4.0 && spots.iter().all(|s| s.distance(p) > 30.0) && site.clear.iter().all(|c| c.0.distance(p.xz()) > c.1 + 1.0) {
            spots.push(Vec3::new(p.x, y, p.z));
        }
    }
    for centre in spots {
        for _ in 0..9 {
            let p = centre + Vec3::new(rng.centered(), 0.0, rng.centered()) * 5.0;
            let home = Vec3::new(p.x, terrain.ground(track, p.x, p.z), p.z);
            let e = hatch(commands, ground.clone(), Transform::from_translation(home), 170.0);
            commands.entity(e).insert(Bird { home, centre, vel: Vec3::ZERO, yaw: rng.f() * TAU, phase: rng.f() * TAU, flying: None });
        }
    }
    for k in 0..4 {
        let f = track.frame(k as f32 / 4.0 + rng.f() * 0.2);
        let centre = Vec3::new(f.pos.x, f.pos.y + rng.range(20.0, 46.0), f.pos.z);
        let (radius, phase) = (rng.range(35.0, 90.0), rng.f() * TAU);
        for j in 0..7 {
            let rank = (j as f32 / 2.0).ceil();
            let place = Vec2::new(rank * 1.9 * if j % 2 == 0 { 1.0 } else { -1.0 }, -rank * 1.6) + Vec2::new(rng.centered(), rng.centered()) * 0.8;
            let e = hatch(commands, gull.clone(), Transform::from_translation(centre).with_scale(Vec3::splat(1.9)), 500.0);
            commands.entity(e).insert(Glider { centre, radius, phase, place });
        }
    }

    let start = site.rail.as_ref().map_or(0.0, |p| p.total() * rng.range(0.35, 0.6));
    info!("country: rail {:.0} m, lane {:.0} m, {} herds, train starts at {:.0}", site.rail.as_ref().map_or(0.0, Path::total), site.lane.as_ref().map_or(0.0, Path::total), site.herds.len(), site.rail.as_ref().map_or(Vec3::ZERO, |p| p.at(start)));
    commands.insert_resource(Traffic { hidden: site.rail_bed.iter().map(|b| *b == Bed::Tunnel).collect(), rail: site.rail.clone(), lane: site.lane.clone(), s: start, way: 1.0, wait: 0.0, long, rng });
}

// ---- Every frame ----

#[allow(clippy::type_complexity)]
pub fn vehicles(
    race: Option<Res<Race>>,
    traffic: Option<ResMut<Traffic>>,
    time: Res<Time>,
    mut carriages: Query<(&Carriage, &mut Transform, &mut Visibility)>,
    mut wheels: Query<(&Wheel, &mut Transform), (Without<Carriage>, Without<Rod>)>,
    mut rods: Query<(&Rod, &mut Transform), (Without<Carriage>, Without<Wheel>)>,
    mut funnel: Query<(&mut Transform, &mut Chimney), (With<Funnel>, Without<Carriage>, Without<Wheel>, Without<Rod>)>,
    mut cars: Query<(&mut Car, &mut Transform), (Without<Carriage>, Without<Wheel>, Without<Rod>, Without<Funnel>)>,
    mut boats: Query<(&mut Boat, &mut Transform), (Without<Car>, Without<Carriage>, Without<Wheel>, Without<Rod>, Without<Funnel>)>,
) {
    let (Some(race), Some(mut traffic)) = (race, traffic) else { return };
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let traffic = &mut *traffic;
    let (dt, now) = (time.delta_secs().min(0.1), time.elapsed_secs());
    if let Some(path) = &traffic.rail {
        let total = path.total();
        if traffic.wait > 0.0 {
            traffic.wait -= dt;
            if traffic.wait <= 0.0 {
                traffic.way = -traffic.way;
                traffic.s = if traffic.way > 0.0 { 0.0 } else { total };
            }
        } else {
            traffic.s += traffic.way * TRAIN_SPEED * dt;
            let gone = if traffic.way > 0.0 { traffic.s - total } else { -traffic.s };
            if gone > traffic.long {
                traffic.wait = traffic.rng.range(6.0, 16.0);
            }
        }
        for (c, mut at_, mut visible) in &mut carriages {
            let s = traffic.s - traffic.way * c.behind;
            let mut on = traffic.wait <= 0.0 && s > c.long * 0.5 && s < total - c.long * 0.5;
            // Whole vehicles underground are not drawn
            let under = |s: f32| traffic.hidden[path.lengths.partition_point(|l| *l <= s).min(traffic.hidden.len() - 1)];
            on &= !(under(s) && under(s - c.long * 0.6) && under(s + c.long * 0.6));
            visible.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            let mut pose = path.pose(s, c.long);
            if traffic.way < 0.0 {
                pose.rotate_local_y(PI);
            }
            // Rocks a little on its springs
            pose.rotate_local_z((now * 2.1 + c.index as f32 * 1.3).sin() * 0.006);
            pose.translation.y += 0.22;
            if c.index == 0 {
                for (mut f, mut chimney) in &mut funnel {
                    f.translation = pose.transform_point(Vec3::new(0.0, 4.35, 3.45));
                    chimney.rate = if on { 26.0 } else { 0.0 };
                    chimney.size = 1.9;
                }
            }
            *at_ = pose;
        }
        let turn = traffic.s * traffic.way / DRIVE;
        for (w, mut t) in &mut wheels {
            t.rotation = Quat::from_rotation_x(turn + w.0);
        }
        for (r, mut t) in &mut rods {
            let a = turn + r.0;
            t.translation.y = DRIVE + a.cos() * 0.3;
            t.translation.z = a.sin() * 0.3;
        }
    }
    if let Some(path) = &traffic.lane {
        for (mut c, mut at_) in &mut cars {
            c.s = (c.s + c.way * c.speed * dt).rem_euclid(path.total());
            let mut pose = path.pose(c.s, 3.6);
            if c.way < 0.0 {
                pose.rotate_local_y(PI);
            }
            // On the right-hand side of the road (left is +x)
            *at_ = pose * Transform::from_xyz(-1.22, 0.05, 0.0);
        }
    }
    for (mut b, mut at_) in &mut boats {
        let dir = Vec3::new(b.heading.sin(), 0.0, b.heading.cos());
        let p = at_.translation;
        b.check -= dt;
        if b.check <= 0.0 {
            b.check = 0.3;
            let land = |d: f32| {
                let q = p + dir * d;
                terrain.height(q.x, q.z) > WATER_LEVEL - 1.0 || q.abs().max_element() > track.size() / 2.0 - 12.0 || track.closest(q.x, q.z).1 < 18.0
            };
            let (ahead, near) = (land(15.0), land(5.0));
            (b.ahead, b.near) = (ahead, near);
        }
        if b.ahead {
            b.turn = lerp(b.turn, 0.45, (dt * 2.0).min(1.0));
        } else {
            b.turn *= (-dt * 0.6).exp();
        }
        b.heading += b.turn * dt + (now * 0.1 + b.phase).sin() * 0.02 * dt;
        let speed = if b.near { 0.0 } else { b.speed };
        at_.translation += dir * speed * dt;
        at_.translation.y = WATER_LEVEL + 0.12 + (now * 1.3 + b.phase).sin() * 0.06;
        at_.rotation = Quat::from_rotation_y(b.heading) * Quat::from_rotation_z(-0.09 + (now * 0.9 + b.phase).sin() * 0.045) * Quat::from_rotation_x((now * 1.1 + b.phase * 2.0).sin() * 0.025);
    }
}

#[allow(clippy::type_complexity)]
pub fn creatures(
    race: Option<Res<Race>>,
    traffic: Option<ResMut<Traffic>>,
    time: Res<Time>,
    camera: Single<&Transform, With<Camera3d>>,
    mut animals: Query<(&mut Animal, &mut Transform, &Children), Without<Camera3d>>,
    mut necks: Query<&mut Transform, (With<Neck>, Without<Animal>, Without<Camera3d>)>,
    mut birds: Query<(&mut Bird, &mut Transform, &Children), (Without<Animal>, Without<Neck>, Without<Camera3d>)>,
    mut gliders: Query<(&Glider, &mut Transform, &Children), (Without<Bird>, Without<Animal>, Without<Neck>, Without<Camera3d>)>,
    mut wings: Query<(&Wing, &mut Transform), (Without<Glider>, Without<Bird>, Without<Animal>, Without<Neck>, Without<Camera3d>)>,
) {
    let (Some(race), Some(mut traffic)) = (race, traffic) else { return };
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let rng = &mut traffic.rng;
    let (dt, now) = (time.delta_secs().min(0.1), time.elapsed_secs());
    for (mut a, mut at_, children) in &mut animals {
        // Too far to be seen: it can wait
        if at_.translation.distance_squared(camera.translation) > 340.0 * 340.0 {
            continue;
        }
        let mut step = 0.0;
        if let Some(goal) = a.target {
            let d = goal - at_.translation;
            let turn = (d.x.atan2(d.z) - a.yaw + PI).rem_euclid(TAU) - PI;
            a.yaw += turn.clamp(-0.8 * dt, 0.8 * dt);
            if turn.abs() < 0.6 {
                let dir = Vec3::new(a.yaw.sin(), 0.0, a.yaw.cos());
                at_.translation += dir * a.pace * dt;
                step = (now * 5.0 + a.phase).sin();
            }
            if d.xz().length() < 0.6 {
                a.target = None;
                a.wait = rng.range(4.0, 14.0);
            }
            a.graze = (a.graze - dt * 1.6).max(0.0);
        } else {
            a.wait -= dt;
            a.graze = (a.graze + dt * 0.8).min(1.0);
            if a.wait <= 0.0 {
                let p = a.home + Vec3::new(rng.centered(), 0.0, rng.centered()) * 19.0;
                let clear = track.closest(p.x, p.z).1 > track.width() / 2.0 + SHOULDER_WIDTH + 7.0 && terrain.height(p.x, p.z) > WATER_LEVEL + 0.8;
                (a.target, a.wait) = if clear { (Some(p), 0.0) } else { (None, 2.0) };
            }
        }
        let p = at_.translation;
        at_.translation.y = terrain.height(p.x, p.z) - 0.02;
        let tilt = Quat::from_rotation_arc(Vec3::Y, terrain.normal(p.x, p.z).lerp(Vec3::Y, 0.35).normalize());
        at_.rotation = tilt * Quat::from_rotation_y(a.yaw) * Quat::from_rotation_z(step * 0.025);
        let chew = (now * 3.0 + a.phase).sin() * 0.05 * a.graze;
        for c in children {
            if let Ok(mut neck) = necks.get_mut(*c) {
                neck.rotation = Quat::from_rotation_x(aikart_sim::noise::smoothstep(0.0, 1.0, a.graze) * 1.12 + chew + step * 0.04);
            }
        }
    }
    let mut beat = |children: &Children, lift: f32, folded: bool| {
        for c in children {
            if let Ok((w, mut t)) = wings.get_mut(*c) {
                let side = if w.0 > 0.0 { Quat::IDENTITY } else { Quat::from_rotation_y(PI) };
                (t.rotation, t.scale) = if folded {
                    (Quat::from_rotation_z(-w.0 * 1.25) * Quat::from_rotation_y(w.0 * 1.2) * side, Vec3::new(0.5, 1.0, 1.0))
                } else {
                    (Quat::from_rotation_z(w.0 * lift) * side, Vec3::ONE)
                };
            }
        }
    };
    for (mut b, mut at_, children) in &mut birds {
        let threat = race.world.karts.iter().map(|k| (k.body.pos.distance(b.centre), k.body.pos)).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((near, from)) = threat else { continue };
        match b.flying {
            None => {
                if near < 19.0 {
                    b.flying = Some(-rng.f() * 0.35);
                    let away = (at_.translation - from).with_y(0.0).normalize_or(Vec3::X);
                    b.vel = away * rng.range(4.0, 7.5) + Vec3::new(rng.centered() * 3.0, rng.range(3.5, 6.0), rng.centered() * 3.0);
                } else if at_.translation.distance_squared(camera.translation) < 60.0 * 60.0 {
                    if rng.chance(dt * 0.35) {
                        b.yaw += rng.centered() * 2.0;
                    }
                    let peck = (now * 5.0 + b.phase).sin().max(0.0) * if (now * 0.4 + b.phase).sin() > 0.0 { 0.75 } else { 0.0 };
                    at_.rotation = Quat::from_rotation_y(b.yaw) * Quat::from_rotation_x(peck);
                    beat(children, 0.0, true);
                }
            }
            Some(t) => {
                b.flying = Some(t + dt);
                if t < 0.0 {
                    continue;
                }
                let rise = if at_.translation.y - b.home.y < 24.0 { 2.8 } else { 0.3 };
                b.vel.y = lerp(b.vel.y, rise, (dt * 0.8).min(1.0));
                // Together they wheel round
                let turn = Quat::from_rotation_y(dt * 0.3 * (b.centre.x * 0.7).sin());
                b.vel = turn * b.vel;
                at_.translation += b.vel * dt;
                at_.rotation = Quat::from_rotation_y(b.vel.x.atan2(b.vel.z)) * Quat::from_rotation_x(-(b.vel.y / 9.0).clamp(-0.4, 0.5));
                at_.scale = Vec3::splat((1.0 - (t - 10.0) / 3.0).clamp(0.0, 1.0));
                beat(children, (now * 24.0 + b.phase).sin() * 0.95, false);
                if t > 24.0 && near > 45.0 {
                    b.flying = None;
                    at_.translation = b.home;
                    at_.scale = Vec3::ONE;
                    at_.rotation = Quat::from_rotation_y(b.yaw);
                    beat(children, 0.0, true);
                }
            }
        }
    }
    for (g, mut at_, children) in &mut gliders {
        let a = g.phase + now * 8.5 / g.radius;
        let ahead = Vec3::new(-a.sin(), 0.0, a.cos());
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let bob = (now * 0.35 + g.phase + g.place.x * 0.2).sin() * 1.6;
        at_.translation = g.centre + out * (g.radius + g.place.x) + ahead * g.place.y + Vec3::Y * bob;
        at_.rotation = Quat::from_rotation_y(ahead.x.atan2(ahead.z)) * Quat::from_rotation_z(-0.18);
        // A few beats of the wings, then a glide
        let effort = ((now * 0.7 + g.phase + g.place.y).sin() * 2.0).clamp(0.0, 1.0);
        beat(children, 0.12 + (now * 9.0 + g.place.x * 2.0).sin() * 0.5 * effort, false);
    }
}
