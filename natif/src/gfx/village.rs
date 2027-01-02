//! Houses, chalets, barns, church, windmill, street lamps and garden walls.

use super::air::Halo;
use super::masonry::*;
use super::materials::*;
use super::shape::Shape;
use super::site::{Building as Kind, Site};
use super::street;
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::lerp;
use aikart_sim::rng::Rng;
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Smoke rises from here
#[derive(Component)]
pub(crate) struct Chimney {
    pub owed: f32,
    /// Puffs per second, and how big they are
    pub rate: f32,
    pub size: f32,
}
#[derive(Component)]
pub(crate) struct Sails;

const FOOT: f32 = 2.6;

fn opening(x: f32, y: f32, w: f32, h: f32) -> Opening {
    Opening { x, y, w, h }
}

struct Plan {
    w: f32,
    d: f32,
    floors: usize,
    storey: f32,
    base: f32,
}

/// One façade: openings spread evenly, a door on the ground floor if wanted. Returns (windows, door)
fn openings(rng: &mut Rng, plan: &Plan, w: f32, door: bool, gable: f32) -> (Vec<(Opening, usize)>, Option<Opening>) {
    let mut out = vec![];
    let count = ((w - 0.8) / 2.5).floor().max(1.0) as usize;
    let place = if door { rng.below(count) } else { usize::MAX };
    let mut entrance = None;
    for floor in 0..plan.floors {
        for i in 0..count {
            let x = (i as f32 + 0.5) * w / count as f32;
            let y = plan.base + floor as f32 * plan.storey;
            if floor == 0 && i == place {
                entrance = Some(opening(x - 0.55, y, 1.1, 2.15));
            } else if rng.chance(if door { 0.96 } else { 0.7 }) {
                out.push((opening(x - 0.48, y + 0.85, 0.96, 1.28), floor));
            }
        }
    }
    if gable > 1.9 {
        out.push((opening(w / 2.0 - 0.36, plan.base + plan.floors as f32 * plan.storey + 0.35, 0.72, 0.9), plan.floors));
    }
    (out, entrance)
}

fn chimney(s: &mut Shape, x: f32, top: f32, z: f32, from: f32, stone: Vec4) -> Vec3 {
    s.block(Vec3::new(0.72, top - from, 0.56), at(x, (top + from) / 2.0, z), stone);
    s.block(Vec3::new(0.9, 0.12, 0.74), at(x, top + 0.02, z), stone * Vec4::new(0.8, 0.8, 0.8, 1.0));
    for k in [-0.17, 0.17] {
        let mut pot = Shape::lathe_y(&[(0.0, 0.12), (0.34, 0.095), (0.36, 0.12), (0.4, 0.12), (0.4, 0.07)], 10).smooth(0.6).tinted(hex(0x9a4a30, PAINT));
        pot.vertices.iter_mut().for_each(|v| v.uv = v.pos.xy());
        s.add(&pot, at(x + k, top + 0.06, z));
    }
    Vec3::new(x, top + 0.5, z)
}

fn flowers(s: &mut Shape, rng: &mut Rng, t: Transform, w: f32) {
    s.beam(Vec3::new(w, 0.2, 0.22), t, hex(0x5b3a22, WOOD));
    let kinds = [[0xd8274au32, 0xf0496b], [0xe8542a, 0xf6c23a], [0xf5f0ea, 0xe88ac0], [0x9a4ad0, 0xf0496b]];
    let kind = *rng.pick(&kinds);
    for k in 0..(w * 95.0) as usize {
        let bloom = k % 5 < 2;
        let round = Vec3::new(rng.centered() * 2.0, 0.25 + rng.f(), rng.f() * 1.4 - 0.3);
        let out = round.normalize_or(Vec3::Y);
        let base = Vec3::new(rng.centered() * (w - 0.1), 0.08, 0.02);
        let c = base + out * Vec3::new(0.12, 0.2, 0.18) * if bloom { rng.range(0.85, 1.1) } else { rng.range(0.3, 0.95) } - Vec3::Y * 0.1 * rng.f() * round.z.max(0.0);
        let turn = Transform::from_translation(c) * Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, (out + rng_dir(rng) * 0.7).normalize_or(Vec3::Z)));
        let p = |x: f32, y: f32, z: f32| (t * turn).transform_point(Vec3::new(x, y, z));
        if bloom {
            let color = hex(*rng.pick(&kind), PAINT);
            let r = rng.range(0.028, 0.042);
            for q in 0..5 {
                let (a, b) = (q as f32 / 5.0 * TAU, (q + 1) as f32 / 5.0 * TAU);
                s.tri([p(0.0, 0.0, 0.0), p(a.cos() * r, a.sin() * r, r * 0.5), p(b.cos() * r, b.sin() * r, r * 0.5)], [Vec2::ZERO; 3], color * Vec4::new(1.0, 1.0, 1.0, 1.0));
            }
        } else {
            let g = rng.range(0.6, 1.15);
            let color = hex(0x4a7a30, PAINT) * Vec4::new(g, g, g, 1.0);
            let (l, h) = (rng.range(0.035, 0.06), rng.range(0.018, 0.03));
            for q in [[p(-l, 0.0, 0.0), p(0.0, -h, 0.008), p(l, 0.0, 0.0)], [p(-l, 0.0, 0.0), p(l, 0.0, 0.0), p(0.0, h, 0.008)]] {
                s.tri(q, [Vec2::ZERO; 3], color);
                s.tri([q[0], q[2], q[1]], [Vec2::ZERO; 3], color);
            }
        }
    }
}
fn rng_dir(rng: &mut Rng) -> Vec3 {
    Vec3::new(rng.centered(), rng.centered(), rng.centered()) * 2.0
}

