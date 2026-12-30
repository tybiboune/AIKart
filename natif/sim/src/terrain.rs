//! The land around the circuit: hills, ridges, lakes, always below the road; ground types per vertex.
use super::noise::{fbm, lerp, smoothstep};
use super::rng::Rng;
use super::track::{Layout, ROAD_LIFT, SHOULDER_WIDTH, Style, TERRAIN_SIZE, Track};
use glam::{Vec3, Vec4};

pub const WATER_LEVEL: f32 = -2.2;
pub const OUTER_Y: f32 = -0.6;
pub const SEGMENTS: usize = 600;
pub const GROUND_CELL: f32 = TERRAIN_SIZE / SEGMENTS as f32;
const HALF: f32 = TERRAIN_SIZE / 2.0;
/// The ground never comes closer than this below the road surface
const ROAD_CLEARANCE: f32 = 1.0;

pub struct Terrain {
    pub seed: i32,
    pub heights: Vec<f32>,
    /// Distance to the centre line of the road
    pub distance: Vec<f32>,
    /// Weights of the ground types: grass, meadow, sand / dirt, rock
    pub splat: Vec<Vec4>,
}

/// Runs `f(row)` for each row on all cores and joins the results in order
pub fn parallel_rows<T: Send>(rows: usize, f: impl Fn(usize) -> Vec<T> + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(rows.max(1));
    let chunk = rows.div_ceil(threads);
    let f = &f;
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..threads)
            .map(|k| s.spawn(move || (k * chunk..((k + 1) * chunk).min(rows)).flat_map(f).collect::<Vec<T>>()))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().expect("terrain worker")).collect()
    })
}

impl Terrain {
    pub fn build(track: &Track) -> Terrain {
        let seed = Rng::phase(track.spec.seed, "terrain").below(100_000) as i32;
        let relief = if track.layout == Layout::Summit {
            0.8
        } else {
            match track.style {
                Style::Mountain => 1.8,
                Style::Hills => 1.25,
                Style::Plain => 1.0,
            }
        };
        let row = SEGMENTS + 1;
        let n = track.samples.len();
        let half_width = track.width() / 2.0;
        let cells = parallel_rows(row, |iz| {
            let z = iz as f32 * GROUND_CELL - HALF;
            (0..row)
                .map(|ix| {
                    let x = ix as f32 * GROUND_CELL - HALF;
                    let (t, distance) = track.closest(x, z);
                    let i = (t * n as f32).round() as usize % n;
                    let base = if track.bridge[i] { track.lower_y[i] } else { track.samples[i].y };
                    let near = base - 0.6 + fbm(x * 0.04, z * 0.04, seed + 1, 2) * 1.2;
                    let blend = smoothstep(half_width + 6.0, half_width + 65.0, distance);
                    let far = if blend > 0.0 { far_height(track, relief, seed, x, z) } else { 0.0 };
                    let mut h = lerp(near, far, blend);
                    let edge = x.abs().max(z.abs());
                    h = lerp(OUTER_Y, h, 1.0 - smoothstep(HALF - 120.0, HALF - 10.0, edge));
                    (h, distance)
                })
                .collect()
        });
        let (mut heights, distance): (Vec<f32>, Vec<f32>) = cells.into_iter().unzip();
        // Hard guarantee: around every point of the road the ground stays below its surface
        let radius = half_width + SHOULDER_WIDTH + GROUND_CELL * 1.5;
        for s in 0..n * 2 {
            let p = track.frame(s as f32 / (n * 2) as f32).pos;
            let limit = p.y - ROAD_CLEARANCE;
            let lo = |v: f32| (((v - radius + HALF) / GROUND_CELL).floor().max(0.0)) as usize;
            let hi = |v: f32| (((v + radius + HALF) / GROUND_CELL).ceil() as usize).min(SEGMENTS);
            for iz in lo(p.z)..=hi(p.z) {
                for ix in lo(p.x)..=hi(p.x) {
                    let (vx, vz) = (ix as f32 * GROUND_CELL - HALF, iz as f32 * GROUND_CELL - HALF);
                    if (vx - p.x).powi(2) + (vz - p.z).powi(2) <= radius * radius {
                        let h = &mut heights[iz * row + ix];
                        *h = h.min(limit);
                    }
                }
            }
        }
        let mut terrain = Terrain { seed, heights, distance, splat: vec![] };
        let splat = parallel_rows(row, |iz| (0..row).map(|ix| terrain.ground_type(ix, iz, half_width)).collect());
        terrain.splat = splat;
        terrain
    }

