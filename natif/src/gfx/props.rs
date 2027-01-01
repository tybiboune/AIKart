//! What lies on the road: coins, item boxes, boost pads, ramps, and the items thrown during the race.

use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::features::{PAD, RAMP};
use aikart_sim::noise::smoothstep;
use bevy::light::NotShadowCaster;
use bevy::material::OpaqueRendererMethod;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Component)]
pub(crate) struct CoinMark(usize);
#[derive(Component)]
pub(crate) struct BoxMark(usize);
/// The sign inside a box, that always faces the eye
#[derive(Component)]
pub(crate) struct BoxSign;
#[derive(Component)]
pub(crate) struct Chevron(f32);
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum Thrown {
    Slick(usize),
    Missile(usize),
}

fn grey(v: f32) -> Vec4 {
    Vec4::new(v, v, v, 1.0)
}

/// A coin with a raised rim and a star struck on each face
fn coin() -> Shape {
    let r = 0.42;
    let profile = [(-0.05, 0.0), (-0.05, r * 0.8), (-0.075, r * 0.84), (-0.075, r * 0.96), (-0.055, r), (0.055, r), (0.075, r * 0.96), (0.075, r * 0.84), (0.05, r * 0.8), (0.05, 0.0)];
    let mut s = Shape::lathe_x(&profile, 40).smooth(0.5);
    // The field inside the rim is struck matt and darker: rim and star stand out from afar
    for p in &mut s.vertices {
        if p.pos.yz().length() < r * 0.83 && p.pos.x.abs() < 0.06 {
            p.color = Vec4::new(0.60, 0.46, 0.30, 1.0);
        }
    }
    for side in [1.0f32, -1.0] {
        let mut star = Shape::default();
        let n = Vec3::X * side;
        let top = star.vertex(Vec3::X * side * 0.105, n, Vec2::ZERO, Vec4::ONE);
        let rim: Vec<u32> = (0..10)
            .map(|k| {
                let a = k as f32 / 10.0 * TAU * side;
                let d = if k % 2 == 0 { r * 0.62 } else { r * 0.27 };
                star.vertex(Vec3::new(side * 0.052, a.cos() * d, a.sin() * d), n, Vec2::ZERO, Vec4::ONE)
            })
            .collect();
        for k in 0..10 {
            star.triangle(top, rim[k], rim[(k + 1) % 10]);
        }
        s.add(&star.smooth(0.15), Transform::IDENTITY);
    }
    s
}

/// The question mark that floats in a box
fn question() -> Shape {
    let arc: Vec<Vec3> = (0..=18)
        .map(|k| {
            let a = PI * 1.02 - k as f32 / 18.0 * PI * 1.42;
            Vec3::new(a.cos() * 0.15, 0.13 + a.sin() * 0.15, 0.0)
        })
        .chain([Vec3::new(0.0, -0.06, 0.0), Vec3::new(0.0, -0.13, 0.0)])
        .collect();
    let mut s = Shape::tube(&arc, |_| 0.050, 14);
    s.add(&Shape::sphere(0.062, 18), Transform::from_xyz(0.0, -0.27, 0.0));
    s
}

