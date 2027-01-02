//! The play of light on the road: boughs that only the sun sees. They stand where the crown of a roadside tree would
//! be, out of the picture, and throw its broken shade on the road, the verges and the karts. The camera never draws
//! them, and their leaves are plain facets: they cost the shadow map a few thousand triangles and nothing else.

use super::Level;
use super::shape::Shape;
use crate::game::Race;
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::scenery::Scene;
use aikart_sim::track::{Track, wrap};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Seen by the sun and not by the camera
pub const SUN_ONLY: usize = 5;
/// Metres above the road: high enough for soft edges, low enough to keep the shape of the leaves
const HEIGHT: f32 = 7.0;

/// A crown seen from below: boughs, and leaves in clusters with holes between them
fn crown(seed: u32, bare: bool) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let quad = |s: &mut Shape, p: [Vec3; 4]| {
        let k = p.map(|p| s.vertex(p, Vec3::Y, Vec2::ZERO, Vec4::ONE));
        s.indices.extend([k[0], k[1], k[2], k[0], k[2], k[3]]);
    };
    for bough in 0..if bare { 11 } else { 7 } {
        let side = if bough % 2 == 0 { 1.0 } else { -1.0 };
        let mut p = Vec3::new(rng.range(-6.0, 6.0), rng.range(-0.6, 0.6), -side * rng.range(3.5, 5.5));
        let mut way = rng.range(-0.7, 0.7) + if side > 0.0 { 0.0 } else { TAU / 2.0 };
        let steps = 7;
        for k in 0..steps {
            way += rng.range(-0.42, 0.42);
            let next = p + Vec3::new(way.sin(), rng.range(-0.08, 0.08), way.cos()) * rng.range(1.1, 1.6);
            let wide = Vec3::new(way.cos(), 0.0, -way.sin()) * (0.15 * (1.0 - k as f32 / steps as f32) + 0.025);
            quad(&mut s, [p - wide, p + wide, next + wide * 0.85, next - wide * 0.85]);
            // Twigs on both sides, all the finer as the tree is bare
            for _ in 0..if bare { 5 } else { 1 } {
                let (from, turn) = (p.lerp(next, rng.f()), way + rng.sign() * rng.range(0.5, 1.2));
                let tip = from + Vec3::new(turn.sin(), 0.0, turn.cos()) * rng.range(0.6, 1.7);
                let thin = Vec3::new(turn.cos(), 0.0, -turn.sin()) * 0.022;
                quad(&mut s, [from - thin, from + thin, tip + thin * 0.5, tip - thin * 0.5]);
            }
            if !bare && k > 0 && rng.chance(0.86) {
                let heart = next + Vec3::new(rng.range(-0.6, 0.6), 0.0, rng.range(-0.6, 0.6));
                let reach = rng.range(0.55, 1.25);
                for _ in 0..(reach * 16.0) as usize {
                    let (a, r) = (rng.f() * TAU, reach * rng.f().sqrt());
                    let at = heart + Vec3::new(a.cos() * r, rng.range(-0.4, 0.4), a.sin() * r);
                    let (b, size) = (rng.f() * TAU, rng.range(0.16, 0.36));
                    let long = Vec3::new(b.sin(), rng.range(-0.3, 0.3), b.cos()) * size;
                    let wide = Vec3::new(b.cos(), rng.range(-0.3, 0.3), -b.sin()) * size * 0.62;
                    quad(&mut s, [at - long, at + wide, at + long, at - wide]);
                }
            }
        }
    }
    s
}

/// How much of the road the trees shade here, 0 to 1
fn shaded(track: &Track, t: f32) -> f32 {
    if track.in_tunnel(t) || track.on_bridge(t) {
        return 0.0;
    }
    if track.on_street(t) {
        return 0.52;
    }
    match track.scenery.list.iter().find(|s| wrap(t - s.start) <= s.len).map(|s| s.scene) {
        Some(Scene::Wood) => 1.05,
        Some(Scene::Grove) => 0.86,
        Some(Scene::Open) => 0.66,
        Some(Scene::Rocks) => 0.22,
        None => 0.40,
    }
}

pub fn spawn(commands: &mut Commands, race: &Race, sun: Vec3, meshes: &mut Assets<Mesh>, standard: &mut Assets<StandardMaterial>) {
    let track = &race.world.track;
    if track.arena || race.daylight.night > 0.5 || sun.y < 0.05 {
        return;
    }
    let bare = race.world.weather.winter();
    let seed = track.spec.look();
    let crowns: Vec<_> = (0..5).map(|k| meshes.add(crown(seed.wrapping_add(900 + k), bare).textured())).collect();
    let material = standard.add(StandardMaterial { double_sided: true, cull_mode: None, unlit: true, ..default() });
    let mut rng = Rng::phase(seed, "dapple");
    let (mut s, mut count) = (0.0, 0);
    while s < track.length {
        let t = wrap(s / track.length);
        s += rng.range(3.6, 5.6);
        // Trees stand in groups: whole lengths of shade, then the open sun
        let group = fbm(s / 38.0, seed as f32 * 0.01 % 97.0, 611, 2) * 1.5 + 0.5;
        if group > shaded(track, t) + smoothstep(0.0, 1.0, rng.f()) * 0.12 {
            continue;
        }
        let high = HEIGHT + rng.range(-1.5, 2.5);
        let place = track.road_point(t, rng.range(-0.62, 0.62) * track.width()) + sun * (high / sun.y);
        commands.spawn((
            Level,
            RenderLayers::layer(SUN_ONLY),
            Mesh3d(crowns[rng.below(crowns.len())].clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(place).with_rotation(Quat::from_rotation_y(rng.f() * TAU)).with_scale(Vec3::splat(rng.range(0.85, 1.25))),
        ));
        count += 1;
    }
    info!("{count} boughs shade the road");
}
