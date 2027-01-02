//! The circuit: predefined and random layouts, road frame, tunnels, bridges, puddles.
use super::crossing::{self, Crossing};
use super::curve::{Curve, CurveKind, left_of};
use super::noise::smoothstep;
use super::rng::Rng;
use super::scenery::Scenery;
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
/// Metres after the mouth of a tunnel where its road begins to dry, and where it is dry
pub const DRY_FROM: (f32, f32) = (5.0, 30.0);
/// Metres before the way out where the road is as outside again, and where it was still dry
pub const DRY_UNTIL: (f32, f32) = (3.0, 20.0);
/// Share of the slipperiness that stays in the heart of a tunnel
pub const DAMP: f32 = 0.2;
/// Width of the pavement along the streets of a village, and how far the land stays level with it
pub const PAVEMENT: f32 = 2.2;
pub const STREET_REACH: f32 = 34.0;
/// The land lies this far under the road surface along a street
pub const STREET_DROP: f32 = 0.45;
/// The land climbs to the level of a street over this many metres at each end
const STREET_RAMP: f32 = 16.0;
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

/// A stretch cut into the side of a mountain: a wall of rock on one side (+1 left), a crash barrier on the other
#[derive(Clone, Copy, Debug)]
pub struct Cliff {
    pub start: f32,
    pub len: f32,
    pub side: f32,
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

impl LevelSpec {
    /// Seed of what is only seen: houses, trees, summits. Each circuit has its own, even when they share the seed of their rules
    pub fn look(&self) -> u32 {
        self.seed.wrapping_add(self.number.wrapping_mul(7919))
    }
}

pub struct Track {
    pub spec: LevelSpec,
    pub style: Style,
    pub layout: Layout,
    pub length: f32,
    pub arena: bool,
    pub samples: Vec<Vec3>,
    pub tunnels: Vec<Tunnel>,
    /// Stretches lined with houses, where the land comes up to the road
    pub streets: Vec<Tunnel>,
    pub cliffs: Vec<Cliff>,
    /// What the road goes through, one stretch after the other
    pub scenery: Scenery,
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
            streets: vec![],
            cliffs: vec![],
            scenery: Scenery::default(),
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
            track.lay_street();
            track.cut_cliffs();
            track.scenery = Scenery::lay(&track);
        }
        track.pour_puddles(&mut Rng::phase(track.spec.seed, "puddles"));
        Some(track)
    }

    /// Bridges over the rivers of the island, tunnels through its hills
    fn cross(mut self, mut land: Crossing) -> Track {
        let n = self.samples.len();
        land.carve_corniche(&self.samples);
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
        // The streets of the towns and villages
        let places: Vec<_> = land.places().collect();
        let built = |i: usize| {
            let p = self.samples[i % n];
            places.iter().any(|o| (p.x - o.at.x).hypot(p.z - o.at.y) < o.radius * 0.9)
        };
        let good: Vec<bool> = (0..n).map(|i| built(i) && self.fit_for_street(i, 0.13)).collect();
        if let Some(first) = good.iter().position(|g| !g) {
            let mut i = 0;
            while i < n {
                let start = i;
                while i < n && good[(first + i) % n] {
                    i += 1;
                }
                if (i - start) as f32 / n as f32 * self.length > 60.0 {
                    self.streets.push(Tunnel { start: wrap((first + start) as f32 / n as f32), len: (i - start) as f32 / n as f32 });
                }
                i += 1;
            }
        }
        // Where the road climbs the massif, it is cut into the rock, on the side of the summit
        let high: Vec<bool> = (0..n).map(|i| (self.samples[i].y > 26.0 || land.corniche_at(self.samples[i].x, self.samples[i].z) > 0.8) && self.fit_for_cliff(i)).collect();
        let mut i = 0;
        while i < n {
            let start = i;
            while i < n && high[i] && ((i - start) as f32 / n as f32 * self.length) < 210.0 {
                i += 1;
            }
            let metres = (i - start) as f32 / n as f32 * self.length;
            if metres > 70.0 {
                let f = self.frame((start + i) as f32 / 2.0 / n as f32);
                let at = |d: f32| land.height(f.pos.x + f.left.x * d, f.pos.z + f.left.z * d);
                let side = if at(28.0) >= at(-28.0) { 1.0 } else { -1.0 };
                self.cliffs.push(Cliff { start: start as f32 / n as f32, len: (i - start) as f32 / n as f32, side });
                i += (45.0 / self.length * n as f32) as usize;
            }
            i += 1;
        }
        self.land = Some(land);
        self.scenery = Scenery::lay(&self);
        self
    }

    fn fit_for_cliff(&self, i: usize) -> bool {
        let n = self.samples.len();
        let t = (i % n) as f32 / n as f32;
        let margin = 14.0 / self.length;
        let metres = t * self.length;
        metres > 60.0
            && metres < self.length - 40.0
            && !self.under_bridge[i % n]
            && [-margin, 0.0, margin].iter().all(|d| !self.walled(t + d) && self.street_level(t + d) <= 0.0)
    }

    /// Circuits in the hills and the mountains have some of their stretches cut into the rock
    fn cut_cliffs(&mut self) {
        let wanted = match self.style {
            _ if self.arena => return,
            Style::Mountain => 3,
            Style::Hills => 2,
            Style::Plain => 1,
        };
        let n = self.samples.len();
        let good: Vec<bool> = (0..n).map(|i| self.fit_for_cliff(i)).collect();
        let mut taken = vec![false; n];
        for metres in [170.0, 120.0, 80.0, 58.0f32] {
            let count = (metres / self.length * n as f32) as usize;
            let gap = (40.0 / self.length * n as f32) as usize;
            for start in (0..n.saturating_sub(count)).step_by(6) {
                if self.cliffs.len() >= wanted {
                    return;
                }
                if !(start..=start + count).all(|i| good[i % n] && !taken[i % n]) {
                    continue;
                }
                // The side on which no other stretch comes near
                let free = |side: f32| {
                    (start..=start + count).step_by(5).all(|i| {
                        let f = self.frame(i as f32 / n as f32);
                        (0..n).step_by(3).all(|j| {
                            let along = (i % n).abs_diff(j);
                            let to = self.samples[j] - f.pos;
                            along.min(n - along) as f32 / n as f32 * self.length < 40.0
                                || to.x.hypot(to.z) > 52.0
                                || (to.x * f.left.x + to.z * f.left.z) * side < 0.0
                        })
                    })
                };
                // Rather on the outside of the bends, where it is seen coming
                let turn = self.frame(start as f32 / n as f32).heading.cross(self.frame((start + count) as f32 / n as f32).heading).y;
                let first = if turn > 0.0 { -1.0 } else { 1.0 };
                let Some(side) = [first, -first].into_iter().find(|s| free(*s)) else { continue };
                self.cliffs.push(Cliff { start: start as f32 / n as f32, len: count as f32 / n as f32, side });
                for i in start.saturating_sub(gap)..=start + count + gap {
                    taken[i % n] = true;
                }
            }
        }
    }

    /// How high the wall of rock stands here, 0..1, and on which side
    pub fn cliff(&self, t: f32) -> (f32, f32) {
        for c in &self.cliffs {
            let along = wrap(t - c.start);
            if along <= c.len {
                return (smoothstep(0.0, 22.0, along.min(c.len - along) * self.length), c.side);
            }
        }
        (0.0, 0.0)
    }

    /// Neither bridge nor tunnel nearby, no steep climb, not at the start line
    fn fit_for_street(&self, i: usize, grade: f32) -> bool {
        let n = self.samples.len();
        let i = i % n;
        let t = i as f32 / n as f32;
        let metres = t * self.length;
        let margin = 12.0 / self.length;
        let (a, b) = (self.samples[i], self.samples[(i + 1) % n]);
        metres > 72.0
            && metres < self.length - 46.0
            && !self.under_bridge[i]
            && [-margin, 0.0, margin].iter().all(|d| !self.walled(t + d))
            && (b.y - a.y).abs() <= grade * (b.x - a.x).hypot(b.z - a.z)
    }

    /// One street per circuit: gentle, not too straight, with room for houses on both sides
    fn lay_street(&mut self) {
        if self.arena {
            return;
        }
        let n = self.samples.len();
        let mut best: Option<(f32, usize, usize)> = None;
        // The longest and flattest first; the mountain circuits have to make do with a slope
        for (metres, grade) in [(190.0, 0.1), (150.0, 0.1), (115.0, 0.12), (85.0, 0.13), (110.0, 0.18), (80.0, 0.2), (66.0f32, 0.23)] {
            let good: Vec<bool> = (0..n).map(|i| self.fit_for_street(i, grade)).collect();
            let count = (metres / self.length * n as f32) as usize;
            for start in (0..n).step_by(4) {
                if !(start..=start + count).all(|i| good[i % n]) {
                    continue;
                }
                // Room: how close the rest of the circuit comes
                let room = (start..=start + count)
                    .step_by(4)
                    .map(|i| {
                        let p = self.samples[i % n];
                        (0..n)
                            .step_by(3)
                            .filter(|&j| {
                                let along = (i % n).abs_diff(j);
                                along.min(n - along) as f32 / n as f32 * self.length > 75.0
                            })
                            .map(|j| (self.samples[j].x - p.x).hypot(self.samples[j].z - p.z))
                            .fold(f32::MAX, f32::min)
                    })
                    .fold(f32::MAX, f32::min);
                if room < 40.0 {
                    continue;
                }
                let heading = |i: usize| self.frame(i as f32 / n as f32).heading;
                let bend: f32 = (start..start + count).step_by(4).map(|i| heading(i).angle_between(heading(i + 4))).sum();
                let score = room.min(80.0) * 0.02 - (bend - 0.9).abs();
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, start, count));
                }
            }
            if best.is_some() {
                break;
            }
        }
        if let Some((_, start, count)) = best {
            self.streets.push(Tunnel { start: start as f32 / n as f32, len: count as f32 / n as f32 });
        }
    }

    /// Along a street: how much the land has come up to the road, 0..1 (the houses stand where it is 1)
    pub fn street_level(&self, t: f32) -> f32 {
        self.streets
            .iter()
            .map(|s| {
                let along = wrap(t - s.start);
                if along > s.len { 0.0 } else { smoothstep(0.0, STREET_RAMP, along.min(s.len - along) * self.length) }
            })
            .fold(0.0, f32::max)
    }
    pub fn on_street(&self, t: f32) -> bool {
        !self.streets.is_empty() && self.street_level(t) >= 0.999
    }
    /// Metres beyond the edge of the road where something solid holds the karts in, if anything does
    pub fn barrier(&self, t: f32) -> Option<f32> {
        if self.walled(t) {
            Some(0.0)
        } else if self.on_street(t) {
            Some(PAVEMENT)
        } else if self.cliff(t).0 > 0.0 || self.coastal(t) {
            Some(SHOULDER_WIDTH + 0.2)
        } else {
            None
        }
    }

    /// Along the sea, with a low wall above the water
    pub fn coastal(&self, t: f32) -> bool {
        self.land.as_ref().is_some_and(|l| {
            let p = self.samples[self.index(t) % self.samples.len()];
            l.corniche_at(p.x, p.z) >= 0.55
        })
    }

    /// Side of the square map
    pub fn size(&self) -> f32 {
        if self.layout == Layout::Crossing { crossing::SIZE } else { TERRAIN_SIZE }
    }

    /// Height of the road under or around a point, shared between the stretches that pass near it
    pub fn level_around(&self, x: f32, z: f32) -> Option<f32> {
        self.around(x, z).map(|a| a[0])
    }
    /// The same, with how much of a street it is, and how much of a cliff
    pub fn around(&self, x: f32, z: f32) -> Option<[f32; 3]> {
        const REACH: f32 = 50.0;
        let g = &self.grid;
        let cell = |v: f32| ((v - g.origin) / CELL).floor() as i32;
        let (mut sum, mut total, mut street, mut rock) = (0.0, 0.0, 0.0, 0.0);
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
                        if !self.streets.is_empty() {
                            street += w * self.street_level(i as f32 / self.samples.len() as f32);
                        }
                        if !self.cliffs.is_empty() {
                            let t = i as f32 / self.samples.len() as f32;
                            let (level, side) = self.cliff(t);
                            if level > 0.0 {
                                let left = self.frame(t).left;
                                if ((x - p.x) * left.x + (z - p.z) * left.z) * side > 0.0 {
                                    rock += w * level;
                                }
                            }
                        }
                    }
                }
            }
        }
        (total > 0.0).then(|| [sum / total, street / total, rock / total])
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
    /// How dry the road is: 0 under the sky, 1 in the heart of a tunnel. The wheels carry rain and snow
    /// through the mouth, then the road dries; before the way out the weather has blown in again.
    pub fn dry(&self, t: f32) -> f32 {
        self.tunnels
            .iter()
            .map(|s| (wrap(t - s.start), s.len))
            .filter(|(into, len)| into <= len)
            .map(|(into, len)| {
                // A short tunnel dries sooner, or it would never be dry
                let scale = (len * self.length / 70.0).min(1.0);
                smoothstep(DRY_FROM.0 * scale, DRY_FROM.1 * scale, into * self.length) * smoothstep(DRY_UNTIL.0 * scale, DRY_UNTIL.1 * scale, (len - into) * self.length)
            })
            .fold(0.0, f32::max)
    }
    /// What is left of the slipperiness of the weather at a place
    pub fn exposed(&self, t: f32) -> f32 {
        1.0 - (1.0 - DAMP) * self.dry(t)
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
        if self.on_street(t) {
            return (edge <= PAVEMENT).then_some(top);
        }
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
