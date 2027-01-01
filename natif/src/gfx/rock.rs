//! Cliffs seen from close by: the steep parts of the land near the road get a skin of fractured blocks,
//! with grass on their ledges, and the drop on the other side gets a crash barrier.

use super::masonry::*;
use super::shape::Shape;
use aikart_sim::noise::{fbm, lerp, smoothstep};
use aikart_sim::terrain::{parallel_rows, Terrain, GROUND_CELL};
use aikart_sim::track::{wrap, Track, SHOULDER_WIDTH};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

/// Parts of a cell of the land, on each side
const FINE: usize = 5;
/// Longest edge of a rock face, in metres, before it is cut in two
const LONG: f32 = 0.72;
/// Cells on the side of a piece
const PIECE: usize = 12;
/// The skin stops this far from the road
const REACH: f32 = 78.0;
/// The cliffs above the sea show from much further, across the bay
const BAY: f32 = 240.0;

fn hash(p: IVec3, seed: u32) -> Vec3 {
    let mut h = (p.x as u32).wrapping_mul(0x8da6_b343) ^ (p.y as u32).wrapping_mul(0xd816_3841) ^ (p.z as u32).wrapping_mul(0xcb1a_b31f) ^ seed.wrapping_mul(0x9e37_79b9);
    let mut next = || {
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297a_2d39);
        h ^= h >> 15;
        (h & 0xff_ffff) as f32 / 16_777_216.0
    };
    Vec3::new(next(), next(), next())
}

/// How far a block stands out at `p`, about 0..1, and the depth of the joint around it, 0..1
fn blocks(p: Vec3, seed: u32) -> (f32, f32) {
    let cell = p.floor().as_ivec3();
    let (mut first, mut second) = ((f32::MAX, Vec3::ZERO, IVec3::ZERO), f32::MAX);
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let c = cell + IVec3::new(x, y, z);
                let to = c.as_vec3() + 0.12 + hash(c, seed) * 0.76 - p;
                // Between the round and the square: faces rather flat, corners broken
                let a = to.abs();
                let d = to.length() * 0.55 + a.max_element() * 0.45;
                if d < first.0 {
                    second = first.0;
                    first = (d, to, c);
                } else if d < second {
                    second = d;
                }
            }
        }
    }
    let r = hash(first.2, seed ^ 0x55aa);
    let tilt = first.1.dot((r - 0.5) * 1.5);
    let joint = smoothstep(0.13, 0.0, second - first.0);
    (r.x * 0.75 + tilt, joint)
}

/// What the rock adds to the smooth land, in metres, along its normal, and how much light its joints lose
pub(super) fn broken(p: Vec3, seed: u32) -> (f32, f32) {
    // The beds of the rock lean a little, its joints run almost upright
    let q = Vec3::new(p.x * 0.94 + p.y * 0.16, p.y, p.z * 0.96 - p.y * 0.12);
    let warp = Vec3::new(fbm(p.x / 9.0, p.z / 9.0 + p.y / 7.0, 5, 2), fbm(p.z / 8.0, p.y / 8.0, 6, 2), fbm(p.y / 9.0, p.x / 9.0, 7, 2)) * 0.24;
    // Great upright slabs with flat faces, parted by deep clefts; the smaller blocks only chip them
    let (big, wide) = blocks(q / Vec3::new(5.4, 8.2, 5.4) + warp, seed);
    let (small, thin) = blocks(q / Vec3::new(2.1, 2.3, 2.1) + warp * 1.6, seed ^ 0x3c);
    (big * 1.75 - wide * 1.15 + small * 0.46 - thin * 0.30, (wide * 0.85).max(thin * 0.45))
}