fn door(s: &mut Shape, t: Transform, o: Opening, leaf: Vec4, stone: Vec4, roof: Vec4) {
    let c = o.x + o.w / 2.0;
    s.beam(Vec3::new(o.w, o.h, 0.07), t * at(c, o.y + o.h / 2.0, -0.12), leaf);
    for (x, y) in [(-0.24, 0.3), (0.24, 0.3), (-0.24, -0.45), (0.24, -0.45)] {
        s.beam(Vec3::new(0.36, 0.6, 0.03), t * at(c + x, o.y + o.h / 2.0 + y, -0.08), leaf * Vec4::new(0.8, 0.8, 0.8, 1.0));
    }
    s.block(Vec3::new(0.07, 0.07, 0.09), t * at(c + 0.42, o.y + 1.02, -0.05), hex(0xc8a24a, METAL));
    for k in 0..5 {
        let (y, out) = (o.y - 0.1 - k as f32 * 0.2, 0.75 + k as f32 * 0.32);
        s.block(Vec3::new(o.w + 0.5 + k as f32 * 0.3, 0.2, out), t * at(c, y, out / 2.0 - 0.04), stone);
    }
    // Canopy on two brackets
    let slab = t * at(c, o.y + o.h + 0.36, 0.45) * Transform::from_rotation(Quat::from_rotation_x(0.38));
    let (w, d) = ((o.w + 0.8) / 2.0, 0.55);
    let p = |x: f32, y: f32, z: f32| slab.transform_point(Vec3::new(x, y, z));
    s.face([p(-w, 0.06, d), p(w, 0.06, d), p(w, 0.06, -d), p(-w, 0.06, -d)], [Vec2::ZERO, Vec2::new(2.0 * w, 0.0), Vec2::new(2.0 * w, 2.0 * d), Vec2::new(0.0, 2.0 * d)], roof);
    s.beam(Vec3::new(2.0 * w, 0.08, 2.0 * d), slab, hex(0x6a4a30, WOOD));
    for x in [-w + 0.12, w - 0.12] {
        s.beam(Vec3::new(0.08, 0.85, 0.08), t * at(c + x, o.y + o.h + 0.02, 0.3) * Transform::from_rotation(Quat::from_rotation_x(0.75)), hex(0x6a4a30, WOOD));
    }
    // Lantern beside the door
    s.beam(Vec3::new(0.13, 0.24, 0.13), t * at(c + o.w / 2.0 + 0.3, o.y + 1.85, 0.12), hex(0xffd9a0, LAMP));
    s.beam(Vec3::new(0.18, 0.05, 0.18), t * at(c + o.w / 2.0 + 0.3, o.y + 2.0, 0.12), hex(0x22242a, METAL));
}

