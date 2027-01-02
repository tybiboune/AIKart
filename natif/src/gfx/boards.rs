//! Advertising: boards beside the straights and around the arena, big billboards in the landscape.

use super::masonry::*;
use super::materials::BuildingMaterial;
use super::shape::Shape;
use super::life;
use super::site::Site;
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::lerp;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{wrap, Track, SHOULDER_WIDTH};
use bevy::prelude::*;

/// Size of the picture of a billboard, and how high its middle stands above the ground
const WIDE: f32 = 8.4;
const HIGH: f32 = 2.8;
const LIFT: f32 = 4.7;

/// Part of the shared picture that holds one advertisement
fn cell(k: usize) -> [Vec2; 4] {
    let (x, y) = ((k % 2) as f32 * 0.5, (k % 8 / 2) as f32 * 0.25);
    let (a, b) = (0.001, 0.002);
    [Vec2::new(x + a, y + 0.25 - b), Vec2::new(x + 0.5 - a, y + 0.25 - b), Vec2::new(x + 0.5 - a, y + b), Vec2::new(x + a, y + b)]
}

/// Where the billboards stand: beside the road, turned towards the drivers who come
pub fn plan(track: &Track, terrain: &Terrain, site: &mut Site) {
    let mut rng = Rng::phase(track.spec.look(), "boards");
    let edge = track.width() / 2.0 + SHOULDER_WIDTH;
    let steps = (track.length / 14.0) as usize;
    let mut last = -1000.0;
    for k in 2..steps {
        let along = k as f32 * 14.0;
        let t = along / track.length;
        if along - last < 85.0 || (-3..=3).any(|d| { let near = wrap(t + d as f32 * 11.0 / track.length); track.walled(near) || track.street_level(near) > 0.0 || track.cliff(near).0 > 0.0 }) {
            continue;
        }
        let f = track.frame(t);
        // On the outside of the coming bend, where the eyes already are
        let after = track.frame(wrap(t + 26.0 / track.length));
        let turn = after.heading.dot(f.left);
        let side = if turn.abs() > 0.08 { -turn.signum() } else { rng.sign() };
        for side in [side, -side] {
            let p = f.pos + f.left * side * (edge + rng.range(7.0, 11.0));
            let foot = Vec3::new(p.x, terrain.ground(track, p.x, p.z), p.z);
            let front = (-f.heading * 0.9 - f.left * side * 0.42).with_y(0.0).normalize();
            let at_ = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)));
            let corners = [-WIDE / 2.0, 0.0, WIDE / 2.0].map(|x| at_.transform_point(Vec3::X * x));
            let free = corners.iter().all(|c| {
                let y = terrain.ground(track, c.x, c.z);
                track.closest(c.x, c.z).1 > edge + 2.5
                    && y > WATER_LEVEL + 0.4
                    && (y - f.pos.y).abs() < 3.2
                    && site.clear.iter().all(|q| q.0.distance(c.xz()) > q.1 + 2.0)
                    && site.lamps.iter().all(|l| l.translation.distance(*c) > 5.0)
            });
            if free {
                site.billboards.push(at_);
                last = along;
                break;
            }
        }
    }
    for b in &site.billboards {
        // Neither trees through it nor in front of it
        for (x, z, r) in [(-3.0, 0.0, 4.4), (3.0, 0.0, 4.4), (0.0, 6.0, 8.0), (0.0, 14.0, 8.0), (0.0, 23.0, 6.5), (-6.0, 28.0, 6.0), (6.0, 28.0, 6.0), (0.0, 33.0, 6.0)] {
            site.clear.push((b.transform_point(Vec3::new(x, 0.0, z)).xz(), r));
        }
    }
}