/// Pieces of cliff: their mesh, in world coordinates. In winter the snow swells and rounds the ledges.
pub fn cliffs(track: &Track, terrain: &Terrain, winter: bool) -> Vec<Shape> {
    let row = terrain.segments + 1;
    let half = track.width() / 2.0;
    let side = terrain.size / 2.0;
    let near = half + SHOULDER_WIDTH + 0.45;
    // How rocky and how steep a vertex of the land is
    let bare = |ix: usize, iz: usize| -> f32 {
        let i = iz * row + ix;
        let d = terrain.distance[i];
        if d > BAY || d < near {
            return 0.0;
        }
        let steep = 1.0 - terrain.normal_at_vertex(ix, iz).y;
        if d > REACH && steep < 0.14 {
            return 0.0;
        }
        // Away from the roads that are cut into the rock, only what stands beside the road
        let (x, z) = (ix as f32 * GROUND_CELL - side, iz as f32 * GROUND_CELL - side);
        let reach = if d > 30.0 && track.land.as_ref().is_some_and(|l| l.sea_wall(x, z) > 0.2) { BAY } else if d > REACH { return 0.0 } else if d > 30.0 && track.cliff(track.closest(x, z).0).0 <= 0.0 { 40.0 } else { REACH };
        smoothstep(0.3, 0.7, terrain.splat[i].w) * smoothstep(0.14, 0.3, steep) * smoothstep(reach, reach - 12.0, d)
    };
    let count = terrain.segments / PIECE;
    let seed = terrain.seed as u32;
    parallel_rows(count, |pz| {
        let mut out = vec![];
        for px in 0..count {
            let (x0, z0) = (px * PIECE, pz * PIECE);
            let weights: Vec<f32> = (0..=PIECE).flat_map(|j| (0..=PIECE).map(move |i| (i, j))).map(|(i, j)| bare(x0 + i, z0 + j)).collect();
            if weights.iter().all(|w| *w < 0.03) {
                continue;
            }
            let at = |i: usize, j: usize| weights[j * (PIECE + 1) + i];
            let fine = PIECE * FINE;
            let mut s = Shape::default();
            // More rings of points around, so that the normals of neighbouring pieces agree
            let ring = if winter { 3 } else { 1 };
            let wide = fine + 1 + 2 * ring;
            let point = |a: f32, b: f32| -> (Vec3, f32, f32) {
                let (u, v) = (a / FINE as f32, b / FINE as f32);
                let (x, z) = ((x0 as f32 + u) * GROUND_CELL - side, (z0 as f32 + v) * GROUND_CELL - side);
                let (i, j) = ((u.floor().max(0.0) as usize).min(PIECE - 1), (v.floor().max(0.0) as usize).min(PIECE - 1));
                let (fu, fv) = ((u - i as f32).clamp(0.0, 1.0), (v - j as f32).clamp(0.0, 1.0));
                let w = lerp(lerp(at(i, j), at(i + 1, j), fu), lerp(at(i, j + 1), at(i + 1, j + 1), fu), fv);
                let p = Vec3::new(x, terrain.height(x, z), z);
                if w < 0.004 {
                    return (p - Vec3::Y * 0.3, 0.0, 0.0);
                }
                let n = terrain.normal(x, z);
                let (relief, dark) = broken(p, seed);
                let mut out = relief * smoothstep(0.0, 0.5, w) - 0.28 * (1.0 - smoothstep(0.02, 0.3, w));
                // Never over the road
                let room = track.closest(x, z).1 - near;
                out = out.min(room.max(0.0) / n.with_y(0.0).length().max(0.2));
                (p + n * out, w, dark * smoothstep(0.1, 0.5, w))
            };
            let r = ring as i32;
            let mut grid: Vec<(Vec3, f32, f32)> = (-r..=fine as i32 + r).flat_map(|b| (-r..=fine as i32 + r).map(move |a| (a, b))).map(|(a, b)| point(a as f32, b as f32)).collect();
            if winter {
                let lift: Vec<f32> = (0..wide * wide)
                    .map(|k| {
                        let (a, b) = (k % wide, k / wide);
                        if a == 0 || b == 0 || a == wide - 1 || b == wide - 1 {
                            return 0.0;
                        }
                        let n = (grid[k + wide].0 - grid[k - wide].0).cross(grid[k + 1].0 - grid[k - 1].0).normalize_or(Vec3::Y);
                        smoothstep(0.42, 0.78, n.y) * smoothstep(0.02, 0.3, grid[k].1) * (1.0 + 0.5 * fbm(grid[k].0.x / 2.3, grid[k].0.z / 2.3, 17, 2))
                    })
                    .collect();
                for b in 1..wide - 1 {
                    for a in 1..wide - 1 {
                        let k = b * wide + a;
                        let around = (lift[k - 1] + lift[k + 1] + lift[k - wide] + lift[k + wide]) * 0.25;
                        grid[k].0.y += 0.34 * (lift[k] * 0.45 + around * 0.55);
                    }
                }
            }
            let g = |a: usize, b: usize| grid[(b + ring - 1) * wide + a + ring - 1];
            let dress = |s: &mut Shape, p: Vec3, n: Vec3, dark: f32| -> u32 {
                    // Earth and grass on the ledges
                    let patch = fbm(p.x / 4.0, p.z / 4.0, terrain.seed + 61, 2) * 0.16;
                    let green = smoothstep(0.84, 0.97, n.y + patch) * 0.82;
                    let meadow = smoothstep(-0.1, 0.3, fbm(p.x / 21.0, p.z / 21.0, terrain.seed + 31, 2));
                    let soil = smoothstep(0.62, 0.84, n.y + patch) * (1.0 - green) * 0.6;
                    s.vertex(p, n, Vec2::ZERO, Vec4::new(green * (1.0 - meadow), green * meadow, soil, (1.0 - green - soil).max(0.0)) * (1.0 - dark * (1.0 - green * 0.6)))
            };
            for b in 1..=fine + 1 {
                for a in 1..=fine + 1 {
                    let (p, _, dark) = g(a, b);
                    let n = (g(a, b + 1).0 - g(a, b - 1).0).cross(g(a + 1, b).0 - g(a - 1, b).0).normalize_or(Vec3::Y);
                    dress(&mut s, p, n, dark);
                }
            }
            // On a steep wall the points of the grid stand far apart: the long edges get one more in their middle,
            // a true point of the rock, or the blocks would show the triangles they are cut from. The halves that are
            // still long are cut again. Only the edge decides, so that both of its triangles agree.
            // Places are counted in quarters of a cell.
            type Corner = ((usize, usize), u32);
            let mut middles: HashMap<(usize, usize), Option<u32>> = HashMap::default();
            let mut middle = |s: &mut Shape, i: Corner, j: Corner| -> Option<Corner> {
                let at = ((i.0 .0 + j.0 .0) / 2, (i.0 .1 + j.0 .1) / 2);
                // Two places next to each other have nothing between them
                if (i.0 .0 + j.0 .0) % 2 + (i.0 .1 + j.0 .1) % 2 > 0 {
                    return None;
                }
                let id = *middles.entry(at).or_insert_with(|| {
                    if winter || s.vertices[i.1 as usize].pos.distance_squared(s.vertices[j.1 as usize].pos) < LONG * LONG {
                        return None;
                    }
                    let (a, b) = (at.0 as f32 * 0.25, at.1 as f32 * 0.25);
                    let (p, _, dark) = point(a, b);
                    let n = (point(a, b + 0.35).0 - point(a, b - 0.35).0).cross(point(a + 0.35, b).0 - point(a - 0.35, b).0).normalize_or(Vec3::Y);
                    Some(dress(s, p, n, dark))
                });
                id.map(|id| (at, id))
            };
            let line = fine as u32 + 1;
            for b in 0..fine {
                for a in 0..fine {
                    let w = [(a, b), (a + 1, b), (a, b + 1), (a + 1, b + 1)].iter().map(|(i, j)| g(i + 1, j + 1).1).fold(0.0f32, f32::max);
                    if w < 0.004 {
                        continue;
                    }
                    let i = b as u32 * line + a as u32;
                    // The shorter diagonal keeps the edges of the blocks sharp
                    let (p, q, r, t) = (g(a + 1, b + 1).0, g(a + 2, b + 1).0, g(a + 1, b + 2).0, g(a + 2, b + 2).0);
                    let c = [(a * 4, b * 4), (a * 4 + 4, b * 4), (a * 4, b * 4 + 4), (a * 4 + 4, b * 4 + 4)];
                    let id = [i, i + 1, i + line, i + line + 1];
                    let halves = if p.distance_squared(t) < q.distance_squared(r) { [[0, 2, 3], [0, 3, 1]] } else { [[0, 2, 1], [1, 2, 3]] };
                    let mut todo: Vec<[Corner; 3]> = halves.iter().map(|k| k.map(|e| (c[e], id[e]))).collect();
                    while let Some(v) = todo.pop() {
                        let m = [0, 1, 2].map(|e| middle(&mut s, v[e], v[(e + 1) % 3]));
                        match m {
                            [None, None, None] => s.triangle(v[0].1, v[1].1, v[2].1),
                            [Some(x), Some(y), Some(z)] => todo.extend([[v[0], x, z], [x, v[1], y], [z, y, v[2]], [x, y, z]]),
                            _ => {
                                // Turned so that the first edge is cut, and the last one is whole
                                let e = (0..3).find(|&e| m[e].is_some() && m[(e + 2) % 3].is_none()).unwrap_or(0);
                                let (v0, v1, v2) = (v[e], v[(e + 1) % 3], v[(e + 2) % 3]);
                                let Some(x) = m[e] else { continue };
                                match m[(e + 1) % 3] {
                                    Some(y) => todo.extend([[x, v1, y], [v0, x, y], [v0, y, v2]]),
                                    None => todo.extend([[v0, x, v2], [x, v1, v2]]),
                                }
                            }
                        }
                    }
                }
            }
            if !s.indices.is_empty() {
                out.push(s.compact());
            }
        }
        out
    })
}

