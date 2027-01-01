//! Shadows of closeness, worked out once when a circuit is laid: how much of the sky each place of the ground still
//! sees between the walls, the rocks, the trunks and the bushes that stand on it. The shaders only read the result.

use aikart_sim::terrain::{parallel_rows, Terrain};
use aikart_sim::track::Track;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::math::Affine3A;
use bevy::mesh::VertexAttributeValues;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::TAU;

/// Finest step of the map, in metres
const CELL: f32 = 0.3;
const WIDEST: usize = 4096;
/// How far from the middle of the road things are still seen closely
const REACH: f32 = 30.0;
/// What hangs higher than this over the ground belongs to the sky: crowns, vaults, roofs
const TALL: f32 = 3.0;

/// A map without any shadow, until a circuit is laid
pub fn blank() -> Image {
    picture(1, vec![255])
}

fn picture(side: usize, data: Vec<u8>) -> Image {
    let size = Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::linear();
    image
}

struct Grid {
    side: usize,
    cell: f32,
    half: f32,
}
impl Grid {
    fn at(&self, x: f32, z: f32) -> Option<usize> {
        let (i, j) = ((x + self.half) / self.cell, (z + self.half) / self.cell);
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.side && (j as usize) < self.side).then(|| j as usize * self.side + i as usize)
    }
    fn middle(&self, i: usize, j: usize) -> (f32, f32) {
        ((i as f32 + 0.5) * self.cell - self.half, (j as f32 + 0.5) * self.cell - self.half)
    }
}

/// Points spread over the surface of a mesh, one in each small cube of space at most
fn spread(mesh: &Mesh, keep: impl Fn(Vec3) -> bool) -> Vec<Vec3> {
    let Some(VertexAttributeValues::Float32x3(places)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return vec![] };
    let Some(indices) = mesh.indices() else { return vec![] };
    let corners: Vec<usize> = indices.iter().collect();
    let mut seen: HashSet<IVec3> = HashSet::default();
    let mut out = vec![];
    for t in corners.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| Vec3::from(places[k]));
        let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
        // The great panels are rare, and far ones are not looked at
        if long < 12.0 && !keep((a + b + c) / 3.0) {
            continue;
        }
        let n = ((long / (CELL * 0.9)).ceil() as usize).clamp(1, 90);
        for i in 0..=n {
            for j in 0..=n - i {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                let p = a + (b - a) * u + (c - a) * v;
                if keep(p) && seen.insert((p / (CELL * 0.8)).round().as_ivec3()) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// `pieces`: every solid thing of the scenery, with its place
pub fn bake(track: &Track, terrain: &Terrain, pieces: &[(Affine3A, AssetId<Mesh>)], meshes: &Assets<Mesh>) -> Image {
    let side = ((terrain.size / CELL).ceil() as usize).min(WIDEST);
    let grid = Grid { side, cell: terrain.size / side as f32, half: terrain.size / 2.0 };
    // Ground along the road, and nothing elsewhere
    const BLOCK: usize = 16;
    let blocks = side.div_ceil(BLOCK);
    let close: Vec<bool> = parallel_rows(blocks, |j| {
        (0..blocks)
            .map(|i| {
                let (x, z) = grid.middle(i * BLOCK + BLOCK / 2, j * BLOCK + BLOCK / 2);
                track.closest(x, z).1 < REACH
            })
            .collect()
    });
    let near = |i: usize, j: usize| close[(j / BLOCK).min(blocks - 1) * blocks + (i / BLOCK).min(blocks - 1)];
    let ground: Vec<f32> = parallel_rows(side, |j| {
        (0..side)
            .map(|i| {
                if !near(i, j) {
                    return f32::NAN;
                }
                let (x, z) = grid.middle(i, j);
                terrain.ground(track, x, z)
            })
            .collect()
    });
    let wanted = |p: Vec3| grid.at(p.x, p.z).is_some_and(|k| ground[k].is_finite() && (-0.4..TALL).contains(&(p.y - ground[k])));

    // The same mesh often stands in a hundred places: its points are spread only once
    let mut sorts: Vec<(AssetId<Mesh>, Vec<Affine3A>)> = vec![];
    let mut known = std::collections::HashMap::new();
    for (at, id) in pieces {
        let spot = at.translation;
        // (a piece drawn in world coordinates stands at the origin)
        if spot.length_squared() > 0.01 && !grid.at(spot.x, spot.z).is_some_and(|k| ground[k].is_finite()) {
            continue;
        }
        let k = *known.entry(*id).or_insert_with(|| {
            sorts.push((*id, vec![]));
            sorts.len() - 1
        });
        sorts[k].1.push(*at);
    }
    let points: Vec<(u32, f32)> = parallel_rows(sorts.len(), |k| {
        let (id, places) = &sorts[k];
        let Some(mesh) = meshes.get(*id) else { return vec![] };
        let fixed = places.len() == 1;
        let local = if fixed { spread(mesh, |p| wanted(places[0].transform_point3(p))) } else { spread(mesh, |p| (-1.0..TALL * 1.3).contains(&p.y)) };
        let mut out = vec![];
        for at in places {
            for p in &local {
                let p = at.transform_point3(*p);
                if wanted(p) {
                    let k = grid.at(p.x, p.z).unwrap();
                    out.push((k as u32, p.y - ground[k]));
                }
            }
        }
        out
    });
    // What only hangs over a place, with nothing at its foot, leaves it open: low branches, signs, balconies
    let (mut top, mut low) = (vec![0.0f32; side * side], vec![f32::MAX; side * side]);
    for (k, h) in &points {
        let k = *k as usize;
        (top[k], low[k]) = (top[k].max(*h), low[k].min(*h));
    }
    top.iter_mut().zip(low).filter(|(_, low)| *low > 0.7).for_each(|(top, _)| *top = 0.0);

    // From each place, how high the horizon stands in sixteen directions
    const STEPS: [f32; 8] = [1.0, 2.0, 3.0, 4.5, 6.5, 9.0, 12.0, 16.0];
    let rays: Vec<(f32, f32)> = (0..16).map(|k| (k as f32 + 0.3) / 16.0 * TAU).map(|a| (a.cos(), a.sin())).collect();
    let data = parallel_rows(side, |j| {
        (0..side)
            .map(|i| {
                let here = ground[j * side + i];
                if !here.is_finite() {
                    return 255;
                }
                let mut lost = 0.0;
                for (dx, dz) in &rays {
                    let mut highest = 0.0f32;
                    for s in STEPS {
                        let (x, z) = (i as f32 + 0.5 + dx * s, j as f32 + 0.5 + dz * s);
                        if x < 0.0 || z < 0.0 || x as usize >= side || z as usize >= side {
                            break;
                        }
                        let k = z as usize * side + x as usize;
                        // The slope of the land is not counted: only what stands on it
                        if top[k] > 0.05 {
                            highest = highest.max(top[k] / (s * grid.cell));
                        }
                    }
                    lost += highest * highest / (1.0 + highest * highest);
                }
                ((1.0 - lost / rays.len() as f32) * 255.0) as u8
            })
            .collect()
    });
    info!("contact: {} places of {:.2} m, {} points on {} meshes", side * side, grid.cell, points.len(), sorts.len());
    picture(side, data)
}
