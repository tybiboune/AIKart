//! The circuit: predefined and random layouts, road frame, tunnels, bridges, puddles.
use super::crossing::{self, Crossing};
use super::curve::{Curve, CurveKind, left_of};
use super::noise::smoothstep;
use super::rng::Rng;
use glam::Vec3;
use std::f32::consts::{PI, TAU};

pub const TRACK_WIDTH: f32 = 8.0;
pub const ARENA_WIDTH: f32 = 18.0;
/// The road surface sits this far above the curve; the land stays below it
pub const ROAD_LIFT: f32 = 3.0;
pub const SHOULDER_WIDTH: f32 = 1.8;
pub const SHOULDER_DROP: f32 = 0.25;
pub const KERB_FRACTION: f32 = 26.0 / 512.0;
/// Horizontal reach and depth of the grassy embankment under the shoulders
pub const BANK_REACH: f32 = 7.0;
pub const BANK_DROP: f32 = 4.6;
pub const TUNNEL_RADIUS: f32 = 5.5;
pub const TUNNEL_CENTRE: f32 = 3.4;
pub const TERRAIN_SIZE: f32 = 900.0;
const SAMPLES: usize = 400;
const FRAMES: usize = 4096;
const BRIDGE_CLEARANCE: f32 = 8.0;
const BRIDGE_ZONE: f32 = 18.0;
const MIN_TURN_RADIUS: f32 = 11.0;
const MAX_GRADE: f32 = 0.32;
const PUDDLE_COLUMNS: usize = 16;