/// Front towards +z. `near`: with everything that only shows from close by
fn house(seed: u32, chalet: bool, near: bool) -> (Shape, Vec<Vec3>, Vec<Vec3>) {
    let mut lights = vec![];
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let plaster = *rng.pick(&[0xf3e8d2u32, 0xeed9b4, 0xe7c9a0, 0xf0e4e0, 0xe0c0a8, 0xdfe3dc, 0xf6efe2]);
    let shutter = hex(*rng.pick(&[0x4f7a5a, 0x4a6d93, 0x8d3a35, 0x6b5a44, 0x5c8a90, 0x7d8a92]), WOOD);
    let roof = hex(if chalet { *rng.pick(&[0x6d6a6a, 0x7a6455, 0x5c5450]) } else { *rng.pick(&[0xb0705a, 0x9c5f4c, 0xbb846a, 0x8f6150, 0xa8796a]) }, TILES);
    let timber = hex(if chalet { *rng.pick(&[0x9a6a42, 0x7c4e2e, 0xb27c4c]) } else { 0x7a5a40 }, WOOD);
    let stone = hex(0xffffff, STONE);
    let dressed = hex(0xcfc6b4, DRESSED) * Vec4::new(1.15, 1.15, 1.15, 1.0);
    let frame = hex(if chalet { 0xe8ddc8 } else { 0xf2eee6 }, PAINT);
    let floors = if chalet { 2 } else if rng.chance(0.55) { 2 } else { 1 };
    let plan = Plan { w: rng.range(7.6, 11.0), d: rng.range(6.4, 8.0), floors, storey: 2.75, base: 0.45 };
    let (w, d) = (plan.w, plan.d);
    let height = plan.base + floors as f32 * plan.storey + 0.25;
    let rise = d * if chalet { 0.3 } else { rng.range(0.38, 0.5) };
    let walls = hex(plaster, PLASTER);
    let low = if chalet || rng.chance(0.25) { stone } else { walls };
    let high = if chalet { timber } else { walls };

    // The four façades, turned one after the other: front, right, back, left
    for side in 0..4 {
        let (len, off) = if side % 2 == 0 { (w, d / 2.0) } else { (d, w / 2.0) };
        let t = yaw(side as f32 * FRAC_PI_2) * at(-len / 2.0, 0.0, off);
        let gable = if side % 2 == 1 { rise } else { 0.0 };
        let (windows, entrance) = openings(&mut rng, &plan, len, side == 0, gable);
        let mut holes: Vec<Opening> = windows.iter().filter(|(_, f)| *f < floors).map(|(o, _)| *o).collect();
        holes.extend(entrance);
        // Ground floor and upper floors can be of different materials
        let split = if chalet { plan.base + plan.storey - 0.1 } else { height };
        s.wall(t * at(0.0, -FOOT, 0.0), len, FOOT + 0.0, -FOOT, &[], 0.0, if near { stone } else { low });
        let lower: Vec<Opening> = holes.iter().copied().filter(|o| o.y < split).collect();
        let over = if chalet { 1.05f32 } else { 0.45 };
        let eaves = |top: f32| {
            if gable > 0.0 { Ledge { x0: 0.0, x1: len, y: top + 0.1, h: 0.2, out: 0.35 } } else { Ledge { x0: -over, x1: len + over, y: top - 0.12, h: 0.3, out: over } }
        };
        let around = |holes: &[Opening]| -> Vec<Ledge> {
            if !near {
                return vec![];
            }
            let leaf = |o: &Opening| o.w * 0.5 + 0.03;
            holes.iter().flat_map(|o| [Ledge { x0: o.x - 0.1, x1: o.x + o.w + 0.1, y: o.y - 0.1, h: 0.1, out: 0.15 }, Ledge { x0: o.x - leaf(o), x1: o.x + o.w + leaf(o), y: o.y, h: o.h, out: 0.07 }]).collect()
        };
        let mut ledges = around(&lower);
        ledges.push(if !chalet { eaves(split) } else { Ledge { x0: 0.2, x1: len - 0.2, y: split - 0.1, h: 0.2, out: if side == 0 { 1.15 } else { 0.1 } } });
        s.shaded_wall(t, len, split, 0.0, &lower, 0.2, low, &ledges);
        if chalet {
            let upper: Vec<Opening> = holes.iter().filter(|o| o.y >= split).map(|o| Opening { y: o.y - split, ..*o }).collect();
            let mut ledges = around(&upper);
            ledges.push(eaves(height - split));
            s.shaded_wall(t * at(0.0, split, 0.0), len, height - split, 2.0, &upper, 0.2, high, &ledges);
            s.beam(Vec3::new(len + 0.12, 0.22, 0.16), t * at(len / 2.0, split, 0.04), timber * Vec4::new(0.7, 0.7, 0.7, 1.0));
        }
        if gable > 0.0 {
            s.pediment(t * at(0.0, height, 0.0), len, gable, height, high);
        }
        if near {
            // Plinth of dressed stone, corner stones
            s.block(Vec3::new(len + 0.12, 0.42, 0.1), t * at(len / 2.0, 0.2, 0.02), stone);
            if !chalet {
                for k in 0..((height - 0.5) / 0.42) as usize {
                    let long = if k % 2 == 0 { 0.52 } else { 0.32 };
                    s.block(Vec3::new(long, 0.39, 0.06), t * at(long / 2.0 - 0.02, 0.66 + k as f32 * 0.42, 0.012), dressed);
                    s.block(Vec3::new(0.84 - long, 0.39, 0.06), t * at(len - (0.84 - long) / 2.0 + 0.02, 0.66 + k as f32 * 0.42, 0.012), dressed);
                }
            } else {
                // Crossed logs at the corners
                for k in 0..((height - split) / 0.34) as usize {
                    s.block(Vec3::new(0.24, 0.24, 0.5), t * at(0.0, split + 0.25 + k as f32 * 0.34, 0.1), timber);
                }
            }
        }
        for (o, floor) in &windows {
            let attic = *floor >= floors;
            let lit = rng.chance(0.6);
            if lit {
                lights.push(t.transform_point(Vec3::new(o.x + o.w / 2.0, o.y + o.h / 2.0, 0.1)));
            }
            let folds = (!attic && near) || (!attic && !near);
            if attic {
                // No hole in the gable: the little window is applied on it
                let t = t * at(0.0, 0.0, 0.15);
                s.window(t, *o, rng.f(), lit, frame, None, dressed, near);
                s.beam(Vec3::new(o.w + 0.22, 0.1, 0.12), t * at(o.x + o.w / 2.0, o.y + o.h + 0.05, -0.1), dressed);
                for x in [o.x - 0.05, o.x + o.w + 0.05] {
                    s.beam(Vec3::new(0.1, o.h, 0.12), t * at(x, o.y + o.h / 2.0, -0.1), dressed);
                }
            } else {
                s.window(t, *o, rng.f(), lit, frame, folds.then_some(shutter), dressed, near);
                if near && !chalet {
                    s.beam(Vec3::new(o.w + 0.3, 0.16, 0.06), t * at(o.x + o.w / 2.0, o.y + o.h + 0.09, 0.01), dressed);
                }
                if near && side == 0 && rng.chance(if chalet { 0.9 } else { 0.5 }) {
                    flowers(&mut s, &mut rng, t * at(o.x + o.w / 2.0, o.y - 0.02, 0.2), o.w + 0.1);
                }
            }
        }
        if let Some(o) = entrance {
            if near {
                door(&mut s, t, o, shutter * Vec4::new(0.8, 0.8, 0.8, 1.0), dressed, roof);
            } else {
                s.beam(Vec3::new(o.w, o.h, 0.07), t * at(o.x + o.w / 2.0, o.y + o.h / 2.0, -0.1), shutter);
            }
        }
    }
    let over = if chalet { 1.05 } else { 0.45 };
    s.gable_roof(at(0.0, height, 0.0), w, d, rise, over, roof, timber);
    let mut smoke = vec![];
    let x = rng.sign() * w * rng.range(0.18, 0.34);
    smoke.push(chimney(&mut s, x, height + rise + 1.0, -d * 0.12, height, if chalet { stone } else { walls }));

    if near {
        // Gutters and the pipe that brings the water down
        let slope = Vec2::new(d / 2.0, rise).normalize();
        let zinc = hex(0x5e676b, METAL);
        for z in [1.0f32, -1.0] {
            let eave = Vec3::new(0.0, height + 0.06 - slope.y * over, (d / 2.0 + slope.x * over + 0.1) * z);
            let half = w / 2.0 + over * 0.75;
            s.add(&Shape::tube(&[eave - Vec3::X * half, eave + Vec3::X * half], |_| 0.075, 8).tinted(zinc), Transform::IDENTITY);
            let corner = eave + Vec3::X * (w / 2.0 - 0.12);
            let foot = Vec3::new(corner.x, 0.1, (d / 2.0 + 0.1) * z);
            s.add(&Shape::tube(&[corner, foot.with_y(height - 0.55), foot], |_| 0.045, 7).tinted(zinc), Transform::IDENTITY);
        }
        // Rafters under the eaves
        for k in 0..(w / 0.8) as usize {
            for z in [1.0f32, -1.0] {
                let x = -w / 2.0 + 0.4 + k as f32 * 0.8;
                let t = at(x, height + 0.0 - slope.y * over * 0.5, (d / 2.0 + slope.x * over * 0.5) * z) * Transform::from_rotation(Quat::from_rotation_x(slope.y.atan2(slope.x) * z));
                s.beam(Vec3::new(0.09, 0.13, over + 0.2), t, timber);
            }
        }
        // Firewood under the eaves, a bench, a barrel
        if rng.chance(0.6) {
            let z = -d / 2.0 - 0.32;
            for r in 0..7 {
                for k in 0..11 {
                    let p = Vec3::new(-w * 0.2 + k as f32 * 0.19 + if r % 2 == 0 { 0.09 } else { 0.0 }, 0.1 + r as f32 * 0.165, z);
                    s.add(&Shape::tube(&[p - Vec3::Z * 0.26, p + Vec3::Z * 0.26], |_| 0.09, 7).tinted(hex([0x9c7650, 0x7d5a3a, 0xb58d62][rng.below(3)], WOOD)), Transform::IDENTITY);
                }
            }
        }
    }
    if chalet {
        // Balcony along the front of the first floor
        let y = plan.base + plan.storey - 0.08;
        let z = d / 2.0;
        s.beam(Vec3::new(w - 0.4, 0.12, 1.15), at(0.0, y, z + 0.58), timber);
        s.beam(Vec3::new(w - 0.4, 0.09, 0.09), at(0.0, y + 1.0, z + 1.1), timber);
        s.beam(Vec3::new(w - 0.4, 0.07, 0.06), at(0.0, y + 0.18, z + 1.1), timber);
        let bars = if near { (w / 0.17) as usize } else { 0 };
        for k in 0..bars {
            s.beam(Vec3::new(0.1, 0.8, 0.03), at(-w / 2.0 + 0.3 + k as f32 * (w - 0.6) / bars as f32, y + 0.58, z + 1.1), timber * Vec4::new(0.9, 0.9, 0.9, 1.0));
        }
        for x in [-w / 2.0 + 0.3, 0.0, w / 2.0 - 0.3] {
            s.beam(Vec3::new(0.14, 1.5, 0.14), at(x, y - 0.55, z + 0.5) * Transform::from_rotation(Quat::from_rotation_x(0.8)), timber);
            s.beam(Vec3::new(0.12, height - y + 0.1, 0.12), at(x, (y + height) / 2.0, z + 1.1), timber);
        }
    }
    // A lean-to against one side
    if !chalet && rng.chance(0.55) {
        let side = -x.signum();
        let (aw, ad, ah) = (rng.range(2.8, 3.8), d * 0.7, 2.5);
        let ax = side * (w / 2.0 + aw / 2.0);
        for k in 0..4 {
            let (len, off) = if k % 2 == 0 { (aw, ad / 2.0) } else { (ad, aw / 2.0) };
            let t = at(ax, 0.0, 0.0) * yaw(k as f32 * FRAC_PI_2) * at(-len / 2.0, 0.0, off);
            let hole = opening(len / 2.0 - 0.45, 1.1, 0.9, 0.9);
            let inner = (k == 1 && side < 0.0) || (k == 3 && side > 0.0);
            s.wall(t * at(0.0, -FOOT, 0.0), len, ah + FOOT, -FOOT, &if inner { vec![] } else { vec![Opening { y: hole.y + FOOT, ..hole }] }, 0.2, stone);
            if !inner {
                s.window(t, hole, rng.f(), rng.chance(0.4), frame, None, dressed, near);
            }
            if k % 2 == 1 {
                s.pediment(t * at(0.0, ah, 0.0), len, 1.1, ah, stone);
            }
        }
        s.gable_roof(at(ax, ah, 0.0), aw, ad, 1.1, 0.35, roof, timber);
    }
    (s, smoke, lights)
}