impl Shape {
    /// Without the points that no triangle uses
    fn compact(self) -> Shape {
        let mut place = vec![u32::MAX; self.vertices.len()];
        let mut out = Shape::default();
        for i in self.indices {
            let to = &mut place[i as usize];
            if *to == u32::MAX {
                *to = out.vertices.len() as u32;
                out.vertices.push(self.vertices[i as usize]);
            }
            out.indices.push(*to);
        }
        out
    }
}

/// Steel crash barrier on posts, along the drop
pub fn barriers(track: &Track) -> Vec<Shape> {
    let steel = hex(0xb9bfc4, METAL);
    let post = hex(0x8f969b, METAL);
    let x0 = track.width() / 2.0 + SHOULDER_WIDTH + 0.12;
    // The W of the rail, from bottom to top: (out of the road, height)
    let profile = [(0.055, 0.42), (0.0, 0.46), (0.0, 0.50), (0.075, 0.565), (0.075, 0.605), (0.0, 0.67), (0.0, 0.71), (0.055, 0.75)];
    let mut out = vec![];
    for c in &track.cliffs {
        // Above the sea there is a wall of stone instead
        if track.coastal(wrap(c.start + c.len * 0.5)) {
            continue;
        }
        let metres = c.len * track.length;
        let steps = (metres / 1.3).ceil() as usize;
        let side = -c.side;
        let mut s = Shape::default();
        for k in 0..steps {
            let (ta, tb) = (wrap(c.start + c.len * k as f32 / steps as f32), wrap(c.start + c.len * (k + 1) as f32 / steps as f32));
            // It rises from the ground at both ends
            let up = |k: usize| smoothstep(0.0, 9.0, (k.min(steps - k)) as f32 * 1.3);
            let p = |t: f32, k: usize, q: (f32, f32)| track.road_point(t, (x0 + q.0 + 0.9 * (1.0 - up(k)).powi(2)) * side) + Vec3::Y * (q.1 - 0.2 - 1.15 * (1.0 - up(k)));
            for q in profile.windows(2) {
                let quad = [p(ta, k, q[0]), p(tb, k + 1, q[0]), p(tb, k + 1, q[1]), p(ta, k, q[1])];
                let uv = [Vec2::ZERO; 4];
                s.face(quad, uv, steel);
                s.face([quad[1], quad[0], quad[3], quad[2]], uv, steel * Vec4::new(0.75, 0.75, 0.75, 1.0));
            }
            if k % 2 == 0 {
                let f = track.frame(ta);
                let foot = track.road_point(ta, (x0 + 0.17 + 0.9 * (1.0 - up(k)).powi(2)) * side) - Vec3::Y * (1.15 * (1.0 - up(k)));
                let t = Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(f.heading.x.atan2(f.heading.z)));
                s.beam(Vec3::new(0.12, 1.5, 0.1), t * at(0.0, -0.22, 0.0), post);
                s.beam(Vec3::new(0.14, 0.2, 0.09), t * at(-0.08 * side, 0.39, 0.0), post);
            }
            if s.vertices.len() > 4000 {
                out.push(std::mem::take(&mut s));
            }
        }
        if !s.is_empty() {
            out.push(s);
        }
    }
    out
}