    fn ground_type(&self, ix: usize, iz: usize, half_width: f32) -> Vec4 {
        let (x, z) = (ix as f32 * GROUND_CELL - HALF, iz as f32 * GROUND_CELL - HALF);
        let i = iz * (SEGMENTS + 1) + ix;
        let h = self.heights[i];
        let seed = self.seed;
        let slope = 1.0 - self.normal_at_vertex(ix, iz).y;
        let rock = (smoothstep(0.12, 0.3, slope) + smoothstep(20.0, 30.0, h) * 0.8).min(1.0);
        let shore = 1.0 - smoothstep(WATER_LEVEL + 0.4, WATER_LEVEL + 2.0, h);
        let dirt = smoothstep(0.45, 0.7, fbm(x / 35.0, z / 35.0, seed + 21, 3)) * 0.85;
        let verge = 1.0 - smoothstep(half_width + 0.5, half_width + 4.0, self.distance[i]);
        let sand = shore.max(dirt).max(verge * 0.75).min(1.0);
        let meadow = smoothstep(-0.15, 0.3, fbm(x / 55.0, z / 55.0, seed + 31, 3));
        let mut left = 1.0 - rock;
        let w_sand = sand * left;
        left -= w_sand;
        let w_meadow = meadow * left;
        left -= w_meadow;
        Vec4::new(left, w_meadow, w_sand, rock)
    }

    pub fn normal_at_vertex(&self, ix: usize, iz: usize) -> Vec3 {
        let at = |x: usize, z: usize| self.heights[z * (SEGMENTS + 1) + x];
        let (x0, x1) = (ix.saturating_sub(1), (ix + 1).min(SEGMENTS));
        let (z0, z1) = (iz.saturating_sub(1), (iz + 1).min(SEGMENTS));
        Vec3::new(
            (at(x0, iz) - at(x1, iz)) / ((x1 - x0) as f32 * GROUND_CELL),
            1.0,
            (at(ix, z0) - at(ix, z1)) / ((z1 - z0) as f32 * GROUND_CELL),
        )
        .normalize()
    }

    fn cell(x: f32, z: f32) -> Option<(usize, usize, f32, f32)> {
        let (fx, fz) = ((x + HALF) / GROUND_CELL, (z + HALF) / GROUND_CELL);
        if fx < 0.0 || fz < 0.0 || fx >= SEGMENTS as f32 || fz >= SEGMENTS as f32 {
            return None;
        }
        Some((fx as usize, fz as usize, fx.fract(), fz.fract()))
    }
    /// Height of the land, on the very triangles that are drawn
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let Some((ix, iz, sx, sz)) = Self::cell(x, z) else { return OUTER_Y };
        let row = SEGMENTS + 1;
        let i = iz * row + ix;
        let (h00, h10) = (self.heights[i], self.heights[i + 1]);
        let (h01, h11) = (self.heights[i + row], self.heights[i + row + 1]);
        // Quads are split along the (1,0)-(0,1) diagonal
        if sx + sz <= 1.0 {
            h00 + (h10 - h00) * sx + (h01 - h00) * sz
        } else {
            h11 + (h01 - h11) * (1.0 - sx) + (h10 - h11) * (1.0 - sz)
        }
    }
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = GROUND_CELL;
        Vec3::new(self.height(x - e, z) - self.height(x + e, z), 2.0 * e, self.height(x, z - e) - self.height(x, z + e))
            .normalize()
    }
    pub fn splat_at(&self, x: f32, z: f32) -> Vec4 {
        match Self::cell(x, z) {
            Some((ix, iz, sx, sz)) => self.splat[(iz + (sz > 0.5) as usize) * (SEGMENTS + 1) + ix + (sx > 0.5) as usize],
            None => Vec4::X,
        }
    }
    /// Height of the ground including the road's embankments
    pub fn ground(&self, track: &Track, x: f32, z: f32) -> f32 {
        let h = self.height(x, z);
        let (t, lateral) = track.locate(x, z);
        match track.embankment(t, lateral.abs() - track.width() / 2.0) {
            Some(b) => h.max(b),
            None => h,
        }
    }
}

fn far_height(track: &Track, relief: f32, seed: i32, x: f32, z: f32) -> f32 {
    let hills = (fbm(x / 140.0, z / 140.0, seed, 4) * 0.5 + 0.5).powf(1.4) * 52.0;
    let ridge = 1.0 - fbm(x / 85.0, z / 85.0, seed + 7, 3).abs();
    let bumps = fbm(x / 25.0, z / 25.0, seed + 3, 3) * 2.5;
    let mut far = (hills + ridge * ridge * 14.0) * relief + bumps - 9.0;
    let lake = smoothstep(0.12, 0.38, fbm(x / 120.0, z / 120.0, seed + 13, 3));
    far = lerp(far, WATER_LEVEL - 5.0, lake * if track.peak.is_some() { 0.3 } else { 1.0 });
    if let Some(p) = track.peak {
        let d2 = (x - p.x).powi(2) + (z - p.z).powi(2);
        far += p.height * (-d2 / (p.sigma * p.sigma)).exp() + bumps * 0.6;
    }
    // Land right by the road level keeps clear of the road itself
    far.max(WATER_LEVEL - 6.0).min(p_limit(track))
}
fn p_limit(track: &Track) -> f32 {
    if track.style == Style::Mountain { 160.0 } else { 90.0 + ROAD_LIFT }
}