fn barn(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let (w, d, h) = (rng.range(11.0, 14.0), 8.0, 4.2);
    let boards = hex(*rng.pick(&[0x8a3b2c, 0x7d6148, 0x967050]), WOOD);
    let stone = hex(0xffffff, STONE);
    let roof = hex(*rng.pick(&[0x9a6a55, 0x77706c]), TILES);
    for k in 0..4 {
        let (len, off) = if k % 2 == 0 { (w, d / 2.0) } else { (d, w / 2.0) };
        let t = yaw(k as f32 * FRAC_PI_2) * at(-len / 2.0, 0.0, off);
        s.wall(t * at(0.0, -FOOT, 0.0), len, FOOT + 1.1, -FOOT, &[], 0.0, stone);
        s.wall(t * at(0.0, 1.1, 0.0), len, h - 1.1, 1.5, &[], 0.0, boards);
        if k % 2 == 1 {
            s.pediment(t * at(0.0, h, 0.0), len, 3.0, h, boards);
        }
        for x in [0.0, len] {
            s.beam(Vec3::new(0.22, h, 0.22), t * at(x, h / 2.0, 0.0), boards * Vec4::new(0.7, 0.7, 0.7, 1.0));
        }
    }
    // Two tall doors with their diagonals, one of them open on the hay
    for x in [-1.25f32, 1.25] {
        let z = d / 2.0 + 0.1;
        let leaf = at(x, 1.6, z);
        s.beam(Vec3::new(2.4, 3.2, 0.08), leaf, boards * Vec4::new(1.15, 1.15, 1.15, 1.0));
        let rail = hex(0xe6ddcc, WOOD);
        for y in [-1.5, 0.0, 1.5] {
            s.beam(Vec3::new(2.4, 0.16, 0.05), leaf * at(0.0, y, 0.06), rail);
        }
        for y in [-0.75, 0.75f32] {
            s.beam(Vec3::new(2.7, 0.14, 0.04), leaf * at(0.0, y, 0.06) * Transform::from_rotation(Quat::from_rotation_z(0.55 * x.signum() * y.signum())), rail);
        }
    }
    s.gable_roof(at(0.0, h, 0.0), w, d, 3.0, 0.6, roof, boards);
    s
}

