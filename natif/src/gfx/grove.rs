//! What makes a wood out of trees: old oaks with their roots and boughs, ferns, and the shade under the crowns.

use super::shape::Shape;
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use bevy::math::FloatExt;
use bevy::prelude::*;
use std::f32::consts::TAU;

/// How much of the sky the crowns hide, on a grid over the land
pub struct Canopy {
    size: f32,
    n: usize,
    cover: Vec<u8>,
}
const CELL: f32 = 2.0;

impl Canopy {
    pub fn new(size: f32) -> Self {
        let n = (size / CELL).ceil() as usize + 1;
        Self { size, n, cover: vec![0; n * n] }
    }
    pub fn add(&mut self, at: Vec3, radius: f32, strength: f32) {
        let (cx, cz) = ((at.x + self.size / 2.0) / CELL, (at.z + self.size / 2.0) / CELL);
        let r = radius / CELL;
        for j in (cz - r).floor().max(0.0) as usize..=((cz + r).ceil().max(0.0) as usize).min(self.n - 1) {
            for i in (cx - r).floor().max(0.0) as usize..=((cx + r).ceil().max(0.0) as usize).min(self.n - 1) {
                let d = (i as f32 - cx).hypot(j as f32 - cz) / r;
                let more = strength * smoothstep(1.0, 0.35, d);
                let v = &mut self.cover[j * self.n + i];
                *v = (255.0 * (1.0 - (1.0 - *v as f32 / 255.0) * (1.0 - more))) as u8;
            }
        }
    }
    /// 0 in the open, 1 in the middle of a wood
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let (u, v) = ((x + self.size / 2.0) / CELL, (z + self.size / 2.0) / CELL);
        if u < 0.0 || v < 0.0 || u >= (self.n - 1) as f32 || v >= (self.n - 1) as f32 {
            return 0.0;
        }
        let (i, j) = (u as usize, v as usize);
        let c = |i: usize, j: usize| self.cover[j * self.n + i] as f32 / 255.0;
        c(i, j).lerp(c(i + 1, j), u.fract()).lerp(c(i, j + 1).lerp(c(i + 1, j + 1), u.fract()), v.fract())
    }
}

/// A trunk that widens towards its roots. `roots`: their directions. Colour b: moss.
pub fn trunk(out: &mut Shape, path: &[Vec3], r0: f32, r1: f32, flare: f32, roots: &[f32], sides: usize, seed: i32) {
    let top = path[path.len() - 1].y;
    let steps = (path.len() - 1) as f32;
    let centre = |y: f32| {
        let k = (y / top).clamp(0.0, 1.0) * steps;
        let i = (k as usize).min(path.len() - 2);
        path[i].lerp(path[i + 1], k - i as f32).with_y(y)
    };
    // Close rings where the foot opens, wide ones above
    let mut heights = vec![-0.9, -0.15];
    let mut y = r0 * 0.35;
    while y < top {
        heights.push(y);
        y += (y * 0.42).clamp(r0 * 0.5, top * 0.14);
    }
    heights.push(top);
    let rows: Vec<Vec<Vec3>> = heights
        .iter()
        .map(|&y| {
            let f = (y / top).clamp(0.0, 1.0);
            let open = flare * (-y.max(0.0) / (r0 * 2.1)).exp();
            (0..sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * TAU;
                    let lobe = roots.iter().map(|b| (a - b).cos().max(0.0).powi(if sides > 12 { 22 } else { 7 })).fold(0.0, f32::max);
                    let knot = fbm(a.cos() * 1.4 + y * 0.45, a.sin() * 1.4, seed, 3) * 0.20 + fbm(a.cos() * 2.6, y * 1.9 + a.sin() * 2.6, seed + 9, 2) * 0.16;
                    // Each root goes on up the trunk as a rib that melts away under the crown
                    let rib = (lobe - 0.35) * 0.16 * (1.0 - f).powi(2);
                    let r = r0.lerp(r1, f.powf(0.85)) * (1.0 + knot + rib) + r0 * open * (0.08 + 1.20 * lobe);
                    centre(y) + Vec3::new(a.cos(), 0.0, a.sin()) * r
                })
                .collect()
        })
        .collect();
    let mut s = Shape::grid(&rows, true).outward(path).wrapped().smooth(1.1);
    let around = (r0 * 7.0).round().max(1.0);
    for v in &mut s.vertices {
        v.uv = Vec2::new(v.uv.x * around, v.pos.y / 1.6);
        v.color = Vec4::new(0.0, 0.72 + 0.12 * smoothstep(0.0, 2.0, v.pos.y), smoothstep(r0 * 5.5, 0.0, v.pos.y), 0.0);
    }
    out.add(&s, Transform::IDENTITY);
}