pub fn spawn(commands: &mut Commands, race: &Race, shine: &super::materials::Shine, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let (track, features) = (&race.world.track, &race.world.features);
    // What stands out in full sun would blind at night
    let g = 1.0 - race.daylight.night * 0.9975;
    // By night the signs must keep their colour: brighter, they would burn to white
    let dimmed = 1.0 - race.daylight.night * 0.58;
    let coin = meshes.add(coin().mesh());
    for (i, c) in features.coins.iter().enumerate() {
        commands.spawn((Level, CoinMark(i), Mesh3d(coin.clone()), MeshMaterial3d(shine.gold.clone()), Transform::from_translation(c.pos)));
    }

    // Item boxes: a glass cube in a frame of light, around a question mark
    let glass = materials.add(StandardMaterial {
        // Clear and dull: a mirror of the screen would put another landscape inside the box
        base_color: Color::srgba(0.24, 0.13, 0.80, 0.34),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, emissive: LinearRgba::rgb(420.0, 180.0, 1700.0) * g * dimmed,
        ..default()
    });
    let light = materials.add(StandardMaterial { base_color: Color::srgb(0.75, 0.45, 1.0), emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, emissive: LinearRgba::rgb(9000.0, 2600.0, 16000.0) * g * dimmed, perceptual_roughness: 0.3, ..default() });
    let rail = materials.add(StandardMaterial { base_color: Color::srgb(0.20, 0.07, 0.42), perceptual_roughness: 0.36, reflectance: 0.6, ..default() });
    let mark = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.60, 0.05), emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, emissive: LinearRgba::rgb(15000.0, 8600.0, 700.0) * g * dimmed, perceptual_roughness: 0.3, ..default() });
    let cube = meshes.add(Shape::rounded_box(Vec3::splat(0.96), 0.1).mesh());
    // Bevelled rails of dark violet, a thread of light along each of them, and steel corners that close the frame
    let (mut frame, mut rails, mut corners) = (Shape::default(), Shape::default(), Shape::default());
    for k in 0..8 {
        let at = Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2 & 1) as f32) * 0.92 - 0.46;
        corners.add(&Shape::rounded_box(Vec3::splat(0.125), 0.032).tinted(grey(0.9)), Transform::from_translation(at));
    }
    for axis in 0..3 {
        for (a, b) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let (a, b) = (a * 0.46, b * 0.46);
            let edge = |c: f32| match axis {
                0 => Vec3::new(c, a, b),
                1 => Vec3::new(a, c, b),
                _ => Vec3::new(a, b, c),
            };
            let out = edge(0.0).normalize();
            frame.add(&Shape::tube(&[edge(-0.42) + out * 0.036, edge(0.42) + out * 0.036], |_| 0.013, 8), Transform::IDENTITY);
            let size = match axis { 0 => Vec3::new(0.86, 0.068, 0.068), 1 => Vec3::new(0.068, 0.86, 0.068), _ => Vec3::new(0.068, 0.068, 0.86) };
            rails.add(&Shape::rounded_box(size, 0.018), Transform::from_translation(edge(0.0)));
        }
    }
    let (rails, corners) = (meshes.add(rails.mesh()), meshes.add(corners.mesh()));
    let (frame, question) = (meshes.add(frame.mesh()), meshes.add(question().mesh()));
    for (i, b) in features.boxes.iter().enumerate() {
        commands.spawn((Level, BoxMark(i), Transform::from_translation(b.pos), Visibility::default())).with_children(|p| {
            p.spawn((Mesh3d(cube.clone()), MeshMaterial3d(glass.clone()), NotShadowCaster));
            p.spawn((Mesh3d(frame.clone()), MeshMaterial3d(light.clone())));
            p.spawn((Mesh3d(rails.clone()), MeshMaterial3d(rail.clone())));
            p.spawn((Mesh3d(corners.clone()), MeshMaterial3d(shine.chrome.clone())));
            p.spawn((BoxSign, Mesh3d(question.clone()), MeshMaterial3d(mark.clone()), Transform::from_scale(Vec3::splat(1.62))));
        });
    }

    // Boost pads: a dark plate set in the road, with chevrons that light up one after the other
    let plate = materials.add(StandardMaterial { perceptual_roughness: 0.46, reflectance: 0.45, ..default() });
    let (w, l) = (PAD.0, PAD.1);
    let on_road = |t: f32, lateral: f32, lift: f32| {
        let f = track.frame(t);
        let up = f.tangent.cross(f.left).normalize();
        let turn = Quat::from_mat3(&Mat3::from_cols(up.cross(f.tangent), up, f.tangent));
        Transform::from_translation(f.pos + f.left * lateral + up * lift).with_rotation(turn)
    };
    for pad in &features.pads {
        let middle = on_road(pad.t + l * 0.5 / track.length, pad.lateral, -0.022);
        // A steel plate worn by the wheels: a bright frame with its bolts, ridges for the grip, grooves for the lamps
        let mut sheet = Shape::rounded_box(Vec3::new(w, 0.07, l), 0.03).tinted(grey(0.050));
        for s in [1.0f32, -1.0] {
            sheet.add(&Shape::rounded_box(Vec3::new(0.09, 0.020, l), 0.008).tinted(grey(0.30)), Transform::from_xyz(s * (w / 2.0 - 0.06), 0.036, 0.0));
            sheet.add(&Shape::rounded_box(Vec3::new(w, 0.020, 0.09), 0.008).tinted(grey(0.30)), Transform::from_xyz(0.0, 0.036, s * (l / 2.0 - 0.06)));
            for k in 0..9 {
                let z = (k as f32 / 8.0 - 0.5) * (l - 0.2);
                sheet.add(&Shape::sphere(0.022, 8).tinted(grey(0.42)), Transform::from_xyz(s * (w / 2.0 - 0.06), 0.044, z).with_scale(Vec3::new(1.0, 0.5, 1.0)));
            }
        }
        let rows = (l / 0.13) as i32;
        for i in 0..rows {
            let columns = 22;
            for j in 0..columns {
                let (x, z) = (((j as f32 + 0.5) / columns as f32 - 0.5) * (w - 0.34), ((i as f32 + 0.5) / rows as f32 - 0.5) * (l - 0.34));
                let turn = if (i + j) % 2 == 0 { 0.785 } else { -0.785 };
                let worn = 0.085 + 0.10 * aikart_sim::noise::fbm(x * 1.7, z * 0.9, 41, 2).max(0.0);
                sheet.add(&Shape::rounded_box(Vec3::new(0.018, 0.012, 0.085), 0.004).tinted(grey(worn)), Transform::from_xyz(x, 0.036, z).with_rotation(Quat::from_rotation_y(turn)));
            }
        }
        commands.spawn((Level, Mesh3d(meshes.add(sheet.mesh())), MeshMaterial3d(plate.clone()), middle));
        for k in 0..3 {
            let mut arrow = Shape::default();
            for s in [1.0f32, -1.0] {
                // Three tubes of light side by side, the first one the widest
                for (row, thick) in [(0.0f32, 0.17f32), (-0.20, 0.085), (-0.33, 0.045)] {
                    arrow.add(&Shape::rounded_box(Vec3::new(w * 0.41, 0.022, thick), 0.010), Transform::from_xyz(s * w * 0.172, 0.0, row).with_rotation(Quat::from_rotation_y(s * 0.55)));
                }
            }
            let own = materials.add(StandardMaterial { emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, base_color: Color::srgb(0.55, 0.20, 0.03), perceptual_roughness: 0.3, ..default() });
            let at = middle * Transform::from_xyz(0.0, 0.045, l * (k as f32 * 0.29 - 0.27));
            commands.spawn((Level, Chevron(k as f32), Mesh3d(meshes.add(arrow.mesh())), MeshMaterial3d(own), at, NotShadowCaster));
        }
    }

    // Jump ramps: a wedge painted with hazard stripes, on a metal frame
    let paint = materials.add(StandardMaterial { perceptual_roughness: 0.72, reflectance: 0.25, cull_mode: None, ..default() });
    let (w, l, h) = RAMP;
    let mut ramp = Shape::default();
    let slope = (h / l).atan();
    let bands = 9;
    for k in 0..bands {
        let f = (k as f32 + 0.5) / bands as f32;
        let color = if k % 2 == 0 { Vec4::new(0.50, 0.17, 0.012, 1.0) } else { grey(0.045) };
        let board = Shape::rounded_box(Vec3::new(w, 0.05, l / bands as f32 / slope.cos() + 0.004), 0.008).tinted(color);
        let at = Transform::from_xyz(0.0, h * f - 0.02, l * f).with_rotation(Quat::from_rotation_x(-slope));
        ramp.add(&board, at);
        // Its paint has lived: rubber in the track of the wheels, dust at the foot, scratches down to the wood
        let deep = l / bands as f32 / slope.cos() - 0.030;
        let rows: Vec<Vec<Vec3>> = (0..=8).map(|j| (0..=64).map(|i| Vec3::new((i as f32 / 64.0 - 0.5) * (w - 0.03), 0.0262, (j as f32 / 8.0 - 0.5) * deep)).collect()).collect();
        let mut sheet = Shape::grid(&rows, false);
        for p in &mut sheet.vertices {
            let (x, z) = (p.pos.x, p.pos.z + f * l);
            let grain = aikart_sim::noise::fbm(x * 0.9, z * 7.0, 60 + k, 3);
            let stain = aikart_sim::noise::fbm(x * 1.3, z * 0.9, 77, 3);
            let tyre = (-((x.abs() - 0.86) / 0.24).powi(2)).exp() * (0.75 + stain * 0.8);
            let bare = smoothstep(0.24, 0.40, grain + tyre * 0.10 + (1.0 - f) * 0.05);
            let dust = smoothstep(0.35, 0.0, f) * (0.5 + stain).clamp(0.0, 0.8);
            let c = (color.truncate() * (1.0 + stain * 0.55)).lerp(Vec3::new(0.19, 0.125, 0.070), bare * 0.85);
            let c = c.lerp(Vec3::splat(0.018), (tyre * 0.62).clamp(0.0, 0.75)).lerp(Vec3::new(0.17, 0.145, 0.11), dust * 0.6);
            p.normal = Vec3::Y;
            p.color = c.extend(1.0);
        }
        ramp.add(&sheet, at);
        // Two screws at each end of a board
        for s in [1.0f32, -1.0] {
            for z in [-0.18f32, 0.18] {
                ramp.add(&Shape::sphere(0.020, 8).tinted(grey(0.30)), at * Transform::from_xyz(s * (w / 2.0 - 0.16), 0.027, z).with_scale(Vec3::new(1.0, 0.35, 1.0)));
            }
        }
    }
    // Steel edges along the slope and on the lip, bright where the wheels rub
    for s in [1.0f32, -1.0] {
        ramp.add(&Shape::rounded_box(Vec3::new(0.07, 0.09, l / slope.cos()), 0.012).tinted(grey(0.20)), Transform::from_xyz(s * (w / 2.0 + 0.01), h / 2.0 - 0.01, l / 2.0).with_rotation(Quat::from_rotation_x(-slope)));
    }
    ramp.add(&Shape::rounded_box(Vec3::new(w, 0.06, 0.09), 0.012).tinted(grey(0.34)), Transform::from_xyz(0.0, h - 0.012, l - 0.03).with_rotation(Quat::from_rotation_x(-slope)));
    for s in [1.0f32, -1.0] {
        for k in 1..=4 {
            let f = k as f32 / 4.0;
            let post = [Vec3::new(s * (w / 2.0 - 0.08), -0.1, l * f - 0.06), Vec3::new(s * (w / 2.0 - 0.08), h * f - 0.06, l * f - 0.06)];
            ramp.add(&Shape::tube(&post, |_| 0.045, 8).tinted(grey(0.16)), Transform::IDENTITY);
        }
    }
    ramp.add(&Shape::rounded_box(Vec3::new(w, h, 0.05), 0.01).tinted(grey(0.07)), Transform::from_xyz(0.0, h / 2.0 - 0.05, l - 0.16));
    let ramp = meshes.add(ramp.mesh());
    for r in &features.ramps {
        commands.spawn((Level, Mesh3d(ramp.clone()), MeshMaterial3d(paint.clone()), on_road(r.t, r.lateral, 0.0)));
    }
}

