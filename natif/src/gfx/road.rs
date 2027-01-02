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
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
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
    masonry: &Handle<BuildingMaterial>,
) {
    let track = &race.world.track;
    let material = roads.add(RoadMaterial {
        base: StandardMaterial::default(),
        extension: Road {
            albedo: library.albedo.clone(),
            surface: library.surface.clone(),
            noise: library.noise.clone(),
            contact: library.contact.clone(),
            bounce: library.bounce.clone(),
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
    let dim = 1.0 - race.daylight.night * 0.9975;
    let rail = standard.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.64, 0.66),
        metallic: 1.0,
        perceptual_roughness: 0.42,
        ..default()
    });

    for (k, tunnel) in track.tunnels.iter().enumerate() {
        let metres = tunnel.len * track.length;
        let built = super::tunnel::build(track, tunnel.start, metres, 900 + k as u32);
        commands.spawn((Level, Mesh3d(meshes.add(built.stone.textured())), MeshMaterial3d(masonry.clone())));
        commands.spawn((Level, Mesh3d(meshes.add(mound(track, tunnel.start, tunnel.len))), MeshMaterial3d(earth.clone())));
        for at in built.lanterns {
            commands.spawn((
                Level,
                PointLight { color: Color::srgb(1.0, 0.67, 0.35), intensity: 6_300_000.0 * dim, range: 12.5, radius: 0.14, ..default() },
                super::glints::Glint { light: Vec3::new(1.0, 0.46, 0.12) * lerp(880_000.0, 620.0, race.daylight.night), radius: 0.2, kart: None },
                // In there the lamps burn by day too, and the eye sees by their light
                super::air::Halo { radius: 1.15, strength: lerp(460.0, 0.75, race.daylight.night), hue: Vec3::new(1.0, 0.58, 0.24) },
                Transform::from_translation(at),
            ));
        }
        // No sky in here: the light that bounces between the walls takes its place
        let mut inside = EnvironmentMapLight::hemispherical_gradient(
            images,
            LinearRgba::rgb(15.0 * dim, 14.5 * dim, 15.0 * dim),
            LinearRgba::rgb(17.0 * dim, 17.0 * dim, 18.0 * dim),
            LinearRgba::rgb(14.0 * dim, 14.5 * dim, 16.0 * dim),
        );
        inside.specular_map = images.add(lantern_light(dim));
        let rooms = (metres / 18.0).ceil();
        for k in 0..rooms as usize {
            let f = track.frame(wrap(tunnel.start + tunnel.len * (k as f32 + 0.5) / rooms));
            commands.spawn((
                Level,
                LightProbe { falloff: Vec3::new(0.02, 0.02, if k == 0 || k as f32 == rooms - 1.0 { 0.12 } else { 0.0 }) },
                inside.clone(),
                Transform::from_translation(f.pos + Vec3::Y * 2.6)
                    .looking_to(f.heading, Vec3::Y)
                    .with_scale(Vec3::new(13.2, 14.2, metres / rooms * 1.45)),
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

/// What polished metal mirrors in a tunnel: a dark vault, a darker road, and a row of lanterns on both sides
fn lantern_light(dim: f32) -> Image {
    const N: usize = 32;
    let look = |d: Vec3| -> Vec3 {
        let wall = Vec3::new(1.0, 0.68, 0.40) * lerp(26.0, 150.0, smoothstep(-0.25, 0.35, d.y)) * lerp(1.0, 0.35, smoothstep(0.55, 1.0, d.y));
        let turn = d.z.atan2(d.x) / (PI / 4.0);
        let off = Vec2::new((turn - turn.round()) * PI / 4.0 * d.with_y(0.0).length(), d.y - 0.36);
        wall + Vec3::new(1.0, 0.74, 0.42) * 5200.0 * (-off.length_squared() * 130.0).exp()
    };
    let mut data: Vec<u8> = vec![];
    for face in 0..6 {
        let mut level: Vec<Vec3> = (0..N * N)
            .map(|i| {
                let (u, v) = (((i % N) as f32 + 0.5) / N as f32 * 2.0 - 1.0, ((i / N) as f32 + 0.5) / N as f32 * 2.0 - 1.0);
                let d = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                look(d.normalize()) * dim
            })
            .collect();
        let mut n = N;
        loop {
            for c in &level {
                for x in [c.x, c.y, c.z, 1.0] {
                    data.extend(half(x).to_le_bytes());
                }
            }
            if n == 1 {
                break;
            }
            n /= 2;
            level = (0..n * n).map(|i| { let (x, y) = (i % n * 2, i / n * 2); (level[y * n * 2 + x] + level[y * n * 2 + x + 1] + level[(y + 1) * n * 2 + x] + level[(y + 1) * n * 2 + x + 1]) / 4.0 }).collect();
        }
    }
    let mut image = Image::new_uninit(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 6 }, TextureDimension::D2, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = N.ilog2() + 1;
    image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    image
}

/// A positive number as a 16-bit float
fn half(x: f32) -> u16 {
    if x < 6.2e-5 {
        return 0;
    }
    let bits = x.min(65000.0).to_bits();
    ((((bits >> 23) as i32 - 112) << 10) as u32 | ((bits >> 13) & 0x3ff)) as u16
}

/// Light that the walls of the tunnels send back to each other (cd/m2)
fn bounce(race: &Race) -> Vec3 {
    Vec3::new(1.0, 0.76, 0.50) * 31.0 * (1.0 - race.daylight.night * 0.9975)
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
                    Vec4::new(cover, b * 0.5 + 0.5, enclosed(track, t), track.dry(t)),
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

/// The grassed mound over a tunnel
fn mound(track: &Track, start: f32, len: f32) -> Mesh {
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
    let outer = arc(TUNNEL_RADIUS + 1.35);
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
    mound.mesh()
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
