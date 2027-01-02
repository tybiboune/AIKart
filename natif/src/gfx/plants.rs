//! Vegetation and rocks: trees grown branch by branch, bushes, boulders, and the grass.

use super::land::ground_material;
use super::materials::*;
use super::nursery::{melt, Kit, Nursery};
use super::shape::{Shape, Turning, Vertex};
use super::feet::{bed, dress, perch, skirt, verge, Perch, Soil};
use super::grove::{fern, flowing, limb, root, stub, trunk, wind, Canopy, Crown, Habit, Pad};
use super::textures::{bouquet, clamp_sampler, fir_bough, flower_cell, foliage_cell, whole_fir, Layer, BEECH, BIRCH, OAK, PINE, TWIG};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::{fbm, lerp, smoothstep};
use aikart_sim::scenery::Scene;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, OUTER_Y, WATER_LEVEL};
use aikart_sim::track::{wrap, Layout, Style, Track, BANK_REACH, SHOULDER_WIDTH};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, VisibilityRange};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::{PI, TAU};

pub const GRASS_TILE: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Species {
    Oak,
    Birch,
    Fir,
    Bush,
    /// The south: umbrella pines, cypresses, and bushes in flower
    Pine,
    Cypress,
    Oleander,
}
/// Meshes of a tree at three distances: wood, leaves
struct Grown {
    wood: Shape,
    leaves: Shape,
    /// Bare boughs, cut out of a plate of their own
    dead: Shape,
    height: f32,
}

/// A spray of leaves: two crossed cards, whose normals follow the round shape of the crown
fn spray(out: &mut Shape, at: Vec3, dir: Vec3, size: f32, uv: Rect, crown: Vec3, radius: f32, rng: &mut Rng, cards: usize) {
    tuft(out, at, dir, size, uv, (crown, radius), None, rng, cards);
}

/// The same within a cushion of leaves, one of those a large tree is made of (its middle, its radius): each has its
/// own lit top and its own dark underside, and the crown stops being an even cloud
fn tuft(out: &mut Shape, at: Vec3, dir: Vec3, size: f32, uv: Rect, (crown, radius): (Vec3, f32), cushion: Option<(Vec3, f32)>, rng: &mut Rng, cards: usize) {
    let dir = dir.normalize_or(Vec3::Y);
    let spin = rng.f() * TAU;
    let phase = rng.f();
    let mut shade = smoothstep(0.25, 1.05, at.distance(crown) / radius);
    let whole = (at - crown).normalize_or(Vec3::Y);
    if let Some((middle, wide)) = cushion {
        let up = (at - middle).dot((Vec3::Y + whole * 0.7).normalize()) / wide;
        shade *= 0.22 + 0.78 * smoothstep(-0.75, 0.55, up);
    }
    for k in 0..cards {
        let around = Quat::from_axis_angle(dir, spin + k as f32 * PI / cards as f32);
        let side = around * dir.any_orthonormal_vector();
        let droop = Vec3::Y * -0.12 * size;
        let corners = [
            (at - side * size * 0.5, Vec2::new(uv.min.x, uv.max.y), 0.35),
            (at + side * size * 0.5, Vec2::new(uv.max.x, uv.max.y), 0.35),
            (at + side * size * 0.5 + dir * size + droop, Vec2::new(uv.max.x, uv.min.y), 1.0),
            (at - side * size * 0.5 + dir * size + droop, Vec2::new(uv.min.x, uv.min.y), 1.0),
        ];
        let ids = corners.map(|(p, uv, free)| {
            let mut n = (p - crown).normalize_or(Vec3::Y) + Vec3::Y * 0.25;
            if let Some((middle, wide)) = cushion {
                n = n * 0.55 + (p - middle) / wide * 0.85;
            }
            out.vertex(p, n.normalize(), uv, Vec4::new(free, shade, phase, 1.0))
        });
        out.quad(ids[0], ids[1], ids[2], ids[3]);
    }
}

/// A spray that turns to the eye: one picture is enough, and its leaves are never stretched.
/// `light`: the normal at a point and its share of light
fn facing(out: &mut Shape, middle: Vec3, size: f32, uv: Rect, upright: bool, light: &dyn Fn(Vec3) -> (Vec3, f32), rng: &mut Rng) {
    let (a, phase) = (rng.f() * TAU, rng.f());
    let side = Vec3::new(a.cos(), 0.0, a.sin()) * size * 0.5;
    let up = if upright { Vec3::Y } else { (Vec3::Y + Vec3::new(rng.centered(), 0.0, rng.centered()) * 1.6).normalize() };
    let up = (up - side * up.dot(side) / side.length_squared()).normalize() * size * 0.5;
    let corners = [(-side - up, uv.min.x, uv.max.y, 0.25, false), (side - up, uv.max.x, uv.max.y, 0.25, true), (side + up, uv.max.x, uv.min.y, 0.75, true), (up - side, uv.min.x, uv.min.y, 0.75, false)];
    let ids = corners.map(|(d, u, v, free, right)| {
        let (n, shade) = light(middle + d);
        let id = out.vertex(middle + d, n, Vec2::new(u, v), Vec4::new(free, shade, phase, 1.0));
        out.turning(id, middle, size, right, if upright { Turning::Upright } else { Turning::Leaning });
        id
    });
    out.quad(ids[0], ids[1], ids[2], ids[3]);
}

/// A bough of a fir from the trunk to its tip, painted from the side on one card; `load`: which of the four
fn bough(out: &mut Shape, root: Vec3, way: Vec3, len: f32, load: usize, shade: f32, rng: &mut Rng) {
    let (uv, phase) = (fir_bough(load), rng.f());
    // It sags under its weight: the shader knows by how much from the phase
    let (fall, drop) = (0.05 + 0.5 * phase).sin_cos();
    let (along, up) = ((way * drop - Vec3::Y * fall) * len * 0.5, (Vec3::Y * drop + way * fall) * len * 0.25);
    let middle = root + along;
    let n = (way * 0.45 + Vec3::Y * 0.9).normalize();
    let ids = [(-along - up, uv.min.x, uv.max.y, 0.25, false), (along - up, uv.max.x, uv.max.y, 0.25, true), (along + up, uv.max.x, uv.min.y, 0.75, true), (up - along, uv.min.x, uv.min.y, 0.75, false)].map(|(d, u, v, free, tip)| {
        // Deep near the trunk, in the light at the tip
        let id = out.vertex(middle + d, n, Vec2::new(u, v), Vec4::new(free, shade * if tip { 1.0 } else { 0.35 }, phase, 1.0));
        out.turning(id, middle, len, tip, Turning::Bough);
        id
    });
    out.quad(ids[0], ids[1], ids[2], ids[3]);
}
/// A whole fir on one card that turns to the eye, or on two that cross for the far tiles
fn painted_fir(out: &mut Shape, foot: Vec3, height: f32, uv: Rect, turns: bool, turn: f32, phase: f32) {
    let middle = foot + Vec3::Y * height * 0.5;
    for k in 0..if turns { 1 } else { 2 } {
        let side = Quat::from_rotation_y(turn + k as f32 * PI / 2.0) * Vec3::X * height * 0.25;
        let up = Vec3::Y * height * 0.5;
        let ids = [(-side - up, uv.min.x, uv.max.y, 0.25, false), (side - up, uv.max.x, uv.max.y, 0.25, true), (side + up, uv.max.x, uv.min.y, 0.75, true), (up - side, uv.min.x, uv.min.y, 0.75, false)].map(|(d, u, v, free, right)| {
            let id = out.vertex(middle + d, (d.with_y(0.0).normalize_or_zero() * 0.5 + Vec3::Y * 0.8).normalize(), Vec2::new(u, v), Vec4::new(free, if free > 0.5 { 0.9 } else { 0.55 }, phase, 1.0));
            if turns {
                out.turning(id, middle, height, right, Turning::Tree);
            }
            id
        });
        out.quad(ids[0], ids[1], ids[2], ids[3]);
    }
}

/// How a spray takes the light within its cushion and its crown
fn lit(middle: Vec3, (crown, radius): (Vec3, f32), (heart, wide): (Vec3, f32)) -> impl Fn(Vec3) -> (Vec3, f32) {
    let whole = (middle - crown).normalize_or(Vec3::Y);
    let up = (middle - heart).dot((Vec3::Y + whole * 0.7).normalize()) / wide;
    let shade = smoothstep(0.25, 1.05, middle.distance(crown) / radius) * (0.22 + 0.78 * smoothstep(-0.75, 0.55, up));
    move |p| ((((p - crown).normalize_or(Vec3::Y) + Vec3::Y * 0.25) * 0.55 + (p - heart) / wide * 0.85).normalize_or(Vec3::Y), shade)
}

/// The leaves of a cushion: a shell of sprays, lit on its top and dark below. `flat`: its height for its width
#[allow(clippy::too_many_arguments)]
fn cushion(out: &mut Shape, pad: &Pad, flat: f32, count: usize, cards: usize, scale: f32, cells: &[(u8, u8)], crown: (Vec3, f32), rng: &mut Rng) {
    let spin = rng.f() * TAU;
    for s in 0..count {
        let f = (s as f32 + 0.5) / count as f32;
        // From the underside, which stays thin, to the top
        let y = if count < 3 { 0.35 } else { -0.38 + 1.34 * f };
        let ring = (1.0 - y * y).max(0.0).sqrt();
        let a = spin + s as f32 * 2.399963 + rng.centered() * 0.5;
        let way = Vec3::new(a.cos() * ring, y, a.sin() * ring);
        let at = pad.at + way * Vec3::new(1.0, flat, 1.0) * pad.wide * rng.range(0.50, 0.86);
        let dir = (way * Vec3::new(1.0, 0.75, 1.0) + pad.dir * 0.35 + Vec3::new(rng.centered(), rng.centered() * 0.6, rng.centered()) * 0.7).normalize_or(Vec3::Y);
        let size = pad.wide * 0.92 * scale * rng.range(0.82, 1.18);
        let uv = bouquet(cells, rng);
        if cards == 0 {
            let size = size * 0.84;
            facing(out, at + dir * size * 0.06, size, uv, false, &lit(at, crown, (pad.at, pad.wide)), rng);
            continue;
        }
        tuft(out, at - dir * size * 0.42, dir, size, uv, crown, Some((pad.at, pad.wide)), rng, cards);
    }
}

/// How many sprays a cushion holds at each distance, how many cards each (0: one that turns to the eye), and their size
fn filling(detail: usize, distant: bool, thin: bool, full: [usize; 3]) -> (usize, usize, f32) {
    if thin {
        (1, 1, 2.1)
    } else if distant {
        (1, 2, 1.9)
    } else {
        (full[detail], 0, [1.0, 1.36, 1.80][detail])
    }
}

/// One oak in a few is a beech
fn is_beech(seed: u32) -> bool {
    seed / 17 % 4 == 3
}

