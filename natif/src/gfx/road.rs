//! The road ribbon and what carries or covers it: bridges, tunnels, arena walls.

use super::land::ground_material;
use super::materials::*;
use super::shape::Shape;
use super::textures::{clamp_sampler, Layer};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::track::{wrap, Track, KERB_FRACTION, TUNNEL_CENTRE, TUNNEL_RADIUS};
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{EnvironmentMapLight, LightProbe};
use bevy::material::OpaqueRendererMethod;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::PI;

pub fn spawn(
    commands: &mut Commands,
    race: &Race,
    library: &Library,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    roads: &mut Assets<RoadMaterial>,
    grounds: &mut Assets<GroundMaterial>,
    standard: &mut Assets<StandardMaterial>,
) {
    let track = &race.world.track;
    let material = roads.add(RoadMaterial {
        base: StandardMaterial::default(),
        extension: Road {
            albedo: library.albedo.clone(),
            surface: library.surface.clone(),
            noise: library.noise.clone(),
            settings: RoadSettings {
                climate: default(),
                shape: Vec4::new(track.width(), track.length, track.arena as u32 as f32, KERB_FRACTION),
                bounce: bounce(race).extend(0.0),
                glints: [Vec4::ZERO; super::materials::GLINTS * 2],
            },
            puddles: images.add(puddle_image(track)),
        },
    });
    for mesh in ribbon(track) {
        commands.spawn((Level, Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone())));
    }

    let mut concrete = ground_material(library, [Layer::Masonry, Layer::Masonry, Layer::Concrete, Layer::Dirt], [0.34, 0.34, 0.25, 0.3], 0.0, 1.0);
    concrete.extension.settings.options.w = bounce(race).x;
    let concrete = grounds.add(concrete);
    let earth = grounds.add(ground_material(library, [Layer::Grass, Layer::Meadow, Layer::Dirt, Layer::Rock], [0.34, 0.27, 0.3, 0.13], 1.0, 1.0));
    // The lamps are dimmed at night, as in real tunnels
    let dim = 1.0 - race.daylight.night * 0.994;
    let lamp = standard.add(StandardMaterial {
        base_color: Color::BLACK,
        emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, emissive: LinearRgba::rgb(9000.0 * dim, 6900.0 * dim, 4300.0 * dim),
        ..default()
    });
    let rail = standard.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.64, 0.66),
        metallic: 1.0,
        perceptual_roughness: 0.42,
        ..default()
    });

    for tunnel in &track.tunnels {
        let (lining, mound, lamps) = tunnel_meshes(track, tunnel.start, tunnel.len);
        commands.spawn((Level, Mesh3d(meshes.add(lining)), MeshMaterial3d(concrete.clone())));
        commands.spawn((Level, Mesh3d(meshes.add(mound)), MeshMaterial3d(earth.clone())));
        commands.spawn((Level, Mesh3d(meshes.add(lamps)), MeshMaterial3d(lamp.clone())));
        let count = (tunnel.len * track.length / 14.0).ceil() as usize;
        for k in 0..count {
            let t = wrap(tunnel.start + tunnel.len * (k as f32 + 0.5) / count as f32);
            commands.spawn((
                Level,
                PointLight { color: Color::srgb(1.0, 0.82, 0.58), intensity: 3_600_000.0 * dim, range: 26.0, radius: 0.3, ..default() },
                Transform::from_translation(track.frame(t).pos + Vec3::Y * (TUNNEL_CENTRE + TUNNEL_RADIUS - 1.2)),
            ));
        }
        // No sky in here: the light that bounces between the walls takes its place
        let inside = EnvironmentMapLight::hemispherical_gradient(
            images,
            LinearRgba::rgb(1250.0 * dim, 1040.0 * dim, 780.0 * dim),
            LinearRgba::rgb(900.0 * dim, 760.0 * dim, 590.0 * dim),
            LinearRgba::rgb(340.0 * dim, 300.0 * dim, 250.0 * dim),
        );
        let metres = tunnel.len * track.length;
        let rooms = (metres / 18.0).ceil();
        for k in 0..rooms as usize {
            let f = track.frame(wrap(tunnel.start + tunnel.len * (k as f32 + 0.5) / rooms));
            commands.spawn((
                Level,
                LightProbe { falloff: Vec3::new(0.02, 0.02, if k == 0 || k as f32 == rooms - 1.0 { 0.25 } else { 0.0 }) },
                inside.clone(),
                Transform::from_translation(f.pos + Vec3::Y * 2.4)
                    .looking_to(f.heading, Vec3::Y)
                    .with_scale(Vec3::new(9.4, 5.4, metres / rooms * 1.45)),
            ));
        }
    }
    for (start, len) in runs(track, |t| track.on_bridge(t)) {
        let (deck, rails) = bridge_meshes(track, &race.world.terrain, start, len);
        commands.spawn((Level, Mesh3d(meshes.add(deck)), MeshMaterial3d(concrete.clone())));
        commands.spawn((Level, Mesh3d(meshes.add(rails)), MeshMaterial3d(rail.clone())));
    }
    if track.arena {
        commands.spawn((Level, Mesh3d(meshes.add(arena_walls(track))), MeshMaterial3d(concrete.clone())));
    }
}

