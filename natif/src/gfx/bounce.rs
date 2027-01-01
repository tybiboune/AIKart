//! Light that the sunlit walls, rocks and ground send back around them, and the share of the sky that each place still
//! sees between them. Worked out once when a circuit is laid, on four storeys along the road; the shaders only read it.

use super::textures::Layer;
use aikart_sim::noise::smoothstep;
use aikart_sim::terrain::{parallel_rows, Terrain};
use aikart_sim::track::Track;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::math::Affine3A;
use bevy::mesh::VertexAttributeValues;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::{PI, TAU};

/// Side of the squares in which solid things are noted, in metres
const CELL: f32 = 1.0;
/// Distance between two places where the light is worked out, and how many at most on a side
const SPACING: f32 = 3.0;
const WIDEST: usize = 576;
/// Heights of the four storeys above the ground (the same as in common.wesl)
const STOREYS: [f32; 4] = [0.8, 3.2, 7.5, 14.0];
/// How far from the middle of the road light is followed
const REACH: f32 = 38.0;
/// Lowest thing that counts, and height of the slices above it
const LOW: f32 = 0.5;
const SLICE: f32 = 0.5;
const FAR: f32 = 27.0;
const RAYS: usize = 64;

/// What a solid thing of the scenery is made of
#[derive(Clone, Copy, PartialEq)]
pub enum Matter {
    /// Colours are in the vertices, with the kind of material
    Built,
    /// The vertices hold the weights of four layers
    Laid([Vec3; 4]),
}

/// Mean colour of a layer of the textures
pub fn tone(layer: u32) -> Vec3 {
    const TONES: [(Layer, [f32; 3]); 19] = [
        (Layer::Grass, [0.07, 0.10, 0.03]),
        (Layer::Meadow, [0.12, 0.14, 0.05]),
        (Layer::Dirt, [0.20, 0.14, 0.09]),
        (Layer::Rock, [0.28, 0.26, 0.23]),
        (Layer::Asphalt, [0.09, 0.09, 0.09]),
        (Layer::Gravel, [0.28, 0.26, 0.23]),
        (Layer::Concrete, [0.35, 0.34, 0.32]),
        (Layer::Snow, [0.82, 0.85, 0.90]),
        (Layer::Masonry, [0.32, 0.28, 0.22]),
        (Layer::Boulder, [0.25, 0.25, 0.22]),
        (Layer::Packed, [0.70, 0.73, 0.78]),
        (Layer::Litter, [0.14, 0.09, 0.05]),
        (Layer::Moss, [0.07, 0.10, 0.03]),
        (Layer::Limestone, [0.55, 0.50, 0.40]),
        (Layer::Ashlar, [0.50, 0.45, 0.36]),
        (Layer::Reef, [0.06, 0.06, 0.06]),
        (Layer::Ochre, [0.42, 0.29, 0.17]),
        (Layer::Gorge, [0.30, 0.27, 0.24]),
        (Layer::Wheat, [0.40, 0.28, 0.11]),
    ];
    TONES.iter().find(|(l, _)| *l as u32 == layer).map_or(Vec3::splat(0.25), |(_, c)| Vec3::from(*c))
}

/// The sun of the race: where it stands, and what it gives (lux)
#[derive(Clone, Copy)]
pub struct Sunshine {
    pub to: Vec3,
    pub light: Vec3,
}

fn half(x: f32) -> u16 {
    let x = x.clamp(-65000.0, 65000.0);
    let sign = if x < 0.0 { 0x8000 } else { 0 };
    let bits = x.abs().to_bits();
    let power = (bits >> 23) as i32 - 127 + 15;
    // Too small for an ordinary number: nothing here needs that fineness
    if power <= 0 { sign } else { sign | ((power as u16) << 10) | ((bits >> 13) & 0x3ff) as u16 }
}

fn picture(side: usize, texels: impl Iterator<Item = [f32; 4]>) -> Image {
    let size = Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 8 };
    let data: Vec<u8> = texels.flat_map(|t| t.map(|x| half(x).to_le_bytes())).flatten().collect();
    let mut image = Image::new(size, TextureDimension::D3, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::linear();
    image
}

