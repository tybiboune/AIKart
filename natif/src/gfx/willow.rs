//! Weeping willows at the edge of the water, where the road sees them.

use super::grove::{limb, trunk};
use super::season::plate;
use super::shape::Shape;
use super::sight::Sight;
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::WATER_LEVEL;
use aikart_sim::track::wrap;
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

use super::materials::{Foliage, FoliageMaterial, FoliageSettings};

/// A curtain of twigs that hangs from `top`, pushed outwards by those under it
fn curtain(out: &mut Shape, top: Vec3, away: Vec3, turn: f32, wide: f32, long: f32, crown: Vec3, shade: f32, rng: &mut Rng) {
    let side = Quat::from_rotation_y(turn) * away.cross(Vec3::Y).normalize_or(Vec3::X) * wide * 0.5 * if rng.chance(0.5) { 1.0 } else { -1.0 };
    let phase = rng.f();
    let mut row = vec![];
    for k in 0..4 {
        let f = k as f32 / 3.0;
        let p = top + away * long * 0.20 * (f * PI * 0.55).sin() - Vec3::Y * long * f;
        let n = ((p - crown).with_y(0.0).normalize_or(away) + Vec3::Y * (0.55 - 0.35 * f)).normalize();
        let color = Vec4::new(0.08 + 0.92 * f * f, shade * (0.72 + 0.28 * f), phase, 1.0);
        row.push([(-1.0, 0.10), (1.0, 0.90)].map(|(s, u)| out.vertex(p + side * s, n, Vec2::new(u, 0.015 + 0.97 * f), color)));
    }
    for w in row.windows(2) {
        out.quad(w[1][0], w[1][1], w[0][1], w[0][0]);
    }
}

/// Wood and leaves, about nine metres high
fn grow(seed: u32, near: bool) -> (Shape, Shape) {
    let mut rng = Rng::new(seed);
    let (mut wood, mut leaves) = (Shape::default(), Shape::default());
    let height = rng.range(9.2, 11.8);
    let lean = Vec3::new(rng.centered(), 0.0, rng.centered()).normalize_or(Vec3::X) * 0.9;
    let bole: Vec<Vec3> = (0..=5)
        .map(|k| {
            let f = k as f32 / 5.0;
            Vec3::Y * height * 0.40 * f + lean * (f * 1.5).sin() + Vec3::new(rng.centered(), 0.0, rng.centered()) * 0.22 * f
        })
        .collect();
    let roots: Vec<f32> = (0..6).map(|k| (k as f32 + rng.f()) / 6.0 * TAU).collect();
    trunk(&mut wood, &bole, 0.40, 0.22, 0.9, &roots, if near { 10 } else { 6 }, seed as i32);
    let fork = bole[5];
    let crown = fork + Vec3::Y * height * 0.10;
    let limbs = 15;
    for i in 0..limbs {
        let a = i as f32 * 2.399 + rng.centered() * 0.5;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        // Arches: the first rise and make the dome, the last spread wide
        let f = i as f32 / (limbs - 1) as f32;
        let (reach, rise) = (0.9 + 3.9 * f.sqrt() * rng.range(0.70, 1.18), height * (0.56 - 0.30 * f) * rng.range(0.80, 1.12));
        let from = bole[if i % 3 == 0 { 4 } else { 5 }];
        let path: Vec<Vec3> = [(0.0, 0.0), (0.30, 0.66), (0.66, 1.0), (1.0, 0.86)].iter().map(|(r, h)| from + out * reach * r + Vec3::Y * rise * h).collect();
        limb(&mut wood, &path, 0.15 - 0.05 * f, 0.03, if near { 7 } else { 4 }, (0.0, 0.25), 0.0);
        let spots = if near { 7 } else { 4 };
        for k in 0..spots {
            let g = 0.32 + 0.68 * (k as f32 + rng.f() * 0.8) / spots as f32;
            let at = (g * 3.0).min(2.999);
            let p = path[at as usize].lerp(path[at as usize + 1], at.fract()) + Vec3::new(rng.centered(), rng.centered() * 0.4, rng.centered()) * 0.8;
            // They stop above the ground at various heights, the outer ones the lowest
            let foot = rng.range(0.15, 1.0) + 1.5 * (1.0 - g) + if rng.chance(0.35) { rng.range(0.8, 2.6) } else { 0.0 };
            let long = (p.y - foot).clamp(2.2, 7.4);
            let away = (p - crown).with_y(0.0).normalize_or(out);
            let shade = 0.34 + 0.66 * g;
            for c in 0..if near { 3 } else { 1 } {
                curtain(&mut leaves, p, away, c as f32 * 1.15 + rng.centered() * 0.7, rng.range(1.0, 1.9) * if near { 1.0 } else { 1.9 }, long * rng.range(0.72, 1.0), crown, shade, &mut rng);
            }
            // The top of the dome, which the curtains leave open
            if g > 0.45 {
                let up = p + Vec3::Y * rng.range(0.2, 0.55);
                curtain(&mut leaves, up, away, rng.centered() * 1.6, 2.1, rng.range(1.5, 2.3), crown, 1.0, &mut rng);
            }
        }
    }
    (wood, leaves)
}

