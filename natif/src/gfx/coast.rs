//! The coast road: a low wall above the water, the harbour with its jetty, its lighthouse and its fishing boats.

use super::masonry::*;
use super::materials::BuildingMaterial;
use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::WATER_LEVEL;
use aikart_sim::track::{wrap, Track, PAVEMENT, SHOULDER_WIDTH};
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// A boat at its mooring
#[derive(Component)]
pub struct Moored {
    phase: f32,
    heading: f32,
}
impl Moored {
    pub fn new(phase: f32, heading: f32) -> Self {
        Self { phase, heading }
    }
}

/// Which side of the road the sea is on (+1 left), if this is the coast road
pub fn seaside(track: &Track, t: f32) -> Option<f32> {
    let land = track.land.as_ref()?;
    let f = track.frame(t);
    if land.corniche_at(f.pos.x, f.pos.z) < 0.55 || track.walled(t) {
        return None;
    }
    [1.0f32, -1.0].into_iter().find(|s| {
        let p = f.pos + f.left * *s * 7.0;
        land.at_sea(p.x, p.z)
    })
}

/// Lines along which the low wall runs
fn parapet(track: &Track) -> Vec<Vec<Vec3>> {
    let steps = (track.length / 1.7) as usize;
    let mut out: Vec<Vec<Vec3>> = vec![];
    let mut line = vec![];
    for k in 0..=steps {
        let t = wrap(k as f32 / steps as f32);
        let side = if k < steps { seaside(track, t) } else { None };
        if let Some(side) = side {
            let away = track.width() / 2.0 + 0.42 + lerp(SHOULDER_WIDTH, PAVEMENT, track.street_level(t));
            line.push(track.road_point(t, away * side) - Vec3::Y * 0.12);
        }
        if side.is_none() || line.len() > 26 {
            let last = line.last().copied();
            if line.len() > 2 {
                out.push(std::mem::take(&mut line));
            }
            line.clear();
            line.extend(last.filter(|_| side.is_some()));
        }
    }
    out
}

/// Squared blocks of pale stone in three courses under flat slabs, low enough to let the harbour show
fn low_wall(line: &[Vec3]) -> Shape {
    let mut s = Shape::default();
    let mut rng = Rng::new(line[0].x.to_bits() ^ line[0].z.to_bits());
    let mut lengths = vec![0.0];
    for w in line.windows(2) {
        lengths.push(lengths[lengths.len() - 1] + w[0].distance(w[1]));
    }
    let total = lengths[lengths.len() - 1];
    let place = |d: f32| {
        let k = lengths.partition_point(|l| *l <= d).clamp(1, line.len() - 1);
        let f = ((d - lengths[k - 1]) / (lengths[k] - lengths[k - 1]).max(0.001)).clamp(0.0, 1.0);
        line[k - 1].lerp(line[k], f)
    };
    let tones = [0xd9cdb8u32, 0xcfc4b0, 0xe2d8c6, 0xc9bca6, 0xd6c6ad, 0xbfb5a4];
    let lay = |rng: &mut Rng, s: &mut Shape, y: f32, tall: f32, thick: f32, long: (f32, f32), gap: f32| {
        let mut d = 0.0;
        while d < total - 0.05 {
            let mut len = rng.range(long.0, long.1);
            if total - d - len < long.0 * 0.6 {
                len = total - d;
            }
            let (a, b) = (place(d), place(d + len));
            let t = Transform::from_translation((a + b) / 2.0 + Vec3::Y * (y + tall / 2.0)).with_rotation(Quat::from_rotation_arc(Vec3::Z, (b - a).normalize_or(Vec3::Z)));
            let tone = hex(*rng.pick(&tones), DRESSED) * Vec4::new(1.2, 1.2, 1.2, 1.0) * Vec4::splat(rng.range(0.86, 1.06)).with_w(1.0);
            s.block(Vec3::new(thick + rng.centered() * 0.03, tall - gap, a.distance(b) - gap), t, tone);
            d += len;
        }
    };
    lay(&mut rng, &mut s, 0.02, 0.32, 0.44, (0.42, 0.85), 0.022);
    lay(&mut rng, &mut s, 0.34, 0.27, 0.42, (0.36, 0.72), 0.022);
    lay(&mut rng, &mut s, 0.60, 0.13, 0.58, (0.8, 1.35), 0.014);
    // Mortar in the joints, and the footing down the bank
    let mortar = hex(0x8d8374, PLASTER);
    let stone = hex(0xffffff, STONE) * Vec4::new(1.45, 1.36, 1.2, 1.0);
    for w in line.windows(2) {
        let t = Transform::from_translation((w[0] + w[1]) / 2.0).with_rotation(Quat::from_rotation_arc(Vec3::Z, (w[1] - w[0]).normalize_or(Vec3::Z)));
        let long = w[0].distance(w[1]);
        s.block(Vec3::new(0.38, 0.62, long + 0.02), t * at(0.0, 0.31, 0.0), mortar);
        s.block(Vec3::new(0.50, 1.7, long + 0.02), t * at(0.0, -0.84, 0.0), stone);
    }
    s
}