/// Shared models of the thrown items
#[derive(Resource)]
pub struct Arsenal {
    slick: Handle<Mesh>,
    oil: Handle<StandardMaterial>,
    missile: Handle<Mesh>,
    shell: Handle<StandardMaterial>,
}
impl FromWorld for Arsenal {
    fn from_world(world: &mut World) -> Self {
        // Puddle of oil: a flat drop with an irregular edge
        let mut slick = Shape::default();
        // Dark in the middle, a film with the colours of oil around, then nothing: the edge melts into the road
        let film = |k: usize, r: usize| {
            let a = k as f32 / 40.0 * TAU;
            let hue = (a * 2.0 + r as f32 * 1.9).sin() * 0.5 + 0.5;
            let c = Vec3::new(0.050, 0.018, 0.062).lerp(Vec3::new(0.012, 0.050, 0.046), hue);
            match r {
                0 => Vec4::new(0.008, 0.007, 0.010, 0.97),
                1 => (c * 0.8).extend(0.93),
                _ => c.extend(0.0),
            }
        };
        let centre = slick.vertex(Vec3::ZERO, Vec3::Y, Vec2::ZERO, Vec4::new(0.006, 0.005, 0.008, 0.98));
        let edge = |k: usize, f: f32| {
            let a = k as f32 / 40.0 * TAU;
            let r = 1.05 + (a * 3.0).sin() * 0.13 + (a * 5.0 + 1.0).sin() * 0.09;
            Vec3::new(a.sin() * r * f, 0.0, a.cos() * r * f)
        };
        let rings: Vec<Vec<u32>> = [0.62, 0.90, 1.04].iter().enumerate().map(|(r, f)| (0..40).map(|k| slick.vertex(edge(k, *f), Vec3::Y, Vec2::ZERO, film(k, r))).collect()).collect();
        for k in 0..40 {
            let n = (k + 1) % 40;
            slick.triangle(centre, rings[0][k], rings[0][n]);
            for r in 0..2 {
                slick.quad(rings[r][k], rings[r + 1][k], rings[r + 1][n], rings[r][n]);
            }
        }
        let body = [(-0.5, 0.0), (-0.5, 0.1), (-0.42, 0.13), (0.25, 0.13), (0.42, 0.1), (0.56, 0.045), (0.62, 0.0)];
        let mut missile = Shape::lathe_x(&body, 24).smooth(0.7).moved(Transform::from_rotation(Quat::from_rotation_y(-FRAC_PI_2))).tinted(Vec4::new(0.8, 0.05, 0.03, 1.0));
        for k in 0..4 {
            missile.add(
                &Shape::rounded_box(Vec3::new(0.02, 0.17, 0.2), 0.008).tinted(grey(0.75)),
                Transform::from_rotation(Quat::from_rotation_z(k as f32 * FRAC_PI_2 + 0.785)) * Transform::from_xyz(0.0, 0.2, -0.38),
            );
        }
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let (slick, missile) = (meshes.add(slick.smooth(1.0).mesh()), meshes.add(missile.mesh()));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        Self {
            slick,
            missile,
            oil: materials.add(StandardMaterial { perceptual_roughness: 0.09, reflectance: 0.42, alpha_mode: AlphaMode::Blend, depth_bias: 80.0, ..default() }),
            shell: materials.add(StandardMaterial { perceptual_roughness: 0.3, clearcoat: 1.0, clearcoat_perceptual_roughness: 0.08, ..default() }),
        }
    }
}