pub const LAST_PREDEFINED: u32 = 7;
/// Number of the great crossing (8: a circuit drawn at random)
pub const CROSSING: u32 = 9;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Style {
    Plain,
    Hills,
    Mountain,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Loop,
    Hairpins,
    Eight,
    Summit,
    Crossing,
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Centre of the road surface
    pub pos: Vec3,
    pub tangent: Vec3,
    pub heading: Vec3,
    pub left: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct Tunnel {
    pub start: f32,
    pub len: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Peak {
    pub x: f32,
    pub z: f32,
    pub height: f32,
    pub sigma: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum LevelKind {
    #[default]
    Circuit,
    Arena,
}

#[derive(Clone, Debug)]
pub struct LevelSpec {
    /// 1..=7: predefined; 0: random
    pub number: u32,
    pub kind: LevelKind,
    pub seed: u32,
    pub style: Option<Style>,
}

pub struct Track {
    pub spec: LevelSpec,
    pub style: Style,
    pub layout: Layout,
    pub length: f32,
    pub arena: bool,
    pub samples: Vec<Vec3>,
    pub tunnels: Vec<Tunnel>,
    pub bridge: Vec<bool>,
    pub under_bridge: Vec<bool>,
    pub lower_y: Vec<f32>,
    pub peak: Option<Peak>,
    /// The island of the great crossing
    pub land: Option<Crossing>,
    frames: Vec<(Vec3, Vec3)>,
    puddles: Vec<u8>,
    pub puddle_rows: usize,
    grid: SampleGrid,
}

const CELL: f32 = 24.0;
struct SampleGrid {
    cells: Vec<Vec<u16>>,
    columns: i32,
    origin: f32,
}
impl SampleGrid {
    fn new(samples: &[Vec3], size: f32) -> Self {
        let columns = (size / CELL).ceil() as i32 + 8;
        let origin = -(columns as f32 / 2.0) * CELL;
        let mut cells = vec![Vec::new(); (columns * columns) as usize];
        for (i, p) in samples.iter().enumerate() {
            let (cx, cz) = (((p.x - origin) / CELL).floor() as i32, ((p.z - origin) / CELL).floor() as i32);
            if cx >= 0 && cz >= 0 && cx < columns && cz < columns {
                cells[(cz * columns + cx) as usize].push(i as u16);
            }
        }
        Self { cells, columns, origin }
    }
}

pub fn wrap(t: f32) -> f32 {
    let w = t.rem_euclid(1.0);
    if w >= 1.0 { 0.0 } else { w }
}

impl Track {
    pub fn build(spec: LevelSpec) -> Track {
        if spec.kind == LevelKind::Arena || (1..=LAST_PREDEFINED).contains(&spec.number) {
            let (points, style) = predefined(&spec);
            return Self::finish(spec, points, CurveKind::Uniform(0.6), style, Layout::Loop, None, 0)
                .expect("predefined circuits are always valid");
        }
        if spec.number == CROSSING {
            for attempt in 0..40 {
                let (land, points) = Crossing::new(spec.seed, attempt);
                if let Some(track) = Self::finish(spec.clone(), points, CurveKind::Centripetal, Style::Hills, Layout::Crossing, None, attempt) {
                    return track.cross(land);
                }
            }
        }
        let mut rng = Rng::phase(spec.seed, "route");
        let roll = rng.f();
        let style = spec.style.unwrap_or(if roll < 0.3 {
            Style::Plain
        } else if roll < 0.6 {
            Style::Hills
        } else {
            Style::Mountain
        });
        let r = rng.f();
        let layout = if style == Style::Mountain {
            match r {
                r if r < 0.25 => Layout::Loop,
                r if r < 0.45 => Layout::Hairpins,
                r if r < 0.65 => Layout::Eight,
                _ => Layout::Summit,
            }
        } else if r < 0.4 {
            Layout::Loop
        } else if r < 0.7 {
            Layout::Hairpins
        } else {
            Layout::Eight
        };
        // Later attempts are gentler, so a valid circuit is always found
        for attempt in 0..60 {
            let mut rng = Rng::phase(spec.seed, &format!("track{attempt}"));
            let (points, peak) = random_points(&mut rng, style, layout, attempt as f32);
            if let Some(track) =
                Self::finish(spec.clone(), points, CurveKind::Centripetal, style, layout, peak, attempt)
            {
                return track;
            }
        }
        let fallback = LevelSpec { number: 2, ..spec };
        Self::build(fallback)
    }

    fn finish(
        spec: LevelSpec,
        points: Vec<Vec3>,
        kind: CurveKind,
        style: Style,
        layout: Layout,
        peak: Option<Peak>,
        attempt: u32,
    ) -> Option<Track> {
        let mut filtered: Vec<Vec3> = Vec::with_capacity(points.len());
        for p in points {
            if filtered.last().is_none_or(|l| l.distance_squared(p) > 1e-4) {
                filtered.push(p);
            }
        }
        if filtered.len() > 1 && filtered[0].distance_squared(filtered[filtered.len() - 1]) < 1e-4 {
            filtered.pop();
        }
        if filtered.len() < 4 {
            return None;
        }
        let curve = Curve::new(filtered, kind);
        let long = layout == Layout::Crossing;
        let count = if long { (curve.length / 1.5) as usize } else { SAMPLES };
        let samples: Vec<Vec3> = (0..count).map(|i| curve.point(i as f32 / count as f32)).collect();
        let random = kind == CurveKind::Centripetal;
        if random && (self_overlaps(&samples) || min_radius(&samples, curve.length) < MIN_TURN_RADIUS || too_steep(&samples)) {
            return None;
        }
        let lift = Vec3::Y * ROAD_LIFT;
        let entries = if long { FRAMES * 2 } else { FRAMES };
        let frames = (0..entries)
            .map(|i| {
                let t = i as f32 / entries as f32;
                (curve.point(t) + lift, curve.tangent(t))
            })
            .collect();
        let arena = spec.kind == LevelKind::Arena;
        let mut track = Track {
            style,
            layout,
            length: curve.length,
            arena,
            grid: SampleGrid::new(&samples, if long { crossing::SIZE } else { TERRAIN_SIZE }),
            samples,
            tunnels: vec![],
            bridge: vec![false; count],
            under_bridge: vec![false; count],
            lower_y: vec![f32::INFINITY; count],
            peak,
            land: None,
            frames,
            puddles: vec![],
            puddle_rows: 0,
            spec,
        };
        track.find_bridges();
        if !long {
            track.dig_tunnel(&mut Rng::phase(track.spec.seed, &format!("bridges{attempt}")));
        }
        track.pour_puddles(&mut Rng::phase(track.spec.seed, "puddles"));
        Some(track)
    }

    /// Bridges over the rivers of the island, tunnels through its hills
    fn cross(mut self, land: Crossing) -> Track {
        let n = self.samples.len();
        let ground: Vec<f32> = self.samples.iter().map(|p| land.height(p.x, p.z)).collect();
        let over = |i: usize| self.samples[i % n].y - ground[i % n];
        let mut bridge = vec![false; n];
        let mut covered = vec![false; n];
        for i in 0..n {
            for (list, sign, deep, end) in [(&mut bridge, 1.0, 8.0, 2.6), (&mut covered, -1.0, 13.0, 6.0)] {
                // Elsewhere than over a river, the road rests on the land that is raised for it
                let river = sign < 0.0 || over(i) > 17.0 || land.by_a_river(self.samples[i].x, self.samples[i].z);
                if list[i] || over(i) * sign < deep || !river {
                    continue;
                }
                // The whole gap, up to where the land meets the road again
                for way in [1, n - 1] {
                    let mut k = i;
                    for _ in 0..n / 8 {
                        list[k] = true;
                        k = (k + way) % n;
                        if over(k) * sign < end {
                            break;
                        }
                    }
                }
            }
        }
        for i in 0..n {
            if bridge[i] {
                self.bridge[i] = true;
                self.lower_y[i] = self.lower_y[i].min(ground[i] + 0.6);
            }
        }
        let mut i = 0;
        while i < n {
            let start = i;
            while i < n && covered[i] && !bridge[i] {
                i += 1;
            }
            // Never a short one
            if (i - start) as f32 / n as f32 * self.length > 24.0 {
                self.tunnels.push(Tunnel { start: start as f32 / n as f32, len: (i - start) as f32 / n as f32 });
            }
            i += 1;
        }
        self.land = Some(land);
        self
    }

    /// Side of the square map
    pub fn size(&self) -> f32 {
        if self.layout == Layout::Crossing { crossing::SIZE } else { TERRAIN_SIZE }
    }

    /// Height of the road under or around a point, shared between the stretches that pass near it
    pub fn level_around(&self, x: f32, z: f32) -> Option<f32> {
        const REACH: f32 = 50.0;
        let g = &self.grid;
        let cell = |v: f32| ((v - g.origin) / CELL).floor() as i32;
        let (mut sum, mut total) = (0.0, 0.0);
        for cz in cell(z - REACH).max(0)..=cell(z + REACH).min(g.columns - 1) {
            for cx in cell(x - REACH).max(0)..=cell(x + REACH).min(g.columns - 1) {
                for &i in &g.cells[(cz * g.columns + cx) as usize] {
                    let i = i as usize;
                    let p = self.samples[i];
                    let d2 = (p.x - x).powi(2) + (p.z - z).powi(2);
                    let fade = 1.0 - d2 / (REACH * REACH);
                    if fade > 0.0 {
                        let w = (fade / (d2 + 1.0)).powi(2);
                        sum += w * if self.bridge[i] { self.lower_y[i] } else { p.y };
                        total += w;
                    }
                }
            }
        }
        (total > 0.0).then(|| sum / total)
    }

    pub fn frame(&self, t: f32) -> Frame {
        let count = self.frames.len();
        let x = wrap(t) * count as f32;
        let i = x as usize % count;
        let f = x - x.floor();
        let (a, b) = (self.frames[i], self.frames[(i + 1) % count]);
        let tangent = a.1.lerp(b.1, f).normalize_or(Vec3::Z);
        let heading = Vec3::new(tangent.x, 0.0, tangent.z).normalize_or(Vec3::Z);
        Frame { pos: a.0.lerp(b.0, f), tangent, heading, left: left_of(heading) }
    }
    /// A point of the road surface, `lateral` metres left of the centre line
    pub fn road_point(&self, t: f32, lateral: f32) -> Vec3 {
        let f = self.frame(t);
        f.pos + f.left * lateral
    }
    pub fn width(&self) -> f32 {
        if self.arena { ARENA_WIDTH } else { TRACK_WIDTH }
    }
    fn index(&self, t: f32) -> usize {
        let count = self.samples.len();
        (wrap(t) * count as f32).round() as usize % count
    }
    pub fn on_bridge(&self, t: f32) -> bool {
        self.bridge[self.index(t)]
    }
    pub fn in_tunnel(&self, t: f32) -> bool {
        self.tunnels.iter().any(|s| wrap(t - s.start) <= s.len)
    }
    pub fn walled(&self, t: f32) -> bool {
        self.arena || self.in_tunnel(t) || self.on_bridge(t)
    }
    pub fn shoulder(&self, t: f32) -> f32 {
        if self.walled(t) { 0.0 } else { SHOULDER_WIDTH }
    }

    /// Progress of a kart: searched near its last known one, so crossings never confuse it
    pub fn progress(&self, p: Vec3, last: f32) -> f32 {
        let count = self.frames.len();
        let reach = (14.0 / self.length * count as f32).ceil() as i32;
        let start = (wrap(last) * count as f32) as i32;
        let d2 = |i: i32| {
            let q = self.frames[i.rem_euclid(count as i32) as usize].0;
            (q.x - p.x).powi(2) + (q.z - p.z).powi(2)
        };
        let (mut best, mut best_d) = (start, d2(start));
        let step = 4;
        let mut k = -reach;
        while k <= reach {
            let d = d2(start + k);
            if d < best_d {
                best_d = d;
                best = start + k;
            }
            k += step;
        }
        if best_d > 40.0 * 40.0 {
            return self.closest(p.x, p.z).0;
        }
        let coarse = best;
        for k in -(step - 1)..step {
            let d = d2(coarse + k);
            if d < best_d {
                best_d = d;
                best = coarse + k;
            }
        }
        // Between two table entries: projected on the segment
        let i = best.rem_euclid(count as i32) as usize;
        let (c, tangent) = self.frames[i];
        let h = Vec3::new(tangent.x, 0.0, tangent.z).normalize_or(Vec3::Z);
        let along = (p.x - c.x) * h.x + (p.z - c.z) * h.z;
        let cell = self.length / count as f32;
        wrap(i as f32 / count as f32 + (along / cell).clamp(-0.6, 0.6) / count as f32)
    }

    /// Closest sample of the centre line on the horizontal plane: (t, distance)
    pub fn closest(&self, x: f32, z: f32) -> (f32, f32) {
        let g = &self.grid;
        let (cx, cz) = (((x - g.origin) / CELL).floor() as i32, ((z - g.origin) / CELL).floor() as i32);
        let (mut best, mut best_d) = (0usize, f32::INFINITY);
        for r in 0..=if self.land.is_some() { 24 } else { 5i32 } {
            for dz in -r..=r {
                let row = cz + dz;
                if row < 0 || row >= g.columns {
                    continue;
                }
                let step = if dz.abs() == r { 1 } else { (2 * r).max(1) };
                let mut dx = -r;
                while dx <= r {
                    let col = cx + dx;
                    dx += step;
                    if col < 0 || col >= g.columns {
                        continue;
                    }
                    for &i in &g.cells[(row * g.columns + col) as usize] {
                        let p = self.samples[i as usize];
                        let d = (p.x - x).powi(2) + (p.z - z).powi(2);
                        if d < best_d {
                            best_d = d;
                            best = i as usize;
                        }
                    }
                }
            }
            if best_d <= (r as f32 * CELL).powi(2) {
                break;
            }
        }
        if best_d == f32::INFINITY {
            for (i, p) in self.samples.iter().enumerate() {
                let d = (p.x - x).powi(2) + (p.z - z).powi(2);
                if d < best_d {
                    best_d = d;
                    best = i;
                }
            }
        }
        (best as f32 / self.samples.len() as f32, best_d.sqrt())
    }

    /// Position on the road of any point of the map: (t, signed lateral offset)
    pub fn locate(&self, x: f32, z: f32) -> (f32, f32) {
        let (t, _) = self.closest(x, z);
        let f = self.frame(t);
        let along = (x - f.pos.x) * f.heading.x + (z - f.pos.z) * f.heading.z;
        let t = wrap(t + along.clamp(-3.0, 3.0) / self.length);
        let f = self.frame(t);
        (t, (x - f.pos.x) * f.left.x + (z - f.pos.z) * f.left.z)
    }

    fn find_bridges(&mut self) {
        let count = self.samples.len();
        let min_separation = (count as f32 * 0.06).ceil() as usize;
        for i in 0..count {
            let a = self.samples[i];
            for j in 0..count {
                let along = i.abs_diff(j).min(count - i.abs_diff(j));
                let b = self.samples[j];
                if along < min_separation || b.y > a.y - BRIDGE_CLEARANCE + 0.5 {
                    continue;
                }
                if (a.x - b.x).powi(2) + (a.z - b.z).powi(2) > BRIDGE_ZONE * BRIDGE_ZONE {
                    continue;
                }
                self.bridge[i] = true;
                self.under_bridge[j] = true;
                self.lower_y[i] = self.lower_y[i].min(b.y);
            }
        }
    }

    fn dig_tunnel(&mut self, rng: &mut Rng) {
        if self.arena {
            return;
        }
        for _ in 0..60 {
            let len = rng.range(1.0 / 7.0, 1.0 / 4.0);
            let start = rng.f();
            let clear = (0..=40).all(|s| {
                let t = wrap(start + s as f32 / 40.0 * len);
                let i = self.index(t);
                !(t > 0.88 || t < 0.06 || self.bridge[i] || self.under_bridge[i])
            });
            if clear {
                self.tunnels.push(Tunnel { start, len });
                return;
            }
        }
    }

    fn pour_puddles(&mut self, rng: &mut Rng) {
        let rows = ((self.length / 2.0).ceil() as usize).min(8192);
        let cell = self.length / rows as f32;
        let mut data = vec![0u8; PUDDLE_COLUMNS * rows];
        for _ in 0..(self.length / 28.0).round() as usize {
            let row = rng.f() * rows as f32;
            let across = if rng.chance(0.65) {
                (if rng.chance(0.5) { 0.14 } else { 0.86 }) + rng.centered() * 0.1
            } else {
                rng.range(0.3, 0.7)
            };
            let col = across * PUDDLE_COLUMNS as f32;
            let reach = rng.range(1.5, 5.0) / cell;
            let spread = rng.range(0.07, 0.17) * PUDDLE_COLUMNS as f32;
            for r in (row - reach).floor() as i32..=(row + reach).ceil() as i32 {
                let rr = r.rem_euclid(rows as i32) as usize;
                let first = (col - spread).floor().max(0.0) as usize;
                let last = ((col + spread).ceil() as usize).min(PUDDLE_COLUMNS - 1);
                for c in first..=last {
                    let d = ((r as f32 + 0.5 - row) / reach).hypot((c as f32 + 0.5 - col) / spread);
                    let v = (255.0 * ((1.0 - d) * 2.2).clamp(0.0, 1.0)) as u8;
                    let k = rr * PUDDLE_COLUMNS + c;
                    data[k] = data[k].max(v);
                }
            }
        }
        self.puddle_rows = rows;
        self.puddles = data;
    }
    pub fn min_radius(&self) -> f32 {
        min_radius(&self.samples, self.length)
    }
    pub fn puddle_map(&self) -> (&[u8], usize, usize) {
        (&self.puddles, PUDDLE_COLUMNS, self.puddle_rows)
    }
    pub fn puddle(&self, t: f32, lateral: f32) -> f32 {
        let u = 0.5 - lateral / self.width();
        if !(0.0..=1.0).contains(&u) {
            return 0.0;
        }
        let c = ((u * PUDDLE_COLUMNS as f32) as usize).min(PUDDLE_COLUMNS - 1);
        let r = (wrap(t) * self.puddle_rows as f32) as usize % self.puddle_rows;
        self.puddles[r * PUDDLE_COLUMNS + c] as f32 / 255.0
    }

    /// Height of the embankment at a distance `edge` beyond the road edge (None: none there)
    pub fn embankment(&self, t: f32, edge: f32) -> Option<f32> {
        let shoulder = self.shoulder(t);
        if shoulder <= 0.0 || edge < 0.0 {
            return None;
        }
        let top = self.frame(t).pos.y - 0.04;
        if edge <= shoulder {
            return Some(top - SHOULDER_DROP * edge / shoulder);
        }
        let f = (edge - shoulder) / BANK_REACH;
        (f <= 1.0).then(|| top - SHOULDER_DROP - BANK_DROP * bank_profile(f))
    }
}
/// Rounded at the top, straight, then easing out at the foot
pub fn bank_profile(f: f32) -> f32 {
    0.35 * f + 0.65 * smoothstep(0.0, 1.0, f)
}

fn self_overlaps(s: &[Vec3]) -> bool {
    let n = s.len();
    let gap = TRACK_WIDTH * 2.4;
    let window = (n as f32 * 0.08).ceil() as usize;
    (0..n).step_by(2).any(|i| {
        (i + window..n).step_by(2).any(|j| {
            n - (j - i) >= window
                && (s[i].x - s[j].x).powi(2) + (s[i].z - s[j].z).powi(2) < gap * gap
                && (s[i].y - s[j].y).abs() < BRIDGE_CLEARANCE
        })
    })
}
/// Smallest turning radius: circle through three samples a few metres apart
fn min_radius(s: &[Vec3], length: f32) -> f32 {
    let n = s.len();
    let k = ((n as f32 * 4.0 / length).round() as usize).max(2);
    (0..n)
        .map(|i| {
            let (a, b, c) = (s[(i + n - k) % n], s[i], s[(i + k) % n]);
            let d = |p: Vec3, q: Vec3| (p.x - q.x).hypot(p.z - q.z);
            let area2 = ((b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z)).abs();
            d(a, b) * d(b, c) * d(c, a) / (2.0 * area2).max(1e-6)
        })
        .fold(f32::INFINITY, f32::min)
}
fn too_steep(s: &[Vec3]) -> bool {
    let n = s.len();
    (0..n).any(|i| {
        let (a, b) = (s[i], s[(i + 1) % n]);
        let run = (b.x - a.x).hypot(b.z - a.z);
        run > 1e-3 && (b.y - a.y).abs() / run > MAX_GRADE
    })
}

// --- Predefined circuits ---
fn predefined(spec: &LevelSpec) -> (Vec<Vec3>, Style) {
    let v = Vec3::new;
    let around = |count: usize, f: &dyn Fn(f32) -> Vec3| -> Vec<Vec3> {
        (0..count).map(|i| f(i as f32 / count as f32 * TAU)).collect()
    };
    if spec.kind == LevelKind::Arena {
        return (around(14, &|a| v(a.cos() * 34.0 * 1.5, 0.0, a.sin() * 26.0 * 1.5)), Style::Plain);
    }
    let mut points = match spec.number {
        1 => {
            // Rounded rectangle, starting in the middle of a straight, with a rise on the far side
            let points = [
                (0.0, -50.0, 0.0),
                (0.0, -76.0, 0.0),
                (7.0, -93.0, 1.5),
                (24.0, -100.0, 3.5),
                (40.0, -100.0, 5.0),
                (57.0, -93.0, 5.0),
                (64.0, -76.0, 3.5),
                (64.0, -50.0, 1.0),
                (64.0, -24.0, 0.0),
                (57.0, -7.0, 0.0),
                (40.0, 0.0, 0.0),
                (24.0, 0.0, 0.0),
                (7.0, -7.0, 0.0),
                (0.0, -24.0, 0.0),
            ];
            points.into_iter().map(|(x, z, y)| v(x, y, z)).collect()
        }
        2 => around(16, &|a| v(a.cos() * 50.0, (a * 2.0).sin() * 5.0, a.sin() * 70.0)),
        // 3 to 5: a bay or a heart shape. The start is on the straight opposite the hairpin
        3 => {
            let (s, h) = (50.0, 6.0);
            vec![
                v(0.0, 0.0, s * 1.3),
                v(s * 0.5, 0.0, s * 1.2),
                v(s * 0.84, 0.0, s * 0.72),
                v(s * 0.68, 0.4, s * 0.36),
                v(s * 0.44, 1.0, s * 0.14),
                v(s * 0.44, 1.8, -s * 0.18),
                v(s * 0.68, h / 2.0, -s * 0.42),
                v(s * 0.84, h * 0.75, -s * 0.8),
                v(s * 0.45, h, -s * 1.25),
                v(-s * 0.45, h, -s * 1.25),
                v(-s * 0.85, h / 2.0, -s * 0.55),
                v(-s * 0.85, 0.0, s * 0.5),
                v(-s * 0.5, 0.0, s * 1.2),
            ]
        }
        4 => {
            let s = 60.0;
            vec![
                v(0.0, 0.0, s * 1.05),
                v(s * 0.55, 0.0, s),
                v(s * 1.2, 0.0, s * 0.5),
                v(s * 1.45, 0.0, -s * 0.5),
                v(s * 1.2, 0.0, -s * 1.3),
                v(s * 0.72, 0.0, -s * 1.45),
                v(s * 0.36, 0.0, -s),
                v(s * 0.26, 0.0, -s * 0.4),
                v(0.0, 0.0, -s * 0.12),
                v(-s * 0.26, 0.0, -s * 0.4),
                v(-s * 0.36, 0.0, -s),
                v(-s * 0.72, 0.0, -s * 1.45),
                v(-s * 1.2, 0.0, -s * 1.3),
                v(-s * 1.45, 0.0, -s * 0.5),
                v(-s * 1.2, 0.0, s * 0.5),
                v(-s * 0.55, 0.0, s),
            ]
        }
        5 => {
            let s = 55.0;
            vec![
                v(0.0, 0.0, s * 1.2),
                v(-s * 0.62, 0.0, s * 0.98),
                v(-s * 1.18, 0.0, s * 0.25),
                v(-s * 1.15, 0.0, -s * 0.45),
                v(-s * 0.72, 0.0, -s * 0.85),
                v(-s * 0.34, 0.0, -s * 0.52),
                v(0.0, 0.0, -s * 0.2),
                v(s * 0.34, 0.0, -s * 0.52),
                v(s * 0.72, 0.0, -s * 0.85),
                v(s * 1.15, 0.0, -s * 0.45),
                v(s * 1.18, 0.0, s * 0.25),
                v(s * 0.62, 0.0, s * 0.98),
            ]
        }
        6 => around(20, &|a| {
            let r = 62.0 + 14.0 * (3.0 * a + 0.5).sin();
            let y = (3.0 + 32.0 * (0.5 - 0.5 * a.cos()).powf(1.3) + 3.0 * (4.0 * a).sin()).max(2.0);
            v(a.cos() * r * 1.15, y, a.sin() * r)
        }),
        _ => around(24, &|a| {
            let r = 58.0 + 10.0 * (2.0 * a).sin();
            v(a.cos() * r, 17.0 - 15.0 * (3.0 * a).cos(), a.sin() * r * 1.2)
        }),
    };
    if spec.number >= 6 {
        let offset = v(points[0].x, 0.0, points[0].z);
        points.iter_mut().for_each(|p| *p -= offset);
    }
    // The original layouts are small for the kart speed: widened, heights unchanged
    for p in &mut points {
        p.x *= 1.5;
        p.z *= 1.5;
    }
    (points, if spec.number >= 6 { Style::Mountain } else { Style::Plain })
}

// --- Random circuits ---
struct Harmonic {
    k: f32,
    amp: f32,
    phase: f32,
}
struct Finger {
    at: f32,
    inward: bool,
    rho: f32,
    depth: f32,
    r0: f32,
    window: f32,
}

fn random_points(rng: &mut Rng, style: Style, layout: Layout, attempt: f32) -> (Vec<Vec3>, Option<Peak>) {
    let mountain = style == Style::Mountain;
    let twist = rng.f() * (1.0 - attempt / 25.0).max(0.15);
    let base_radius = (if mountain { 90.0 } else { 78.0 }) + rng.f() * 40.0 + twist * 25.0;
    let stretch = rng.range(0.7, 1.3);
    let mut harmonics: Vec<Harmonic> = (0..1 + (twist * 2.0).round() as usize)
        .map(|_| Harmonic {
            k: 2.0 + (rng.f() * (2.0 + twist * 4.0)).floor(),
            amp: rng.range(0.08, 0.28) * (0.4 + twist),
            phase: rng.f() * TAU,
        })
        .collect();
    if layout == Layout::Loop {
        let strength = (1.0 - attempt / 28.0).max(0.35);
        harmonics = (0..2 + rng.below(2))
            .map(|_| Harmonic {
                k: 3.0 + rng.below(5) as f32,
                amp: rng.range(0.1, 0.22) * strength,
                phase: rng.f() * TAU,
            })
            .collect();
    }
    let (phase, phase2) = (rng.f() * TAU, rng.f() * TAU);
    let waves = 1.0 + rng.below(3) as f32;
    let gentle = (1.0 - attempt / 30.0).max(0.5);
    let height = gentle
        * match style {
            Style::Plain => rng.range(2.0, 6.0),
            Style::Hills => rng.range(6.0, 13.0),
            Style::Mountain => rng.range(22.0, 36.0),
        };
    let mut peak = None;
    let mut points: Vec<Vec3> = match layout {
        Layout::Eight => {
            let (a, b) = (rng.range(105.0, 140.0) * stretch, rng.range(55.0, 80.0));
            let h = BRIDGE_CLEARANCE / 2.0 + 1.0 + rng.f() * if mountain { 8.0 } else { 3.0 };
            let base = h + 1.0 + if mountain { height * 0.4 } else { 0.0 };
            (0..36)
                .map(|i| {
                    let t = PI / 2.0 + i as f32 / 36.0 * TAU;
                    let wobble: f32 =
                        1.0 + harmonics.iter().map(|w| w.amp * 0.25 * (w.k * t + w.phase).sin()).sum::<f32>();
                    Vec3::new(t.sin() * a * wobble, base + h * t.cos(), (2.0 * t).sin() * b * wobble)
                })
                .collect()
        }
        Layout::Summit => {
            let r0 = rng.range(125.0, 155.0);
            let sigma = r0 * 0.62;
            let top = rng.range(40.0, 58.0) * gentle;
            peak = Some(Peak { x: 0.0, z: 0.0, height: top, sigma });
            let radius = |a: f32| {
                let mut r = r0 * (0.32 + 0.68 * (0.5 + 0.5 * a.cos()));
                for w in &harmonics {
                    r *= 1.0 + w.amp * 0.15 * (w.k * a + w.phase).sin();
                }
                r
            };
            radial_loop(34, &radius, vec![], &|x, z| {
                Vec3::new(x, 1.7 + top * (-(x * x + z * z) / (sigma * sigma)).exp(), z)
            })
        }
        Layout::Loop | Layout::Hairpins | Layout::Crossing => {
            let hairpins = layout == Layout::Hairpins;
            let mut fingers = vec![];
            if hairpins {
                let n = 2 + rng.below(2);
                for f in 0..n {
                    fingers.push(Finger {
                        at: (f as f32 + rng.range(0.35, 0.65)) / n as f32 * TAU,
                        inward: rng.chance(0.7),
                        rho: rng.range(15.0, 18.0),
                        depth: rng.range(35.0, 60.0) * gentle,
                        r0: 0.0,
                        window: 0.0,
                    });
                }
            }
            let loop_stretch = if hairpins { 1.0 } else { stretch };
            let softness = if hairpins { 0.4 } else { 1.0 };
            let size = base_radius * if hairpins { 1.0 } else { 1.25 };
            let radius = |a: f32| {
                let shape =
                    1.0 + harmonics.iter().map(|w| w.amp * softness * (w.k * a + w.phase).sin()).sum::<f32>();
                size * shape.max(0.35)
            };
            let elevation = |a: f32| match style {
                Style::Plain => ((a * 2.0 + phase).sin() * height).max(0.0),
                Style::Hills => 2.0 + height * (0.5 + 0.5 * (a * 2.0 + phase).sin()),
                Style::Mountain => {
                    2.0 + height * (0.5 + 0.5 * (a * waves + phase).sin()).powf(1.3)
                        + 4.0 * (0.5 + 0.5 * (a * 5.0 + phase2).sin())
                }
            };
            radial_loop(if hairpins { 30 } else { 40 }, &radius, fingers, &|x, z| {
                Vec3::new(x * loop_stretch, elevation(z.atan2(x)), z)
            })
        }
    };
    let offset = Vec3::new(points[0].x, 0.0, points[0].z);
    points.iter_mut().for_each(|p| *p -= offset);
    if let Some(p) = &mut peak {
        p.x -= offset.x;
        p.z -= offset.z;
    }
    (points, peak)
}

/// A loop given by a radius per angle (never crosses itself), with optional hairpin "fingers": two parallel legs
/// joined by a half circle, connected to the loop by rounded fillets. Points in driving order.
fn radial_loop(
    count: usize,
    radius: &dyn Fn(f32) -> f32,
    mut fingers: Vec<Finger>,
    make: &dyn Fn(f32, f32) -> Vec3,
) -> Vec<Vec3> {
    const FILLET: f32 = 20.0;
    type P = (f32, f32);
    let add = |p: P, v: P, k: f32| (p.0 + v.0 * k, p.1 + v.1 * k);
    let angular = |a: f32, b: f32| (a - b).sin().atan2((a - b).cos()).abs();
    let mut entries: Vec<(f32, Vec3)> = vec![];
    for f in &mut fingers {
        f.r0 = radius(f.at);
        f.depth = if f.inward { f.depth.min(f.r0 - f.rho - 28.0) } else { f.depth.min(330.0 - f.r0 - f.rho) };
        f.window = (f.rho + FILLET + 6.0) / f.r0;
    }
    fingers.retain(|f| f.depth > FILLET + 10.0);
    for i in 0..count {
        let a = i as f32 / count as f32 * TAU;
        if fingers.iter().any(|f| angular(a, f.at) < f.window) {
            continue;
        }
        let r = radius(a);
        entries.push((a, make(a.cos() * r, a.sin() * r)));
    }
    let loop_point = |a: f32| -> P {
        let r = radius(a);
        (a.cos() * r, a.sin() * r)
    };
    let loop_tangent = |a: f32| -> P {
        let (p0, p1) = (loop_point(a - 0.01), loop_point(a + 0.01));
        let l = (p1.0 - p0.0).hypot(p1.1 - p0.1);
        ((p1.0 - p0.0) / l, (p1.1 - p0.1) / l)
    };
    let bezier = |p0: P, d0: P, p3: P, d3: P| -> Vec<P> {
        let (p1, p2) = (add(p0, d0, FILLET * 0.6), add(p3, d3, -FILLET * 0.6));
        (0..=4)
            .map(|q| {
                let t = q as f32 / 4.0;
                let u = 1.0 - t;
                let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                (
                    w[0] * p0.0 + w[1] * p1.0 + w[2] * p2.0 + w[3] * p3.0,
                    w[0] * p0.1 + w[1] * p1.1 + w[2] * p2.1 + w[3] * p3.1,
                )
            })
            .collect()
    };
    for f in &fingers {
        let dir = (f.at.cos(), f.at.sin());
        let perp = (-f.at.sin(), f.at.cos());
        let s = if f.inward { -1.0 } else { 1.0 };
        let leg = (dir.0 * s, dir.1 * s);
        let corner_in = add(add((0.0, 0.0), dir, f.r0), perp, -f.rho);
        let corner_out = add(add((0.0, 0.0), dir, f.r0), perp, f.rho);
        let mut path: Vec<P> = vec![];
        let entry = f.at - (f.rho + FILLET) / f.r0;
        let mut join = bezier(loop_point(entry), loop_tangent(entry), add(corner_in, leg, FILLET), leg);
        join.pop();
        path.extend(join);
        let leg_len = f.depth - FILLET;
        let steps = (leg_len / 10.0).ceil().max(1.0) as usize;
        for k in 0..=steps {
            path.push(add(corner_in, leg, FILLET + leg_len * k as f32 / steps as f32));
        }
        let tip = add((0.0, 0.0), dir, f.r0 + s * f.depth);
        for j in 1..10 {
            let phi = j as f32 / 10.0 * PI;
            path.push(add(add(tip, leg, f.rho * phi.sin()), perp, -f.rho * phi.cos()));
        }
        for k in (0..=steps).rev() {
            path.push(add(corner_out, leg, FILLET + leg_len * k as f32 / steps as f32));
        }
        let exit = f.at + (f.rho + FILLET) / f.r0;
        let back = (-leg.0, -leg.1);
        path.extend(bezier(add(corner_out, leg, FILLET), back, loop_point(exit), loop_tangent(exit)).into_iter().skip(1));
        let n = (path.len() - 1) as f32;
        for (i, q) in path.into_iter().enumerate() {
            entries.push((f.at - f.window * 0.95 + i as f32 / n * f.window * 1.9, make(q.0, q.1)));
        }
    }
    entries.sort_by(|a, b| a.0.rem_euclid(TAU).total_cmp(&b.0.rem_euclid(TAU)));
    entries.into_iter().map(|e| e.1).collect()
}