/// `detail`: 0 near, 1 middle, 2 far, 3 melted into a tile of distant trees, 4 melted into a tile on the horizon
fn grow(species: Species, seed: u32, detail: usize, bare: bool) -> Grown {
    let mut rng = Rng::new(seed);
    let (mut wood, mut leaves) = (Shape::default(), Shape::default());
    let distant = detail > 2;
    let thin = detail > 3;
    let detail = detail.min(2);
    match species {
        Species::Oak => {
            // One tree in four is a beech: smoother, taller, its boughs rise then bow
            let beech = is_beech(seed);
            let height = if beech { rng.range(11.0, 13.5) } else { rng.range(9.5, 12.5) };
            let r = height * if beech { rng.range(0.036, 0.045) } else { rng.range(0.044, 0.058) };
            // A short heavy bole that leans one way, then the other, then great boughs that carry the crown
            let mut dead = Shape::default();
            let split = height * if beech { rng.range(0.36, 0.44) } else { rng.range(0.32, 0.40) };
            let lean = Vec3::new(rng.centered(), 0.0, rng.centered()).normalize_or(Vec3::X) * height * rng.range(0.06, 0.15);
            let swing = Vec3::new(-lean.z, 0.0, lean.x).normalize() * height * rng.range(0.015, 0.045);
            let bole: Vec<Vec3> = (0..=6)
                .map(|k| {
                    let f = k as f32 / 6.0;
                    lean * (f * 0.55 + 0.45 * (f * PI * 1.25).sin()) + swing * (f * TAU * 0.72).sin() + Vec3::Y * split * 1.3 * f
                })
                .collect();
            let turn = rng.f() * TAU;
            let roots: Vec<f32> = (0..7).map(|k| turn + (k as f32 + rng.f() * 0.7) / 7.0 * TAU).collect();
            trunk(&mut wood, &bole, r, r * 0.66, 1.45, &roots, [30, 14, 6][detail], seed as i32);
            let mut close = Rng::new(seed + 7);
            if detail < 2 {
                for a in &roots {
                    root(&mut wood, *a, r, &mut close);
                }
                // Boughs lost long ago
                for _ in 0..1 + close.below(2) {
                    let f = close.range(0.3, 0.72);
                    let a = close.f() * TAU;
                    let way = Vec3::new(a.cos(), 0.0, a.sin());
                    let k = f * 6.0;
                    let from = bole[k as usize].lerp(bole[k as usize + 1], k.fract());
                    let size = r * close.range(3.2, 5.0);
                    let uv = super::textures::plate_cell(if f < 0.5 { 12 + close.below(4) } else { close.below(12) });
                    tuft(&mut dead, from + way * r * 0.8, way + Vec3::Y * close.range(0.1, 0.8), size, uv, (from, size), None, &mut close, 2);
                    stub(&mut wood, from + way * r * 0.55, way + Vec3::Y * close.range(0.3, 1.0), r * close.range(1.3, 2.4), r * close.range(0.22, 0.34));
                }
            }
            let habit = if beech {
                Habit { wander: 0.26, rise: 0.10, droop: 0.24, pad: height * 0.130, floor: height * 0.34 }
            } else {
                Habit { wander: 0.46, rise: 0.16, droop: 0.03, pad: height * 0.118, floor: height * 0.34 }
            };
            let mut crown = Crown::default();
            let mut pads = vec![];
            let top = bole[6];
            let spin = rng.f() * TAU;
            let count = 6;
            for k in 0..count {
                let a = spin + (k as f32 + rng.centered() * 0.7) / count as f32 * TAU;
                let from = bole[4].lerp(top, k as f32 / count as f32);
                // The lowest go far and almost level, the highest climb
                let up = if beech { rng.range(0.55, 1.0) } else { rng.range(0.10, 0.34) + 0.75 * k as f32 / count as f32 };
                let long = height * rng.range(0.40, 0.58) * (1.0 - 0.18 * k as f32 / count as f32);
                wind(&mut crown, &mut pads, from, Vec3::new(a.cos(), up, a.sin()), long, r * rng.range(0.40, 0.56), 2, &habit, &mut rng);
            }
            // The leader goes on to the top
            wind(&mut crown, &mut pads, top - Vec3::Y * 0.2, Vec3::Y - lean * 0.06, height * if beech { 0.50 } else { 0.40 }, r * 0.60, 2, &habit, &mut rng);
            let centre = lean * 0.7 + Vec3::Y * height * 0.58;
            let radius = height * 0.50;
            for b in &crown.boughs {
                if b.level + 1 > detail && (detail < 2 || b.level == 2) {
                    let sides = [[4, 6, 10], [3, 4, 6], [3, 3, 4]][detail][b.level];
                    let sway = [(0.3, 0.6), (0.12, 0.35), (0.0, 0.14)][b.level];
                    let path = if detail == 0 && b.level > 0 { flowing(&b.path, 2) } else { b.path.clone() };
                    limb(&mut wood, &path, b.r.0, b.r.1, sides, sway, [0.0, 0.15, 0.55][b.level]);
                }
            }
            // A few boughs have died inside the crown, or at its edge
            if detail < 2 {
                for b in crown.boughs.iter().filter(|b| b.level == 1) {
                    if !close.chance(0.40) {
                        continue;
                    }
                    let k = close.below(b.path.len() - 1);
                    let (from, way) = (b.path[k].lerp(b.path[k + 1], close.f()), (b.path[k + 1] - b.path[k]).normalize_or(Vec3::Y));
                    let turn = Vec3::new(close.centered(), close.centered() * 0.8 - 0.2, close.centered()) * 1.6;
                    let uv = super::textures::plate_cell(close.below(16));
                    tuft(&mut dead, from, way + turn, height * close.range(0.10, 0.19), uv, (from, height * 0.2), None, &mut close, 2);
                }
            }
            // Without its leaves the crown lets the sky through
            let (each, cards, scale) = filling(detail, distant, thin, if bare { [8, 4, 2] } else { [16, 8, 3] });
            let cells = if beech { BEECH } else { OAK };
            for (k, pad) in pads.iter().enumerate() {
                let mut own = Rng::new(seed * 131 + k as u32);
                if thin && k % 2 == 1 {
                    continue;
                }
                // Here and there a hole, through which the sky shows
                let edge = smoothstep(0.55, 0.95, pad.at.distance(centre) / radius);
                if !distant && own.chance(0.40 - 0.20 * edge) {
                    continue;
                }
                // Flat storeys with air between them, where the boughs show
                cushion(&mut leaves, pad, if beech { 0.24 } else { 0.28 }, each, cards, scale, &cells, (centre, radius), &mut own);
                // Loose twigs run ahead of the leaves: the outline of a crown is never the edge of a cushion
                if !beech && !bare && detail < 2 {
                    for _ in 0..[2, 1][detail] {
                        if !own.chance(edge * 0.7) {
                            continue;
                        }
                        let way = ((pad.at - centre).normalize_or(Vec3::Y) + Vec3::new(own.centered(), own.centered() * 0.7 + 0.25, own.centered()) * 0.9).normalize_or(Vec3::Y);
                        // Most of it stays within the leaves: only its tips stand out
                        let size = pad.wide * own.range(0.80, 1.10);
                        let middle = pad.at + way * (pad.wide * 0.46 + size * 0.20);
                        facing(&mut leaves, middle, size, bouquet(&TWIG, &mut own), false, &|p| ((p - centre).normalize_or(Vec3::Y), 0.92), &mut own);
                    }
                }
            }
            Grown { wood, leaves, dead, height }
        }
        Species::Birch => {
            let height = rng.range(8.5, 11.5);
            let r = height * 0.019;
            let lean = Vec3::new(rng.centered(), 0.0, rng.centered()).normalize_or(Vec3::X);
            // Often two stems from the same foot, that draw apart
            let stems = if rng.chance(0.55) { 2 } else { 1 };
            let crown = Vec3::Y * height * 0.66;
            let crown_radius = height * 0.30;
            let (each, cards, scale) = if thin { (1, 1, 1.9) } else if distant { (1, 2, 1.7) } else { ([4, 3, 1][detail], 2, [1.0, 1.2, 1.7][detail]) };
            for stem in 0..stems {
                let way = if stem == 0 { lean } else { -lean + Vec3::new(-lean.z, 0.0, lean.x) * 0.5 };
                let tall = height * if stem == 0 { 1.0 } else { rng.range(0.72, 0.9) };
                let (bow, sweep) = (height * rng.range(0.09, 0.17), rng.centered() * height * 0.07);
                let path: Vec<Vec3> = (0..=7)
                    .map(|k| {
                        let f = k as f32 / 7.0;
                        // Out at once, upright further up, and the top nods
                        way * bow * (f * PI * 0.66).sin() + Vec3::new(-way.z, 0.0, way.x) * sweep * (f * TAU * 0.7).sin() * f + Vec3::Y * tall * 0.92 * f
                    })
                    .collect();
                let roots: Vec<f32> = (0..5).map(|k| (k as f32 + rng.f()) / 5.0 * TAU).collect();
                trunk(&mut wood, &path, r * if stem == 0 { 1.3 } else { 1.05 }, r * 0.16, 1.1, &roots, [11, 6, 4][detail], (seed + stem) as i32);
                if detail == 0 && stem == 0 {
                    let mut close = Rng::new(seed + 7);
                    for a in &roots {
                        root(&mut wood, *a, r * 1.2, &mut close);
                    }
                }
                let clear = 0.26;
                let boughs = if stems == 2 { 9 } else { 13 };
                for b in 0..boughs {
                    let f = (b as f32 + rng.f() * 0.7) / boughs as f32;
                    let on = (clear + (0.97 - clear) * f) * 7.0;
                    let i = (on as usize).min(6);
                    let from = path[i].lerp(path[i + 1], on - i as f32);
                    let a = b as f32 * 2.4 + rng.centered() * 0.8;
                    let out = Vec3::new(a.cos(), 0.0, a.sin());
                    let reach = height * 0.24 * (1.0 - (f * 1.35 - 0.45).powi(2)).max(0.16).sqrt() * rng.range(0.72, 1.2);
                    // It climbs, arches over, and its end hangs
                    let bough = [from, from + out * reach * 0.42 + Vec3::Y * reach * 0.52, from + out * reach * 0.86 + Vec3::Y * reach * 0.62, from + out * reach * 1.12 + Vec3::Y * reach * 0.30];
                    if detail < 2 {
                        limb(&mut wood, &bough, r * 0.40 * (1.0 - f * 0.45), r * 0.06, [5, 3][detail], (0.0, 0.5), 0.0);
                    }
                    let mut own = Rng::new(seed * 97 + stem * 31 + b as u32);
                    if thin && b % 2 == 1 {
                        continue;
                    }
                    for s in 0..each {
                        let g = (0.9 + 2.0 * (s as f32 + own.f()) / each as f32).min(2.99);
                        let at = bough[g as usize].lerp(bough[g as usize + 1], g.fract());
                        // The picture hangs from the bough by its top
                        let size = height * 0.225 * scale * own.range(0.75, 1.2);
                        let dir = (Vec3::Y * 1.0 - out * own.range(0.0, 0.30) + Vec3::new(own.centered(), 0.0, own.centered()) * 0.25).normalize();
                        let pad = (at - Vec3::Y * size * 0.35, size * 0.62);
                        let uv = bouquet(&BIRCH, &mut own);
                        if distant {
                            tuft(&mut leaves, at - dir * size * 0.88, dir, size, uv, (crown, crown_radius), Some(pad), &mut own, cards);
                        } else {
                            let middle = at - Vec3::Y * size * 0.42;
                            facing(&mut leaves, middle, size, uv, true, &lit(middle, (crown, crown_radius), pad), &mut own);
                        }
                    }
                }
            }
            Grown { wood, leaves, dead: Shape::default(), height }
        }
        Species::Fir => {
            let height = rng.range(9.0, 14.0);
            let r = height * if bare { 0.020 } else { 0.023 };
            let roots: Vec<f32> = (0..6).map(|k| (k as f32 + rng.f() * 0.7) / 6.0 * TAU).collect();
            // Pushed aside when it was young, it found the vertical again: the foot bends, the top is straight
            let side = Vec3::new(rng.centered(), 0.0, rng.centered()).normalize_or(Vec3::X) * height * rng.range(0.004, 0.014);
            let swing = Vec3::new(-side.z, 0.0, side.x) * 0.5;
            let stem = |f: f32| side * (f * PI * 0.85).sin() + swing * (f * TAU * 0.8).sin() * f + Vec3::Y * height * 0.97 * f;
            let model = [0, 2, 1, 0, 2, 1, 0][seed as usize / 17 % 7];
            // How much of its picture each tree fills, and how far its lowest boughs reach
            let (fills, wide) = [(1.03 / 0.90, 0.27), (1.03 / 0.98, 0.20), (0.86 / 0.53, 0.36)][model];
            if detail > 0 {
                // From here on a picture of the whole tree, and the foot of its trunk
                limb(&mut wood, &[stem(0.0) - Vec3::Y * 0.3, stem(0.04), stem(0.08)], r, r * 0.8, 4, (0.0, 0.3), 0.0);
                painted_fir(&mut leaves, Vec3::Y * -height * 0.01, height * fills, whole_fir(model, seed % 2 == 0), !distant, rng.f() * TAU, rng.f());
                return Grown { wood, leaves, dead: Shape::default(), height };
            }
            trunk(&mut wood, &(0..=8).map(|k| stem(k as f32 / 8.0 * 0.94)).collect::<Vec<_>>(), r, r * 0.10, 1.2, &roots, 11, seed as i32);
            // The picture of the whole tree is its heart, real boughs come out of it on every side
            painted_fir(&mut leaves, Vec3::Y * -height * 0.01, height * fills, whole_fir(model, seed % 2 == 0), true, 0.0, rng.f());
            let mut close = Rng::new(seed + 7);
            if !bare {
                for a in &roots {
                    root(&mut wood, *a, r, &mut close);
                }
            }
            // One side has less light than the other
            let (poor, loss) = (rng.f() * TAU, rng.range(0.05, 0.34));
            // Tiers of great boughs with dark gaps between them, where the trunk shows; no two trees are built alike
            let whorls = rng.range(8.0, 10.5) as usize;
            for w in 0..whorls {
                let f = ((w as f32 + rng.centered() * 0.35) / whorls as f32).max(0.0);
                let y = height * (0.17 + 0.72 * f.powf(0.92));
                let reach = height * wide * (1.0 - f).powf(0.95) + 0.30;
                let count = (6.5 * (1.0 - f * 0.35)) as usize;
                let turn = rng.f() * TAU;
                for k in 0..count {
                    let a = turn + k as f32 / count as f32 * TAU + rng.centered() * 0.5;
                    // No two boughs of a tier have the same length, and some are missing
                    let whole = if f < 0.8 && rng.chance(0.12) { 0.5 } else { 1.0 };
                    let len = reach * rng.range(0.80, 1.20) * (1.0 - loss * (0.5 + 0.5 * (a - poor).cos())) * whole;
                    let way = Vec3::new(a.cos(), 0.0, a.sin());
                    let root = stem((y + rng.centered() * height * 0.03) / (height * 0.97)) - way * len * 0.06 - Vec3::Y * len * 0.05;
                    bough(&mut leaves, root, way, len * 1.08, [0, 1, 0, 3, 1, 3, 1][rng.below(7) as usize], rng.range(0.62, 0.84) + f * 0.16, &mut rng);
                }
            }
            Grown { wood, leaves, dead: Shape::default(), height }
        }
        Species::Bush => {
            let height = rng.range(1.1, 1.9);
            let crown = Vec3::Y * height * 0.35;
            let count = [30, 18, 9][detail];
            for _ in 0..count {
                let a = rng.f() * TAU;
                let up = rng.range(0.1, 1.0);
                let dir = Vec3::new(a.cos() * (1.1 - up * 0.7), up, a.sin() * (1.1 - up * 0.7)).normalize();
                let at = dir * height * rng.range(0.1, 0.55);
                let size = height * rng.range(0.42, 0.62) * [1.0, 1.25, 1.7][detail];
                if distant {
                    spray(&mut leaves, at, dir, size, foliage_cell(Vec2::ONE), crown, height * 0.75, &mut rng, 2);
                } else {
                    let middle = at + dir * size * 0.45;
                    facing(&mut leaves, middle, size, foliage_cell(Vec2::ONE), false, &lit(middle, (crown, height * 0.95), (crown, height * 0.95)), &mut rng);
                }
            }
            limb(&mut wood, &[Vec3::Y * -0.3, Vec3::Y * height * 0.4], 0.04, 0.02, 4, (0.0, 0.0), 0.0);
            Grown { wood, leaves, dead: Shape::default(), height }
        }
        Species::Pine => {
            let height = rng.range(9.0, 12.5);
            let r = height * 0.032;
            // The wind of the coast has bent it one way, then the light the other
            let lean = Vec3::new(rng.centered(), 0.0, rng.centered()).normalize_or(Vec3::X) * height * rng.range(0.10, 0.20);
            let swing = height * rng.range(0.05, 0.11);
            let on = |f: f32| lean * f * f + lean.normalize() * swing * (f * TAU * 0.86).sin() * (0.35 + 0.65 * f) + Vec3::Y * height * 0.82 * f;
            let bole: Vec<Vec3> = (0..=8).map(|k| on(k as f32 / 8.0)).collect();
            let roots: Vec<f32> = (0..6).map(|k| (k as f32 + rng.f()) / 6.0 * TAU).collect();
            trunk(&mut wood, &bole, r, r * 0.42, 1.2, &roots, [16, 8, 5][detail], seed as i32);
            if detail == 0 {
                let mut close = Rng::new(seed + 7);
                for a in &roots {
                    root(&mut wood, *a, r, &mut close);
                }
                for _ in 0..3 {
                    let (f, a) = (close.range(0.35, 0.66), close.f() * TAU);
                    let way = Vec3::new(a.cos(), 0.0, a.sin());
                    stub(&mut wood, on(f) + way * r * 0.5, way + Vec3::Y * close.range(-0.1, 0.5), close.range(0.4, 1.3), r * close.range(0.14, 0.24));
                }
            }
            let habit = Habit { wander: 0.40, rise: 0.12, droop: 0.05, pad: height * 0.145, floor: height * 0.36 };
            let (mut crown, mut pads) = (Crown::default(), vec![]);
            let spin = rng.f() * TAU;
            for k in 0..7 {
                let a = spin + (k as f32 + rng.centered() * 0.6) * 2.399963;
                let f = 0.60 + 0.40 * k as f32 / 6.0;
                wind(&mut crown, &mut pads, on(f), Vec3::new(a.cos(), rng.range(0.15, 0.55), a.sin()), height * rng.range(0.27, 0.36) * (1.12 - 0.3 * (f - 0.6) / 0.4), r * 0.40, 2, &habit, &mut rng);
            }
            for b in &crown.boughs {
                if b.level + 1 > detail && (detail < 2 || b.level == 2) {
                    let path = if detail == 0 && b.level > 0 { flowing(&b.path, 2) } else { b.path.clone() };
                    limb(&mut wood, &path, b.r.0, b.r.1, [[4, 5, 8], [3, 4, 5], [3, 3, 4]][detail][b.level], [(0.3, 0.6), (0.1, 0.35), (0.0, 0.14)][b.level], 0.0);
                }
            }
            let middle = on(1.0) - Vec3::Y * height * 0.10;
            let (each, cards, scale) = filling(detail, distant, thin, [14, 7, 3]);
            for (k, pad) in pads.iter().enumerate() {
                let mut own = Rng::new(seed * 131 + k as u32);
                if thin && k % 2 == 1 {
                    continue;
                }
                if !distant && own.chance(0.14) {
                    continue;
                }
                cushion(&mut leaves, pad, 0.34, each, cards, scale, &PINE, (middle, height * 0.42), &mut own);
            }
            Grown { wood, leaves, dead: Shape::default(), height }
        }
        Species::Cypress => {
            let height = rng.range(8.0, 12.0);
            limb(&mut wood, &[Vec3::Y * -0.4, Vec3::Y * height * 0.5], height * 0.016, height * 0.006, [8, 5, 4][detail], (0.0, 0.0), 0.0);
            let (count, scale) = [(150, 1.0), (72, 1.35), (34, 1.8)][detail];
            let (count, scale) = if distant { (17, scale * 1.3) } else { (count, scale) };
            for k in 0..count {
                let f = (k as f32 + rng.f()) / count as f32;
                let a = k as f32 * 2.399963 + rng.centered() * 0.5;
                // A spindle: full from the ground, pointed at the top
                let wide = height * 0.085 * ((f + 0.05) * 3.4).min(1.0) * (1.0 - f).powf(0.55);
                let axis = Vec3::Y * height * (0.03 + 0.86 * f);
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let dir = (Vec3::Y + out * rng.range(0.1, 0.36)).normalize();
                let size = height * 0.115 * scale * rng.range(0.85, 1.15) * (1.0 - f * 0.35);
                spray(&mut leaves, axis + out * wide * 0.75, dir, size, foliage_cell(Vec2::Y), axis - Vec3::Y * 0.4, wide + 0.35, &mut rng, 2);
            }
            Grown { wood, leaves, dead: Shape::default(), height }
        }
        Species::Oleander => {
            let height = rng.range(1.7, 2.6);
            let crown = Vec3::Y * height * 0.4;
            let count = [34, 18, 9][detail];
            for k in 0..count * if bare { 1 } else { 2 } {
                let a = rng.f() * TAU;
                let up = rng.range(0.1, 1.0);
                let dir = Vec3::new(a.cos() * (1.0 - up * 0.65), up, a.sin() * (1.0 - up * 0.65)).normalize();
                let wide = [1.0, 1.3, 1.8][detail];
                if k < count {
                    spray(&mut leaves, dir * height * rng.range(0.1, 0.5), dir, height * rng.range(0.38, 0.55) * wide, foliage_cell(Vec2::X), crown, height * 0.7, &mut rng, 2);
                } else {
                    // Spikes of pink flowers all around
                    let size = height * rng.range(0.26, 0.36) * wide;
                    spray(&mut leaves, dir * height * rng.range(0.52, 0.72), (dir + Vec3::Y * 0.3).normalize(), size, flower_cell(0), crown - Vec3::Y, height * 0.6, &mut rng, 2);
                }
            }
            limb(&mut wood, &[Vec3::Y * -0.3, Vec3::Y * height * 0.4], 0.04, 0.02, 4, (0.0, 0.0), 0.0);
            Grown { wood, leaves, dead: Shape::default(), height }
        }
    }
}