#[allow(clippy::type_complexity)]
pub fn animate(
    mut commands: Commands,
    race: Option<Res<Race>>,
    arsenal: Res<Arsenal>,
    time: Res<Time>,
    camera: Single<&Transform, (With<Camera3d>, Without<CoinMark>, Without<BoxMark>, Without<Thrown>, Without<BoxSign>)>,
    mut coins: Query<(&CoinMark, &mut Transform, &mut Visibility), (Without<BoxMark>, Without<Thrown>, Without<BoxSign>)>,
    mut boxes: Query<(&BoxMark, &mut Transform, &mut Visibility, &Children), (Without<CoinMark>, Without<Thrown>, Without<BoxSign>)>,
    mut signs: Query<&mut Transform, (With<BoxSign>, Without<BoxMark>, Without<CoinMark>, Without<Thrown>, Without<Camera3d>)>,
    chevrons: Query<(&Chevron, &MeshMaterial3d<StandardMaterial>)>,
    mut thrown: Query<(Entity, &Thrown, &mut Transform), (Without<CoinMark>, Without<BoxMark>, Without<BoxSign>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(race) = race else { return };
    let (features, items) = (&race.world.features, &race.world.items);
    let now = time.elapsed_secs();
    let show = |on: bool| if on { Visibility::Inherited } else { Visibility::Hidden };
    for (mark, mut at, mut visible) in &mut coins {
        let c = &features.coins[mark.0];
        visible.set_if_neq(show(c.timer <= 0.0));
        let turn = now * 2.8 + mark.0 as f32 * 0.35;
        at.rotation = Quat::from_rotation_y(turn);
        at.translation = c.pos + Vec3::Y * (turn * 0.9).sin() * 0.06;
        // A coin left behind shrinks before it fills the picture
        at.scale = Vec3::splat(0.86 * smoothstep(3.0, 7.0, at.translation.distance(camera.translation)).max(0.02));
    }
    for (mark, mut at, mut visible, parts) in &mut boxes {
        let b = &features.boxes[mark.0];
        visible.set_if_neq(show(b.timer <= 0.0));
        let turn = now * 0.9 + b.phase;
        at.rotation = Quat::from_euler(EulerRot::YXZ, turn, (turn * 0.7).sin() * 0.28, (turn * 0.6).cos() * 0.22);
        at.translation = b.pos + Vec3::Y * (now * 1.8 + b.phase).sin() * 0.09;
        let to = camera.translation - at.translation;
        let mut parts = signs.iter_many_mut(parts);
        while let Some(sign) = parts.fetch_next() {
            // The glass and the rails are not the sign
            let Ok(mut sign) = sign else { continue };
            sign.rotation = at.rotation.inverse() * Quat::from_rotation_y(to.x.atan2(to.z) + (now * 1.3 + b.phase).sin() * 0.30);
        }
    }
    for (chevron, material) in &chevrons {
        if let Some(m) = materials.get_mut(&material.0) {
            let glow = (1.0 - (now * 1.7 - chevron.0 * 0.22).rem_euclid(1.0)).powi(3) * 34_000.0 + 9_000.0;
            let glow = glow * (1.0 - race.daylight.night * 0.9975);
            m.into_inner().emissive = LinearRgba::rgb(glow, glow * 0.30, glow * 0.025);
        }
    }
    let mut seen = vec![];
    for (entity, kind, mut at) in &mut thrown {
        let place = match *kind {
            Thrown::Slick(i) => items.slicks.get(i).map(|s| slick_place(s)),
            Thrown::Missile(i) => items.missiles.get(i).map(|m| missile_place(m, race.blend)),
        };
        match place {
            Some(p) => {
                *at = p;
                seen.push(*kind);
            }
            None => commands.entity(entity).despawn(),
        }
    }
    for (i, s) in items.slicks.iter().enumerate() {
        if !seen.contains(&Thrown::Slick(i)) {
            commands.spawn((Level, Thrown::Slick(i), Mesh3d(arsenal.slick.clone()), MeshMaterial3d(arsenal.oil.clone()), slick_place(s), NotShadowCaster));
        }
    }
    for (i, m) in items.missiles.iter().enumerate() {
        if !seen.contains(&Thrown::Missile(i)) {
            commands.spawn((Level, Thrown::Missile(i), Mesh3d(arsenal.missile.clone()), MeshMaterial3d(arsenal.shell.clone()), missile_place(m, race.blend)));
        }
    }
}

fn slick_place(s: &aikart_sim::items::Slick) -> Transform {
    let grown = 1.0 - (-s.age * 7.0).exp();
    Transform::from_translation(s.pos + s.normal * 0.02)
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, s.normal) * Quat::from_rotation_y(s.yaw))
        .with_scale(Vec3::new(grown, 1.0, grown))
}
fn missile_place(m: &aikart_sim::items::Missile, blend: f32) -> Transform {
    let mut at = Transform::from_translation(m.prev.lerp(m.pos, blend));
    if m.vel.length_squared() > 0.01 {
        at.look_to(-m.vel.normalize(), Vec3::Y);
    }
    at.rotate_local_z(m.age * 6.0);
    at
}