/// A tube of wood that tapers. `free`: how much its end sways
pub fn limb(out: &mut Shape, path: &[Vec3], r0: f32, r1: f32, sides: usize, free: (f32, f32), moss: f32) {
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut tube = Shape::tube(path, |f| r0 + (r1 - r0) * f.powf(0.8), sides);
    let base = path[0];
    for v in &mut tube.vertices {
        let up = (v.pos - base).length();
        v.uv = Vec2::new(v.uv.x * (r0 * 7.0).round().max(1.0), up / 1.6);
        v.color = Vec4::new(free.0.lerp(free.1, (up / length).min(1.0)), 0.8, moss, 0.0);
    }
    out.add(&tube, Transform::IDENTITY);
}

/// Roots that run over the ground before they dive into it
pub fn root(out: &mut Shape, a: f32, r: f32, rng: &mut Rng) {
    let long = r * rng.range(4.8, 7.4);
    let bend = rng.centered() * 1.5;
    let path: Vec<Vec3> = [(0.6f32, 1.35f32, 0.0f32), (1.3, 0.72, 0.2), (2.2, 0.38, 0.45), (3.3, 0.16, 0.5), (long / r, -1.0, 1.0)]
        .iter()
        .map(|&(d, y, f)| {
            let b = a + bend * f * 0.5;
            Vec3::new(b.cos() * d * r, y * r - if f == 1.0 { 0.35 } else { 0.0 }, b.sin() * d * r)
        })
        .collect();
    limb(out, &flowing(&path, 2), r * 0.36, r * 0.09, 7, (0.0, 0.0), 0.9);
}

pub struct Bough {
    pub path: Vec<Vec3>,
    pub r: (f32, f32),
    pub level: usize,
}
/// The wood of a crown
#[derive(Default)]
pub struct Crown {
    pub boughs: Vec<Bough>,
}