fn billboard() -> Shape {
    let (steel, frame) = (hex(0x9aa0a6, METAL), hex(0x22262c, LACQUER));
    let mut s = Shape::default();
    for x in [-2.7f32, 2.7] {
        s.beam(Vec3::new(0.24, LIFT + 3.4, 0.24), at(x, (LIFT + 1.2) / 2.0 - 1.1, -0.28), steel);
        s.beam(Vec3::new(0.12, 4.4, 0.12), at(x, 1.6, -1.35) * Transform::from_rotation(Quat::from_rotation_x(0.5)), steel);
        s.block(Vec3::new(0.7, 0.9, 0.7), at(x, -0.2, -0.28), hex(0xbdb8ae, PLASTER));
    }
    s.beam(Vec3::new(WIDE + 0.1, HIGH + 0.1, 0.1), at(0.0, LIFT, -0.1), frame);
    for (w, h, x, y) in [(WIDE + 0.36, 0.18, 0.0, HIGH / 2.0 + 0.06), (WIDE + 0.36, 0.18, 0.0, -HIGH / 2.0 - 0.06), (0.18, HIGH + 0.3, WIDE / 2.0 + 0.09, 0.0), (0.18, HIGH + 0.3, -WIDE / 2.0 - 0.09, 0.0)] {
        s.block(Vec3::new(w, h, 0.2), at(x, LIFT + y, -0.02), frame);
    }
    // Footbridge for the bill-sticker, and the lamps
    s.beam(Vec3::new(WIDE, 0.05, 0.7), at(0.0, LIFT - HIGH / 2.0 - 0.3, 0.32), steel);
    for k in 0..4 {
        let x = (k as f32 - 1.5) * 2.1;
        s.add(&Shape::tube(&[Vec3::new(x, LIFT + 1.5, 0.0), Vec3::new(x, LIFT + 1.95, 0.45), Vec3::new(x, LIFT + 1.92, 0.95)], |_| 0.03, 6).tinted(steel), Transform::IDENTITY);
        s.block(Vec3::new(0.5, 0.09, 0.2), at(x, LIFT + 1.87, 1.0), frame);
        s.beam(Vec3::new(0.42, 0.02, 0.14), at(x, LIFT + 1.815, 1.0), hex(0xfff0d0, LAMP));
    }
    s
}