/// A pane with a round top applied on the wall, framed with stone
fn arch(s: &mut Shape, t: Transform, w: f32, h: f32, pane: Vec4, stone: Vec4) {
    let r = w / 2.0;
    let mut rim = vec![Vec2::new(r, 0.0), Vec2::new(r, h - r)];
    rim.extend((1..12).map(|k| Vec2::from_angle(k as f32 / 12.0 * PI) * r + Vec2::Y * (h - r)));
    rim.extend([Vec2::new(-r, h - r), Vec2::new(-r, 0.0)]);
    let c = Vec2::new(0.0, h * 0.45);
    let mut closed = rim.clone();
    closed.push(rim[0]);
    for q in closed.windows(2) {
        s.tri([c, q[0], q[1]].map(|p| t.transform_point(p.extend(0.03))), [c, q[0], q[1]].map(|p| p - c), pane);
    }
    let path: Vec<Vec3> = rim.iter().map(|p| t.transform_point(p.extend(0.04))).collect();
    let mut edge = Shape::tube(&path, |_| 0.11, 6).tinted(stone);
    edge.vertices.iter_mut().for_each(|v| v.uv = Vec2::new(v.pos.x + v.pos.z, v.pos.y));
    s.add(&edge, Transform::IDENTITY);
    s.beam(Vec3::new(w + 0.4, 0.14, 0.28), t * at(0.0, -0.05, 0.08), stone);
}