/// Light that the walls of the tunnels send back to each other (cd/m2)
fn bounce(race: &Race) -> Vec3 {
    Vec3::new(1.0, 0.9, 0.77) * 1000.0 * (1.0 - race.daylight.night * 0.994)
}

/// How hidden from the sky a point of the road is: 0 outside and at the portals, 1 deep in a tunnel
fn enclosed(track: &Track, t: f32) -> f32 {
    track
        .tunnels
        .iter()
        .filter(|s| wrap(t - s.start) <= s.len)
        .map(|s| {
            let into = wrap(t - s.start);
            1.0 - (-into.min(s.len - into) * track.length / 3.2).exp()
        })
        .fold(0.0, f32::max)
}

/// Stretches of the circuit where a condition holds, as (start, length) in turns
fn runs(track: &Track, test: impl Fn(f32) -> bool) -> Vec<(f32, f32)> {
    let n = (track.length / 1.0) as usize;
    let on: Vec<bool> = (0..n).map(|k| test(k as f32 / n as f32)).collect();
    if on.iter().all(|v| *v) {
        return vec![(0.0, 1.0)];
    }
    let mut out = vec![];
    for k in 0..n {
        if on[k] && !on[(k + n - 1) % n] {
            let len = (0..n).take_while(|j| on[(k + j) % n]).count();
            out.push((k as f32 / n as f32, len as f32 / n as f32));
        }
    }
    out
}

/// Signed sharpness of the bend at t: 1 = tight to the left, -1 = tight to the right
pub fn bend(track: &Track, t: f32) -> f32 {
    let d = 11.0 / track.length;
    let (a, b) = (track.frame(wrap(t - d)), track.frame(wrap(t + d)));
    (b.heading.dot(a.left).atan2(b.heading.dot(a.heading)) / 0.85).clamp(-1.0, 1.0)
}