#[derive(Clone, Copy, PartialEq)]
pub enum Planted {
    Pine,
    Cypress,
    Oleander,
    Agave,
}
/// What the gardeners of the coast put along the road: pines and cypresses on top of the rock, flowers at its foot and over the wall
pub fn planted(track: &Track, terrain: &aikart_sim::terrain::Terrain, clear: &[(Vec2, f32)]) -> Vec<(Planted, Transform)> {
    let mut rng = Rng::phase(track.spec.look(), "coast plants");
    let mut out: Vec<(Planted, Transform)> = vec![];
    let half = track.width() / 2.0;
    let steps = (track.length / 2.0) as usize;
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let Some(sea) = seaside(track, t) else { continue };
        let street = track.street_level(t) > 0.0;
        let mut put = |rng: &mut Rng, kind: Planted, away: f32, size: f32, apart: f32| {
            let p = track.road_point(t, away) + track.frame(t).heading * rng.centered() * 1.6;
            let q = p.xz();
            let steep = terrain.normal(p.x, p.z).y;
            let free = clear.iter().all(|(c, r)| c.distance(q) > r + apart * 0.4) && out.iter().all(|(o, at_)| (*o != kind) || at_.translation.xz().distance(q) > apart);
            let upright = if matches!(kind, Planted::Pine | Planted::Cypress) { 0.62 } else { 0.0 };
            if free && steep > upright && track.closest(p.x, p.z).1 > half + SHOULDER_WIDTH + 0.45 && terrain.height(p.x, p.z) > WATER_LEVEL + 0.6 {
                let sink = if steep < 0.8 { 0.35 } else { 0.08 };
                out.push((kind, Transform::from_xyz(p.x, terrain.ground(track, p.x, p.z) - sink, p.z).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(size))));
            }
        };
        let land = -sea;
        let foot = half + SHOULDER_WIDTH;
        for _ in 0..3 {
            let away = foot + rng.range(4.5, 30.0);
            let size = rng.range(0.85, 1.3);
            put(&mut rng, Planted::Pine, land * away, size, 9.0);
        }
        if rng.chance(0.4) {
            let away = foot + rng.range(12.0, 42.0);
            let size = rng.range(0.8, 1.25);
            put(&mut rng, Planted::Cypress, land * away, size, 3.4);
        }
        if street {
            continue;
        }
        // Drifts of flowers, bare rock between them
        let drift = (k as f32 * 0.21).sin() + (k as f32 * 0.083 + 1.0).sin();
        if drift > 0.1 {
            let (away, size) = (foot + rng.range(0.7, 1.5), rng.range(0.45, 0.8));
            put(&mut rng, Planted::Oleander, land * away, size, 1.5);
            let (away, size) = (foot + rng.range(5.5, 10.0), rng.range(0.7, 1.1));
            put(&mut rng, Planted::Oleander, land * away, size, 1.9);
        }
        if drift < 0.4 {
            let (away, size) = (foot + rng.range(0.6, 1.1), rng.range(0.7, 1.15));
            put(&mut rng, Planted::Agave, land * away, size, 7.0);
        }
        if rng.chance(0.22) {
            let (away, size) = (foot + rng.range(1.1, 2.2), rng.range(0.35, 0.55));
            put(&mut rng, Planted::Oleander, sea * away, size, 5.0);
        }
    }
    out
}