pub fn spawn(commands: &mut Commands, race: &Race, site: &Site, library: &Library, meshes: &mut Assets<Mesh>, standard: &mut Assets<StandardMaterial>, material: &Handle<BuildingMaterial>) {
    let track = &race.world.track;
    let night = race.daylight.night;
    let paper = standard.add(StandardMaterial {
        base_color_texture: Some(library.adverts.clone()),
        perceptual_roughness: 0.42,
        reflectance: 0.35,
        // Lit by its own lamps at night
        emissive: LinearRgba::rgb(1.0, 0.93, 0.8) * (2.2 * night),
        emissive_texture: Some(library.adverts.clone()),
        emissive_exposure_weight: 1.0,
        opaque_render_method: if night > 0.5 { bevy::material::OpaqueRendererMethod::Forward } else { bevy::material::OpaqueRendererMethod::Auto },
        ..default()
    });
    let first = track.spec.look() as usize;
    let mut post = billboard();
    if race.world.weather.winter() {
        let snow = super::winter::settle(&post, true, 9);
        post.add(&snow, Transform::IDENTITY);
    }
    let post = meshes.add(post.textured());
    for (k, b) in site.billboards.iter().enumerate() {
        let mut s = Shape::default();
        let q = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0f32)].map(|(x, y)| Vec3::new(x * WIDE / 2.0, LIFT + y * HIGH / 2.0, 0.0));
        s.face(q, cell(first + k * 3), Vec4::ONE);
        commands.spawn((Level, *b, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(paper.clone())));
        commands.spawn((Level, *b, Mesh3d(post.clone()), MeshMaterial3d(material.clone())));
    }

    // Low boards that follow the road
    let half = track.width() / 2.0;
    let (mut faces, mut backs) = (Shape::default(), Shape::default());
    // In front of the stands
    for (n, at) in life::stands(race).into_iter().enumerate() {
        let wide = life::STAND.x / 9.0;
        for k in 0..9 {
            let x = (k as f32 - 4.5) * wide;
            let q = [(x, 0.13), (x + wide, 0.13), (x + wide, 0.98), (x, 0.98)].map(|(x, y): (f32, f32)| at.transform_point(Vec3::new(x, y, 0.02)));
            faces.face(q, cell(first + n * 3 + k / 3 * 5), Vec4::ONE);
        }
    }
    // On the gantry: the name of the game between two sponsors
    if !track.arena {
        let f = track.frame(life::GANTRY / track.length);
        let title = standard.add(StandardMaterial {
            base_color_texture: Some(library.logo.clone()),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.35,
            emissive: LinearRgba::rgb(1.0, 0.95, 0.9) * lerp(1500.0, 5.0, night),
            emissive_texture: Some(library.logo.clone()),
            emissive_exposure_weight: 1.0,
            ..default()
        });
        for side in [1.0f32, -1.0] {
            let front = -f.heading * side;
            let at = Transform::from_translation(f.pos).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)));
            let quad = |x: f32, w: f32, h: f32, z: f32| [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(a, b): (f32, f32)| at.transform_point(Vec3::new(x + a / 2.0, 6.55 + b / 2.0, z)));
            let mut s = Shape::default();
            s.face(quad(0.0, 7.0, 7.0 * 224.0 / 992.0, 0.34), [Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::new(1.0, 0.0), Vec2::ZERO], Vec4::ONE);
            commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(title.clone()), bevy::light::NotShadowCaster));
            for x in [-5.25f32, 5.25] {
                faces.face(quad(x, 3.5, 1.17, 0.325), cell(first + if x > 0.0 { 1 } else { 4 }), Vec4::ONE);
            }
        }
    }
    let length = 2.85;
    let count = (track.length / length) as usize;
    for k in 0..count {
        let (a, b) = (k as f32 / count as f32, (k as f32 + 0.985) / count as f32);
        for side in [1.0f32, -1.0] {
            if track.arena {
                // Hung on the wall, one stretch out of two on each side
                if (k / 6) % 2 == (side > 0.0) as usize {
                    let p = |t: f32, x: f32, y: f32| track.road_point(wrap(t), (half + x) * side) + Vec3::Y * y;
                    let (l, r) = if side > 0.0 { (a, b) } else { (b, a) };
                    faces.face([p(l, 0.2, 0.44), p(r, 0.2, 0.44), p(r, 0.275, 1.13), p(l, 0.275, 1.13)], cell(first + k / 6 * 3 + k % 2), Vec4::ONE);
                }
                continue;
            }
            let along = a * track.length;
            let near_line = along < 62.0 || along > track.length - 46.0;
            let far = (along / 145.0).fract() < 0.17 && ((along / 145.0) as usize + (side > 0.0) as usize) % 2 == 0;
            let straight = track.frame(a).heading.dot(track.frame(wrap(a + 12.0 / track.length)).heading) > 0.965;
            if !(near_line || far && straight) || track.walled(a) || track.walled(b) || track.street_level(a) > 0.0 || track.street_level(b) > 0.0 || track.cliff(a).0 > 0.0 || track.cliff(b).0 > 0.0 || site.lamps.iter().any(|l| l.translation.distance(track.road_point(a, half * side)) < 5.5) {
                continue;
            }
            // Nothing across the feet of the gantry
            if (along + length / 2.0 - life::GANTRY).abs() < 2.4 {
                continue;
            }
            let x = half + SHOULDER_WIDTH + 0.45;
            let p = |t: f32, out: f32, y: f32| track.road_point(wrap(t), (x + out) * side) + Vec3::Y * y;
            let (l, r) = if side > 0.0 { (a, b) } else { (b, a) };
            let (lo, hi) = (-0.12, 0.8);
            faces.face([p(l, 0.0, lo), p(r, 0.0, lo), p(r, 0.06, hi), p(l, 0.06, hi)], cell(first + k / 2 * 3), Vec4::ONE);
            let dark = hex(0x24282e, LACQUER);
            backs.board([p(r, 0.12, lo), p(l, 0.12, lo), p(l, 0.12, hi), p(r, 0.12, hi)], dark);
            backs.board([p(l, 0.06, hi), p(r, 0.06, hi), p(r, 0.12, hi), p(l, 0.12, hi)], dark);
            for t in [l, r] {
                let foot = p(t, 0.2, 0.1);
                backs.beam(Vec3::new(0.07, 1.7, 0.07), Transform::from_translation(foot), hex(0x9aa0a6, METAL));
            }
        }
    }
    if !faces.is_empty() {
        commands.spawn((Level, Mesh3d(meshes.add(faces.textured())), MeshMaterial3d(paper)));
    }
    if !backs.is_empty() {
        commands.spawn((Level, Mesh3d(meshes.add(backs.textured())), MeshMaterial3d(material.clone())));
    }
}