pub fn spawn(commands: &mut Commands, race: &Race, sight: &Sight, library: &Library, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain, weather) = (&race.world.track, &race.world.terrain, &race.world.weather);
    // Bare in winter, and no tree of the south
    if weather.winter() || track.arena || super::season::country(race) == super::season::Country::Provence {
        return;
    }
    let mut rng = Rng::new(track.spec.look() ^ 0x5a11);
    let half = track.width() / 2.0;
    let mut kept: Vec<Vec3> = vec![];
    for _ in 0..(track.length * 1.6) as usize {
        let t = rng.f();
        let f = track.frame(wrap(t));
        let away = half + rng.range(7.5, 46.0);
        let p = f.pos + f.left * if rng.chance(0.5) { away } else { -away };
        let y = terrain.height(p.x, p.z);
        // On the bank: dry feet, and water a few steps away
        if !(WATER_LEVEL + 0.35..WATER_LEVEL + 2.4).contains(&y) || track.closest(p.x, p.z).1 < half + 7.0 || kept.iter().any(|k| k.distance_squared(p) < 15.0 * 15.0) {
            continue;
        }
        let shore = (0..8).any(|k| {
            let (s, c) = (k as f32 / 8.0 * TAU).sin_cos();
            terrain.height(p.x + c * 6.5, p.z + s * 6.5) < WATER_LEVEL - 0.1
        });
        if shore && sight.score(p.x, p.z) > 0.0 {
            kept.push(p.with_y(y));
            if kept.len() > 18 {
                break;
            }
        }
    }
    if kept.is_empty() {
        return;
    }
    info!("willows: {}", kept.len());
    let (color, surface) = (images.add(super::textures::plate_color(include_bytes!("../../art/textures/branche-saule.png"))), images.add(super::textures::plain_surface()));
    let green = plate(&color, &surface, 1.05, library, foliage);
    let bark = foliage.add(FoliageMaterial {
        base: StandardMaterial::default(),
        extension: Foliage {
            color: library.bark.clone(),
            surface: library.bark_surface.clone(),
            settings: FoliageSettings { climate: default(), tint: Vec4::new(0.92, 0.90, 0.82, 1.0) },
            mossy: library.mossy.clone(),
        },
    });
    let kinds: Vec<[(Handle<Mesh>, Handle<Mesh>); 2]> = (0..3)
        .map(|k| {
            [true, false].map(|near| {
                let (wood, leaves) = grow(900 + k, near);
                (meshes.add(wood.textured()), meshes.add(leaves.textured()))
            })
        })
        .collect();
    for p in kept {
        let at = Transform::from_translation(p - Vec3::Y * 0.12).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(rng.range(0.78, 1.18)));
        for (k, (wood, leaves)) in kinds[rng.below(3)].iter().enumerate() {
            let range = || if k == 0 { VisibilityRange { start_margin: 0.0..0.0, end_margin: 46.0..54.0, use_aabb: false } } else { VisibilityRange { start_margin: 46.0..54.0, end_margin: 560.0..600.0, use_aabb: false } };
            commands.spawn((Level, at, Mesh3d(wood.clone()), MeshMaterial3d(bark.clone()), range()));
            commands.spawn((Level, at, Mesh3d(leaves.clone()), MeshMaterial3d(green.clone()), range()));
        }
    }
}