/// The same path with its corners rounded: `parts` pieces between two of its points
pub fn flowing(path: &[Vec3], parts: usize) -> Vec<Vec3> {
    let at = |i: isize| path[i.clamp(0, path.len() as isize - 1) as usize];
    let mut out = vec![path[0]];
    for i in 0..path.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 1..=parts {
            let t = k as f32 / parts as f32;
            out.push(0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    out
}

/// A cushion of leaves at the end of a bough: its middle, how wide it is, the way the bough goes
pub struct Pad {
    pub at: Vec3,
    pub wide: f32,
    pub dir: Vec3,
}
/// How the boughs of a species grow
pub struct Habit {
    /// How sharply they turn, to one side then to the other
    pub wander: f32,
    /// What lifts them at each step, and what pulls their ends down
    pub rise: f32,
    pub droop: f32,
    /// Width of a cushion, in metres
    pub pad: f32,
    /// No bough goes lower than this
    pub floor: f32,
}

/// An old bough: it winds, sends smaller ones to each side in turn, and every end carries a cushion of leaves
pub fn wind(crown: &mut Crown, pads: &mut Vec<Pad>, from: Vec3, dir: Vec3, length: f32, r: f32, level: usize, habit: &Habit, rng: &mut Rng) {
    let steps = [3, 5, 7][level.min(2)];
    let mut path = vec![from];
    let mut ways = vec![];
    let mut d = dir.normalize_or(Vec3::Y);
    let mut turn = rng.sign();
    for s in 0..steps {
        let last = path[s];
        let next = last + d * length / steps as f32 * rng.range(0.82, 1.18);
        path.push(next.with_y(next.y.max(habit.floor.min(last.y + length / steps as f32 * 0.5))));
        ways.push(d);
        let f = (s + 1) as f32 / steps as f32;
        let across = d.cross(Vec3::Y).normalize_or(Vec3::X);
        let pull = habit.rise * (1.0 - f) - habit.droop * f + rng.centered() * habit.wander * 1.1;
        d = (d + across * turn * habit.wander * rng.range(0.45, 1.1) + Vec3::Y * pull).normalize_or(d);
        if rng.chance(0.8) {
            turn = -turn;
        }
    }
    ways.push(d);
    let at = |f: f32| {
        let k = (f * steps as f32).min(steps as f32 - 0.001);
        (path[k as usize].lerp(path[k as usize + 1], k.fract()), ways[k as usize])
    };
    if level > 0 {
        let count = [0, 2, 4][level.min(2)];
        for c in 0..count {
            let f = 0.34 + 0.58 * (c as f32 + rng.f() * 0.6) / count as f32;
            let (p, b) = at(f);
            let across = b.cross(Vec3::Y).normalize_or(Vec3::X);
            let side = if c % 2 == 0 { 1.0 } else { -1.0 };
            let away = across * side * rng.range(0.65, 1.15) + Vec3::Y * rng.range(0.05, 0.75) + b * rng.range(0.45, 0.9);
            wind(crown, pads, p, away, length * rng.range(0.34, 0.54), r * (1.0 - 0.6 * f) * rng.range(0.5, 0.66), level - 1, habit, rng);
        }
        let end = path[steps];
        pads.push(Pad { at: end + Vec3::Y * habit.pad * 0.12, wide: habit.pad * rng.range(0.82, 1.22), dir: d });
    }
    let thin = r * [0.18, 0.22, 0.16][level.min(2)];
    crown.boughs.push(Bough { path, r: (r, thin), level });
}

/// What is left of a bough that broke: a short piece with a torn end
pub fn stub(out: &mut Shape, from: Vec3, dir: Vec3, length: f32, r: f32) {
    let d = dir.normalize_or(Vec3::X);
    let path = [from, from + d * length * 0.5 + Vec3::Y * length * 0.08, from + d * length * 0.86, from + d * length];
    let mut s = Shape::tube(&path, |f| r * if f > 0.9 { 0.12 } else { 1.0 - 0.32 * f }, 7);
    for v in &mut s.vertices {
        v.uv = Vec2::new(v.uv.x * (r * 7.0).round().max(1.0), (v.pos - from).length() / 1.6);
        v.color = Vec4::new(0.0, 0.8, 0.35, 0.0);
    }
    out.add(&s, Transform::IDENTITY);
}

/// A tuft of ferns: fronds that arch out of the same foot. The cell of the atlas is `uv`.
pub fn fern(seed: u32, uv: Rect) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let count = 7 + (seed % 3) as usize;
    for k in 0..count {
        let a = (k as f32 + rng.f() * 0.6) / count as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let across = Vec3::new(-a.sin(), 0.0, a.cos());
        let long = rng.range(0.62, 1.0);
        let (rise, wide, phase) = (rng.range(0.75, 1.25), long * 0.42, rng.f());
        let rows: Vec<[u32; 3]> = [0.0f32, 0.3, 0.55, 0.78, 1.0]
            .iter()
            .map(|&g| {
                let p = out * long * g * (1.0 - 0.1 * g) + Vec3::Y * long * (rise * g - rise * 0.92 * g * g);
                let slope = rise - 1.84 * rise * g;
                let n = (Vec3::Y - out * slope).normalize();
                [-1.0f32, 0.0, 1.0].map(|side| {
                    let q = p + across * side * wide - Vec3::Y * side.abs() * wide * 0.28;
                    let n = (n + across * side * 0.35).normalize();
                    let at = Vec2::new(uv.min.x + (side * 0.5 + 0.5) * uv.width(), uv.max.y - g * uv.height());
                    s.vertex(q, n, at, Vec4::new(g * 0.5, 0.35 + 0.65 * g.sqrt(), phase, 1.0))
                })
            })
            .collect();
        for r in rows.windows(2) {
            for i in 0..2 {
                s.quad(r[0][i], r[0][i + 1], r[1][i + 1], r[1][i]);
            }
        }
    }
    s
}
