//! Vegetation and rocks: trees grown branch by branch, bushes, boulders, and the grass.

use super::land::ground_material;
use super::materials::*;
use super::shape::{Shape, Vertex};
use super::textures::{clamp_sampler, Layer};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, OUTER_Y, WATER_LEVEL};
use aikart_sim::track::{Layout, Style, Track, BANK_REACH, SHOULDER_WIDTH};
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
}
/// Meshes of a tree at three distances: wood, leaves
struct Grown {
    wood: Shape,
    leaves: Shape,
    height: f32,
}

/// A spray of leaves: two crossed cards, whose normals follow the round shape of the crown
fn spray(out: &mut Shape, at: Vec3, dir: Vec3, size: f32, cell: Vec2, crown: Vec3, radius: f32, rng: &mut Rng, cards: usize) {
    let dir = dir.normalize_or(Vec3::Y);
    let spin = rng.f() * TAU;
    let phase = rng.f();
    let shade = smoothstep(0.25, 1.05, at.distance(crown) / radius);
    for k in 0..cards {
        let around = Quat::from_axis_angle(dir, spin + k as f32 * PI / cards as f32);
        let side = around * dir.any_orthonormal_vector();
        let uv = Rect::from_corners(cell * 0.5 + Vec2::splat(0.004), cell * 0.5 + Vec2::splat(0.496));
        let droop = Vec3::Y * -0.12 * size;
        let corners = [
            (at - side * size * 0.5, Vec2::new(uv.min.x, uv.max.y), 0.35),
            (at + side * size * 0.5, Vec2::new(uv.max.x, uv.max.y), 0.35),
            (at + side * size * 0.5 + dir * size + droop, Vec2::new(uv.max.x, uv.min.y), 1.0),
            (at - side * size * 0.5 + dir * size + droop, Vec2::new(uv.min.x, uv.min.y), 1.0),
        ];
        let ids = corners.map(|(p, uv, free)| {
            let n = (p - crown).normalize_or(Vec3::Y) + Vec3::Y * 0.25;
            out.vertex(p, n.normalize(), uv, Vec4::new(free, shade, phase, 1.0))
        });
        out.quad(ids[0], ids[1], ids[2], ids[3]);
    }
}

fn limb(out: &mut Shape, path: &[Vec3], r0: f32, r1: f32, sides: usize, free: f32) {
    let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut tube = Shape::tube(path, |f| r0 + (r1 - r0) * f.powf(0.8), sides);
    let base = path[0];
    for v in &mut tube.vertices {
        let up = (v.pos - base).length();
        v.uv = Vec2::new(v.uv.x * (r0 * 7.0).round().max(1.0), up / 1.6);
        v.color = Vec4::new(free * (up / length).min(1.0), 0.8, 0.0, 0.0);
    }
    out.add(&tube, Transform::IDENTITY);
}