/// Do the lowest boughs of a tree that stands at `x, z` pass above the karts? `low`: their height, `reach`: how far they go
fn headroom(track: &Track, terrain: &Terrain, x: f32, z: f32, low: f32, reach: f32) -> bool {
    let (t, d) = track.closest(x, z);
    d > track.width() / 2.0 + reach || terrain.height(x, z) + low > track.frame(t).pos.y + 3.0
}

/// A boulder: a sphere worn by noise, with flat broken faces
/// `moss`: how much of it is green
fn boulder(seed: u32, moss: f32) -> Shape {
    rounded(seed, moss, 28)
}
fn pebble(seed: u32, moss: f32) -> Shape {
    rounded(seed, moss, 9)
}
fn rounded(seed: u32, moss: f32, segments: usize) -> Shape {
    let mut rng = Rng::new(seed);
    let cuts: Vec<(Vec3, f32)> = (0..9)
        .map(|_| (Vec3::new(rng.centered(), rng.centered() * 0.8, rng.centered()).normalize_or(Vec3::Y), rng.range(0.62, 0.92)))
        .collect();
    let stretch = Vec3::new(rng.range(0.9, 1.35), rng.range(0.6, 0.95), rng.range(0.85, 1.2));
    let s = seed as i32;
    let mut shape = Shape::sphere(1.0, segments);
    for v in &mut shape.vertices {
        let mut p = v.pos;
        for (n, d) in &cuts {
            let over = p.dot(*n) - d;
            if over > 0.0 {
                p -= *n * over * 0.80;
            }
        }
        let bump = fbm(p.x * 2.1 + p.y, p.z * 2.1 - p.y, s, 4) * 0.19;
        *v = Vertex { pos: (p * (1.0 + bump)) * stretch, color: Vec4::new(0.0, 0.0, 0.0, 1.0), ..*v };
    }
    let mut shape = shape.smooth(0.55);
    for v in &mut shape.vertices {
        let green = moss * smoothstep(0.05, 0.55, v.normal.y + fbm(v.pos.x * 3.0, v.pos.z * 3.0 + v.pos.y * 2.0, s + 5, 3) * 0.7);
        v.color = Vec4::new(green, 0.0, 0.0, 1.0 - green);
    }
    shape
}

struct Placed {
    at: Transform,
}

/// Chooses places by trying points at random and keeping them according to the land
fn scatter(rng: &mut Rng, draw: impl Fn(&mut Rng) -> Vec2, tries: usize, spacing: f32, taken: &mut Vec<(Vec2, f32)>, keep: impl Fn(f32, f32, &mut Rng) -> Option<Transform>) -> Vec<Placed> {
    let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    let cell = |p: Vec2| ((p.x / 8.0).floor() as i32, (p.y / 8.0).floor() as i32);
    for (i, (p, _)) in taken.iter().enumerate() {
        grid.entry(cell(*p)).or_default().push(i);
    }
    let mut out = vec![];
    for _ in 0..tries {
        let p = draw(rng);
        let (x, z) = (p.x, p.y);
        let (cx, cz) = cell(p);
        let free = (-1..=1).all(|j| {
            (-1..=1).all(|i| {
                grid.get(&(cx + i, cz + j)).is_none_or(|l| l.iter().all(|&k| taken[k].0.distance(p) > taken[k].1 + spacing))
            })
        });
        if !free {
            continue;
        }
        if let Some(at) = keep(x, z, rng) {
            grid.entry((cx, cz)).or_default().push(taken.len());
            // The older a tree, the more room it keeps for itself
            taken.push((p, spacing * (0.45 + 0.75 * at.scale.x)));
            out.push(Placed { at });
        }
    }
    out
}

/// Leans by at most `most` radians, to any side: no tree stands quite upright
fn tilt(rng: &mut Rng, most: f32) -> Quat {
    let a = rng.f() * TAU;
    Quat::from_axis_angle(Vec3::new(a.cos(), 0.0, a.sin()), most * rng.f().sqrt())
}

/// Anywhere on a square of land
fn anywhere(room: f32) -> impl Fn(&mut Rng) -> Vec2 {
    move |rng| Vec2::new(rng.centered() * room, rng.centered() * room)
}
/// Beside the road, along the woods it goes through. `near`, `far`: metres from the edge of the road
fn beside<'a>(track: &'a Track, passages: &'a [(f32, f32)], near: f32, far: f32) -> impl Fn(&mut Rng) -> Vec2 + 'a {
    move |rng| {
        let (s, l) = passages[((rng.f() * passages.len() as f32) as usize).min(passages.len() - 1)];
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let out = near + (far - near) * rng.f().powf(1.35);
        let p = track.road_point(wrap(s + rng.f() * l / track.length), side * (track.width() / 2.0 + out));
        Vec2::new(p.x, p.z)
    }
}

/// Gaps in a wood, where an old tree has fallen: one side of the road at a time, full of light and of young shoots
fn glade(track: &Track, t: f32, side: f32, seed: i32) -> f32 {
    smoothstep(0.10, 0.26, fbm(t * track.length / 27.0, side * 13.0, seed + 131, 2))
}

/// Stretches where the road goes through a wood: (start in t, length in metres)
pub fn passages(track: &Track, seed: i32) -> Vec<(f32, f32)> {
    if track.arena {
        return vec![];
    }
    if track.land.is_none() {
        let mut list: Vec<_> = track.scenery.list.iter().filter(|s| s.scene == Scene::Wood).map(|s| (s.start, s.len * track.length)).collect();
        list.sort_by(|a, b| b.1.total_cmp(&a.1));
        return list;
    }
    // The longest stretches with nothing beside them: no street, tunnel, bridge, cliff nor stand
    let n = (track.length / 4.0) as usize;
    let open: Vec<bool> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let from_line = t.min(1.0 - t) * track.length;
            // On the great crossing, only where the country is wooded
            let country = track.land.as_ref().is_none_or(|l| {
                [-20.0f32, 20.0].iter().all(|side| {
                    let p = track.road_point(t, *side);
                    l.woods(p.x, p.z, 0.8) > 0.45
                })
            });
            from_line > 80.0 && country && !track.on_street(t) && !track.walled(t)
        })
        .collect();
    let bare_of_rock = |i: usize| track.cliff(i as f32 / n as f32).0 <= 0.0;
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut start = None;
    for i in 0..=n {
        // A stretch ends where a cliff begins or stops
        let on = i < n && open[i] && start.is_none_or(|s| bare_of_rock(s) == bare_of_rock(i));
        match (start, on) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                runs.push((s, i - s));
                start = None;
            }
            _ => {}
        }
    }
    // Trees on both sides are worth much more than trees facing a wall of rock
    runs.sort_by_key(|(s, l)| std::cmp::Reverse(if bare_of_rock(*s) { l * 3 } else { *l }));
    let wanted = ((track.length / 600.0).round() as usize).clamp(1, 3);
    runs.into_iter()
        .filter(|(_, l)| *l as f32 * 4.0 > 44.0)
        .take(wanted)
        .map(|(s, l)| {
            let metres = (l as f32 * 4.0).min(210.0);
            // Not always at the same end of a long stretch
            let spare = (l as f32 * 4.0 - metres) * (seed.rem_euclid(97) as f32 / 97.0);
            (wrap(s as f32 / n as f32 + spare / track.length), metres)
        })
        .collect()
}

/// Woods: clumps drawn by a broad noise, thinning at their edges, and those that the road goes through
pub fn wooded(track: &Track, passages: &[(f32, f32)], seed: i32, x: f32, z: f32) -> f32 {
    let even = smoothstep(-0.2, 0.22, fbm(x / 95.0, z / 95.0, seed + 41, 3));
    let even = track.land.as_ref().map_or(even, |l| l.woods(x, z, even));
    let (open, rock) = scene(track, x, z);
    // Groves are islands, with a clear outline
    let isle = smoothstep(-0.02, 0.16, fbm(x / 37.0, z / 37.0, seed + 141, 2));
    let near = smoothstep(150.0, 90.0, track.closest(x, z).1);
    let even = even * (1.0 - near) + near * isle * (0.35 + 0.65 * even);
    (even * (1.0 - open) * (1.0 - 0.72 * rock)).max(through(track, passages, x, z))
}
/// How open and how rocky the land is; far from the road the hills are wooded again
fn scene(track: &Track, x: f32, z: f32) -> (f32, f32) {
    let s = track.scenery.at(x, z);
    let near = smoothstep(240.0, 140.0, track.closest(x, z).1);
    (s.open * (1.0 - 0.6 * s.rock) * near, s.rock * near)
}
/// How much a place belongs to a wood that the road goes through
fn through(track: &Track, passages: &[(f32, f32)], x: f32, z: f32) -> f32 {
    if passages.is_empty() {
        return 0.0;
    }
    if track.closest(x, z).1 > 80.0 {
        return 0.0;
    }
    let (t, lateral) = track.locate(x, z);
    let d = lateral.abs();
    // Not in the wall of rock
    let (wall, side) = track.cliff(t);
    if wall > 0.0 && side * lateral > track.width() / 2.0 + 2.0 {
        return 0.0;
    }
    let along = |s: f32| wrap(t - s) * track.length;
    passages.iter().map(|(s, l)| smoothstep(-5.0, 25.0, along(*s)) * smoothstep(-5.0, 25.0, l - along(*s))).fold(0.0, f32::max) * smoothstep(78.0, 48.0, d)
}

const SPECIES: [Species; 7] = [Species::Fir, Species::Oak, Species::Birch, Species::Bush, Species::Pine, Species::Cypress, Species::Oleander];

/// The woods that the road of the current race goes through
#[derive(Resource, Default)]
pub struct Passages {
    pub list: Vec<(f32, f32)>,
    /// How deep the camera is in one of them, 0..1
    pub depth: f32,
}
impl Passages {
    /// How deep in a wood a place is
    pub fn at(&self, track: &Track, x: f32, z: f32) -> f32 {
        through(track, &self.list, x, z)
    }
}

/// Where everything grows, and the shade it gives: known before the ground is drawn
pub struct Grove {
    places: Vec<Vec<Placed>>,
    taken: Vec<(Vec2, f32)>,
    rng: Rng,
    pub canopy: Canopy,
    pub fields: Vec<super::season::Field>,
    /// Boulders at the edge of the road
    boulders: Vec<Placed>,
    sight: super::sight::Sight,
    /// Where dead leaves cover the ground: under a wood, hardly under a tree alone in the grass
    pub floor: Canopy,
    pub passages: Vec<(f32, f32)>,
}