/// An open country without any reflection, until a circuit is laid
pub fn blank() -> Image {
    picture(1, (0..8).map(|k| if k < 4 { [0.0, 0.0, 0.0, 1.0] } else { [0.0; 4] }))
}

/// A bit of surface: place, side it faces, colour
type Chip = (Vec3, Vec3, Vec3);

fn colours(mesh: &Mesh) -> Option<Vec<Vec4>> {
    Some(match mesh.attribute(Mesh::ATTRIBUTE_COLOR)? {
        VertexAttributeValues::Float32x4(all) => all.iter().map(|c| Vec4::from(*c)).collect(),
        VertexAttributeValues::Float16x4(all) => all.iter().map(|c| Vec4::from(c.map(|x| x.to_f32()))).collect(),
        _ => return None,
    })
}

/// Colour that a face of a building sends back
fn built(c: Vec4) -> Vec3 {
    let body = match c.w.round() as i32 {
        // Glass, lamps, tail lights and flames
        5 | 7 | 9 | 17 => 0.0,
        0 | 1 | 14 | 15 | 21 => 0.80,
        19 => 0.70,
        11 | 12 => 0.20,
        20 => 0.45,
        _ => 0.55,
    };
    (c.truncate() * body).clamp(Vec3::ZERO, Vec3::splat(0.85))
}

/// Chips spread over the surface of a mesh, one for each side in each cube of space at most
fn spread(mesh: &Mesh, matter: Matter, keep: impl Fn(Vec3) -> bool) -> Vec<Chip> {
    let Some(VertexAttributeValues::Float32x3(places)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return vec![] };
    let Some(indices) = mesh.indices() else { return vec![] };
    let tints = colours(mesh);
    let corners: Vec<usize> = indices.iter().collect();
    let mut seen: HashSet<(IVec3, u8)> = HashSet::default();
    let mut out = vec![];
    for t in corners.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|k| Vec3::from(places[k]));
        let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
        if long < 12.0 && !keep((a + b + c) / 3.0) {
            continue;
        }
        let normal = (b - a).cross(c - a).normalize_or_zero();
        if normal == Vec3::ZERO {
            continue;
        }
        let tint = tints.as_ref().map_or(Vec4::ONE, |all| (all[t[0]] + all[t[1]] + all[t[2]]) / 3.0);
        let colour = match matter {
            Matter::Built => built(tint),
            Matter::Laid(layers) => (layers[0] * tint.x + layers[1] * tint.y + layers[2] * tint.z + layers[3] * tint.w) / (tint.x + tint.y + tint.z + tint.w).max(0.01),
        };
        let n = ((long / (CELL * 0.7)).ceil() as usize).clamp(1, 60);
        for i in 0..=n {
            for j in 0..=n - i {
                let p = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                if keep(p) && seen.insert(((p / (CELL * 0.6)).round().as_ivec3(), side(normal) as u8)) {
                    out.push((p, normal, colour));
                }
            }
        }
    }
    out
}

const SIDES: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
/// The one of the six directions a surface faces most
fn side(n: Vec3) -> usize {
    (0..6).max_by(|a, b| n.dot(SIDES[*a]).total_cmp(&n.dot(SIDES[*b]))).unwrap()
}

/// What the faces of a small block send back: for each of its six sides, colour then light, and how many chips made it
#[derive(Clone, Copy, Default)]
struct Block {
    colour: [Vec3; 6],
    normal: [Vec3; 6],
    count: [f32; 6],
}