/// `detail`: 0 near, 1 middle, 2 far
fn grow(species: Species, seed: u32, detail: usize, bare: bool) -> Grown {
    let mut rng = Rng::new(seed);
    let (mut wood, mut leaves) = (Shape::default(), Shape::default());
    let sides = [9, 6, 4][detail];
    match species {
        Species::Oak | Species::Birch => {
            let birch = species == Species::Birch;
            let height = if birch { rng.range(8.0, 11.0) } else { rng.range(7.5, 10.5) };
            let clear = height * if birch { 0.28 } else { 0.24 };
            let crown_radius = height * if birch { 0.24 } else { 0.42 };
            let crown = Vec3::Y * (clear + (height - clear) * 0.52);
            let wobble = |rng: &mut Rng, y: f32| Vec3::new(rng.centered() * 0.5, y, rng.centered() * 0.5) * Vec3::new(y / height, 1.0, y / height);
            let trunk: Vec<Vec3> = (0..=6).map(|k| wobble(&mut rng, k as f32 / 6.0 * height * 0.9)).collect();
            let r = height * if birch { 0.017 } else { 0.034 };
            let mut foot = trunk.clone();
            foot[0].y -= 0.6;
            limb(&mut wood, &foot, r * 1.25, r * 0.16, sides, 0.0);
            // Root flare
            if detail == 0 {
                for k in 0..5 {
                    let a = k as f32 / 5.0 * TAU + rng.f();
                    let out = Vec3::new(a.cos(), 0.0, a.sin());
                    limb(&mut wood, &[Vec3::Y * r * 3.0, out * r * 1.1 + Vec3::Y * r, out * r * 3.0 - Vec3::Y * 0.25], r * 0.7, r * 0.15, 5, 0.0);
                }
            }
            let boughs = if birch { 15 } else { 13 };
            // Without its leaves the crown lets the sky through
            let (per, cards, scale) = if bare { [(6, 2, 1.1), (4, 2, 1.35), (3, 1, 1.75)] } else { [(11, 2, 1.0), (6, 2, 1.38), (4, 1, 1.9)] }[detail];
            let cell = if birch { Vec2::new(1.0, 0.0) } else { Vec2::ZERO };
            for b in 0..boughs {
                let f = (b as f32 + rng.f() * 0.6) / boughs as f32;
                let y = clear + (height * 0.88 - clear) * f;
                let i = (y / (height * 0.9) * 6.0).min(5.99);
                let from = trunk[i as usize].lerp(trunk[i as usize + 1], i.fract());
                let a = b as f32 * 2.4 + rng.centered() * 0.7;
                // Round crown: widest a little below the middle
                let reach = crown_radius * (1.0 - (f * 1.55 - 0.55).powi(2)).max(0.12).sqrt() * rng.range(0.8, 1.1);
                let rise = if birch { rng.range(0.55, 0.95) } else { rng.range(0.2, 0.62) };
                let tip = from + Vec3::new(a.cos(), rise, a.sin()).normalize() * reach;
                let middle = from.lerp(tip, 0.5) + Vec3::Y * reach * if birch { 0.1 } else { -0.07 };
                if detail < 2 {
                    limb(&mut wood, &[from, middle, tip], r * 0.42 * (1.0 - f * 0.5), r * 0.07, sides.min(6), 0.5);
                }
                for s in 0..per {
                    let g = 0.3 + 0.7 * (s as f32 + rng.f()) / per as f32;
                    let on = if g < 0.5 { from.lerp(middle, g * 2.0) } else { middle.lerp(tip, g * 2.0 - 1.0) };
                    let out = (on - crown).normalize_or(Vec3::Y);
                    let scatter = Vec3::new(rng.centered(), rng.centered() * 0.7, rng.centered());
                    let at = on + scatter * crown_radius * 0.34;
                    let dir = out * 0.8 + Vec3::new(rng.centered(), 0.35 + if birch { -0.5 } else { 0.0 }, rng.centered());
                    let size = height * if birch { 0.115 } else { 0.165 } * rng.range(0.8, 1.2) * scale;
                    spray(&mut leaves, at - dir.normalize() * size * 0.35, dir, size, cell, crown, crown_radius, &mut rng, cards);
                }
            }
            Grown { wood, leaves, height }
        }
        Species::Fir => {
            let height = rng.range(9.0, 14.0);
            let r = height * 0.02;
            limb(&mut wood, &[Vec3::Y * -0.6, Vec3::Y * height * 0.5, Vec3::Y * height * 0.97], r, r * 0.12, sides, 0.0);
            let whorls = [24, 17, 12][detail];
            for w in 0..whorls {
                let f = w as f32 / whorls as f32;
                let y = height * (0.09 + 0.88 * f.powf(0.92));
                let reach = height * 0.25 * (1.0 - f).powf(0.8) + 0.3;
                let count = ([9, 7, 5][detail] as f32 * (1.0 - f * 0.45)) as usize;
                let turn = rng.f() * TAU;
                for k in 0..count {
                    let a = turn + k as f32 / count as f32 * TAU + rng.centered() * 0.3;
                    let len = reach * rng.range(0.82, 1.15);
                    // Branches sag under their weight, the young ones at the top still point up
                    let fall = -0.42 + f * 0.75 + rng.centered() * 0.12;
                    let dir = Vec3::new(a.cos(), fall, a.sin()).normalize();
                    let across = Vec3::new(-a.sin(), 0.0, a.cos());
                    let from = Vec3::Y * y;
                    let uv = Rect::new(0.003, 0.503, 0.497, 0.997);
                    let (shade, phase) = (0.38 + f * 0.32, rng.f());
                    // Older branches hang more: seen from the side, each tier covers the next
                    let droop = rng.range(0.62, 0.95) * (1.0 - f * 0.45);
                    let half = len * 0.46;
                    // A branch is a folded card: its two halves hang on each side like a roof
                    let mid = from + dir * len * 0.55 + Vec3::Y * len * 0.05;
                    let tip = from + dir * len;
                    let rows = [(from, 0.0, 0.25), (mid, 0.55, 0.85), (tip, 1.0, 1.0)];
                    let mut ids = vec![];
                    for (p, g, free) in rows {
                        for side in [-1.0f32, 0.0, 1.0] {
                            let q = p + across * side * half * (1.0 - g * 0.15) - Vec3::Y * side.abs() * half * droop;
                            let n = (Vec3::new(a.cos(), 0.75, a.sin()) + across * side * 0.6).normalize();
                            let uv = Vec2::new(uv.min.x + (side * 0.5 + 0.5) * uv.width(), uv.max.y - g * uv.height());
                            ids.push(leaves.vertex(q, n, uv, Vec4::new(free * 0.7, shade + g * 0.45, phase, 1.0)));
                        }
                    }
                    for j in 0..2 {
                        for i in 0..2 {
                            let q = j * 3 + i;
                            leaves.quad(ids[q], ids[q + 1], ids[q + 4], ids[q + 3]);
                        }
                    }
                }
            }
            Grown { wood, leaves, height }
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
                spray(&mut leaves, at, dir, height * rng.range(0.42, 0.62) * [1.0, 1.25, 1.7][detail], Vec2::new(1.0, 1.0), crown, height * 0.75, &mut rng, 2);
            }
            limb(&mut wood, &[Vec3::Y * -0.3, Vec3::Y * height * 0.4], 0.04, 0.02, 4, 0.0);
            Grown { wood, leaves, height }
        }
    }
}