pub fn plan(race: &Race, site: &super::site::Site, sight: &super::sight::Sight) -> Grove {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut rng = Rng::phase(track.spec.look(), "plants");
    let winter = race.world.weather.winter();
    let seed = terrain.seed;
    let mountain = track.style == Style::Mountain || track.layout == Layout::Summit;
    let half = track.width() / 2.0;
    // Nothing grows through the stands and the houses
    let mut taken: Vec<(Vec2, f32)> = site.clear.clone();
    let fields = super::season::fields(race, site, sight);
    taken.extend(fields.iter().flat_map(|f| f.ground()));
    let country = super::season::country(race);
    let (autumn, provence) = (country == super::season::Country::Autumn, country == super::season::Country::Provence);
    let mut canopy = Canopy::new(terrain.size);
    let mut floor = Canopy::new(terrain.size);
    // On a large map the trees are only thick where they are seen from the road
    let room = terrain.size - 40.0;
    let wide = (terrain.size / 900.0).powi(2);
    let seen = |x: f32, z: f32| if track.land.is_some() { 0.12 + 0.88 * smoothstep(330.0, 90.0, track.closest(x, z).1) } else { 1.0 };
    let passages = passages(track, seed);
    info!("woods crossed by the road: {passages:?}");
    let south = |x: f32, z: f32| super::coast::riviera(track, x, z);
    let warm = if track.land.is_some() { [1500, 1300, 5200] } else if provence { [500, 1500, 1500] } else { [0; 3] };
    let tries: [usize; 4] = if mountain { [14000, 1700, 1800, 9000] } else { [6500, 9000, 5000, 12000] };
    let tries = tries.into_iter().chain(warm);
    let mut places = vec![];
    // First the old trees that hold their boughs over the road
    let mut giants = if passages.is_empty() {
        vec![]
    } else {
        let metres: f32 = passages.iter().map(|p| p.1).sum();
        scatter(&mut rng, beside(track, &passages, 3.6, 46.0), (metres * 11.0) as usize, 2.8, &mut taken, |x, z, rng| {
            let n = terrain.normal(x, z);
            let from_road = track.closest(x, z).1 - half;
            if from_road < 3.4 || n.y < 0.70 || terrain.height(x, z) < WATER_LEVEL + 0.8 || !rng.chance(through(track, &passages, x, z)) {
                return None;
            }
            let (t, lateral) = track.locate(x, z);
            if rng.chance(glade(track, t, lateral.signum(), seed) * smoothstep(34.0, 24.0, from_road) * 0.94) {
                return None;
            }
            let size = rng.range(1.0, 1.75);
            let need = (track.frame(t).pos.y + 2.5 - terrain.height(x, z)) / 3.2;
            if from_road < 6.0 * size && need > 1.95 {
                return None;
            }
            let size = if from_road < 6.0 * size { size.max(need) } else { size };
            Some(
                Transform::from_xyz(x, terrain.ground(track, x, z) - 0.08, z)
                    .with_rotation(tilt(rng, 0.13) * Quat::from_rotation_y(rng.f() * TAU))
                    .with_scale(Vec3::new(size, size * rng.range(0.95, 1.15), size)),
            )
        })
    };
    giants.extend(avenue(track, terrain, &passages, super::sky::hour(race, &passages).to_sun(), &mut rng, &mut taken));
    let lones = lone_trees(track, terrain, country, winter, mountain, &mut rng, &mut taken);
    let hedges = hedges(track, terrain, sight, &passages, winter, mountain, &mut rng, &mut taken);
    let boulders = boulders(track, terrain, mountain, &mut rng, &mut taken);
    let gardens = super::coast::planted(track, terrain, &site.clear);
    taken.extend(gardens.iter().map(|(kind, at)| (at.translation.xz(), if *kind == super::coast::Planted::Pine { 2.0 } else { 0.7 })));
    for (species, tries) in SPECIES.into_iter().zip(tries) {
        let (spacing, margin) = match species {
            // Loaded with snow they spread wide: none reaches over the road, in the face of the driver
            Species::Fir => (1.5, if winter { 5.0 } else { 3.4 }),
            Species::Oak => (2.8, 0.7),
            Species::Birch => (1.6, 1.2),
            Species::Bush => (0.7, 0.4),
            Species::Pine => (4.2, 1.4),
            Species::Cypress => (1.5, 1.6),
            Species::Oleander => (1.1, 0.5),
        };
        let mut placed = scatter(&mut rng, anywhere(room), // Under the snow each fir must show its shape, not a wall of them
            (tries as f32 * wide * if winter && species == Species::Fir { 0.62 } else { 1.35 }) as usize, if winter && species == Species::Fir { 3.6 } else { spacing }, &mut taken, |x, z, rng| {
            let h = terrain.height(x, z);
            let n = terrain.normal(x, z);
            if h < WATER_LEVEL + 0.8 || n.y < if species == Species::Bush { 0.60 } else { 0.72 } || track.closest(x, z).1 < half + SHOULDER_WIDTH + BANK_REACH * 0.55 + margin - 1.5 * through(track, &passages, x, z) {
                return None;
            }
            if matches!(species, Species::Oak | Species::Pine) && !headroom(track, terrain, x, z, 2.7, 6.5) {
                return None;
            }
            // No tree where nobody would see it; its shade counts beside the road
            if !sight.tree(x, z) && track.closest(x, z).1 > 34.0 {
                return None;
            }
            let w = wooded(track, &passages, seed, x, z);
            let (open, rock) = scene(track, x, z);
            // Old oaks along the road, unless it is high in the mountains
            let kind = fbm(x / 70.0, z / 70.0, seed + 43, 2) + h * 0.012 + if winter { 0.55 } else { 0.0 } - if mountain { 0.0 } else { 0.35 * through(track, &passages, x, z) };
            let chance = match species {
                Species::Fir => w * smoothstep(-0.2, 0.3, kind) * if winter { 0.18 + 0.82 * smoothstep(-0.16, 0.04, fbm(x / 34.0, z / 34.0, seed + 47, 2)) } else { 1.0 },
                Species::Oak => 0.03 + w * 0.9 * smoothstep(0.3, -0.2, kind),
                // Birches come first wherever there is light: at the edge of the woods
                Species::Birch => 0.01 + w * (1.0 - w) * 2.2,
                // No slope stays bare: scrub in drifts, thicker where it is too steep for the mower
                // They make the mantle of a wood: many at its edge, few in its shade, none in the meadow
                Species::Bush => 0.03 + (w * (1.0 - w) * 4.0).powi(2) * 0.9 + w * 0.05 + rock * 0.22 * smoothstep(0.05, 0.2, fbm(x / 11.0, z / 11.0, seed + 98, 2)) + smoothstep(0.985, 0.88, n.y) * 0.7 * smoothstep(-0.05, 0.20, fbm(x / 19.0, z / 19.0, seed + 97, 3)),
                Species::Pine | Species::Cypress | Species::Oleander => 1.0,
            };
            let warm = if provence { 0.55 } else { south(x, z) };
            // Fewer firs among the colours of autumn
            let chance = if autumn && !mountain && species == Species::Fir { chance * 0.3 } else { chance };
            let chance = match species {
                Species::Fir | Species::Birch | Species::Oak => chance * (1.0 - warm),
                // The slopes of the south wear a scrub in clumps, denser in the folds
                Species::Bush => chance * (1.0 - warm * 0.5) + warm * 0.8 * smoothstep(-0.02, 0.22, fbm(x / 17.0, z / 17.0, seed + 93, 3)),
                Species::Pine => warm * smoothstep(-0.12, 0.22, fbm(x / 40.0, z / 40.0, seed + 91, 2)),
                Species::Cypress => warm * smoothstep(0.12, 0.3, fbm(x / 26.0, z / 26.0, seed + 92, 2)),
                Species::Oleander => warm * smoothstep(38.0, 12.0, track.closest(x, z).1),
            };
            // A meadow keeps its few lone trees, and nothing else
            let chance = chance * (1.0 - 0.985 * open) * (1.0 - 0.55 * rock * (species != Species::Bush) as u32 as f32);
            rng.chance(chance * seen(x, z)).then(|| {
                // In the heart of a wood the old have taken the light; the young stand at its edge, lower and lower
                let heart = smoothstep(0.35, 0.85, w);
                let size = if species == Species::Bush {
                    rng.range(0.34, 1.30) * lerp(0.72, 1.05, heart)
                } else if rng.chance(lerp(0.62, if species == Species::Fir { 0.30 } else { 0.14 }, heart)) {
                    rng.range(0.30, 0.74)
                } else {
                    rng.range(0.82, 1.42)
                } * if winter && species == Species::Fir { 1.16 } else { 1.0 };
                let lean = match species { Species::Oak | Species::Birch => 0.15, Species::Pine => 0.12, Species::Fir => 0.075, _ => 0.05 };
                Transform::from_xyz(x, terrain.ground(track, x, z) - 0.06, z)
                    .with_rotation(tilt(rng, lean) * Quat::from_rotation_y(rng.f() * TAU))
                    .with_scale(Vec3::new(size, size * rng.range(0.86, 1.16), size))
            })
        });
        placed.extend(lones.iter().filter(|l| l.0 == species).map(|l| Placed { at: l.1 }));
        // Seeds fall around the old trees, and those that reach the light grow: families of every height
        if matches!(species, Species::Fir | Species::Oak | Species::Birch | Species::Pine) {
            let parents: Vec<(Vec2, f32)> = placed.iter().filter(|p| p.at.scale.x > 0.85 && track.closest(p.at.translation.x, p.at.translation.z).1 < 150.0).map(|p| (p.at.translation.xz(), p.at.scale.x)).collect();
            if !parents.is_empty() {
                let wide = match species { Species::Fir => 3.4, Species::Birch => 3.2, _ => 5.6 };
                let around = |rng: &mut Rng| {
                    let (at, size) = parents[rng.below(parents.len())];
                    at + Vec2::from_angle(rng.f() * TAU) * wide * size * rng.range(0.85, 1.9)
                };
                let young = scatter(&mut rng, around, parents.len() * 3, 0.8, &mut taken, |x, z, rng| {
                    let h = terrain.height(x, z);
                    let (t, lateral) = track.locate(x, z);
                    if h < WATER_LEVEL + 0.8 || terrain.normal(x, z).y < 0.74 || track.closest(x, z).1 < half + SHOULDER_WIDTH + BANK_REACH * 0.55 + if winter { 3.0 } else { 1.6 } {
                        return None;
                    }
                    let light = 1.0 - smoothstep(0.55, 0.9, wooded(track, &passages, seed, x, z)) * (1.0 - glade(track, t, lateral.signum(), seed));
                    rng.chance(light * if species == Species::Fir { 0.62 } else { 0.34 }).then(|| {
                        let size = rng.range(0.20, 0.66) * if species == Species::Fir { 1.1 } else { 0.9 };
                        Transform::from_xyz(x, terrain.ground(track, x, z) - 0.05, z)
                            .with_rotation(tilt(rng, 0.09) * Quat::from_rotation_y(rng.f() * TAU))
                            .with_scale(Vec3::new(size, size * rng.range(0.9, 1.2), size))
                    })
                });
                placed.extend(young);
            }
        }
        // Shrubs shelter against the large stones, on one side only
        if species == Species::Bush {
            let stones: Vec<(Vec2, f32)> = boulders.iter().filter(|b| b.at.scale.x > 0.8).map(|b| (b.at.translation.xz(), b.at.scale.x)).collect();
            if !stones.is_empty() {
                let lee = |rng: &mut Rng| {
                    let (at, size) = stones[rng.below(stones.len())];
                    at + Vec2::from_angle(0.9 + rng.centered() * 2.2 + (at.x * 0.13).sin()) * size * rng.range(1.15, 1.9)
                };
                let sheltered = scatter(&mut rng, lee, stones.len() * 2, 0.1, &mut taken, |x, z, rng| {
                    if terrain.height(x, z) < WATER_LEVEL + 0.6 || track.closest(x, z).1 < half + SHOULDER_WIDTH + 1.6 {
                        return None;
                    }
                    let size = rng.range(0.28, 0.62);
                    Some(Transform::from_xyz(x, terrain.ground(track, x, z) - 0.06, z).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::new(size, size * rng.range(0.8, 1.1), size)))
                });
                placed.extend(sheltered);
            }
        }
        let garden = match species {
            Species::Pine => Some(super::coast::Planted::Pine),
            Species::Cypress => Some(super::coast::Planted::Cypress),
            Species::Oleander => Some(super::coast::Planted::Oleander),
            _ => None,
        };
        if let Some(kind) = garden {
            placed.extend(gardens.iter().filter(|p| p.0 == kind).map(|p| Placed { at: p.1 }));
        }
        if species == Species::Bush {
            placed.extend(hedges.iter().map(|p| Placed { at: p.at }));
        }
        // Under the snow firs loaded to the ground replace most of the bare oaks
        let share = match (winter, species) {
            (false, Species::Oak) => 0..3,
            (true, Species::Fir) => 0..3,
            _ => 0..0,
        };
        if !share.is_empty() {
            placed.extend(giants.iter().enumerate().filter(|(i, _)| share.contains(&(i % 3))).filter_map(|(_, p)| {
                let mut at = p.at;
                if species == Species::Fir {
                    let (t, lateral) = track.locate(at.translation.x, at.translation.z);
                    let room = half + SHOULDER_WIDTH + 4.2 * at.scale.x;
                    if lateral.abs() < room {
                        let f = track.frame(t);
                        let q = f.pos + f.left * lateral.signum() * room;
                        at.translation = Vec3::new(q.x, terrain.ground(track, q.x, q.z) - 0.06, q.z);
                        // Moved away from the road, it may now stand in front of a billboard
                        if site.clear.iter().any(|c| c.0.distance(at.translation.xz()) < c.1) {
                            return None;
                        }
                    }
                }
                Some(Placed { at })
            }));
        }
        let (reach, shade) = match species {
            Species::Fir => (4.4, 0.75),
            Species::Oak => (6.2, 0.85),
            Species::Birch => (3.4, 0.45),
            Species::Bush => (1.6, 0.25),
            Species::Pine => (4.6, 0.6),
            Species::Cypress => (1.3, 0.5),
            Species::Oleander => (1.7, 0.3),
        };
        for p in &placed {
            canopy.add(p.at.translation, reach * p.at.scale.x, shade);
            let c = p.at.translation;
            floor.add(c, reach * p.at.scale.x, shade * (if autumn { 0.8 } else { 0.24 } + if autumn { 0.2 } else { 0.76 } * smoothstep(0.15, 0.5, wooded(track, &passages, seed, c.x, c.z))));
        }
        places.push(placed);
    }
    // The shade of a wood has no holes
    for &(s, l) in &passages {
        for k in 0..=(l / 6.0) as usize {
            let t = wrap(s + (k as f32 * 6.0).min(l) / track.length);
            for out in [-34.0f32, -22.0, -11.0, 11.0, 22.0, 34.0] {
                let p = track.road_point(t, out);
                let shade = 0.45 * through(track, &passages, p.x, p.z) * (1.0 - 0.9 * glade(track, t, out.signum(), seed) * (out.abs() < 30.0) as u32 as f32);
                canopy.add(p, 11.0, shade);
                floor.add(p, 11.0, shade);
            }
        }
    }
    Grove { places, taken, rng, canopy, floor, passages, fields, boulders, sight: sight.clone() }
}