/// Solid things along the road, noted in squares of ground: one bit for each slice of height
struct Space<'a> {
    terrain: &'a Terrain,
    side: usize,
    half: f32,
    ground: Vec<f32>,
    solid: Vec<u64>,
}
impl Space<'_> {
    fn at(&self, x: f32, z: f32) -> Option<usize> {
        let (i, j) = ((x + self.half) / CELL, (z + self.half) / CELL);
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.side && (j as usize) < self.side).then(|| j as usize * self.side + i as usize)
    }
    fn floor(&self, x: f32, z: f32) -> f32 {
        match self.at(x, z).map(|k| self.ground[k]) {
            Some(h) if h.is_finite() => h,
            _ => self.terrain.height(x, z),
        }
    }
    fn blocked(&self, p: Vec3) -> bool {
        let Some(k) = self.at(p.x, p.z) else { return false };
        let h = (p.y - self.ground[k] - LOW) / SLICE;
        self.solid[k] != 0 && (0.0..64.0).contains(&h) && self.solid[k] & (3u64 << h as u32) != 0
    }
    /// Does the sun reach this place?
    fn lit(&self, from: Vec3, to: Vec3) -> bool {
        let mut s = 1.2;
        while s < 70.0 {
            let p = from + to * s;
            if p.y < self.floor(p.x, p.z) - 0.1 || self.blocked(p) {
                return false;
            }
            s += 0.75 + s * 0.02;
        }
        true
    }
}