/// A point of the broken face of a cliff, above a place of the land
fn face(track: &Track, terrain: &Terrain, x: f32, z: f32) -> Vec3 {
    let (p, n) = (Vec3::new(x, terrain.height(x, z), z), terrain.normal(x, z));
    let relief = broken(p, terrain.seed as u32).0 * smoothstep(0.14, 0.3, 1.0 - n.y);
    let room = track.closest(x, z).1 - (track.width() / 2.0 + SHOULDER_WIDTH + 0.45);
    p + n * relief.min(room.max(0.0) / n.with_y(0.0).length().max(0.2))
}

/// Cushions of flowers and grass on the ledges and at the foot of the cliffs: foot, normal, size
pub fn ledges(track: &Track, terrain: &Terrain, seed: u32) -> Vec<(Vec3, f32)> {
    let mut rng = aikart_sim::rng::Rng::new(seed ^ 0x77ab);
    let mut out = vec![];
    // The gorge has its own plants, on its own rock
    let gorge = super::gorge::Gorge::plan(track, terrain);
    for c in &track.cliffs {
        let metres = c.len * track.length;
        let mut s = 6.0;
        while s < metres - 6.0 {
            let t = wrap(c.start + s / track.length);
            let f = track.frame(t);
            for k in 0..8 {
                let away = track.width() / 2.0 + SHOULDER_WIDTH + 0.5 + rng.f() * rng.f() * 6.5;
                let p = f.pos + f.left * c.side * away + f.heading * rng.centered() * 2.0;
                // Small cushions in the cracks, and now and then a real bush that spills over its ledge
                let size = if k == 0 && rng.chance(0.45) { rng.range(0.62, 1.10) } else { rng.range(0.22, 0.55) };
                // On the broken rock itself, and only where it is flat enough to hold a little earth
                let foot = face(track, terrain, p.x, p.z);
                let reach = 0.35;
                let along = face(track, terrain, p.x + reach, p.z) - face(track, terrain, p.x - reach, p.z);
                let across = face(track, terrain, p.x, p.z + reach) - face(track, terrain, p.x, p.z - reach);
                if across.cross(along).normalize_or(Vec3::Y).y > 0.50 && !gorge.as_ref().is_some_and(|g| g.holds(foot.x, foot.z)) {
                    out.push((foot, size));
                }
            }
            s += rng.range(1.0, 2.4);
        }
    }
    brow(track, terrain, &mut rng, &mut out);
    out
}