/// Free ground beside the road, `away` metres from its edge
fn roadside(track: &Track, terrain: &Terrain, t: f32, side: f32, away: f32) -> Option<Vec3> {
    let half = track.width() / 2.0;
    let f = track.frame(t);
    let p = f.pos + f.left * side * (half + away);
    let (wall, rock) = track.cliff(t);
    let shut = [-7.0f32, 0.0, 7.0].iter().any(|k| {
        let u = wrap(t + k / track.length);
        track.in_tunnel(u) || track.on_bridge(u) || track.on_street(u) || track.walled(u)
    });
    let y = terrain.ground(track, p.x, p.z);
    (!shut && !(wall > 0.0 && rock * side > 0.0) && track.closest(p.x, p.z).1 > half + away - 0.6 && y > WATER_LEVEL + 0.6 && (-1.8..4.0).contains(&(y - f.pos.y))).then(|| p.with_y(y))
}
/// The trees of open land: far from each other, each with its whole crown, now and then with its young
fn lone_trees(track: &Track, terrain: &Terrain, country: super::season::Country, winter: bool, mountain: bool, rng: &mut Rng, taken: &mut Vec<(Vec2, f32)>) -> Vec<(Species, Transform)> {
    let mut out: Vec<(Species, Transform)> = vec![];
    if track.arena {
        return out;
    }
    let half = track.width() / 2.0;
    let warm = country == super::season::Country::Provence;
    for _ in 0..(track.length * 1.6) as usize {
        let (t, side) = (rng.f(), rng.sign());
        let away = 9.0 + 135.0 * rng.f().powf(1.15);
        let p = track.road_point(t, side * (half + away));
        let (open, rock) = scene(track, p.x, p.z);
        let n = terrain.normal(p.x, p.z);
        let h = terrain.height(p.x, p.z);
        let apart = if winter { 21.0 } else { 27.0 } + away * 0.07;
        if !rng.chance(open.max(rock * 0.4)) || n.y < 0.80 || h < WATER_LEVEL + 1.0 || track.closest(p.x, p.z).1 < half + 8.0 || taken.iter().any(|(c, r)| c.distance(p.xz()) < r + 2.5) || out.iter().any(|(_, o)| o.translation.xz().distance(p.xz()) < apart) {
            continue;
        }
        let species = if winter {
            if rng.chance(0.86) { Species::Fir } else { Species::Oak }
        } else if warm {
            if rng.chance(0.55) { Species::Pine } else { Species::Oak }
        } else if mountain {
            if rng.chance(0.7) { Species::Fir } else { Species::Oak }
        } else if rng.chance(0.88) {
            Species::Oak
        } else {
            Species::Birch
        };
        if matches!(species, Species::Oak | Species::Pine) && !headroom(track, terrain, p.x, p.z, 2.7, 7.5) {
            continue;
        }
        let size = match species { Species::Oak => rng.range(1.05, 1.65), Species::Fir => rng.range(0.85, 1.55), _ => rng.range(0.9, 1.3) };
        taken.push((p.xz(), 2.6 * size));
        out.push((species, Transform::from_xyz(p.x, terrain.ground(track, p.x, p.z) - 0.08, p.z).with_rotation(tilt(rng, 0.10) * Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::new(size, size * rng.range(0.86, 1.05), size))));
    }
    info!("{} lone trees in the open land", out.len());
    out
}
/// Hedgerows, on the side where they hide the least of the view
#[allow(clippy::too_many_arguments)]
fn hedges(track: &Track, terrain: &Terrain, sight: &super::sight::Sight, passages: &[(f32, f32)], winter: bool, mountain: bool, rng: &mut Rng, taken: &mut Vec<(Vec2, f32)>) -> Vec<Placed> {
    let mut out = vec![];
    if track.arena || winter || mountain {
        return out;
    }
    let mut s = 30.0 + rng.f() * 25.0;
    while s < track.length - 30.0 {
        let here = track.road_point(wrap(s / track.length), 0.0);
        // They divide the meadows: long and clipped there, wild elsewhere
        let clipped = scene(track, here.x, here.z).0 > 0.5;
        let long = if clipped { rng.range(38.0, 80.0) } else { rng.range(14.0, 30.0) };
        let f = track.frame(wrap((s + long / 2.0) / track.length));
        let view = |side: f32| {
            let p = f.pos + f.left * side * 30.0;
            sight.score(p.x, p.z)
        };
        let side = if view(1.0) < view(-1.0) { 1.0 } else { -1.0 };
        let mut d = 0.0;
        while d < long {
            let t = wrap((s + d) / track.length);
            d += rng.range(0.95, 1.35);
            let Some(p) = roadside(track, terrain, t, side, rng.range(3.0, 3.7)) else { continue };
            if through(track, passages, p.x, p.z) > 0.3 || taken.iter().any(|(c, r)| *r > 0.9 && c.distance(p.xz()) < r + 0.2) {
                continue;
            }
            let size = if clipped { rng.range(0.60, 0.70) } else { rng.range(0.66, 1.12) } * smoothstep(-0.5, 5.0, d.min(long - d) + 2.0);
            taken.push((p.xz(), 0.6));
            out.push(Placed { at: Transform::from_translation(p - Vec3::Y * 0.1).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::new(size, size * if clipped { rng.range(0.92, 1.0) } else { rng.range(0.85, 1.2) }, size)) });
        }
        s += long + if clipped { rng.range(12.0, 45.0) } else { rng.range(45.0, 110.0) };
    }
    out
}
/// A large stone and its small ones, at the edge of the road
fn boulders(track: &Track, terrain: &Terrain, mountain: bool, rng: &mut Rng, taken: &mut Vec<(Vec2, f32)>) -> Vec<Placed> {
    let mut out = vec![];
    if track.arena {
        return out;
    }
    let mut s = 25.0;
    while s < track.length - 25.0 {
        let side = rng.sign();
        let here = track.road_point(wrap(s / track.length), 0.0);
        let rock = scene(track, here.x, here.z).1;
        for k in 0..3 + rng.below(4) {
            let t = wrap((s + rng.centered() * if k == 0 { 0.0 } else { 7.0 }) / track.length);
            let size = match k {
                0 => rng.range(0.9, if mountain { 2.3 } else { 1.6 }) * (1.0 + 0.5 * rock),
                1 => rng.range(0.55, 1.15),
                _ => rng.range(0.2, 0.55),
            };
            let Some(p) = roadside(track, terrain, t, side, 2.5 + size * 0.8 + rng.f() * 1.6) else { continue };
            if taken.iter().any(|(c, r)| c.distance(p.xz()) < r + size * 0.5) {
                continue;
            }
            taken.push((p.xz(), size * 0.7));
            out.push(Placed { at: Transform::from_translation(p - Vec3::Y * size * 0.22).with_rotation(tilt(rng, 0.3) * Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(size)) });
        }
        s += if mountain { rng.range(13.0, 30.0) } else { rng.range(30.0, 80.0) } * (1.0 - 0.6 * rock);
    }
    // Others came out of the slopes that overlook the road, one large with its splinters
    let mut s = 12.0;
    while s < track.length - 12.0 {
        let p = track.road_point(wrap(s / track.length), rng.sign() * rng.range(16.0, 105.0));
        let (open, rock) = scene(track, p.x, p.z);
        if rng.chance(open * 0.6) {
            s += 9.0;
            continue;
        }
        for k in 0..1 + rng.below(4) {
            let size = if k == 0 { rng.range(1.0, 2.6) * (1.0 + 0.75 * rock * rng.f()) } else { rng.range(0.4, 0.9) };
            let q = p.xz() + if k == 0 { Vec2::ZERO } else { Vec2::from_angle(rng.f() * TAU) * rng.range(1.6, 4.5) };
            let (n, h) = (terrain.normal(q.x, q.y), terrain.height(q.x, q.y));
            if h < WATER_LEVEL + 0.5 || n.y > 0.955 || track.closest(q.x, q.y).1 < track.width() / 2.0 + SHOULDER_WIDTH + 5.0 || taken.iter().any(|(c, r)| c.distance(q) < r + size * 0.6) {
                continue;
            }
            taken.push((q, size * 0.8));
            out.push(Placed { at: Transform::from_xyz(q.x, h - size * 0.38, q.y).with_rotation(tilt(rng, 0.45) * Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::new(size, size * rng.range(0.7, 1.1), size)) });
        }
        s += rng.range(5.0, 13.0);
    }
    out
}