/// A rosette of thick blades, folded along their middle, pointed and paler at the rim
fn agave(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let count = 34;
    for k in 0..count {
        let f = k as f32 / count as f32;
        let a = k as f32 * 2.399963 + rng.centered() * 0.2;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let across = Vec3::new(-a.sin(), 0.0, a.cos());
        // The outer blades lie down, those of the heart stand
        let rise = 0.18 + f * 1.25;
        let long = rng.range(0.85, 1.1) * (1.0 - f * 0.25);
        let wide = 0.095 * (1.0 - f * 0.3);
        let bend = rng.range(0.1, 0.32) * (1.0 - f);
        let point = |g: f32| out * (0.06 + rise.cos() * long * g) + Vec3::Y * (0.05 + rise.sin() * long * g - bend * g * g * long);
        let width = |g: f32| wide * ((g * 2.6 + 0.55).min(1.0) * (1.0 - g.powi(3)).max(0.0)).max(0.02);
        let green = hex(if k % 3 == 0 { 0x6f8f80 } else { 0x5b7f74 }, MATT);
        let rim = hex(0xa9b98c, MATT);
        let rows: Vec<Vec<Vec3>> = (0..=7)
            .map(|j| {
                let g = j as f32 / 7.0;
                let (c, w) = (point(g), width(g));
                [-1.0f32, -0.8, 0.0, 0.8, 1.0].map(|x| c + across * x * w + Vec3::Y * x.abs() * w * 0.55).to_vec()
            })
            .collect();
        let mut blade = Shape::grid(&rows, false).smooth(1.2);
        for v in &mut blade.vertices {
            let g = (v.pos - point(0.0)).length() / long;
            let edge = (v.pos - point(g.min(1.0))).dot(across).abs() / width(g.min(1.0));
            v.color = if edge > 0.92 { rim } else { green * Vec4::splat(0.72 + g * 0.4).with_w(1.0) };
        }
        s.add(&blade, Transform::IDENTITY);
        s.add(&blade.flipped(), Transform::from_translation(Vec3::Y * -0.012));
    }
    s
}

/// The tower on its stone base, its foot at the origin
fn lighthouse() -> Shape {
    let (white, red) = (hex(0xf6f1e6, PLASTER), hex(0xc02a24, LACQUER));
    let stone = hex(0xdccfb6, STONE);
    let mut s = Shape::default();
    for (w, h, y) in [(9.4, 1.6, 0.8), (8.0, 1.5, 2.3), (6.6, 0.5, 3.3)] {
        s.block(Vec3::new(w, h, w), at(0.0, y, 0.0), stone);
    }
    s.add(&Shape::lathe_y(&[(3.4, 2.45), (4.0, 2.32), (9.5, 1.86), (14.6, 1.62), (14.9, 1.95), (15.1, 2.45), (15.35, 2.5), (15.4, 0.0)], 40).smooth(0.5).tinted(white), Transform::IDENTITY);
    // Gallery and its railing
    s.add(&Shape::lathe_y(&[(15.35, 2.52), (15.55, 2.52), (15.56, 0.0)], 40).smooth(0.4).tinted(red), Transform::IDENTITY);
    for (y, r) in [(16.05, 0.035), (16.5, 0.05)] {
        let ring: Vec<Vec3> = (0..=40).map(|k| Quat::from_rotation_y(k as f32 / 40.0 * TAU) * Vec3::new(2.4, y, 0.0)).collect();
        s.add(&Shape::tube(&ring, |_| r, 8).tinted(red), Transform::IDENTITY);
    }
    for k in 0..20 {
        let t = Transform::from_rotation(Quat::from_rotation_y(k as f32 / 20.0 * TAU)) * at(2.4, 16.0, 0.0);
        s.beam(Vec3::new(0.05, 1.0, 0.05), t, red);
    }
    // Lantern: glass between its red uprights, dome and ball
    s.add(&Shape::lathe_y(&[(15.5, 1.25), (17.6, 1.25)], 24).smooth(1.0).tinted(hex(0x9fc4d4, GLASS)), Transform::IDENTITY);
    s.add(&Shape::lathe_y(&[(15.9, 0.0), (16.0, 0.45), (17.1, 0.45), (17.2, 0.0)], 16).smooth(0.8).tinted(hex(0xffe2a8, LAMP)), Transform::IDENTITY);
    for k in 0..8 {
        let t = Transform::from_rotation(Quat::from_rotation_y(k as f32 / 8.0 * TAU)) * at(1.27, 16.55, 0.0);
        s.beam(Vec3::new(0.09, 2.1, 0.09), t, red);
    }
    s.add(&Shape::lathe_y(&[(17.5, 1.55), (17.65, 1.6), (17.9, 1.42), (18.5, 0.95), (18.95, 0.3), (19.1, 0.12), (19.6, 0.05), (19.62, 0.0)], 32).smooth(0.6).tinted(red), Transform::IDENTITY);
    s.add(&Shape::sphere(0.2, 14).tinted(red), at(0.0, 19.6, 0.0));
    // Door and slits
    s.block(Vec3::new(1.15, 2.1, 0.3), at(0.0, 4.5, 2.22), hex(0x2f5b6d, WOOD));
    for (y, r) in [(7.6, 2.02), (10.4, 1.80), (12.9, 1.68)] {
        s.block(Vec3::new(0.5, 0.85, 0.2), at(0.0, y, r), hex(0x24303a, GLASS));
    }
    s
}

