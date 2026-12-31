//! The banks of the lakes: beds of reeds with their brown heads standing in the shallows, and stones at the
//! water's edge.

use super::masonry::*;
use super::materials::BuildingMaterial;
use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::noise::fbm;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{Track, SHOULDER_WIDTH};
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::TAU;

/// A clump about a metre wide: blades that bend at the tip, and a few stems that carry a head
fn reeds(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let greens = [0x5f7a34u32, 0x6e8439, 0x4f6b30, 0x8a8a48];
    for _ in 0..46 {
        let (a, r) = (rng.f() * TAU, rng.f().sqrt() * 0.62);
        let foot = Vec3::new(a.cos() * r, -0.45, a.sin() * r);
        let lean = Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(0.05, 0.42) + Vec3::new(rng.centered(), 0.0, rng.centered()) * 0.12;
        let tall = rng.range(1.25, 2.15);
        let turn = rng.f() * TAU;
        let across = Vec3::new(turn.cos(), 0.0, turn.sin());
        let wide = rng.range(0.011, 0.020);
        let green = hex(*rng.pick(&greens), MATT) * Vec4::splat(rng.range(0.7, 1.15)).with_w(1.0);
        let row = |g: f32| {
            let c = foot + Vec3::Y * tall * (g - 0.10 * g * g * g) + lean * g * g;
            let w = wide * (1.0 - g * g * 0.92);
            vec![c - across * w, c + across * w]
        };
        let blade = Shape::grid(&(0..=5).map(|j| row(j as f32 / 5.0)).collect::<Vec<_>>(), false).tinted(green);
        s.add(&blade, Transform::IDENTITY);
        s.add(&blade.flipped(), Transform::IDENTITY);
    }
    for _ in 0..4 {
        let (a, r) = (rng.f() * TAU, rng.f().sqrt() * 0.5);
        let foot = Vec3::new(a.cos() * r, -0.4, a.sin() * r);
        let top = foot + Vec3::new(rng.centered() * 0.35, rng.range(1.7, 2.3), rng.centered() * 0.35);
        s.add(&Shape::tube(&[foot, top], |_| 0.007, 4).tinted(hex(0x7d8a48, MATT)), Transform::IDENTITY);
        let along = (top - foot).normalize();
        s.add(&Shape::tube(&[top - along * 0.24, top - along * 0.21, top - along * 0.05, top - along * 0.02], |f| if (0.1..0.9).contains(&f) { 0.017 } else { 0.008 }, 7).tinted(hex(0x7a5230, MATT)), Transform::IDENTITY);
    }
    s
}

/// Points beside the road where the ground passes through the surface of a lake
fn banks(track: &Track, terrain: &Terrain, what: &str, per_metre: f32, low: f32, high: f32, mut keep: impl FnMut(&mut Rng, Vec3)) {
    let mut rng = Rng::phase(track.spec.look(), what);
    let room = track.width() / 2.0 + SHOULDER_WIDTH + 0.9;
    for k in 0..(track.length * per_metre) as usize {
        let t = k as f32 / (track.length * per_metre);
        let away = (room + rng.f().powf(1.5) * 60.0) * if k % 2 == 0 { 1.0 } else { -1.0 };
        let p = track.road_point(t, away);
        let y = terrain.height(p.x, p.z);
        if y < WATER_LEVEL + low || y > WATER_LEVEL + high || track.closest(p.x, p.z).1 < room {
            continue;
        }
        if track.land.as_ref().is_some_and(|l| l.at_sea(p.x, p.z) || l.corniche_at(p.x, p.z) > 0.1) {
            continue;
        }
        keep(&mut rng, Vec3::new(p.x, y, p.z));
    }
}

/// Stones along the water: large ones by themselves, small ones in strings
pub fn stones(track: &Track, terrain: &Terrain) -> Vec<Transform> {
    let mut out = vec![];
    banks(track, terrain, "lake stones", 110.0, -0.35, 0.35, |rng, p| {
        if out.len() < 700 && fbm(p.x * 0.11, p.z * 0.11, 71, 2) > 0.02 {
            let size = 0.10 + rng.f().powi(4) * 0.85;
            out.push(Transform::from_translation(p + Vec3::Y * size * 0.12)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, rng.f() * TAU, rng.centered() * 0.6, rng.centered() * 0.6))
                .with_scale(Vec3::new(size, size * 0.72, size)));
        }
    });
    out
}

pub fn spawn(commands: &mut Commands, race: &Race, clear: &[(Vec2, f32)], meshes: &mut Assets<Mesh>, material: &Handle<BuildingMaterial>) {
    let clumps: Vec<Mesh3d> = (0..4).map(|k| Mesh3d(meshes.add(reeds(310 + k).textured()))).collect();
    let mut count = 0usize;
    banks(&race.world.track, &race.world.terrain, "lake reeds", 110.0, -0.65, 0.06, |rng, p| {
        // In beds, with open water between them
        if count >= 620 || fbm(p.x * 0.045, p.z * 0.045, 72, 2) < 0.04 || clear.iter().any(|c| c.0.distance(p.xz()) < c.1) {
            return;
        }
        // Not through the pavements and the walls of a street
        let (t, across) = race.world.track.locate(p.x, p.z);
        if race.world.track.on_street(t) && across.abs() < race.world.track.width() / 2.0 + 11.0 {
            return;
        }
        let place = Transform::from_xyz(p.x, WATER_LEVEL, p.z).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(rng.range(0.7, 1.15)));
        commands.spawn((Level, place, clumps[count % 4].clone(), MeshMaterial3d(material.clone()), VisibilityRange::abrupt(0.0, 140.0)));
        count += 1;
    });
}