fn ribbon(track: &Track) -> Vec<Mesh> {
    let width = track.width();
    let kerb = KERB_FRACTION * width;
    let half = width / 2.0;
    // (metres left of the centre, height): kerbs rise slightly, the road is flat
    let columns = [
        (-half, 0.0),
        (-half + 0.04, 0.035),
        (-half + kerb * 0.55, 0.03),
        (-half + kerb, 0.0),
        (-half * 0.45, 0.0),
        (0.0, 0.0),
        (half * 0.45, 0.0),
        (half - kerb, 0.0),
        (half - kerb * 0.55, 0.03),
        (half - 0.04, 0.035),
        (half, 0.0),
    ];
    let steps = (track.length / 1.0).ceil() as usize;
    let per_mesh = 96;
    let mut out = vec![];
    let mut k = 0;
    while k < steps {
        let last = (k + per_mesh).min(steps);
        let mut s = Shape::default();
        for j in k..=last {
            let u = j as f32 / steps as f32;
            let t = wrap(u);
            let f = track.frame(t);
            let up = f.left.cross(f.tangent).normalize();
            let up = if up.y < 0.0 { -up } else { up };
            // Smoothed over neighbours so that the rubber line does not kink
            let b = [-0.012, -0.006, 0.0, 0.006, 0.012].iter().map(|d| bend(track, wrap(t + d))).sum::<f32>() / 5.0;
            let cover = [-3.0, 0.0, 3.0].iter().filter(|d| track.in_tunnel(wrap(t + **d / track.length))).count() as f32 / 3.0;
            for (lateral, y) in columns {
                s.vertex(
                    track.road_point(t, lateral) + Vec3::Y * y,
                    up,
                    Vec2::new(lateral / width + 0.5, u * track.length),
                    Vec4::new(cover, b * 0.5 + 0.5, enclosed(track, t), 1.0),
                );
            }
        }
        let n = columns.len() as u32;
        for j in 0..(last - k) as u32 {
            for i in 0..n - 1 {
                let a = j * n + i;
                s.quad(a, a + n, a + n + 1, a + 1);
            }
        }
        out.push(facing_up(s).textured());
        k = last;
    }
    out
}