/// A double-ended fishing boat with its low cabin and its mast
fn fishing_boat(tint: u32, band: u32, cabin: bool) -> Shape {
    let mut s = Shape::default();
    let paint = |mut s: Shape, c: Vec4| {
        for v in &mut s.vertices {
            v.color = c;
            v.uv = Vec2::new(v.pos.x + v.pos.z, v.pos.y);
        }
        s
    };
    let hull = [(-3.4, 0.06, 0.15, 1.12, 2.0), (-2.9, 0.62, -0.25, 0.95, 2.2), (-1.4, 1.12, -0.5, 0.74, 2.6), (0.4, 1.22, -0.55, 0.72, 2.7), (2.0, 0.92, -0.42, 0.9, 2.4), (3.0, 0.42, -0.1, 1.2, 2.1), (3.6, 0.05, 0.3, 1.5, 2.0)];
    s.add(&paint(Shape::loft(&hull, 28), hex(tint, LACQUER)), Transform::IDENTITY);
    let rim = hull.map(|(z, w, _, y1, _)| (z, w * 1.04 + 0.02, y1 - 0.2, y1 - 0.03, 2.4));
    s.add(&paint(Shape::loft(&rim, 28), hex(band, LACQUER)), Transform::IDENTITY);
    let deck = hull.map(|(z, w, _, y1, _)| (z, w * 0.86, y1 - 0.12, y1 + 0.012, 6.0));
    s.add(&paint(Shape::loft(&deck, 20), hex(0xb98a56, WOOD)), Transform::IDENTITY);
    let wood = hex(0xa87845, WOOD);
    if cabin {
        s.block(Vec3::new(1.35, 1.35, 1.5), at(0.0, 1.35, -0.9), hex(0xf4f2ea, LACQUER));
        s.block(Vec3::new(1.65, 0.1, 1.85), at(0.0, 2.07, -0.9), hex(tint, LACQUER));
        s.block(Vec3::new(1.38, 0.46, 1.1), at(0.0, 1.6, -0.9), hex(0x18242c, GLASS));
        s.block(Vec3::new(0.95, 0.46, 1.53), at(0.0, 1.6, -0.9), hex(0x18242c, GLASS));
    }
    let z = if cabin { 0.9 } else { 0.3 };
    let tall = if cabin { 5.2 } else { 7.4 };
    s.add(&Shape::tube(&[Vec3::new(0.0, 0.5, z), Vec3::new(0.0, tall, z - 0.15)], |f| 0.075 - f * 0.03, 8).tinted(wood), Transform::IDENTITY);
    // The yard with its furled sail, and the stays
    s.add(&Shape::tube(&[Vec3::new(0.05, 1.7, z + 0.6), Vec3::new(0.05, 2.0, z - 3.0)], |f| 0.05 + 0.09 * (f * PI).sin(), 8).tinted(hex(0xe9dfc8, MATT)), Transform::IDENTITY);
    for end in [Vec3::new(0.0, 1.5, 3.4), Vec3::new(0.0, 1.05, -3.2), Vec3::new(1.05, 0.7, z - 0.4), Vec3::new(-1.05, 0.7, z - 0.4)] {
        s.add(&Shape::tube(&[Vec3::new(0.0, tall * 0.94, z - 0.14), end], |_| 0.012, 4).tinted(hex(0x3a3630, METAL)), Transform::IDENTITY);
    }
    for (x, z) in [(1.2, 0.5), (-1.2, 0.2), (1.08, -1.3), (-1.08, 1.4)] {
        s.add(&Shape::sphere(0.17, 10).tinted(hex(0xe8742a, LACQUER)), at(x, 0.35, z));
    }
    s
}