/// The bell tower stands at +z, above the porch
fn church(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let stone = hex(0xffffff, STONE) * Vec4::new(1.55, 1.4, 1.14, 1.0);
    let dressed = hex(0xe8dcc2, DRESSED) * Vec4::new(1.15, 1.15, 1.15, 1.0);
    let slate = hex(0xa9705a, TILES);
    let oak = hex(0x6a4a30, WOOD);
    let glass = |rng: &mut Rng| Vec4::new(rng.f(), 1.0, 1.0, GLASS);
    let mut nave = |s: &mut Shape, w: f32, d: f32, h: f32, rise: f32, z: f32, bays: usize| {
        for k in 0..4 {
            // The ridge runs along z
            let (len, off) = if k % 2 == 0 { (w, d / 2.0) } else { (d, w / 2.0) };
            let t = at(0.0, 0.0, z) * yaw(k as f32 * FRAC_PI_2) * at(-len / 2.0, 0.0, off);
            s.wall(t * at(0.0, -4.0, 0.0), len, h + 4.0, -4.0, &[], 0.0, stone);
            if k % 2 == 0 {
                s.pediment(t * at(0.0, h, 0.0), len, rise, h, stone);
            } else {
                for b in 0..bays {
                    let x = (b as f32 + 0.5) * len / bays as f32;
                    arch(s, t * at(x, h * 0.3, 0.0), 1.05, h * 0.52, glass(&mut rng), dressed);
                }
                for b in 0..=bays {
                    let x = (b as f32 * len / bays as f32).clamp(0.4, len - 0.4);
                    s.beam(Vec3::new(0.7, h * 0.8 + 3.0, 0.9), t * at(x, h * 0.4 - 1.5, 0.45), stone);
                    s.beam(Vec3::new(0.8, 0.14, 1.25), t * at(x, h * 0.8 + 0.15, 0.4) * Transform::from_rotation(Quat::from_rotation_x(0.6)), dressed);
                }
            }
        }
        s.gable_roof(at(0.0, h, z) * yaw(FRAC_PI_2), d, w, rise, 0.4, slate, oak);
    };
    nave(&mut s, 9.0, 18.0, 7.2, 5.6, -3.5, 4);
    nave(&mut s, 6.6, 6.0, 5.6, 4.0, -15.4, 2);
    // Tower
    let (side, top, z) = (5.4, 17.0, 8.0);
    for k in 0..4 {
        let t = at(0.0, 0.0, z) * yaw(k as f32 * FRAC_PI_2) * at(-side / 2.0, 0.0, side / 2.0);
        s.wall(t * at(0.0, -4.0, 0.0), side, top + 4.0, -4.0, &[], 0.0, stone);
        for (y, over) in [(9.2, 0.14), (top - 0.1, 0.3)] {
            s.beam(Vec3::new(side + over * 2.0, 0.26, over), t * at(side / 2.0, y, over / 2.0), dressed);
        }
        // Openings of the belfry, with their slanted boards
        for x in [-0.95f32, 0.95] {
            let c = t * at(side / 2.0 + x, 12.0, 0.0);
            arch(&mut s, c, 1.15, 3.6, hex(0x0a0a0c, PAINT), dressed);
            for l in 0..8 {
                s.beam(Vec3::new(1.05, 0.05, 0.3), c * at(0.0, 0.25 + l as f32 * 0.38, 0.06) * Transform::from_rotation(Quat::from_rotation_x(0.7)), oak);
            }
        }
        for x in [0.0, side] {
            s.beam(Vec3::new(0.9, 13.0, 0.5), t * at(x, 2.5, 0.12), stone);
        }
        // Clock
        let mut dial = Shape::lathe_y(&[(0.0, 0.95), (0.07, 0.95), (0.09, 0.86), (0.05, 0.84), (0.05, 0.0)], 32).smooth(0.4).tinted(hex(0xf4efe2, PAINT));
        dial.vertices.iter_mut().for_each(|v| v.uv = v.pos.xz());
        let face = t * at(side / 2.0, 10.55, 0.0);
        s.add(&dial, face * Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        for h in 0..12 {
            let a = h as f32 / 12.0 * TAU;
            s.beam(Vec3::new(0.05, 0.16, 0.02), face * Transform::from_rotation(Quat::from_rotation_z(a)) * at(0.0, 0.7, 0.07), hex(0x1a1a1e, PAINT));
        }
        for (a, l, w) in [(1.1f32, 0.42, 0.07), (-0.9, 0.62, 0.05)] {
            s.beam(Vec3::new(w, l, 0.02), face * Transform::from_rotation(Quat::from_rotation_z(a)) * at(0.0, l / 2.0, 0.09), hex(0x1a1a1e, PAINT));
        }
    }
    // Spire: eight sides springing from the square of the tower
    let tip = 7.5;
    let around = |f: f32, k: usize| {
        let a = (k as f32 + 0.5) / 8.0 * TAU;
        let c = Vec2::from_angle(a);
        let square = c / c.x.abs().max(c.y.abs()) * (side / 2.0 + 0.35);
        let r = square.lerp(c * side * 0.44, (f * 5.0).min(1.0)) * if f < 0.2 { 1.0 - f } else { (1.0 - f) * 0.98 };
        Vec3::new(r.x, top + f * tip, z + r.y)
    };
    let levels = [0.0, 0.07, 0.2, 0.5, 0.8, 1.0];
    for l in levels.windows(2) {
        for k in 0..8 {
            let p = [around(l[0], k + 1), around(l[0], k), around(l[1], k), around(l[1], k + 1)];
            let (a, b) = ((p[1] - p[0]).length(), (p[2] - p[3]).length());
            let uv = [Vec2::new(-a / 2.0, l[0] * tip), Vec2::new(a / 2.0, l[0] * tip), Vec2::new(b / 2.0, l[1] * tip), Vec2::new(-b / 2.0, l[1] * tip)];
            s.face(p, uv, slate);
        }
    }
    let mut finial = Shape::lathe_y(&[(-0.4, 0.1), (0.4, 0.05), (0.5, 0.22), (0.72, 0.22), (0.86, 0.05), (2.2, 0.03), (2.2, 0.0)], 10).smooth(0.7).tinted(hex(0xc9a24c, METAL));
    finial.vertices.iter_mut().for_each(|v| v.uv = v.pos.xy());
    s.add(&finial, at(0.0, top + tip, z));
    // Porch
    let front = at(0.0, 0.0, z + side / 2.0);
    arch(&mut s, front * at(0.0, 0.3, 0.12), 2.1, 3.7, hex(0x5a3a24, WOOD), dressed);
    for k in 0..4 {
        s.block(Vec3::new(3.6 + k as f32 * 0.7, 0.18, 0.5 + k as f32 * 0.4), front * at(0.0, 0.2 - k as f32 * 0.18, 0.3 + k as f32 * 0.2), dressed);
    }
    s
}

/// Tower of the windmill, and its sails around the origin
fn mill() -> (Shape, Shape) {
    let mut s = Shape::default();
    let stone = hex(0xf4ecdc, STONE);
    let wood = hex(0x7a5236, WOOD);
    let mut tower = Shape::lathe_y(&[(-2.5, 3.5), (0.0, 3.3), (9.5, 2.35), (9.7, 2.6), (9.9, 2.6)], 28).smooth(0.5).tinted(stone);
    for v in &mut tower.vertices {
        v.uv = Vec2::new(v.uv.y * TAU * 2.8, v.pos.y);
    }
    s.add(&tower, Transform::IDENTITY);
    let mut cap = Shape::lathe_y(&[(9.8, 2.85), (10.8, 2.3), (12.3, 1.0), (12.9, 0.12), (12.95, 0.0)], 20).smooth(0.4).tinted(hex(0x7d5f4c, TILES));
    for v in &mut cap.vertices {
        v.uv = Vec2::new(v.uv.y * 12.0, v.pos.y);
    }
    s.add(&cap, Transform::IDENTITY);
    s.beam(Vec3::new(0.34, 0.34, 3.6), at(0.0, 10.7, 2.0), wood);
    for (a, y) in [(0.0f32, 4.2), (0.4, 7.2), (2.2, 3.0), (4.0, 5.5)] {
        let r = lerp(3.3, 2.35, y / 9.5) - 0.02;
        arch(&mut s, yaw(a) * at(0.0, y, r), 0.8, 1.25, Vec4::new(a * 0.2, 1.0, 0.0, GLASS), hex(0xd8cfbc, PLASTER));
    }
    arch(&mut s, at(0.0, 0.1, 3.3), 1.3, 2.4, wood, hex(0xd8cfbc, PLASTER));
    let mut sails = Shape::default();
    sails.block(Vec3::new(0.7, 0.7, 0.5), Transform::IDENTITY, wood);
    for k in 0..4 {
        let t = Transform::from_rotation(Quat::from_rotation_z(k as f32 * FRAC_PI_2 + 0.35)) * Transform::from_rotation(Quat::from_rotation_y(0.22));
        sails.beam(Vec3::new(0.2, 8.6, 0.16), t * at(0.0, 4.3, 0.1), wood);
        for j in 0..15 {
            sails.beam(Vec3::new(1.75, 0.05, 0.05), t * at(0.75, 1.5 + j as f32 * 0.5, 0.1), wood);
        }
        for x in [0.75, 1.6] {
            sails.beam(Vec3::new(0.05, 7.1, 0.05), t * at(x, 5.0, 0.12), wood);
        }
        let p = [(0.1, 1.6), (1.55, 1.6), (1.55, 8.4), (0.1, 8.4)].map(|(x, y): (f32, f32)| t.transform_point(Vec3::new(x, y, 0.05 + (x * 2.0).sin() * 0.06)));
        sails.board(p, hex(0xf0e6d0, PLASTER));
        sails.board([p[1], p[0], p[3], p[2]], hex(0xf0e6d0, PLASTER));
    }
    (s, sails)
}

/// Cast-iron lamp post, its arm reaching towards +z
fn lamp_post() -> Shape {
    let iron = hex(0x2c3a36, METAL);
    let mut s = Shape::lathe_y(&[(-1.9, 0.17), (0.35, 0.17), (0.42, 0.12), (0.8, 0.1), (0.86, 0.13), (0.92, 0.075), (4.6, 0.05), (4.66, 0.085), (4.74, 0.05)], 12).smooth(0.5).tinted(iron);
    let curl: Vec<Vec3> = (0..=14).map(|k| {
        let a = k as f32 / 14.0 * PI;
        Vec3::new(0.0, 4.7 + a.sin() * 0.55, 0.62 - a.cos() * 0.62)
    }).collect();
    s.add(&Shape::tube(&curl, |_| 0.034, 8).tinted(iron), Transform::IDENTITY);
    let head = at(0.0, 4.62, 1.24);
    s.add(&Shape::lathe_y(&[(-0.02, 0.3), (0.02, 0.31), (0.16, 0.2), (0.27, 0.06), (0.34, 0.03)], 16).smooth(0.7).tinted(iron), head);
    s.add(&Shape::lathe_y(&[(-0.3, 0.0), (-0.27, 0.09), (-0.14, 0.19), (-0.02, 0.24)], 14).smooth(1.2).tinted(hex(0xffcf8a, LAMP)), head);
    s
}

pub fn garden_wall(line: &[Vec3]) -> Shape {
    let mut s = Shape::default();
    let stone = hex(0xeee6d6, STONE);
    let mut along = 0.0;
    let side = |k: usize| {
        let d = line[(k + 1).min(line.len() - 1)] - line[k.saturating_sub(1)];
        Vec3::new(d.z, 0.0, -d.x).normalize_or(Vec3::X) * 0.2
    };
    for k in 0..line.len() - 1 {
        let (a, b) = (line[k], line[k + 1]);
        let (sa, sb) = (side(k), side(k + 1));
        let next = along + a.distance(b);
        let (lo, hi) = (Vec3::Y * -0.7, Vec3::Y * 0.85);
        for f in [1.0f32, -1.0] {
            let p = [a + sa * f + lo, b + sb * f + lo, b + sb * f + hi, a + sa * f + hi];
            let uv = [Vec2::new(along, -0.7), Vec2::new(next, -0.7), Vec2::new(next, 0.85), Vec2::new(along, 0.85)];
            if f > 0.0 { s.face([p[1], p[0], p[3], p[2]], [uv[1], uv[0], uv[3], uv[2]], stone) } else { s.face(p, uv, stone) }
        }
        // Flat stones on top
        let middle = (a + b) / 2.0 + hi;
        let d = b - a;
        let t = Transform::from_translation(middle + Vec3::Y * 0.05).with_rotation(Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z)));
        s.block(Vec3::new(0.54, 0.12, d.length() - 0.03), t, hex(0xcfc6b4, STONE));
        along = next;
    }
    for (k, out) in [(0, 1.0f32), (line.len() - 1, -1.0)] {
        let _ = out;
        s.block(Vec3::new(0.52, 1.9, 0.52), Transform::from_translation(line[k] + Vec3::Y * 0.25), stone);
        s.block(Vec3::new(0.66, 0.14, 0.66), Transform::from_translation(line[k] + Vec3::Y * 1.26), hex(0xcfc6b4, STONE));
    }
    s
}