/// A boulder: a sphere worn by noise, with flat broken faces
fn boulder(seed: u32) -> Shape {
    let mut rng = Rng::new(seed);
    let cuts: Vec<(Vec3, f32)> = (0..9)
        .map(|_| (Vec3::new(rng.centered(), rng.centered() * 0.8, rng.centered()).normalize_or(Vec3::Y), rng.range(0.62, 0.92)))
        .collect();
    let stretch = Vec3::new(rng.range(0.9, 1.35), rng.range(0.6, 0.95), rng.range(0.85, 1.2));
    let s = seed as i32;
    let mut shape = Shape::sphere(1.0, 28);
    for v in &mut shape.vertices {
        let mut p = v.pos;
        for (n, d) in &cuts {
            let over = p.dot(*n) - d;
            if over > 0.0 {
                p -= *n * over * 0.92;
            }
        }
        let bump = fbm(p.x * 2.1 + p.y, p.z * 2.1 - p.y, s, 4) * 0.12;
        *v = Vertex { pos: (p * (1.0 + bump)) * stretch, color: Vec4::new(0.0, 0.0, 0.0, 1.0), ..*v };
    }
    shape.smooth(0.55)
}

struct Placed {
    at: Transform,
}

/// Chooses places by trying points at random and keeping them according to the land
fn scatter(rng: &mut Rng, room: f32, tries: usize, spacing: f32, taken: &mut Vec<(Vec2, f32)>, keep: impl Fn(f32, f32, &mut Rng) -> Option<Transform>) -> Vec<Placed> {
    let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
    let cell = |p: Vec2| ((p.x / 8.0).floor() as i32, (p.y / 8.0).floor() as i32);
    for (i, (p, _)) in taken.iter().enumerate() {
        grid.entry(cell(*p)).or_default().push(i);
    }
    let mut out = vec![];
    for _ in 0..tries {
        let (x, z) = (rng.centered() * room, rng.centered() * room);
        let p = Vec2::new(x, z);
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
            taken.push((p, spacing));
            out.push(Placed { at });
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    race: &Race,
    site: &super::site::Site,
    library: &Library,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    foliage: &mut Assets<FoliageMaterial>,
    grass: &mut Assets<GrassMaterial>,
    water: &mut Assets<WaterMaterial>,
    grounds: &mut Assets<GroundMaterial>,
) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut rng = Rng::phase(track.spec.seed, "plants");
    let seed = terrain.seed;
    let mountain = track.style == Style::Mountain || track.layout == Layout::Summit;
    let half = track.width() / 2.0;
    let winter = race.world.weather.winter();
    // Nothing grows through the stands and the houses
    let mut taken: Vec<(Vec2, f32)> = site.clear.clone();

    let base = StandardMaterial { double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() };
    let leaf = |tint: Vec3, foliage: &mut Assets<FoliageMaterial>| {
        foliage.add(FoliageMaterial {
            base: base.clone(),
            extension: Foliage {
                color: if winter { library.frosted.clone() } else { library.foliage.clone() },
                surface: if winter { library.frosted_surface.clone() } else { library.foliage_surface.clone() },
                settings: FoliageSettings { climate: default(), tint: tint.extend(if winter { -1.0 } else { 0.0 }) },
            },
        })
    };
    let wood = |tint: Vec3, foliage: &mut Assets<FoliageMaterial>| {
        foliage.add(FoliageMaterial {
            base: StandardMaterial::default(),
            extension: Foliage {
                color: library.bark.clone(),
                surface: library.bark_surface.clone(),
                settings: FoliageSettings { climate: default(), tint: tint.extend(1.0) },
            },
        })
    };

    let ground_at = |x: f32, z: f32| terrain.height(x, z);
    let clearing = |x: f32, z: f32, margin: f32| {
        let (_, d) = track.closest(x, z);
        d > half + SHOULDER_WIDTH + BANK_REACH * 0.55 + margin
    };
    // Woods: clumps drawn by a broad noise, thinning at their edges
    let woods = move |x: f32, z: f32| {
        let even = smoothstep(-0.2, 0.22, fbm(x / 95.0, z / 95.0, seed + 41, 3));
        track.land.as_ref().map_or(even, |l| l.woods(x, z, even))
    };
    // On a large map the trees are only thick where they are seen from the road
    let room = terrain.size - 40.0;
    let wide = (terrain.size / 900.0).powi(2);
    let seen = |x: f32, z: f32| if track.land.is_some() { 0.12 + 0.88 * smoothstep(330.0, 90.0, track.closest(x, z).1) } else { 1.0 };

    let kinds: [(Species, usize, f32, f32); 4] = if mountain {
        [(Species::Fir, 14000, 1.5, 0.8), (Species::Oak, 1200, 2.6, 1.5), (Species::Birch, 1800, 1.6, 1.2), (Species::Bush, 6000, 0.7, 0.4)]
    } else {
        [(Species::Fir, 6500, 1.5, 0.8), (Species::Oak, 7000, 2.6, 1.5), (Species::Birch, 5000, 1.6, 1.2), (Species::Bush, 8000, 0.7, 0.4)]
    };
    let mut total = 0;
    for (species, tries, spacing, margin) in kinds {
        let (leaf_tint, bark_tint) = match species {
            Species::Oak => (Vec3::new(1.0, 1.0, 0.95), Vec3::new(0.75, 0.72, 0.7)),
            Species::Birch => (Vec3::new(1.0, 1.02, 0.85), Vec3::new(2.1, 2.1, 2.0)),
            Species::Fir => (Vec3::new(0.95, 1.0, 1.0), Vec3::new(0.85, 0.66, 0.55)),
            Species::Bush => (Vec3::new(0.95, 1.0, 0.9), Vec3::new(0.7, 0.65, 0.6)),
        };
        let (leaf, wood) = (leaf(leaf_tint, foliage), wood(bark_tint, foliage));
        let variants: Vec<Vec<(Handle<Mesh>, Handle<Mesh>)>> = (0..4)
            .map(|k| {
                (0..3)
                    .map(|d| {
                        let g = grow(species, 100 + k * 17 + species as u32 * 1000, d, winter);
                        let _ = g.height;
                        (meshes.add(g.wood.textured()), meshes.add(g.leaves.textured()))
                    })
                    .collect()
            })
            .collect();
        let mut places = scatter(&mut rng, room, (tries as f32 * wide) as usize, spacing, &mut taken, |x, z, rng| {
            let h = ground_at(x, z);
            let n = terrain.normal(x, z);
            if h < WATER_LEVEL + 0.8 || n.y < 0.72 || !clearing(x, z, margin) {
                return None;
            }
            let w = woods(x, z);
            let chance = match species {
                Species::Fir => w * smoothstep(-0.2, 0.3, fbm(x / 70.0, z / 70.0, seed + 43, 2) + h * 0.012),
                Species::Oak => 0.05 + w * 0.8 * smoothstep(0.3, -0.2, fbm(x / 70.0, z / 70.0, seed + 43, 2) + h * 0.012),
                Species::Birch => 0.03 + w * (1.0 - w) * 2.2,
                Species::Bush => 0.1 + w * (1.0 - w) * 2.6,
            };
            rng.chance(chance * seen(x, z)).then(|| {
                let size = rng.range(0.75, 1.25);
                Transform::from_xyz(x, h - 0.06, z)
                    .with_rotation(Quat::from_rotation_y(rng.f() * TAU))
                    .with_scale(Vec3::new(size, size * rng.range(0.92, 1.12), size))
            })
        });
        total += places.len();
        if species == Species::Bush {
            places.extend(site.shrubs.iter().map(|(p, h)| Placed { at: Transform::from_translation(*p).with_scale(Vec3::splat(*h)).with_rotation(Quat::from_rotation_y(p.x * 7.0)) }));
        }
        if species == Species::Oak {
            places.extend(site.trees.iter().map(|(p, h)| Placed { at: Transform::from_translation(*p).with_scale(Vec3::splat(*h)).with_rotation(Quat::from_rotation_y(p.z * 5.0)) }));
        }
        let far = if species == Species::Bush { [34.0, 80.0, 240.0] } else { [52.0, 150.0, 4000.0] };
        // Woods on the hills beyond the map: the simplest trees, their crowns only
        if matches!(species, Species::Fir | Species::Oak) {
            let mut far_rng = Rng::phase(track.spec.seed, if species == Species::Fir { "far firs" } else { "far oaks" });
            let hills = |x: f32, z: f32| super::land::horizon_height(seed, terrain.size, track.land.as_ref(), x, z);
            let inner = terrain.size / 2.0;
            let mut planted = 0;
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
                let size = far_rng.range(1.1, 1.9);
                let at = Transform::from_xyz(x, h - 0.8, z).with_rotation(Quat::from_rotation_y(far_rng.f() * TAU)).with_scale(Vec3::splat(size));
                commands.spawn((Level, Mesh3d(variants[planted % 4][2].1.clone()), MeshMaterial3d(leaf.clone()), at, NotShadowCaster));
            }
        }
        for (i, p) in places.iter().enumerate() {
            let from_road = track.closest(p.at.translation.x, p.at.translation.z).1;
            for (d, (wood_mesh, leaf_mesh)) in variants[i % 4].iter().enumerate() {
                // Never seen from that close
                if track.land.is_some() && from_road > far[d] * 1.12 + 25.0 {
                    continue;
                }
                let near = if d == 0 { 0.0 } else { far[d - 1] };
                let blend = |x: f32| x..x * 1.12;
                let range = VisibilityRange { start_margin: if d == 0 { 0.0..0.0 } else { blend(near) }, end_margin: blend(far[d]), use_aabb: false };
                let mut wood_part = commands.spawn((Level, Mesh3d(wood_mesh.clone()), MeshMaterial3d(wood.clone()), p.at, range.clone()));
                if species == Species::Bush {
                    wood_part.insert(NotShadowCaster);
                }
                commands.spawn((Level, Mesh3d(leaf_mesh.clone()), MeshMaterial3d(leaf.clone()), p.at, range));
            }
        }
    }

    // Boulders on the slopes and in the meadows
    let stone = grounds.add(ground_material(library, [Layer::Grass, Layer::Meadow, Layer::Dirt, Layer::Rock], [0.34, 0.27, 0.3, 0.42], 0.0, 1.0));
    let stones: Vec<Handle<Mesh>> = (0..6).map(|k| meshes.add(boulder(40 + k).mesh())).collect();
    let rocks = scatter(&mut rng, room, (if mountain { 1500.0 } else { 800.0 } * wide) as usize, 0.8, &mut taken, |x, z, rng| {
        let n = terrain.normal(x, z);
        if !clearing(x, z, 0.5) || !rng.chance(0.14 + (1.0 - n.y) * 2.2) {
            return None;
        }
        let size = 0.25 + rng.f().powi(4) * 2.4;
        Some(
            Transform::from_xyz(x, ground_at(x, z) - size * 0.18, z)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(rng.f() * TAU))
                .with_scale(Vec3::splat(size)),
        )
    });
    for (i, p) in rocks.iter().enumerate() {
        let size = p.at.scale.x;
        commands.spawn((
            Level,
            Mesh3d(stones[i % stones.len()].clone()),
            MeshMaterial3d(stone.clone()),
            p.at,
            VisibilityRange::abrupt(0.0, 90.0 + size * 420.0),
        ));
    }
    info!("{total} trees and bushes, {} rocks", rocks.len());

    // Grass: three densities of the same tile
    let (heights, growth) = land_maps(track, terrain, site);
    let heights = images.add(heights);
    // The sea goes on to the horizon
    let sea = if track.land.is_some() { 24_000.0 } else { terrain.size };
    commands.spawn((
        Level,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(sea, sea))),
        MeshMaterial3d(water.add(WaterMaterial {
            base: default(),
            extension: Water { heights: heights.clone(), noise: library.noise.clone(), settings: WaterSettings { climate: default(), land: Vec4::new(terrain.size, WATER_LEVEL, 0.0, 0.0) } },
        })),
        Transform::from_xyz(0.0, WATER_LEVEL, 0.0),
        NotShadowCaster,
    ));
    let extension = Grass {
        heights,
        growth: images.add(growth),
        noise: library.noise.clone(),
        settings: GrassSettings { climate: default(), land: Vec4::new(terrain.size, GRASS_TILE, 0.0085, 110.0), karts: [Vec4::new(0.0, -900.0, 0.0, 0.0); 8] },
    };
    let material = grass.add(GrassMaterial {
        base: StandardMaterial { double_sided: true, cull_mode: None, ..default() },
        extension,
    });
    commands.insert_resource(Lawn {
        meshes: [
            meshes.add(grass_tile(1, 5200, 5)),
            meshes.add(grass_tile(2, 2100, 3)),
            meshes.add(grass_tile(3, 760, 2)),
        ],
        material,
        tiles: Default::default(),
    });
}

/// Heights of the land, and what grows where: r density, g height of the grass, b extra height of embankments / 16
fn land_maps(track: &Track, terrain: &Terrain, site: &super::site::Site) -> (Image, Image) {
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
                let mut lift = 0.0;
                if edge < SHOULDER_WIDTH + BANK_REACH && !track.walled(t) {
                    let bank = terrain.ground(track, x, z) - h;
                    lift = (bank / 16.0).clamp(0.0, 1.0);
                    if bank > 0.0 {
                        density = smoothstep(SHOULDER_WIDTH - 0.1, SHOULDER_WIDTH + 1.2, edge);
                        tall = (tall * smoothstep(SHOULDER_WIDTH, SHOULDER_WIDTH + 4.0, edge)).min(0.55);
                    }
                }
                if edge < 0.4 || (track.walled(t) && edge < 1.5) || (track.on_street(t) && edge < aikart_sim::track::PAVEMENT + 1.1) {
                    density = 0.0;
                }
                if worn[j * n + i] > 0 {
                    density = 0.0;
                }
                tall *= 1.0 - 0.8 * mown[j * n + i];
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
            wanted.insert(key, if d < 20.0 { 0 } else if d < 48.0 { 1 } else { 2 });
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