/// Rocks piled against the jetty and in the shallows: place and size, kept clear of the road
pub fn rocks(track: &Track, terrain: &aikart_sim::terrain::Terrain) -> Vec<Transform> {
    let Some(land) = &track.land else { return vec![] };
    let Some((from, sea, south)) = land.harbour() else { return vec![] };
    let mut rng = Rng::phase(track.spec.look(), "coast rocks");
    let mut out = vec![];
    let mut put = |rng: &mut Rng, p: Vec2, y: f32, sizes: (f32, f32)| {
        let (y, size) = (y + rng.centered() * 0.5, rng.range(sizes.0, sizes.1));
        out.push(Transform::from_xyz(p.x, y, p.y).with_rotation(Quat::from_euler(EulerRot::YXZ, rng.f() * TAU, rng.centered() * 0.8, rng.centered() * 0.8)).with_scale(Vec3::new(size, size * 0.85, size)));
    };
    for k in 0..190 {
        let along = 3.0 + k as f32 / 190.0 * (JETTY + 3.0);
        let side = if k % 3 == 0 { 1.0 } else { -1.0 };
        let out = rng.range(2.6, 5.6);
        put(&mut rng, from + sea * along + south * side * out, WATER_LEVEL + 1.7 - (out - 2.6) * 0.85, (0.7, 1.5));
    }
    // A skirt around the lighthouse, wider towards the open sea
    for _ in 0..150 {
        let a = rng.f() * TAU;
        let r = 6.0 + rng.f() * 6.5;
        let away = sea * a.cos() * r * 1.15 + south * a.sin() * r;
        put(&mut rng, from + sea * (JETTY + 4.0) + away, WATER_LEVEL + 1.5 - (r - 6.0) * 0.42, (0.8, 2.1));
    }
    // At the foot of the wall, and here and there in the shallows
    let steps = (track.length / 1.3) as usize;
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let Some(side) = seaside(track, t) else { continue };
        for _ in 0..2 {
            let away = 9.0 + rng.f().powi(2) * 26.0;
            let p = track.road_point(t, away * side) + track.frame(t).heading * rng.centered() * 3.0;
            let keep = if away < 15.0 { 0.75 } else { 0.22 };
            let floor = terrain.height(p.x, p.z);
            if rng.chance(keep) && floor < WATER_LEVEL + 2.0 && floor > WATER_LEVEL - 3.0 {
                let size = rng.range(0.5, 1.7);
                put(&mut rng, p.xz(), floor.max(WATER_LEVEL - 1.1) + size * 0.25, (size, size));
            }
        }
    }
    out
}

const JETTY: f32 = 74.0;