/// Old trees in short rows along the open road, on the side of the sun: they frame the view,
/// hold their boughs over the bitumen and lay a moving lace of light on it
fn avenue(track: &Track, terrain: &Terrain, passages: &[(f32, f32)], sun: Vec3, rng: &mut Rng, taken: &mut Vec<(Vec2, f32)>) -> Vec<Placed> {
    let mut out = vec![];
    if track.arena {
        return out;
    }
    let half = track.width() / 2.0;
    let metre = 1.0 / track.length;
    let sun = sun.with_y(0.0).normalize_or(Vec3::X);
    let mut s = 34.0 + rng.f() * 20.0;
    while s < track.length - 30.0 {
        let lit = track.frame(wrap(s * metre)).left.dot(sun);
        let side = if lit.abs() < 0.2 { rng.sign() } else if rng.chance(0.86) { lit.signum() } else { -lit.signum() };
        let here = track.road_point(wrap(s * metre), 0.0);
        let (open, rock) = scene(track, here.x, here.z);
        // Across the meadows one old tree at a time stands by the road, and the eye goes far between two of them
        let alone = open.max(rock) > 0.5;
        for _ in 0..if alone { 1 } else { 2 + rng.below(3) } {
            let t = wrap(s * metre);
            let f = track.frame(t);
            for (side, chance) in [(side, 1.0), (-side, 0.34)] {
              for away in [3.7f32, 5.2, 7.0] {
                let p = f.pos + f.left * side * (half + away + rng.f() * 1.5);
                let (wall, rock) = track.cliff(t);
                let shut = [-12.0f32, 0.0, 12.0].iter().any(|k| { let u = wrap(t + k * metre); track.in_tunnel(u) || track.on_bridge(u) || track.on_street(u) });
                let ground = terrain.ground(track, p.x, p.z);
                let fits = !shut
                    && !(wall > 0.0 && rock * side > 0.0)
                    && track.closest(p.x, p.z).1 > half + 3.3
                    && terrain.normal(p.x, p.z).y > 0.55
                    && ground > WATER_LEVEL + 0.8
                    && (-3.7..4.5).contains(&(ground - f.pos.y))
                    && headroom(track, terrain, p.x, p.z, 3.0, 5.5)
                    && through(track, passages, p.x, p.z) < 0.25
                    && taken.iter().all(|(c, r)| c.distance(p.xz()) > r + 1.0);
                if fits && rng.chance(chance) {
                    let size = rng.range(0.92, 1.42) * if alone { 1.12 } else { 1.0 };
                    taken.push((p.xz(), 2.5));
                    out.push(Placed {
                        at: Transform::from_xyz(p.x, terrain.ground(track, p.x, p.z) - 0.08, p.z)
                            .with_rotation(tilt(rng, 0.12) * Quat::from_rotation_y(rng.f() * TAU))
                            .with_scale(Vec3::new(size, size * rng.range(0.95, 1.12), size)),
                    });
                }
                if fits {
                    break;
                }
              }
            }
            s += rng.range(8.5, 13.5);
        }
        s += if alone { rng.range(26.0, 62.0) } else { rng.range(14.0, 40.0) };
    }
    info!("{} old trees along the open road", out.len());
    out
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    race: &Race,
    site: &super::site::Site,
    grove: Grove,
    library: &Library,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    foliage: &mut Assets<FoliageMaterial>,
    grass: &mut Assets<GrassMaterial>,
    water: &mut Assets<WaterMaterial>,
    grounds: &mut Assets<GroundMaterial>,
) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let Grove { places, mut taken, mut rng, canopy, passages, boulders, sight, .. } = grove;
    let seed = terrain.seed;
    let mountain = track.style == Style::Mountain || track.layout == Layout::Summit;
    let half = track.width() / 2.0;
    let winter = race.world.weather.winter();
    let country = super::season::country(race);
    let warm_country = track.land.is_some() || country == super::season::Country::Provence;

    let base = StandardMaterial { double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() };
    let leaf = |tint: Vec3, needles: bool, south: bool, fir: bool, foliage: &mut Assets<FoliageMaterial>| {
        let (color, surface) = if fir {
            if winter { (&library.white_firs, &library.white_firs_surface) } else { (&library.firs, &library.firs_surface) }
        } else if winter {
            (&library.frosted, &library.frosted_surface)
        } else if south {
            (&library.south, &library.south_surface)
        } else if country == super::season::Country::Autumn {
            (&library.autumn, &library.autumn_surface)
        } else if country == super::season::Country::Provence {
            (&library.provence, &library.provence_surface)
        } else {
            (&library.foliage, &library.foliage_surface)
        };
        foliage.add(FoliageMaterial {
            base: base.clone(),
            extension: Foliage {
                color: color.clone(),
                surface: surface.clone(),
                settings: FoliageSettings { climate: default(), tint: tint.extend(if winter && fir { -2.0 } else if winter { -1.0 } else if needles { 0.25 } else { 0.0 }) },
                mossy: library.mossy.clone(),
            },
        })
    };
    let wood = |tint: Vec3, species: Species, beech: bool, foliage: &mut Assets<FoliageMaterial>| {
        let (color, surface) = match species {
            Species::Oak if beech && country != super::season::Country::Provence => (&library.beech, &library.beech_surface),
            Species::Birch => (&library.birch, &library.birch_surface),
            Species::Pine => (&library.pine, &library.pine_surface),
            Species::Fir => (&library.fir, &library.fir_surface),
            Species::Oak if country == super::season::Country::Provence => (&library.plane, &library.plane_surface),
            _ => (&library.bark, &library.bark_surface),
        };
        foliage.add(FoliageMaterial {
            base: StandardMaterial::default(),
            extension: Foliage {
                color: color.clone(),
                surface: surface.clone(),
                settings: FoliageSettings { climate: default(), tint: tint.extend(1.0) },
                mossy: library.mossy.clone(),
            },
        })
    };

    let ground_at = |x: f32, z: f32| terrain.height(x, z);
    let clearing = |x: f32, z: f32, margin: f32| {
        let (_, d) = track.closest(x, z);
        d > half + SHOULDER_WIDTH + BANK_REACH * 0.55 + margin
    };
    let room = terrain.size - 40.0;
    let wide = (terrain.size / 900.0).powi(2);

    // Ferns at the foot of the trees along the road
    let mut nursery = Nursery::new(96.0);
    let mut settled: Vec<(Transform, usize)> = vec![];
    let fronds = leaf(Vec3::new(0.95, 1.0, 0.9), false, false, false, foliage);
    let tufts: Vec<usize> = (0..4)
        .map(|k| {
            let tuft = meshes.add(fern(300 + k, foliage_cell(Vec2::new(2.0, 0.0))).textured());
            nursery.kit(Kit { details: vec![vec![(tuft, fronds.clone(), false)]], ends: vec![30.0], distant: vec![], horizon: vec![] })
        })
        .collect();
    let mut ferns = 0;
    let mut feet: Vec<(Vec2, f32)> = vec![];
    if !passages.is_empty() {
        let metres: f32 = passages.iter().map(|p| p.1).sum();
        let draw = beside(track, &passages, SHOULDER_WIDTH + 0.5, 22.0);
        for _ in 0..(metres * if winter { 0.0 } else { 26.0 }) as usize {
            let p = draw(&mut rng);
            // In drifts, that leave the dead leaves bare between them
            let drift = smoothstep(-0.12, 0.16, fbm(p.x / 5.5, p.y / 5.5, seed + 61, 3));
            if rng.chance(drift * through(track, &passages, p.x, p.y)) && track.closest(p.x, p.y).1 > half + SHOULDER_WIDTH + 0.4 {
                feet.push((p, rng.range(0.8, 1.6)));
            }
        }
    }
    for p in places[..3].iter().flatten() {
        let c = p.at.translation;
        if track.closest(c.x, c.z).1 > half + 36.0 || feet.len() > 7000 {
            continue;
        }
        // Under the snow nothing is left of the ferns
        for _ in 0..if winter { 0 } else { 5 } {
            let (a, r) = (rng.f() * TAU, rng.range(0.9, 4.6));
            let (x, z) = (c.x + a.cos() * r, c.z + a.sin() * r);
            if track.closest(x, z).1 < half + SHOULDER_WIDTH + 1.0 || !rng.chance(0.25 + 0.75 * canopy.at(x, z)) {
                continue;
            }
            feet.push((Vec2::new(x, z), rng.range(0.7, 1.35)));
        }
    }
    for (Vec2 { x, y: z }, size) in feet {
        {
            ferns += 1;
            let lean = Quat::from_rotation_arc(Vec3::Y, terrain.normal(x, z).lerp(Vec3::Y, 0.4).normalize());
            let at = Transform::from_xyz(x, terrain.ground(track, x, z) - 0.04, z).with_rotation(lean * Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(size));
            settled.push((at, tufts[ferns % tufts.len()]));
        }
    }
    // Every trunk near the road gets what gathers at its foot
    let plate = |color: &Handle<Image>, surface: &Handle<Image>, foliage: &mut Assets<FoliageMaterial>| {
        foliage.add(FoliageMaterial {
            base: base.clone(),
            extension: Foliage {
                color: color.clone(),
                surface: surface.clone(),
                settings: FoliageSettings { climate: default(), tint: Vec4::new(1.0, 1.0, 1.0, 0.4) },
                mossy: library.mossy.clone(),
            },
        })
    };
    let twigs = plate(&library.dead_wood, &library.dead_wood_surface, foliage);
    let (floor, flowers) = (plate(&library.floor, &library.floor_surface, foliage), plate(&library.flowers, &library.flowers_surface, foliage));
    let creepers = plate(&library.hanging, &images.add(super::textures::plain_surface()), foliage);
    let (wreath, walls) = (plate(&library.skirt, &library.skirt_surface, foliage), plate(&library.walls, &library.walls_surface, foliage));
    let dressings: Vec<(Soil, Vec<usize>)> = [Soil::Leaves, Soil::Needles, Soil::Meadow, Soil::South]
        .into_iter()
        .map(|soil| {
            let kits = (0..6)
                .map(|k| {
                    let (things, plants) = dress(soil, 700 + k + soil as u32 * 40, 0.42, winter);
                    let mut parts = vec![(meshes.add(things.textured()), floor.clone(), false)];
                    if !plants.is_empty() {
                        parts.push((meshes.add(plants.textured()), flowers.clone(), false));
                    }
                    let ring = skirt(soil, 1700 + k + soil as u32 * 40, 0.42, winter);
                    if !ring.is_empty() {
                        parts.push((meshes.add(ring.textured()), wreath.clone(), false));
                    }
                    nursery.kit(Kit { details: vec![parts], ends: vec![54.0], distant: vec![], horizon: vec![] })
                })
                .collect();
            (soil, kits)
        })
        .collect();
    // Wild flowers along the road, in drifts, where neither wood nor village takes the ground
    let mut clumps = 0;
    if !winter && !track.arena {
        let kits: Vec<usize> = (0..10)
            .map(|k| {
                let shape = meshes.add(bed(2300 + k, warm_country).textured());
                nursery.kit(Kit { details: vec![vec![(shape, flowers.clone(), false)]], ends: vec![84.0], distant: vec![], horizon: vec![] })
            })
            .collect();
        let whole = [(0.0, track.length)];
        let (draw, further) = (beside(track, &whole, SHOULDER_WIDTH + 0.9, 15.0), beside(track, &whole, 13.0, 58.0));
        let close = (track.length * 15.0) as usize;
        for k in 0..close + (track.length * 22.0) as usize {
            let p = if k < close { draw(&mut rng) } else { further(&mut rng) };
            if k >= close && !rng.chance(scene(track, p.x, p.y).0) {
                continue;
            }
            let drift = smoothstep(-0.16, 0.10, fbm(p.x / 17.0, p.y / 17.0, seed + 83, 3));
            if !rng.chance(drift * smoothstep(0.95, 0.55, wooded(track, &passages, seed, p.x, p.y))) {
                continue;
            }
            let (t, _) = track.locate(p.x, p.y);
            let (y, n) = (terrain.ground(track, p.x, p.y), terrain.normal(p.x, p.y));
            let paved = site.bare.iter().chain(&site.lawn).any(|(c, r)| c.distance(p) < r + 0.8);
            if track.in_tunnel(t) || track.on_street(t) || n.y < 0.80 || y < WATER_LEVEL + 0.5 || y < track.frame(t).pos.y - 5.0 || track.closest(p.x, p.y).1 < half + SHOULDER_WIDTH + 1.2 || paved {
                continue;
            }
            // One sort leads over some twenty metres
            let sort = (fbm(p.x / 40.0, p.y / 40.0, seed + 91, 2) * 9.0 + 20.0) as usize + rng.below(3) as usize;
            let lie = Quat::from_rotation_arc(Vec3::Y, n);
            settled.push((Transform::from_xyz(p.x, y, p.y).with_rotation(lie * Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(rng.range(0.8, 1.25))), kits[sort % kits.len()]));
            clumps += 1;
        }
    }
    // The edge of the road is never a clean line: the grass comes over the gravel
    if !winter && !track.arena {
        let soils = if warm_country { [Soil::South, Soil::Leaves] } else { [Soil::Meadow, Soil::Leaves] };
        let kits = soils.map(|soil| {
            (0..6)
                .map(|k| {
                    let shape = meshes.add(verge(2600 + k + soil as u32 * 20, soil).textured());
                    nursery.kit(Kit { details: vec![vec![(shape, wreath.clone(), false)]], ends: vec![64.0], distant: vec![], horizon: vec![] })
                })
                .collect::<Vec<usize>>()
        });
        let count = (track.length / 0.75) as usize;
        for k in 0..count * 2 {
            let t = wrap((k / 2) as f32 / count as f32 + rng.f() * 0.6 / track.length);
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let f = track.frame(t);
            // Tongues of grass, wider here and there
            let reach = fbm(t * track.length / 9.0, side * 40.0, seed + 97, 3);
            let p = f.pos + f.left * side * (half + SHOULDER_WIDTH * (0.86 - 0.55 * reach.max(0.0)) + rng.f() * 0.55);
            if track.in_tunnel(t) || track.on_street(t) || reach < -0.22 || track.closest(p.x, p.z).1 < half + 0.75 {
                continue;
            }
            let y = terrain.ground(track, p.x, p.z);
            if y < f.pos.y - 0.6 || y < WATER_LEVEL + 0.2 {
                continue;
            }
            let shaded = canopy.at(p.x, p.z) > 0.5;
            let at = Transform::from_xyz(p.x, y - 0.01, p.z).looking_to(f.heading * if rng.chance(0.5) { 1.0 } else { -1.0 }, Vec3::Y).with_scale(Vec3::splat(rng.range(0.75, 1.2)));
            settled.push((at, kits[shaded as usize][k / 2 % 6]));
        }
    }
    info!("{clumps} clumps of wild flowers");
    let mut trunks: Vec<(Vec2, f32)> = vec![];
    for (species, trees) in SPECIES.into_iter().zip(&places) {
        if matches!(species, Species::Bush | Species::Oleander) {
            continue;
        }
        for (k, p) in trees.iter().enumerate() {
            let c = p.at.translation;
            if track.closest(c.x, c.z).1 > half + 48.0 {
                continue;
            }
            let soil = match species {
                Species::Pine | Species::Cypress => Soil::South,
                _ if wooded(track, &passages, seed, c.x, c.z) < 0.35 => Soil::Meadow,
                Species::Fir => Soil::Needles,
                _ => Soil::Leaves,
            };
            // The trunks of oaks are the widest
            let wide = p.at.scale.x * if species == Species::Oak { 1.25 } else { 0.72 };
            let lie = Quat::from_rotation_arc(Vec3::Y, terrain.normal(c.x, c.z));
            let at = Transform::from_xyz(c.x, terrain.ground(track, c.x, c.z), c.z)
                .with_rotation(lie * Quat::from_rotation_y(c.x * 3.0 + c.z))
                .with_scale(Vec3::splat(wide.clamp(0.6, 1.5)));
            let kits = &dressings.iter().find(|d| d.0 == soil).expect("a dressing for every soil").1;
            settled.push((at, kits[k % kits.len()]));
            trunks.push((Vec2::new(c.x, c.z), wide));
        }
    }
    // On the fronts of the tunnels and on the ledges of the cliffs
    if !winter {
        let mut spots: Vec<(Vec3, Vec3, f32, Perch)> = vec![];
        for (k, tunnel) in track.tunnels.iter().enumerate() {
            spots.extend(super::tunnel::garden(track, tunnel.start, tunnel.len * track.length, 900 + k as u32));
        }
        spots.extend(site.gorge.iter().flat_map(|(_, built)| built.plants.iter().copied()));
        for (k, (p, size)) in super::rock::ledges(track, terrain, track.spec.look() ^ 0x2f).into_iter().enumerate() {
            let out = terrain.normal(p.x, p.z);
            let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
            // Most of the ledges are dry: their plants are on the plate of the cliffs
            let sort = match k % 9 { _ if size > 0.6 => Perch::Sun, 0 => Perch::Fern, 2 | 5 => Perch::Moss, 3 | 7 => Perch::Sun, _ => continue };
            spots.push((p + out * 0.12, out, size * 1.7, if track.land.is_some() && sort == Perch::Fern { Perch::Sun } else { sort }));
        }
        for (p, size) in site.gorge.iter().flat_map(|(_, built)| built.bushes.iter().copied()) {
            let out = terrain.normal(p.x, p.z);
            let out = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
            spots.push((p + out * 0.10, out, size * 1.6, if rng.chance(0.6) { Perch::Fern } else { Perch::Sun }));
        }
        for group in spots.chunks(24) {
            let origin = group[0].0;
            for (skin, creeping) in [(&walls, false), (&creepers, true)] {
                let mut s = Shape::default();
                for (p, out, size, sort) in group.iter().filter(|g| (g.3 == Perch::Moss) == creeping) {
                    perch(&mut s, *p - origin, *out, *size * if creeping { 1.35 } else { 1.0 }, *sort, &mut rng);
                }
                if !s.vertices.is_empty() {
                    commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(skin.clone()), VisibilityRange::abrupt(0.0, if creeping { 110.0 } else { 75.0 }), NotShadowCaster));
                }
            }
        }
    }
    // Ferns and moss along the foot of the walls, in the tunnels
    if !winter {
        for tunnel in &track.tunnels {
            let metres = tunnel.len * track.length;
            for k in 0..(metres * 4.0) as usize {
                let d = metres * (k as f32 + rng.f()) / (metres * 4.0);
                let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
                // It grows by the daylight and under the lanterns, in clumps with bare stone between them
                let light = (1.0 - smoothstep(2.0, 18.0, d.min(metres - d))).max(super::tunnel::lantern_light(d));
                let clump = smoothstep(-0.10, 0.30, aikart_sim::noise::fbm(d * 0.21, side * 31.0, 77, 2));
                if !rng.chance(clump * (0.22 + 0.78 * light)) {
                    continue;
                }
                let f = track.frame(wrap(tunnel.start + d / track.length));
                let p = f.pos + f.left * side * (super::tunnel::foot() - 0.06 - 0.52 * rng.f().powi(2)) + Vec3::Y * 0.06;
                let size = rng.range(0.34, 0.62) * (0.75 + 0.55 * clump * light);
                let at = Transform::from_translation(p).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(size));
                settled.push((at, tufts[k % tufts.len()]));
            }
        }
    }
    let mut total = 0;
    let mut places = places;
    let by_the_sea = track.land.is_some();
    if by_the_sea {
        // Along this coast the tall trees are umbrella pines; an oak remains here and there
        let (oak, pine) = (1, 4);
        let mut k = 0;
        let moved: Vec<Placed> = {
            let all = std::mem::take(&mut places[oak]);
            let mut gone = vec![];
            for p in all {
                k += 1;
                if k % 4 == 0 { places[oak].push(p) } else { gone.push(p) }
            }
            gone
        };
        places[pine].extend(moved);
    }
    for (species, mut places) in SPECIES.into_iter().zip(places) {
        let (leaf_tint, bark_tint) = match species {
            Species::Oak => (Vec3::new(1.0, 1.0, 0.95), Vec3::new(0.95, 0.9, 0.84)),
            Species::Birch => (Vec3::new(1.0, 1.02, 0.85), Vec3::ONE),
            Species::Fir => (Vec3::new(0.95, 1.0, 1.0), Vec3::new(0.92, 0.84, 0.76)),
            Species::Bush => (Vec3::new(0.95, 1.0, 0.9), Vec3::new(0.7, 0.65, 0.6)),
            Species::Pine => (Vec3::new(0.94, 1.0, 0.82), Vec3::new(0.74, 0.76, 0.76)),
            Species::Cypress => (Vec3::new(1.0, 1.05, 0.95), Vec3::new(0.8, 0.72, 0.65)),
            Species::Oleander => (Vec3::new(1.0, 1.0, 0.95), Vec3::new(0.7, 0.65, 0.6)),
        };
        if places.is_empty() && matches!(species, Species::Pine | Species::Cypress | Species::Oleander) {
            continue;
        }
        // Cold bark, in the light of the snow
        let bark_tint = if winter { bark_tint * if species == Species::Fir { Vec3::new(0.95, 1.02, 1.16) } else { Vec3::new(0.58, 0.62, 0.72) } } else { bark_tint };
        // In autumn no two trees have the same colour: gold, orange, red, and some still green
        let shades: &[Vec3] = if country == super::season::Country::Autumn && matches!(species, Species::Oak | Species::Birch | Species::Bush) {
            &[Vec3::new(1.34, 1.60, 1.42), Vec3::new(1.26, 1.22, 1.22), Vec3::new(1.16, 1.88, 1.30), Vec3::new(1.36, 1.02, 1.18)]
        } else {
            &[Vec3::ONE]
        };
        let coats: Vec<_> = shades
            .iter()
            .map(|s| leaf(leaf_tint * *s, matches!(species, Species::Pine | Species::Cypress | Species::Fir), warm_country && matches!(species, Species::Cypress | Species::Oleander | Species::Bush), species == Species::Fir, foliage))
            .collect();
        let plain = wood(bark_tint, species, false, foliage);
        let smooth = wood(bark_tint * Vec3::new(0.94, 1.00, 1.02), species, true, foliage);
        let low = matches!(species, Species::Bush | Species::Oleander);
        let far = if low { [20.0, 60.0, 240.0] } else if species == Species::Fir { [26.0, 96.0, 4000.0] } else { [28.0, 78.0, 4000.0] };
        let mut crowns = vec![];
        // Those seen most have more shapes
        let sorts = if matches!(species, Species::Fir | Species::Oak | Species::Birch) { 7 } else { 4 };
        let variants: Vec<usize> = (0..sorts)
            .map(|k| {
                let leaf = coats[k as usize % coats.len()].clone();
                let seed = 100 + k * 17 + species as u32 * 1000;
                let wood = if species == Species::Oak && is_beech(seed) { smooth.clone() } else { plain.clone() };
                let (mut distant, mut horizon) = (vec![], vec![]);
                let details = (0..3)
                    .map(|d| {
                        let g = grow(species, seed, d, winter);
                        let _ = g.height;
                        if d == 2 {
                            let g = grow(species, seed, 3, winter);
                            distant = vec![(g.wood, wood.clone()), (g.leaves, leaf.clone())];
                            let g = grow(species, seed, 4, winter);
                            crowns.push([(g.leaves.clone(), leaf.clone())]);
                            horizon = vec![(g.wood, wood.clone()), (g.leaves, leaf.clone())];
                        }
                        let mut parts = vec![(meshes.add(g.wood.textured()), wood.clone(), !low), (meshes.add(g.leaves.textured()), leaf.clone(), true)];
                        if !g.dead.is_empty() {
                            parts.push((meshes.add(g.dead.textured()), twigs.clone(), false));
                        }
                        parts
                    })
                    .collect();
                nursery.kit(Kit { details, ends: far.to_vec(), distant, horizon })
            })
            .collect();
        info!("{species:?}: {} triangles from afar", crowns.iter().map(|c| c[0].0.indices.len() / 3).sum::<usize>() / sorts as usize);
        total += places.len();
        if species == Species::Bush {
            places.extend(site.shrubs.iter().map(|(p, h)| Placed { at: Transform::from_translation(*p).with_scale(Vec3::splat(*h)).with_rotation(Quat::from_rotation_y(p.x * 7.0)) }));
        }
        if species == if by_the_sea { Species::Pine } else { Species::Oak } {
            places.extend(site.trees.iter().map(|(p, h)| Placed { at: Transform::from_translation(*p).with_scale(Vec3::splat(*h)).with_rotation(Quat::from_rotation_y(p.z * 5.0)) }));
        }
        // Woods on the hills beyond the map: the simplest trees, their crowns only
        if matches!(species, Species::Fir | Species::Oak) {
            let mut far_rng = Rng::phase(track.spec.look(), if species == Species::Fir { "far firs" } else { "far oaks" });
            let far = super::land::far_seed(track, terrain);
            let hills = |x: f32, z: f32| super::land::horizon_height(far, terrain.size, track.land.as_ref(), x, z);
            let inner = terrain.size / 2.0;
            let mut planted = 0;
            let mut hillsides: std::collections::HashMap<IVec2, Vec<(Transform, usize)>> = Default::default();
            for _ in 0..26_000 {
                if planted >= 3200 {
                    break;
                }
                let (a, r) = (far_rng.f() * TAU, inner + 25.0 + far_rng.f().powf(1.5) * 2600.0);
                let (x, z) = (a.cos() * r * 1.2, a.sin() * r * 1.2);
                if x.abs().max(z.abs()) < inner + 20.0 {
                    continue;
                }
                let grove = smoothstep(0.02, 0.2, fbm(x / 330.0, z / 330.0, seed + 61, 3)) + smoothstep(0.25, 0.4, fbm(x / 90.0, z / 90.0, seed + 62, 2)) * 0.3;
                let h = hills(x, z);
                let steep = (hills(x + 14.0, z) - h).abs().max((hills(x, z + 14.0) - h).abs()) / 14.0;
                let fir = smoothstep(20.0, 150.0, h + fbm(x / 200.0, z / 200.0, seed + 63, 2) * 160.0);
                let kind = if species == Species::Fir { 0.15 + fir * 0.85 } else { 0.9 - fir * 0.8 };
                if h < OUTER_Y - 0.5 || h > 360.0 || steep > 0.62 || !far_rng.chance(grove * kind) {
                    continue;
                }
                planted += 1;
                let size = far_rng.range(0.8, 1.35);
                let at = Transform::from_xyz(x, h - 0.8, z).with_rotation(Quat::from_rotation_y(far_rng.f() * TAU)).with_scale(Vec3::splat(size));
                hillsides.entry((Vec2::new(x, z) / 500.0).floor().as_ivec2()).or_default().push((at, planted % sorts as usize));
            }
            for (key, woods) in hillsides {
                let centre = (key.as_vec2() + 0.5) * 500.0;
                melt(commands, meshes, woods.iter().map(|(at, k)| (*at, crowns[*k].as_slice())), Vec3::new(centre.x, 0.0, centre.y), false, None);
            }
        }
        settled.extend(places.iter().enumerate().map(|(i, p)| (p.at, variants[i % variants.len()])));
    }
    nursery.settle(commands, meshes, settled);
    info!("{} tiles of distant trees, vertices of each sort {:?}", nursery.count(), nursery.weights());
    commands.insert_resource(nursery);

    // Boulders on the slopes and in the meadows
    let mut stone = ground_material(library, [Layer::Grass, Layer::Meadow, Layer::Dirt, super::land::rock_layer(track)], [0.34, 0.27, 0.3, 0.42], 0.0, 1.0);
    if super::land::rock_layer(track) == Layer::Rock {
        stone.extension.settings.rock = super::land::rock_tint(track);
    }
    if !mountain && super::land::rock_layer(track) == Layer::Rock {
        // Split boulders, with moss in their cracks: their own colours are kept
        stone.extension.settings.layers.w = Layer::Boulder as u32;
        stone.extension.settings.scale.w = 0.46;
        stone.extension.settings.rock = Vec4::ONE;
    }
    if mountain && super::land::rock_layer(track) == Layer::Rock {
        // Granite of the heights, spotted with lichen: its own colours are kept
        stone.extension.settings.layers.w = Layer::Lichen as u32;
        stone.extension.settings.scale.w = 0.5;
        stone.extension.settings.rock = Vec4::ONE;
    }
    let stone = grounds.add(stone);
    let stones: Vec<Handle<Mesh>> = (0..6).map(|k| meshes.add(boulder(40 + k, 0.0).mesh())).collect();
    let cushion = grounds.add(ground_material(library, [Layer::Moss, Layer::Meadow, Layer::Dirt, Layer::Boulder], [0.9, 0.27, 0.3, 0.42], 0.0, 1.0));
    let cushions: Vec<Handle<Mesh>> = (0..6).map(|k| meshes.add(boulder(40 + k, 1.0).mesh())).collect();
    let mossy = if passages.is_empty() {
        vec![]
    } else {
        let metres: f32 = passages.iter().map(|p| p.1).sum();
        scatter(&mut rng, beside(track, &passages, SHOULDER_WIDTH + 1.2, 16.0), (metres * 1.8) as usize, 0.7, &mut taken, |x, z, rng| {
            let size = rng.range(0.35, 1.25);
            (track.closest(x, z).1 > half + SHOULDER_WIDTH + 0.4 + size && rng.chance(through(track, &passages, x, z))).then(|| {
                Transform::from_xyz(x, ground_at(x, z) - size * 0.22, z)
                    .with_rotation(Quat::from_rotation_y(rng.f() * TAU))
                    .with_scale(Vec3::new(size, size * 0.8, size))
            })
        })
    };
    let mut rocks = scatter(&mut rng, anywhere(room), (if mountain { 1500.0 } else { 800.0 } * wide) as usize, 0.8, &mut taken, |x, z, rng| {
        let n = terrain.normal(x, z);
        if !clearing(x, z, 0.5) || !rng.chance(0.14 + (1.0 - n.y) * 2.2 + canopy.at(x, z) * 0.3) {
            return None;
        }
        if sight.near(x, z) > 200.0 {
            return None;
        }
        let size = 0.25 + rng.f().powi(4) * 2.4;
        Some(
            Transform::from_xyz(x, ground_at(x, z) - size * 0.18, z)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(rng.f() * TAU))
                .with_scale(Vec3::splat(size)),
        )
    });
    rocks.extend(boulders);
    rocks.extend(super::lake::stones(track, terrain).into_iter().map(|at| Placed { at }));
    // Those that the waves reach are black with salt and weed
    let reef = grounds.add(ground_material(library, [Layer::Moss, Layer::Meadow, Layer::Dirt, Layer::Reef], [0.9, 0.27, 0.3, 0.33], 0.0, 1.0));
    for (i, at) in super::coast::rocks(track, terrain).into_iter().enumerate() {
        let washed = at.translation.y < WATER_LEVEL + 1.3;
        commands.spawn((Level, Mesh3d(stones[i % stones.len()].clone()), MeshMaterial3d(if washed { &reef } else { &stone }.clone()), at, VisibilityRange::abrupt(0.0, 90.0 + at.scale.x * 420.0)));
    }
    let plain = rocks.len();
    rocks.extend(mossy);
    for (i, p) in rocks.iter().enumerate() {
        let size = p.at.scale.x;
        commands.spawn((
            Level,
            Mesh3d(if i < plain { &stones } else { &cushions }[i % stones.len()].clone()),
            MeshMaterial3d(if i < plain { &stone } else { &cushion }.clone()),
            p.at,
            VisibilityRange::abrupt(0.0, 90.0 + size * 420.0),
        ));
    }
    // The plough has thrown the snow on both verges: lumps of every size, in rows that come and go
    if winter && !track.arena {
        let white = grounds.add(ground_material(library, [Layer::Snow; 4], [0.36; 4], 0.0, 1.0));
        let rows: Vec<Handle<Mesh>> = (0..7)
            .map(|k| {
                let mut rng = Rng::new(930 + k);
                // Broken blocks half sunk in a low bank: (place, radius, height, way they are turned, lean of their top)
                let clods: Vec<(Vec2, f32, f32, f32, Vec2)> = (0..64)
                    .map(|_| {
                        let size = 0.07 + 0.30 * rng.f().powi(3);
                        (Vec2::new(rng.centered() * 1.05, rng.centered() * 5.5), size, size * rng.range(0.45, 1.15), rng.f() * TAU, Vec2::new(rng.centered(), rng.centered()) * 1.1)
                    })
                    .collect();
                let (across, along) = (24, 96);
                let high = |x: f32, z: f32| {
                    let bank = (1.0 - (x / 0.70).powi(2)).max(0.0) * smoothstep(3.0, 2.2, z.abs());
                    let mut h = bank * (0.13 + 0.16 * fbm(x * 1.6, z * 0.9, 50 + k as i32, 3)).max(0.0);
                    for (at, r, top, turn, lean) in &clods {
                        let d = (Vec2::new(x, z) - *at) / *r;
                        if d.length_squared() > 2.2 {
                            continue;
                        }
                        // Snow breaks along planes: five uneven sides, a tilted top, edges worn by the wind
                        let wall = (0..5).map(|e| d.dot(Vec2::from_angle(turn + e as f32 * TAU / 5.0 + (e as f32 * 2.3 + turn).sin() * 0.35)) * (1.0 + 0.3 * (e as f32 * 1.7 + turn * 3.0).sin())).fold(0.0, f32::max);
                        let worn = 0.16 * fbm(x * 6.0 + at.y, z * 6.0, 70 + k as i32, 2);
                        let dome = smoothstep(1.05, 0.45, wall + worn) * (1.0 + d.dot(*lean) * 0.55).max(0.15);
                        h = h.max(bank * 0.05 + top * dome + h * 0.35 * dome);
                    }
                    h + 0.02 * fbm(x * 9.0, z * 9.0, 90, 2) - 0.05 * (1.0 - bank)
                };
                let lines: Vec<Vec<Vec3>> = (0..=along)
                    .map(|j| {
                        let z = (j as f32 / along as f32 - 0.5) * 6.0;
                        (0..=across).map(|i| (0.5 - i as f32 / across as f32) * 1.5).map(|x| Vec3::new(x, high(x, z), z)).collect()
                    })
                    .collect();
                let s = Shape::grid(&lines, false).smooth(1.5).tinted(Vec4::new(0.0, 0.0, 0.0, 1.0));
                meshes.add(s.mesh())
            })
            .collect();
        let mut s = 0.0;
        while s < track.length {
            for side in [-1.0f32, 1.0] {
                let t = wrap(s / track.length);
                let bare = [-4.0f32, 0.0, 4.0].iter().any(|k| {
                    let u = wrap(t + k / track.length);
                    track.in_tunnel(u) || track.on_bridge(u) || track.on_street(u)
                });
                // Against a wall of rock the wind has made a drift of its own
                let (rock, wall) = track.cliff(t);
                if bare || rng.chance(0.14) || (rock > 0.0 && wall == side) {
                    continue;
                }
                let f = track.frame(t);
                let p = f.pos + f.left * side * (half + SHOULDER_WIDTH * 0.62 + rng.range(0.0, 0.5));
                let way = f.left.cross(Vec3::Y).normalize_or(Vec3::Z);
                let up = terrain.normal(p.x, p.z);
                let lie = Quat::from_rotation_arc(Vec3::Y, if up.y > 0.93 { up } else { Vec3::Y }) * Quat::from_rotation_y(way.x.atan2(way.z) + if rng.chance(0.5) { PI } else { 0.0 });
                commands.spawn((
                    Level,
                    Mesh3d(rows[rng.below(rows.len())].clone()),
                    MeshMaterial3d(white.clone()),
                    Transform::from_xyz(p.x, terrain.ground(track, p.x, p.z), p.z).with_rotation(lie),
                    VisibilityRange::abrupt(0.0, 120.0),
                    NotShadowCaster,
                ));
            }
            s += 5.4;
        }
    }
    // Pebbles between the roots
    let pebbles: Vec<Handle<Mesh>> = (0..5)
        .map(|k| {
            let mut rng = Rng::new(860 + k);
            let mut s = Shape::default();
            for j in 0..5 + rng.below(5) as u32 {
                let (a, r, size) = (rng.f() * TAU, rng.range(0.5, 1.5), 0.05 + 0.13 * rng.f().powi(2));
                s.add(&pebble(k * 20 + j, 0.7), Transform::from_xyz(a.cos() * r, size * 0.25, a.sin() * r).with_scale(Vec3::splat(size)));
            }
            meshes.add(s.mesh())
        })
        .collect();
    for (k, (p, wide)) in trunks.iter().enumerate() {
        let lie = Quat::from_rotation_arc(Vec3::Y, terrain.normal(p.x, p.y));
        commands.spawn((
            Level,
            Mesh3d(pebbles[k % pebbles.len()].clone()),
            MeshMaterial3d(if winter { &stone } else { &cushion }.clone()),
            Transform::from_xyz(p.x, terrain.ground(track, p.x, p.y), p.y).with_rotation(lie * Quat::from_rotation_y(p.x * 5.0)).with_scale(Vec3::splat(wide.clamp(0.7, 1.5))),
            VisibilityRange::abrupt(0.0, 40.0),
            NotShadowCaster,
        ));
    }
    info!("{total} trees and bushes, {ferns} ferns, {} rocks, {} dressed trunks", rocks.len(), trunks.len());

    // Grass: three densities of the same tile
    let (heights, growth) = land_maps(track, terrain, site, &canopy, |x, z| wooded(track, &passages, seed, x, z), &trunks);
    let heights = images.add(heights);
    // The sea goes on to the horizon
    let sea = if track.land.is_some() { 24_000.0 } else { terrain.size };
    commands.spawn((
        Level,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(sea, sea))),
        MeshMaterial3d(water.add(WaterMaterial {
            base: default(),
            extension: Water { heights: heights.clone(), noise: library.noise.clone(), settings: WaterSettings { climate: default(), land: Vec4::new(terrain.size, WATER_LEVEL, if track.land.is_some() { 1.0 } else { 0.0 }, 0.0) } },
        })),
        Transform::from_xyz(0.0, WATER_LEVEL, 0.0),
        NotShadowCaster,
    ));
    let extension = Grass {
        heights,
        growth: images.add(growth),
        noise: library.noise.clone(),
        contact: library.contact.clone(),
        settings: GrassSettings { climate: default(), land: Vec4::new(terrain.size, GRASS_TILE, 0.0085, 110.0), karts: [Vec4::new(0.0, -900.0, 0.0, 0.0); 8] },
    };
    let material = grass.add(GrassMaterial {
        base: StandardMaterial { double_sided: true, cull_mode: None, ..default() },
        extension,
    });
    commands.insert_resource(Lawn {
        meshes: [
            meshes.add(grass_tile(1, 6600, 5)),
            meshes.add(grass_tile(2, 2700, 3)),
            meshes.add(grass_tile(3, 760, 2)),
        ],
        material,
        tiles: Default::default(),
    });
}