pub fn building_material(library: &Library) -> BuildingMaterial {
    BuildingMaterial {
        base: StandardMaterial::default(),
        extension: Building {
            albedo: library.albedo.clone(),
            surface: library.surface.clone(),
            noise: library.noise.clone(),
            contact: library.contact.clone(),
            bounce: library.bounce.clone(),
            settings: BuildingSettings { climate: default(), options: Vec4::ZERO, glints: [Vec4::ZERO; super::materials::GLINTS * 2] },
        },
    }
}

pub fn spawn(commands: &mut Commands, race: &Race, site: &Site, meshes: &mut Assets<Mesh>, material: &Handle<BuildingMaterial>) {
    for p in &site.plots {
        let (t, away) = race.world.track.closest(p.at.translation.x, p.at.translation.z);
        info!("site: {:?} t {t:.3} away {away:.0} at {:.0}", p.kind, p.at.translation);
    }
    let near = || VisibilityRange { start_margin: 0.0..0.0, end_margin: 90.0..100.0, use_aabb: false };
    let far = || VisibilityRange { start_margin: 90.0..100.0, end_margin: 4000.0..4001.0, use_aabb: false };
    let winter = race.world.weather.winter();
    let snowed = |mut s: Shape, near: bool, seed: u32| {
        if winter {
            let snow = super::winter::settle(&s, near, seed);
            s.add(&snow, Transform::IDENTITY);
        }
        s
    };
    if winter {
        super::winter::spawn(commands, race, meshes, material);
    }
    for plot in &site.plots {
        let mut put = |shape: Shape, range: Option<VisibilityRange>| {
            let shape = snowed(shape, range.as_ref().is_none_or(|r| r.start_margin.end <= 0.0), plot.seed);
            let mut e = commands.spawn((Level, plot.at, Visibility::default(), MeshMaterial3d(material.clone())));
            match range {
                Some(range) if range.start_margin.end <= 0.0 => e.insert((Upclose(shape.textured()), range)),
                Some(range) => e.insert((Mesh3d(meshes.add(shape.textured())), range)),
                None => e.insert(Mesh3d(meshes.add(shape.textured()))),
            };
        };
        match plot.kind {
            Kind::House | Kind::Chalet => {
                let chalet = plot.kind == Kind::Chalet;
                let (full, smoke, lights) = house(plot.seed, chalet, true);

                put(full, Some(near()));
                put(house(plot.seed, chalet, false).0, Some(far()));
                if race.daylight.night > 0.5 {
                    for p in lights {
                        commands.spawn((Level, Transform::from_translation(plot.at.transform_point(p)), Halo::ROOM));
                    }
                }
                for p in smoke {
                    commands.spawn((Level, Chimney { owed: plot.seed as f32 % 7.0 * 0.1, rate: 3.2, size: 1.0 }, Transform::from_translation(plot.at.transform_point(p))));
                }
            }
            Kind::Townhouse => {
                let coast = super::coast::riviera(&race.world.track, plot.at.translation.x, plot.at.translation.z) > 0.4;
                let built = street::townhouse(plot.seed, plot.size, true, coast);
                put(built.shape, Some(VisibilityRange { start_margin: 0.0..0.0, end_margin: 70.0..78.0, use_aabb: false }));
                put(street::townhouse(plot.seed, plot.size, false, coast).shape, Some(VisibilityRange { start_margin: 70.0..78.0, end_margin: 4000.0..4001.0, use_aabb: false }));
                commands.spawn((Level, Chimney { owed: plot.seed as f32 % 7.0 * 0.1, rate: 2.0, size: 0.8 }, Transform::from_translation(plot.at.transform_point(built.smoke))));
                if race.daylight.night > 0.5 {
                    // What the rooms throw on the front, floor by floor
                    for floor in 0..plot.size.y as usize {
                        let (low, high) = (floor as f32 * 2.8, floor as f32 * 2.8 + 2.9);
                        let here: Vec<Vec3> = built.panes.iter().copied().filter(|p| p.y > low && p.y <= high).collect();
                        if !here.is_empty() {
                            let middle = here.iter().sum::<Vec3>() / here.len() as f32 + Vec3::Z * 1.5;
                            commands.spawn((
                                Level,
                                Transform::from_translation(plot.at.transform_point(middle)),
                                PointLight { color: Color::srgb(1.0, 0.60, 0.26), intensity: 900.0 + 650.0 * here.len() as f32, range: 9.0, radius: 0.5, shadow_maps_enabled: false, ..default() },
                            ));
                        }
                    }
                    for p in built.aside {
                        commands.spawn((Level, Transform::from_translation(plot.at.transform_point(p)), Halo::ROOM));
                    }
                    for p in built.panes {
                        commands.spawn((Level, Halo::ROOM, Transform::from_translation(plot.at.transform_point(p)), super::glints::Glint { light: Vec3::new(1.0, 0.36, 0.06) * 85.0, radius: 0.42, kart: None }));
                    }
                    for p in built.lanterns {
                        commands.spawn((
                            Level,
                            Transform::from_translation(plot.at.transform_point(p) - Vec3::Y * 0.05),
                            super::glints::Glint { light: Vec3::new(1.0, 0.35, 0.05) * 420.0, radius: 0.13, kart: None },
                            Halo::LANTERN,
                            PointLight { color: Color::srgb(1.0, 0.62, 0.27), intensity: 8_500.0, range: 15.0, radius: 0.1, shadow_maps_enabled: false, ..default() },
                        ));
                    }
                }
            }
            Kind::Barn => put(barn(plot.seed), None),
            Kind::Church => put(church(plot.seed), None),
            Kind::Mill => {
                let (tower, sails) = mill();
                put(tower, None);
                commands.spawn((Level, Sails, plot.at * at(0.0, 10.7, 3.9), Mesh3d(meshes.add(sails.textured())), MeshMaterial3d(material.clone())));
            }
        }
    }
    let post = meshes.add(snowed(lamp_post(), true, 5).textured());
    for t in &site.lamps {
        commands.spawn((Level, *t, Mesh3d(post.clone()), MeshMaterial3d(material.clone())));
        if race.daylight.night > 0.5 {
            let head = *t * at(0.0, 4.3, 1.24);
            commands.spawn((
                Level,
                Transform::from_translation(head.translation).looking_to(Vec3::NEG_Y, Vec3::X),
                super::glints::Glint { light: Vec3::new(1.0, 0.40, 0.075) * 900.0, radius: 0.2, kart: None },
                Halo::POST,
                SpotLight { color: Color::srgb(1.0, 0.65, 0.30), intensity: 17_000.0, range: 32.0, radius: 0.15, outer_angle: 1.25, inner_angle: 0.6, shadow_maps_enabled: false, ..default() },
            ));
        }
    }
    if race.world.weather.winter() {
        let caps = super::winter::caps(&race.world.track, &race.world.terrain);
        info!("snow on the cliffs: {} points", caps.iter().map(|s| s.vertices.len()).sum::<usize>());
        for s in caps {
            commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
        }
    }
    for s in super::rock::barriers(&race.world.track) {
        commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
    }
    for s in street::pavement(&race.world.track) {
        commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
    }
    let mut points = 0;
    for (near, range) in [(true, 0.0..55.0f32), (false, 55.0..600.0)] {
        for (origin, s) in street::borders(&race.world.track, &site.edges, near) {
            if s.is_empty() {
                continue;
            }
            let s = snowed(s, near, points as u32);
            points += s.vertices.len();
            let fade = |a: f32| if a <= 0.0 { 0.0..0.0 } else { a..a + 6.0 };
            let seen = VisibilityRange { start_margin: fade(range.start), end_margin: fade(range.end), use_aabb: false };
            let mut e = commands.spawn((Level, Transform::from_translation(origin), Visibility::default(), MeshMaterial3d(material.clone()), seen));
            if near {
                e.insert(Upclose(s.textured()));
            } else {
                e.insert(Mesh3d(meshes.add(s.textured())));
            }
        }
    }
    info!("streets: {} borders, {points} points", site.edges.len());
    if !site.walls.is_empty() {
        for w in &site.walls {
            commands.spawn((Level, Mesh3d(meshes.add(snowed(garden_wall(w), true, 77).textured())), MeshMaterial3d(material.clone())));
        }
    }
}