pub fn spawn(commands: &mut Commands, race: &Race, clear: &[(Vec2, f32)], meshes: &mut Assets<Mesh>, material: &Handle<BuildingMaterial>) {
    let track = &race.world.track;
    let Some(land) = &track.land else { return };
    let mut wear = |s: Shape| Mesh3d(meshes.add(s.textured()));
    for line in parapet(track) {
        commands.spawn((Level, wear(low_wall(&line)), MeshMaterial3d(material.clone())));
    }
    let rosettes: Vec<Mesh3d> = (0..3).map(|k| wear(agave(60 + k))).collect();
    for (k, (_, place)) in planted(track, &race.world.terrain, clear).into_iter().filter(|p| p.0 == Planted::Agave).enumerate() {
        commands.spawn((Level, place, rosettes[k % 3].clone(), MeshMaterial3d(material.clone()), VisibilityRange::abrupt(0.0, 170.0)));
    }
    let Some((from, sea, south)) = land.harbour() else { return };
    let mut rng = Rng::phase(track.spec.look(), "harbour");
    let along = Vec3::new(sea.x, 0.0, sea.y);
    let turn = Quat::from_rotation_y(along.x.atan2(along.z));
    let root = Transform::from_xyz(from.x, WATER_LEVEL, from.y).with_rotation(turn);
    let side = if (root.rotation * Vec3::X).xz().dot(south) > 0.0 { 1.0 } else { -1.0 };

    // The jetty: dressed stone, a parapet on the open side, bollards on the other
    let stone = hex(0xe2d6bf, STONE);
    let cap = hex(0xcfc4ae, STONE);
    let mut s = Shape::default();
    let pieces = (JETTY / 6.0).ceil() as usize;
    for k in 0..pieces {
        let z = (k as f32 + 0.5) / pieces as f32 * JETTY;
        s.block(Vec3::new(5.0, 7.0, JETTY / pieces as f32 - 0.02), at(0.0, -1.75, z), stone);
        s.block(Vec3::new(5.3, 0.22, JETTY / pieces as f32 - 0.03), at(0.0, 1.86, z), cap);
        s.block(Vec3::new(0.55, 1.0, JETTY / pieces as f32 - 0.02), at(-side * 2.35, 2.4, z), stone);
        s.add(&Shape::lathe_y(&[(1.95, 0.13), (2.3, 0.12), (2.36, 0.2), (2.46, 0.2), (2.5, 0.0)], 14).smooth(0.6).tinted(hex(0x2b2f33, METAL)), at(side * 2.25, 0.0, z));
    }
    s.block(Vec3::new(11.5, 7.4, 11.5), at(0.0, -1.7, JETTY + 4.5), stone);
    commands.spawn((Level, root, wear(s), MeshMaterial3d(material.clone())));
    let tower = root * at(0.0, 1.95, JETTY + 4.5) * Transform::from_rotation(Quat::from_rotation_y(-side * PI / 2.0));
    commands.spawn((Level, tower, wear(lighthouse()), MeshMaterial3d(material.clone())));
    if race.daylight.night > 0.5 {
        let lamp = tower * at(0.0, 16.55, 0.0);
        commands.spawn((Level, Transform::from_translation(lamp.translation), super::air::Halo { radius: 5.0, strength: 1.3, hue: Vec3::new(1.0, 0.80, 0.48) }));
    }

    // Boats at their moorings, sheltered by the jetty
    let models: Vec<Mesh3d> = [(0x2f7fb8, 0xf2efe6, true), (0xc4372c, 0xf2efe6, true), (0xf2efe6, 0x2f7fb8, false), (0x2a8f8a, 0xf0c54a, true), (0xf2efe6, 0xc4372c, false), (0xe3b23c, 0x2b4f73, false)]
        .map(|(a, b, c)| wear(fishing_boat(a, b, c)))
        .to_vec();
    let mut berths: Vec<Vec2> = vec![];
    for _ in 0..400 {
        if berths.len() >= 15 {
            break;
        }
        // A row along the jetty first, then the bay
        let p = if berths.len() < 6 {
            from + sea * (16.0 + berths.len() as f32 * 9.5) + south * (6.6 + rng.f())
        } else {
            from + sea * rng.range(4.0, JETTY) + south * rng.range(15.0, 66.0)
        };
        let deep = race.world.terrain.height(p.x, p.y) < WATER_LEVEL - 0.9;
        if berths.len() < 6 || deep && track.closest(p.x, p.y).1 > 20.0 && berths.iter().all(|q| q.distance(p) > 8.5) {
            berths.push(p);
        }
    }
    let quay = along.x.atan2(along.z);
    for (k, p) in berths.into_iter().enumerate() {
        let heading = if k < 6 { quay + rng.centered() * 0.12 + if k % 2 == 0 { PI } else { 0.0 } } else { quay + rng.centered() * 1.5 };
        let size = rng.range(0.92, 1.2);
        commands.spawn((
            Level,
            Moored { phase: rng.f() * TAU, heading },
            Transform::from_xyz(p.x, WATER_LEVEL, p.y).with_scale(Vec3::splat(size)),
            models[k % models.len()].clone(),
            MeshMaterial3d(material.clone()),
        ));
    }
}

pub fn rock(race: Option<Res<Race>>, time: Res<Time>, camera: Single<&Transform, With<Camera3d>>, mut boats: Query<(&Moored, &mut Transform), Without<Camera3d>>) {
    let Some(race) = race else { return };
    let now = time.elapsed_secs();
    let swell = 1.0 + race.world.weather.sky.storm * 2.5;
    for (b, mut at_) in &mut boats {
        if at_.translation.distance_squared(camera.translation) > 400.0 * 400.0 {
            continue;
        }
        at_.translation.y = WATER_LEVEL + 0.05 + (now * 1.1 + b.phase).sin() * 0.06 * swell;
        at_.rotation = Quat::from_rotation_y(b.heading + (now * 0.23 + b.phase).sin() * 0.06) * Quat::from_rotation_z((now * 0.95 + b.phase * 2.0).sin() * 0.035 * swell) * Quat::from_rotation_x((now * 0.8 + b.phase).sin() * 0.02 * swell);
    }
}

/// Where the plants of the south grow: 0..1
pub fn riviera(track: &Track, x: f32, z: f32) -> f32 {
    track.land.as_ref().map_or(0.0, |l| smoothstep(0.0, 0.6, l.riviera(x, z)))
}