/// Heights of the land, and what grows where: r density, g height of the grass, b extra height of embankments / 16
fn land_maps(track: &Track, terrain: &Terrain, site: &super::site::Site, canopy: &Canopy, wood: impl Fn(f32, f32) -> f32 + Sync, trunks: &[(Vec2, f32)]) -> (Image, Image) {
    let row = terrain.segments + 1;
    let side = terrain.size;
    let half = track.width() / 2.0;
    let size = Extent3d { width: row as u32, height: row as u32, depth_or_array_layers: 1 };
    let heights: Vec<u8> = terrain.heights.iter().flat_map(|h| h.to_le_bytes()).collect();
    let n = terrain.segments * 2;
    // Where the grass is worn away
    let mut worn = vec![0u8; n * n];
    let metre = n as f32 / side;
    for (p, r) in &site.bare {
        let (cx, cz, reach) = ((p.x + side / 2.0) * metre, (p.y + side / 2.0) * metre, r * metre);
        for j in (cz - reach).max(0.0) as usize..=((cz + reach) as usize).min(n - 1) {
            for i in (cx - reach).max(0.0) as usize..=((cx + reach) as usize).min(n - 1) {
                if (i as f32 + 0.5 - cx).hypot(j as f32 + 0.5 - cz) <= reach + 0.4 {
                    worn[j * n + i] = 1;
                }
            }
        }
    }
    // Where it is mown, 0..1
    let mut mown = vec![0f32; n * n];
    for (p, r) in &site.lawn {
        let (cx, cz) = ((p.x + side / 2.0) * metre, (p.y + side / 2.0) * metre);
        for j in (cz - r * metre).max(0.0) as usize..=((cz + r * metre) as usize).min(n - 1) {
            for i in (cx - r * metre).max(0.0) as usize..=((cx + r * metre) as usize).min(n - 1) {
                let d = (i as f32 + 0.5 - cx).hypot(j as f32 + 0.5 - cz) / metre;
                let m = &mut mown[j * n + i];
                *m = m.max(smoothstep(*r, r - 3.0, d));
            }
        }
    }
    // Nobody mows against a trunk
    let mut wild = vec![0f32; n * n];
    for (p, wide) in trunks {
        let (cx, cz, r) = ((p.x + side / 2.0) * metre, (p.y + side / 2.0) * metre, wide.max(0.7) * 1.7 * metre);
        for j in (cz - r).max(0.0) as usize..=((cz + r).max(0.0) as usize).min(n - 1) {
            for i in (cx - r).max(0.0) as usize..=((cx + r).max(0.0) as usize).min(n - 1) {
                let d = (i as f32 + 0.5 - cx).hypot(j as f32 + 0.5 - cz) / r;
                let w = &mut wild[j * n + i];
                *w = w.max(1.0 - smoothstep(0.35, 1.0, d));
            }
        }
    }
    let growth = aikart_sim::terrain::parallel_rows(n, |j| {
        (0..n)
            .flat_map(|i| {
                let (x, z) = ((i as f32 + 0.5) / metre - side / 2.0, (j as f32 + 0.5) / metre - side / 2.0);
                let s = terrain.splat_at(x, z);
                let h = terrain.height(x, z);
                let (t, d) = track.closest(x, z);
                let edge = d - half;
                let mut density = (s.x + s.y) * smoothstep(WATER_LEVEL + 0.3, WATER_LEVEL + 1.2, h);
                let mut tall = (s.y * 0.75 + smoothstep(0.0, 0.5, fbm(x / 26.0, z / 26.0, terrain.seed + 51, 3)) * 0.5).min(1.0);
                // No scythe goes up a steep slope: the grass stands high there, in tufts
                tall = tall.max(smoothstep(0.97, 0.86, terrain.normal(x, z).y) * (0.52 + 0.9 * fbm(x / 7.0, z / 7.0, terrain.seed + 53, 2)).clamp(0.0, 1.0));
                let mut lift = 0.0;
                if edge < SHOULDER_WIDTH + BANK_REACH && !track.walled(t) {
                    let bank = terrain.ground(track, x, z) - h;
                    // Weeds push through the gravel of the verge, in patches, thicker away from the kerb
                    if bank > -0.12 && !track.in_tunnel(t) {
                        let weeds = (0.62 + 0.38 * smoothstep(-0.14, 0.12, fbm(x / 2.6, z / 2.6, terrain.seed + 77, 2))) * smoothstep(0.12, 0.85, edge);
                        density = density.max(weeds);
                    }
                    lift = (bank / 16.0).clamp(0.0, 1.0);
                    if bank > 0.0 {
                        density = density.max(smoothstep(0.35, 1.25, edge));
                        let patch = smoothstep(-0.10, 0.22, fbm(x / 4.2, z / 4.2, terrain.seed + 78, 2));
                        tall = (tall * smoothstep(0.5, SHOULDER_WIDTH + 2.5, edge)).clamp(0.24 + 0.22 * patch * smoothstep(0.5, 1.4, edge), 0.80);
                    }
                }
                if edge < 0.22 || (track.walled(t) && edge < 1.5) || (track.on_street(t) && edge < aikart_sim::track::PAVEMENT + 1.1) {
                    density = 0.0;
                }
                if worn[j * n + i] > 0 {
                    density = 0.0;
                }
                // No meadow hangs on a wall of rock
                if edge > SHOULDER_WIDTH + 0.5 {
                    density *= 1.0 - smoothstep(0.30, 0.62, s.w) * smoothstep(0.90, 0.74, terrain.normal(x, z).y);
                }
                // Little grass grows in the shade
                let shade = canopy.at(x, z);
                // but under a tree that stands alone the light comes in from the sides
                let deep = 0.22 + 0.40 * smoothstep(0.3, 0.75, wood(x, z));
                density *= 1.0 - deep * smoothstep(0.3, 0.85, shade);
                tall *= (1.0 - 0.8 * mown[j * n + i]) * (1.0 - 0.5 * shade);
                if density > 0.0 && lift <= 0.0 {
                    let w = wild[j * n + i];
                    density = density.max(w * 0.62);
                    tall = (tall + w * 0.35).min(1.0);
                }
                let b = |v: f32| (v.clamp(0.0, 1.0) * 65535.0) as u16;
                [b(density), b(tall), b(lift), 65535].into_iter().flat_map(|v| v.to_le_bytes())
            })
            .collect()
    });
    let mut a = Image::new(size, TextureDimension::D2, heights, TextureFormat::R32Float, RenderAssetUsages::RENDER_WORLD);
    let extent = Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 };
    let mut b = Image::new(extent, TextureDimension::D2, growth, TextureFormat::Rgba16Unorm, RenderAssetUsages::RENDER_WORLD);
    a.sampler = clamp_sampler();
    b.sampler = clamp_sampler();
    (a, b)
}