/// Bushes that hang over the brow of the cliffs above the sea, where the meadow would end on a hard line
fn brow(track: &Track, terrain: &Terrain, rng: &mut aikart_sim::rng::Rng, out: &mut Vec<(Vec3, f32)>) {
    let Some(land) = &track.land else { return };
    let (row, side) = (terrain.segments + 1, terrain.size / 2.0);
    let near = track.width() / 2.0 + SHOULDER_WIDTH + 1.2;
    for iz in 1..terrain.segments {
        for ix in 1..terrain.segments {
            let i = iz * row + ix;
            let d = terrain.distance[i];
            if d < near || d > 130.0 {
                continue;
            }
            let (x, z) = (ix as f32 * GROUND_CELL - side, iz as f32 * GROUND_CELL - side);
            // Meadow here, bare and steep rock one cell lower
            if land.sea_wall(x, z) < 0.05 || terrain.splat[i].w > 0.45 {
                continue;
            }
            let here = terrain.height(x, z);
            let falls = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| {
                let j = (iz as i32 + b) as usize * row + (ix as i32 + a) as usize;
                let low = terrain.height(x + *a as f32 * GROUND_CELL, z + *b as f32 * GROUND_CELL);
                terrain.splat[j].w > 0.45 && here - low > GROUND_CELL * 0.35
            });
            if falls && rng.chance(0.75) {
                let (x, z) = (x + rng.centered() * GROUND_CELL, z + rng.centered() * GROUND_CELL);
                out.push((Vec3::new(x, terrain.height(x, z) - 0.1, z), rng.range(0.7, 1.5)));
            }
        }
    }
}