fn facing_up(s: Shape) -> Shape {
    let t = &s.indices[0..3];
    let p = [t[0], t[1], t[2]].map(|i| s.vertices[i as usize].pos);
    if (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0 { s } else { s.flipped() }
}

fn puddle_image(track: &Track) -> Image {
    let (data, columns, rows) = track.puddle_map();
    let mut image = Image::new(
        Extent3d { width: columns as u32, height: rows as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data.to_vec(),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let ImageSampler::Descriptor(d) = clamp_sampler() else { unreachable!() };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_v: ImageAddressMode::Repeat, ..d });
    image
}

/// Extrudes a cross-section (lateral, height, colour) along the road. `open` profiles only.
fn sweep(track: &Track, start: f32, len: f32, step: f32, profile: impl Fn(f32) -> Vec<(f32, f32, Vec4)>) -> Shape {
    let steps = ((len * track.length / step).ceil() as usize).max(1);
    let mut s = Shape::default();
    let mut n = 0;
    for k in 0..=steps {
        let f = k as f32 / steps as f32;
        let t = wrap(start + len * f);
        let points = profile(f);
        n = points.len() as u32;
        for (lateral, y, color) in points {
            s.vertex(track.road_point(t, lateral) + Vec3::Y * y, Vec3::Y, Vec2::ZERO, color);
        }
    }
    for j in 0..steps as u32 {
        for i in 0..n - 1 {
            let a = j * n + i;
            s.quad(a, a + 1, a + n + 1, a + n);
        }
    }
    s
}

const CONCRETE: Vec4 = Vec4::X;

/// Lining (with its two portals), the grassed mound over it, and the strips of light
fn tunnel_meshes(track: &Track, start: f32, len: f32) -> (Mesh, Mesh, Mesh) {
    let arc = |radius: f32| -> Vec<(f32, f32)> {
        // From the foot on the left, over the top, to the foot on the right
        let foot = (TUNNEL_CENTRE / TUNNEL_RADIUS).asin();
        (0..=20)
            .map(|k| {
                let a = -foot + (PI + 2.0 * foot) * k as f32 / 20.0;
                (radius * a.cos(), TUNNEL_CENTRE + radius * a.sin())
            })
            .collect()
    };
    let inner = arc(TUNNEL_RADIUS);
    let outer = arc(TUNNEL_RADIUS + 0.9);
    let mut lining = sweep(track, start, len, 2.0, |f| {
        let deep = enclosed(track, wrap(start + len * f.clamp(0.001, 0.999)));
        let wall = Vec4::new(1.0 - deep, deep, 0.0, 0.0);
        // A low kerb closes the gap between the road and the foot of the walls
        let edge = track.width() / 2.0 - 0.02;
        let mut points = vec![(edge, -0.05, wall), (edge, 0.09, wall), (inner[0].0.max(edge + 0.02), 0.09, wall)];
        points.extend(inner.iter().filter(|p| p.1 > 0.12).map(|(x, y)| (*x, *y, wall)));
        points.extend([(-inner[0].0.max(edge + 0.02), 0.09, wall), (-edge, 0.09, wall), (-edge, -0.05, wall)]);
        points
    })
    .smooth(0.8);
    // Arches of dressed stone that carry the vault, every few metres, and a plinth along the walls
    let metres = len * track.length;
    let ribs = (metres / 9.0).round().max(1.0) as usize;
    for k in 0..=ribs {
        let middle = (metres * k as f32 / ribs as f32).clamp(0.6, metres - 0.6);
        let half = 0.42;
        let section = [(-half, 0.0f32), (-half + 0.06, 0.2), (half - 0.06, 0.2), (half, 0.0)];
        let deep = enclosed(track, wrap(start + middle / track.length));
        let stone = Vec4::new((1.0 - deep) * 0.2, deep, 5.0, 0.0);
        let points: Vec<&(f32, f32)> = inner.iter().filter(|p| p.1 > 0.12).collect();
        let mut rib = Shape::default();
        let rows: Vec<Vec<u32>> = section
            .iter()
            .map(|(along, proud)| {
                let f = track.frame(wrap(start + (middle + along) / track.length));
                points
                    .iter()
                    .map(|(x, y)| {
                        let to = Vec2::new(-x, TUNNEL_CENTRE - y).normalize_or(Vec2::NEG_Y) * (proud - 0.02);
                        rib.vertex(f.pos + f.left * (x + to.x) + Vec3::Y * (y + to.y), Vec3::Y, Vec2::ZERO, stone)
                    })
                    .collect()
            })
            .collect();
        for r in 0..rows.len() - 1 {
            for i in 0..points.len() - 1 {
                rib.quad(rows[r][i], rows[r + 1][i], rows[r + 1][i + 1], rows[r][i + 1]);
            }
        }
        lining.add(&rib.smooth(0.4), Transform::IDENTITY);
    }
    // Portals: a thick frame at each end, standing proud of the mound
    for (t, dir) in [(start, -1.0f32), (start + len, 1.0)] {
        let f = track.frame(wrap(t));
        let ring = |points: &[(f32, f32)], out: f32, s: &mut Shape| -> Vec<u32> {
            points
                .iter()
                .map(|(x, y)| {
                    let p = f.pos + f.left * *x + Vec3::Y * y.max(-3.5) + f.heading * dir * out;
                    s.vertex(p, Vec3::Y, Vec2::ZERO, CONCRETE)
                })
                .collect()
        };
        let mut s = Shape::default();
        let big: Vec<(f32, f32)> = outer
            .iter()
            .map(|(x, y)| if *y > 1.5 { (x * 1.22 + x.signum() * 0.2, y * 1.03 + 0.6) } else { (25.5 * x.signum(), -14.5) })
            .collect();
        let small: Vec<(f32, f32)> = inner.iter().map(|(x, y)| (*x, if *y < 0.4 { -0.2 } else { *y })).collect();
        let rows = [ring(&small, 0.0, &mut s), ring(&small, 1.6, &mut s), ring(&big, 1.6, &mut s), ring(&big, -1.8, &mut s)];
        for r in 0..3 {
            for i in 0..small.len() - 1 {
                let (a, b, c, d) = (rows[r][i], rows[r][i + 1], rows[r + 1][i + 1], rows[r + 1][i]);
                if dir > 0.0 { s.quad(a, b, c, d) } else { s.quad(a, d, c, b) }
            }
        }
        // The wings stand on a wall that goes down into the slope
        for side in [-1.0f32, 1.0] {
            let corner = |x: f32, y: f32, s: &mut Shape| s.vertex(f.pos + f.left * x * side + Vec3::Y * y + f.heading * dir * 1.6, f.heading * dir, Vec2::ZERO, CONCRETE);
            let (near, far) = (inner[0].0, 25.5);
            let q = [corner(near, -0.2, &mut s), corner(far, -3.5, &mut s), corner(far, -16.0, &mut s), corner(near, -16.0, &mut s)];
            if side * dir > 0.0 { s.quad(q[0], q[3], q[2], q[1]) } else { s.quad(q[0], q[1], q[2], q[3]) }
        }
        lining.add(&s.smooth(0.5), Transform::IDENTITY);
    }
    // Past the portals its flanks widen, and run into the hill
    let mound = sweep(track, start - 1.2 / track.length, len + 2.4 / track.length, 3.0, |f| {
        let deep = smoothstep(4.0, 17.0, f.min(1.0 - f) * len * track.length);
        let (foot, flank) = (lerp(-15.0, -6.0, deep), lerp(-7.0, 4.4, deep));
        let mut points: Vec<(f32, f32, Vec4)> = vec![(25.0, foot, Vec4::new(0.5, 0.5, 0.0, 0.0)), (lerp(17.0, 14.0, deep), flank, Vec4::new(0.5, 0.5, 0.0, 0.0))];
        points.extend(outer.iter().filter(|(_, y)| *y > 1.5).map(|(x, y)| {
            let high = y * 1.03 + 0.25;
            (x * 1.22, high.max(lerp(high, 5.9, deep)), Vec4::new(0.55, 0.45, 0.0, 0.0))
        }));
        points.push((-lerp(17.0, 14.0, deep), flank, Vec4::new(0.5, 0.5, 0.0, 0.0)));
        points.push((-25.0, foot, Vec4::new(0.5, 0.5, 0.0, 0.0)));
        points
    })
    .with_grid_normals();
    // Two broken lines of lamps under the vault
    let mut lamps = Shape::default();
    let count = (len * track.length / 5.5) as usize;
    for k in 0..count {
        let t = wrap(start + len * (k as f32 + 0.5) / count as f32);
        let f = track.frame(t);
        for side in [-1.0, 1.0] {
            let a = PI / 2.0 + side * 0.42;
            let p = f.pos + f.left * (TUNNEL_RADIUS - 0.12) * a.cos() + Vec3::Y * (TUNNEL_CENTRE + (TUNNEL_RADIUS - 0.12) * a.sin());
            let rotation = Transform::default().looking_to(f.heading, Vec3::Y).rotation * Quat::from_rotation_z(side * 0.42);
            lamps.add(&Shape::rounded_box(Vec3::new(0.26, 0.09, 1.7), 0.03), Transform::from_translation(p).with_rotation(rotation));
        }
    }
    let lining = with_outward(lining);
    (lining.mesh(), mound.mesh(), lamps.mesh())
}
/// The lining is seen from inside and its portals from outside: both faces are drawn
fn with_outward(s: Shape) -> Shape {
    let mut back = s.clone().flipped();
    back.vertices.iter_mut().for_each(|v| v.normal = -v.normal);
    let mut s = s;
    s.add(&back, Transform::IDENTITY);
    s
}

fn bridge_meshes(track: &Track, terrain: &aikart_sim::terrain::Terrain, start: f32, len: f32) -> (Mesh, Mesh) {
    let half = track.width() / 2.0;
    let edge = half + 0.45;
    let deck = [
        (half, 0.0),
        (half, 0.32),
        (edge, 0.32),
        (edge, -0.55),
        (half * 0.72, -1.05),
        (-half * 0.72, -1.05),
        (-edge, -0.55),
        (-edge, 0.32),
        (-half, 0.32),
        (-half, 0.0),
    ];
    let mut s = with_outward(sweep(track, start, len, 1.5, |_| deck.iter().map(|(x, y)| (*x, *y, CONCRETE)).collect()).smooth(0.35));
    // Piers, except above the road that passes under
    let metres = len * track.length;
    let deepest = (0..40).map(|k| track.frame(wrap(start + len * k as f32 / 40.0)).pos).map(|p| p.y - terrain.height(p.x, p.z)).fold(0.0, f32::max);
    // Taller piers stand further apart, and are stouter
    let tall = deepest > 16.0;
    let count = (metres / if tall { 21.0 } else { 9.0 }) as usize;
    for k in 0..=count {
        let t = wrap(start + len * k as f32 / count.max(1) as f32);
        let f = track.frame(t);
        let clear = (0..200).all(|j| {
            let u = j as f32 / 200.0;
            let q = track.frame(u).pos;
            let apart = (u - t).rem_euclid(1.0).min((t - u).rem_euclid(1.0)) * track.length;
            apart < 25.0 || (q.x - f.pos.x).hypot(q.z - f.pos.z) > track.width() * 0.5 + 3.4 || q.y > f.pos.y - 2.0
        });
        if !clear {
            continue;
        }
        let rotation = Transform::default().looking_to(f.heading, Vec3::Y).rotation;
        for side in [-1.0, 1.0] {
            let top = f.pos + f.left * side * half * 0.55 - Vec3::Y * 0.9;
            let high = (top.y - terrain.height(top.x, top.z).min(terrain.height(f.pos.x, f.pos.z)) + 2.0).max(4.0);
            let wide = if tall { 1.5 } else { 0.9 };
            s.add(&Shape::rounded_box(Vec3::new(wide, high, wide), 0.14), Transform::from_translation(top - Vec3::Y * high / 2.0).with_rotation(rotation));
        }
        // Ties between the two legs of the high ones
        let drop = f.pos.y - terrain.height(f.pos.x, f.pos.z);
        for j in 1..(drop / 9.0) as usize + 1 {
            if tall && (j as f32) * 9.0 < drop - 2.0 {
                s.add(&Shape::rounded_box(Vec3::new(half * 1.1, 1.0, 1.0), 0.1), Transform::from_translation(f.pos - Vec3::Y * (j as f32 * 9.0)).with_rotation(rotation));
            }
        }
        s.add(
            &Shape::rounded_box(Vec3::new(track.width() * 0.9, 0.7, 1.2), 0.08),
            Transform::from_translation(f.pos - Vec3::Y * 1.3).with_rotation(rotation),
        );
    }
    // Steel railing: posts and three pipes
    let mut rails = Shape::default();
    let posts = (metres / 2.0).ceil() as usize;
    for side in [-1.0f32, 1.0] {
        let lateral = side * (half + 0.24);
        for k in 0..=posts {
            let p = track.road_point(wrap(start + len * k as f32 / posts as f32), lateral);
            rails.add(&Shape::rounded_box(Vec3::new(0.07, 0.95, 0.07), 0.015), Transform::from_translation(p + Vec3::Y * 0.76));
        }
        for y in [0.62, 0.92, 1.22] {
            let path: Vec<Vec3> = (0..=posts * 2)
                .map(|k| track.road_point(wrap(start + len * k as f32 / (posts * 2) as f32), lateral) + Vec3::Y * y)
                .collect();
            rails.add(&Shape::tube(&path, |_| if y > 1.0 { 0.045 } else { 0.03 }, 8), Transform::IDENTITY);
        }
    }
    (s.mesh(), rails.mesh())
}

fn arena_walls(track: &Track) -> Mesh {
    let half = track.width() / 2.0;
    let mut all = Shape::default();
    for side in [-1.0f32, 1.0] {
        let wall = [(0.0, -0.1), (0.05, 0.25), (0.22, 0.42), (0.3, 1.15), (0.36, 1.2), (0.6, 1.2), (0.66, 1.15), (0.7, 0.3), (0.95, -4.5)];
        let s = sweep(track, 0.0, 1.0, 1.5, |_| wall.iter().map(|(x, y)| ((half + x) * side, *y, CONCRETE)).collect()).smooth(0.5);
        all.add(&s, Transform::IDENTITY);
    }
    with_outward(all).mesh()
}