/// `pieces`: every solid thing of the scenery, its place and its matter; `land`: colours of the four layers of the ground
pub fn bake(track: &Track, terrain: &Terrain, pieces: &[(Affine3A, AssetId<Mesh>, Matter)], land: [Vec3; 4], sun: Sunshine, meshes: &Assets<Mesh>) -> Image {
    let side = (terrain.size / CELL).ceil() as usize;
    let mut space = Space { terrain, side, half: terrain.size / 2.0, ground: vec![], solid: vec![0; side * side] };
    let middle = |i: usize, j: usize| ((i as f32 + 0.5) * CELL - space.half, (j as f32 + 0.5) * CELL - space.half);
    const SQUARE: usize = 8;
    let squares = side.div_ceil(SQUARE);
    let close: Vec<bool> = parallel_rows(squares, |j| {
        (0..squares)
            .map(|i| {
                let (x, z) = middle(i * SQUARE + SQUARE / 2, j * SQUARE + SQUARE / 2);
                track.closest(x, z).1 < REACH + 6.0
            })
            .collect()
    });
    space.ground = parallel_rows(side, |j| {
        (0..side)
            .map(|i| {
                if !close[(j / SQUARE) * squares + i / SQUARE] {
                    return f32::NAN;
                }
                let (x, z) = middle(i, j);
                terrain.ground(track, x, z)
            })
            .collect()
    });
    let top = LOW + SLICE * 64.0;
    let wanted = |p: Vec3| space.at(p.x, p.z).is_some_and(|k| (LOW..top).contains(&(p.y - space.ground[k])));

    // The same mesh often stands in a hundred places: its chips are spread only once
    let mut sorts: Vec<(AssetId<Mesh>, Matter, Vec<Affine3A>)> = vec![];
    let mut known: HashMap<AssetId<Mesh>, usize> = HashMap::default();
    for (at, id, matter) in pieces {
        let spot = at.translation;
        if spot.length_squared() > 0.01 && !space.at(spot.x, spot.z).is_some_and(|k| space.ground[k].is_finite()) {
            continue;
        }
        let k = *known.entry(*id).or_insert_with(|| {
            sorts.push((*id, *matter, vec![]));
            sorts.len() - 1
        });
        sorts[k].2.push(*at);
    }
    let key = |k: usize, h: f32| (k as u64) << 8 | (h.max(0.0) as u64).min(255);
    let chips: Vec<(u64, u32, Vec3, Vec3)> = parallel_rows(sorts.len(), |k| {
        let (id, matter, places) = &sorts[k];
        let Some(mesh) = meshes.get(*id) else { return vec![] };
        let local = if places.len() == 1 { spread(mesh, *matter, |p| wanted(places[0].transform_point3(p))) } else { spread(mesh, *matter, |_| true) };
        let mut out = vec![];
        for at in places {
            for (p, n, colour) in &local {
                let p = at.transform_point3(*p);
                if wanted(p) {
                    let k = space.at(p.x, p.z).unwrap();
                    let h = p.y - space.ground[k];
                    out.push((key(k, h), ((h - LOW) / SLICE) as u32, at.transform_vector3(*n).normalize_or_zero(), *colour));
                }
            }
        }
        out
    });
    let mut blocks: HashMap<u64, Block> = HashMap::default();
    for (at, slice, n, colour) in &chips {
        space.solid[(at >> 8) as usize] |= 1 << slice.min(&63);
        let b = blocks.entry(*at).or_default();
        let s = self::side(*n);
        (b.colour[s], b.normal[s], b.count[s]) = (b.colour[s] + *colour, b.normal[s] + *n, b.count[s] + 1.0);
    }

    // What the sun gives to each face, and what the face makes of it (cd/m2)
    let whole = sun.light / PI;
    let all: Vec<(u64, Block)> = blocks.into_iter().collect();
    let shining: Vec<(u64, [Vec3; 6])> = parallel_rows(all.len(), |k| {
        let (at, b) = &all[k];
        let cell = (at >> 8) as usize;
        let (x, z) = ((cell % side) as f32 + 0.5, (cell / side) as f32 + 0.5);
        let p = Vec3::new(x * CELL - space.half, space.ground[cell] + (at & 255) as f32 + 0.5, z * CELL - space.half);
        vec![(
            *at,
            std::array::from_fn(|s| {
                if b.count[s] == 0.0 {
                    return Vec3::ZERO;
                }
                let n = b.normal[s].normalize_or(SIDES[s]);
                let facing = n.dot(sun.to);
                if facing <= 0.02 || !space.lit(p + n * 1.3, sun.to) { Vec3::ZERO } else { b.colour[s] / b.count[s] * whole * facing }
            }),
        )]
    });
    let shining: HashMap<u64, [Vec3; 6]> = shining.into_iter().collect();
    let lane = track.width() / 2.0;
    let floor: Vec<Vec3> = parallel_rows(side, |j| {
        (0..side)
            .map(|i| {
                let k = j * side + i;
                let (x, z) = ((i as f32 + 0.5) * CELL - space.half, (j as f32 + 0.5) * CELL - space.half);
                let h = space.ground[k];
                if !h.is_finite() {
                    return Vec3::ZERO;
                }
                let n = terrain.normal(x, z);
                if !space.lit(Vec3::new(x, h + 0.3, z), sun.to) {
                    return Vec3::ZERO;
                }
                let w = terrain.splat_at(x, z);
                let earth = (land[0] * w.x + land[1] * w.y + land[2] * w.z + land[3] * w.w) / (w.x + w.y + w.z + w.w).max(0.01);
                let colour = if track.closest(x, z).1 < lane { tone(Layer::Asphalt as u32) } else { earth };
                colour * whole * n.dot(sun.to).max(0.0)
            })
            .collect()
    });

    // At each place light is gathered from every side, evenly
    let rays: Vec<Vec3> = (0..RAYS)
        .map(|k| {
            let y = 1.0 - (k as f32 + 0.5) / RAYS as f32 * 2.0;
            let (s, c) = (k as f32 * TAU * 0.618_034).sin_cos();
            Vec3::new(c * (1.0 - y * y).sqrt(), y, s * (1.0 - y * y).sqrt())
        })
        .collect();
    let open: f32 = rays.iter().filter(|d| d.y > 0.0).map(|d| 0.25 + d.y).sum();
    let places = ((terrain.size / SPACING).ceil() as usize).min(WIDEST);
    let step = terrain.size / places as f32;
    let lowest = |x: f32, z: f32| (0..9).map(|k| space.floor(x + (k % 3) as f32 * step - step, z + (k / 3) as f32 * step - step)).fold(f32::MAX, f32::min);
    #[derive(Clone, Copy)]
    struct Place {
        light: Vec3,
        sky: f32,
        from: Vec3,
        base: f32,
        /// Inside a wall or under the ground, where nothing can be seen
        buried: bool,
    }
    let found: Vec<[Place; 4]> = parallel_rows(places, |j| {
        (0..places)
            .map(|i| {
                let (x, z) = ((i as f32 + 0.5) * step - space.half, (j as f32 + 0.5) * step - space.half);
                let away = track.closest(x, z).1;
                let nothing = Place { light: Vec3::ZERO, sky: 1.0, from: Vec3::ZERO, base: terrain.height(x, z), buried: false };
                if away > REACH {
                    return [nothing; 4];
                }
                let base = lowest(x, z);
                // Under a vault the lanterns do the work
                if away < 14.0 && track.in_tunnel(track.locate(x, z).0) {
                    return [Place { base, ..nothing }; 4];
                }
                let keep = smoothstep(REACH, REACH - 10.0, away);
                STOREYS.map(|h| {
                    let here = Vec3::new(x, base + h, z);
                    if here.y < space.floor(x, z) + 0.2 || space.blocked(here) {
                        return Place { base, buried: true, ..nothing };
                    }
                    let (mut light, mut from, mut hidden) = (Vec3::ZERO, Vec3::ZERO, 0.0);
                    for d in &rays {
                        let mut s = 0.8;
                        while s < FAR {
                            let p = here + *d * s;
                            let Some(k) = space.at(p.x, p.z).filter(|k| space.ground[*k].is_finite()) else { break };
                            let h = p.y - space.ground[k];
                            let got = if h < 0.0 {
                                // (the sky of the engine already counts a plain ground below the horizon)
                                Some(floor[k] * 0.5)
                            } else if space.blocked(p) {
                                let faces = shining.get(&key(k, h)).or_else(|| shining.get(&key(k, h + 0.5))).or_else(|| shining.get(&key(k, h - 0.5)));
                                Some(faces.map_or(Vec3::ZERO, |f| {
                                    (0..6).map(|s| f[s] * (-d.dot(SIDES[s])).max(0.0).powi(2)).sum()
                                }))
                            } else {
                                None
                            };
                            if let Some(got) = got {
                                light += got;
                                from += *d * got.element_sum();
                                hidden += if d.y > 0.0 { 0.25 + d.y } else { 0.0 };
                                break;
                            }
                            s += 0.75 + s * 0.03;
                        }
                    }
                    // A quarter of all that crosses the place: what a surface would receive, were the light even.
                    // Light that bounces twice and more adds a little
                    let share = TAU * 2.0 / RAYS as f32 * 0.25 * 1.25;
                    Place { from: from / light.element_sum().max(1e-3), light: light * share * keep, sky: 1.0 - hidden / open * keep, base, buried: false }
                })
            })
            .collect()
    });
    // What is buried takes the light of its neighbours: the picture is smoothed from one place to the next
    let mut found = found;
    for _ in 0..3 {
        let before = found.clone();
        for j in 1..places - 1 {
            for i in 1..places - 1 {
                for s in 0..4 {
                    if !before[j * places + i][s].buried {
                        continue;
                    }
                    let around = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)].map(|(a, b): (i32, i32)| before[(j as i32 + b) as usize * places + (i as i32 + a) as usize][s]);
                    let good: Vec<_> = around.iter().filter(|p| !p.buried).collect();
                    if !good.is_empty() {
                        let n = good.len() as f32;
                        let to = &mut found[j * places + i][s];
                        to.light = good.iter().map(|p| p.light).sum::<Vec3>() / n;
                        to.from = good.iter().map(|p| p.from).sum::<Vec3>() / n;
                        to.sky = good.iter().map(|p| p.sky).sum::<f32>() / n;
                        to.buried = false;
                    }
                }
            }
        }
    }
    let brightest = found.iter().flatten().map(|p| p.light.max_element()).fold(0.0, f32::max);
    info!("bounce: {places}2 places of {step:.1} m, {} chips, {} blocks, at most {brightest:.0} lx", chips.len(), shining.len());
    let found = &found;
    picture(
        places,
        (0..8).flat_map(move |k| {
            found.iter().map(move |p| {
                let p = &p[k % 4];
                if k < 4 { p.light.extend(p.sky).to_array() } else { p.from.extend(p.base).to_array() }
            })
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_numbers_are_right() {
        for (x, bits) in [(0.0, 0u16), (1.0, 0x3c00), (-2.0, 0xc000), (0.5, 0x3800), (1000.0, 0x63d0)] {
            assert_eq!(half(x), bits, "{x}");
        }
    }
}