/// `count` blades of `joints` segments spread over a tile
fn grass_tile(seed: u32, count: usize, joints: usize) -> Mesh {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    for _ in 0..count {
        let root = Vec2::new(rng.f(), rng.f()) * GRASS_TILE;
        let random = Vec4::new(rng.f(), rng.f(), rng.f(), rng.f());
        let base = s.vertices.len() as u32;
        for j in 0..joints {
            let y = j as f32 / joints as f32;
            s.vertex(Vec3::new(-1.0, y, 0.0), Vec3::Y, root, random);
            s.vertex(Vec3::new(1.0, y, 0.0), Vec3::Y, root, random);
        }
        s.vertex(Vec3::new(0.0, 1.0, 0.0), Vec3::Y, root, random);
        for j in 0..joints as u32 {
            let a = base + j * 2;
            if j + 1 < joints as u32 {
                s.quad(a, a + 1, a + 3, a + 2);
            } else {
                s.triangle(a, a + 1, a + 2);
            }
        }
    }
    s.textured()
}

/// Tiles of grass that exist now, by place
#[derive(Resource)]
pub struct Lawn {
    meshes: [Handle<Mesh>; 3],
    material: Handle<GrassMaterial>,
    tiles: std::collections::HashMap<(i32, i32), (Entity, usize)>,
}

/// Lays the tiles that are in front of the camera, at the density their distance calls for
pub fn mow(
    mut commands: Commands,
    lawn: Option<ResMut<Lawn>>,
    race: Option<Res<Race>>,
    camera: Single<(&Transform, &Projection), With<Camera3d>>,
    mut materials: ResMut<Assets<GrassMaterial>>,
) {
    let (Some(mut lawn), Some(race)) = (lawn, race) else { return };
    let lawn = &mut *lawn;
    if let Some(m) = materials.get_mut(&lawn.material) {
        let settings = &mut m.into_inner().extension.settings;
        for (slot, i) in settings.karts.iter_mut().zip(0..race.world.karts.len()) {
            let k = &race.world.karts[i];
            *slot = race.pose(i).pos.extend(k.body.vel.length());
        }
    }
    let (at, projection) = *camera;
    let eye = Vec2::new(at.translation.x, at.translation.z);
    let forward = at.forward();
    let ahead = Vec2::new(forward.x, forward.z).normalize_or(Vec2::Y);
    let spread = if let Projection::Perspective(p) = projection { (p.fov * 0.5).tan() * p.aspect_ratio } else { 1.0 };
    let cone = (spread.atan() + 0.12).cos();
    let looking_down = forward.y < -0.6;
    let mut wanted: std::collections::HashMap<(i32, i32), usize> = Default::default();
    let reach = (110.0 / GRASS_TILE) as i32 + 1;
    let (cx, cz) = ((eye.x / GRASS_TILE).floor() as i32, (eye.y / GRASS_TILE).floor() as i32);
    for j in -reach..=reach {
        for i in -reach..=reach {
            let key = (cx + i, cz + j);
            let centre = (Vec2::new(key.0 as f32, key.1 as f32) + 0.5) * GRASS_TILE;
            let to = centre - eye;
            let d = to.length();
            if d > 112.0 || centre.x.abs().max(centre.y.abs()) > race.world.terrain.size / 2.0 - 4.0 {
                continue;
            }
            if d > GRASS_TILE * 1.6 && !looking_down && to.dot(ahead) / d < cone {
                continue;
            }
            wanted.insert(key, if d < 25.0 { 0 } else if d < 60.0 { 1 } else { 2 });
        }
    }
    lawn.tiles.retain(|key, (entity, level)| {
        let keep = wanted.get(key) == Some(level);
        if !keep {
            commands.entity(*entity).try_despawn();
        }
        keep
    });
    for (key, level) in wanted {
        lawn.tiles.entry(key).or_insert_with(|| {
            let at = Transform::from_xyz(key.0 as f32 * GRASS_TILE, 0.0, key.1 as f32 * GRASS_TILE);
            let e = commands
                .spawn((Level, Mesh3d(lawn.meshes[level].clone()), MeshMaterial3d(lawn.material.clone()), at, NoFrustumCulling, NotShadowCaster))
                .id();
            (e, level)
        });
    }
}