/// A mesh too rich to be kept on the graphics card for every house of an island: it is sent there when
/// the camera comes near, well before it shows, and leaves once the street is far behind
#[derive(Component)]
pub struct Upclose(Mesh);

pub fn furnish(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    camera: Single<&Transform, With<Camera3d>>,
    rich: Query<(Entity, &Transform, &Upclose, Has<Mesh3d>), Without<Camera3d>>,
) {
    let mut ahead: Option<(f32, Entity, &Upclose)> = None;
    for (entity, at, mesh, sent) in &rich {
        let d = at.translation.distance(camera.translation);
        if sent {
            if d > 240.0 {
                commands.entity(entity).remove::<Mesh3d>();
            }
        } else if d < 115.0 {
            commands.entity(entity).insert(Mesh3d(meshes.add(mesh.0.clone())));
        } else if d < 200.0 && ahead.as_ref().is_none_or(|a| d < a.0) {
            ahead = Some((d, entity, mesh));
        }
    }
    // One a picture, so that arriving in a town never shows
    if let Some((_, entity, mesh)) = ahead {
        commands.entity(entity).insert(Mesh3d(meshes.add(mesh.0.clone())));
    }
}

pub fn animate(race: Option<Res<Race>>, time: Res<Time>, mut sails: Query<&mut Transform, With<Sails>>) {
    let Some(race) = race else { return };
    let wind = 0.35 + race.world.weather.sky.storm * 0.8;
    for mut t in &mut sails {
        t.rotate_local_z(time.delta_secs() * wind);
    }
}
