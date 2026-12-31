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
                    let lobe = roots.iter().map(|b| (a - b).cos().max(0.0).powi(7)).fold(0.0, f32::max);
                    let knot = fbm(a.cos() * 1.4 + y * 0.45, a.sin() * 1.4, seed, 3) * 0.16;
                    let r = r0.lerp(r1, f.powf(0.85)) * (1.0 + knot) + r0 * open * (0.22 + 0.95 * lobe);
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
    let long = r * rng.range(3.6, 5.6);
    let bend = rng.centered() * 0.9;
    let path: Vec<Vec3> = [(0.8f32, 0.95f32, 0.0f32), (1.6, 0.36, 0.25), (2.5, 0.0, 0.6), (long / r, -1.1, 1.0)]
        .iter()
        .map(|&(d, y, f)| {
            let b = a + bend * f * 0.5;
            Vec3::new(b.cos() * d * r, y * r - if f == 1.0 { 0.35 } else { 0.0 }, b.sin() * d * r)
        })
        .collect();
    limb(out, &path, r * 0.44, r * 0.12, 6, (0.0, 0.0), 0.9);
}

pub struct Bough {
    pub path: Vec<Vec3>,
    pub r: (f32, f32),
    pub level: usize,
}
/// The wood of a crown, and where its leaves grow: (place, direction)
#[derive(Default)]
pub struct Crown {
    pub boughs: Vec<Bough>,
    pub sprays: Vec<(Vec3, Vec3)>,
}

/// A bough that twists as it grows, forks, and ends in leaves
pub fn fork(crown: &mut Crown, from: Vec3, dir: Vec3, length: f32, r: f32, level: usize, rng: &mut Rng) {
    const STEPS: usize = 4;
    let mut path = vec![from];
    let mut d = dir.normalize_or(Vec3::Y);
    let twist = [0.30, 0.42, 0.5][level.min(2)];
    let mut bends = vec![d];
    for _ in 0..STEPS {
        let last = path[path.len() - 1];
        path.push(last + d * length / STEPS as f32);
        // Old boughs sink, then turn back up to the light
        d = (d + Vec3::new(rng.centered(), rng.centered() * 0.8 + 0.08, rng.centered()) * twist).normalize_or(d);
        bends.push(d);
    }
    // To a point: seen without its leaves, a bough never ends like a sawn log
    let thin = r * [0.07, 0.20, 0.30][level.min(2)];
    let at = |f: f32| {
        let k = (f * STEPS as f32).min(STEPS as f32 - 0.001);
        (path[k as usize].lerp(path[k as usize + 1], k.fract()), bends[k as usize])
    };
    let sprays = [3, 2, 1][level.min(2)];
    for s in 0..sprays {
        let f = 1.0 - 0.62 * s as f32 / sprays as f32 - rng.f() * 0.12;
        let (p, b) = at(f);
        crown.sprays.push((p, (b + Vec3::new(rng.centered(), rng.centered() * 0.6 + 0.1, rng.centered()) * 1.1).normalize_or(b)));
    }
    if level > 0 {
        let count = if level > 1 { 5 } else { 3 };
        for c in 0..count {
            let (p, b) = at(0.36 + 0.62 * (c as f32 + rng.f() * 0.5) / count as f32);
            let across = b.cross(Vec3::Y).normalize_or(Vec3::X);
            // They leave on each side in turn, and a few above
            let side = if c % 2 == 0 { 1.0 } else { -1.0 };
            let away = across * side * rng.range(0.6, 1.1) + Vec3::Y * rng.range(-0.1, 0.65) + b * rng.range(0.5, 0.9);
            fork(crown, p, away, length * rng.range(0.42, 0.62), r * rng.range(0.42, 0.56), level - 1, rng);
        }
    }
    crown.boughs.push(Bough { path, r: (r, thin), level });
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
