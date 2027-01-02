//! The land around the circuit: hills, ridges, lakes, always below the road; ground types per vertex.
use super::noise::{fbm, lerp, smoothstep};
use super::rng::Rng;
use super::track::{Layout, ROAD_LIFT, SHOULDER_WIDTH, STREET_DROP, STREET_REACH, Style, TERRAIN_SIZE, Track, wrap};
use glam::{Vec3, Vec4};

pub const WATER_LEVEL: f32 = -2.2;
pub const OUTER_Y: f32 = -0.6;
pub const GROUND_CELL: f32 = TERRAIN_SIZE / 600.0;
/// The ground never comes closer than this below the road surface
const ROAD_CLEARANCE: f32 = 1.0;

pub struct Terrain {
    pub seed: i32,
    /// Side of the square, in metres and in cells
    pub size: f32,
    pub segments: usize,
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
        let size = track.size();
        let segments = (size / GROUND_CELL).round() as usize;
        let half = size / 2.0;
        let row = segments + 1;
        let n = track.samples.len();
        let half_width = track.width() / 2.0;
        let cells = parallel_rows(row, |iz| {
            let z = iz as f32 * GROUND_CELL - half;
            (0..row)
                .map(|ix| {
                    let x = ix as f32 * GROUND_CELL - half;
                    let (t, distance) = track.closest(x, z);
                    let i = (t * n as f32).round() as usize % n;
                    let base = if track.bridge[i] { track.lower_y[i] } else { track.samples[i].y };
                    let base = track.land.as_ref().and_then(|_| track.level_around(x, z)).unwrap_or(base);
                    let near = base - 0.6 + fbm(x * 0.04, z * 0.04, seed + 1, 2) * 1.2;
                    // On the corniche the bank drops straight into the sea
                    let ledge = track.land.as_ref().map_or(0.0, |l| if distance < 70.0 && l.at_sea(x, z) { l.corniche_at(x, z) } else { 0.0 });
                    let blend = smoothstep(half_width + lerp(6.0, 2.6, ledge), half_width + lerp(65.0, 10.5, ledge), distance);
                    let far = match &track.land {
                        _ if blend <= 0.0 => 0.0,
                        Some(land) => land.height(x, z),
                        None => scened(track, far_height(track, relief, seed, x, z), distance, seed, x, z),
                    };
                    let mut h = lerp(near, far, blend);
                    if let Some(land) = &track.land {
                        let clear = smoothstep(half_width + 7.0, half_width + 24.0, distance);
                        if clear > 0.0 {
                            h += land.crags(x, z, h) * clear;
                        }
                    }
                    if !track.streets.is_empty() && distance < STREET_REACH + 18.0 {
                        // The village stands level with its street
                        if let Some([level, street, _]) = track.around(x, z).filter(|a| a[1] > 0.0) {
                            let own = track.frame(track.locate(x, z).0).pos.y;
                            let shared = lerp(own, level + ROAD_LIFT, smoothstep(9.0, 22.0, distance));
                            let wanted = shared - STREET_DROP + fbm(x * 0.06, z * 0.06, seed + 9, 2) * 0.5 * smoothstep(10.0, 24.0, distance);
                            // On the harbour side the quay ends at the water
                            let quay = 1.0 - ledge * smoothstep(half_width + 4.5, half_width + 8.0, distance);
                            h = lerp(h, wanted, quay * street * (1.0 - smoothstep(STREET_REACH * 0.7, STREET_REACH + 18.0, distance)));
                        }
                    }
                    if !track.cliffs.is_empty() && distance < 64.0 {
                        // The wall of rock that the road is cut into, then the shoulder of the mountain above it
                        if let Some([_, _, rock]) = track.around(x, z).filter(|a| a[2] > 0.0) {
                            let foot = distance - half_width - SHOULDER_WIDTH - 0.8;
                            if foot > 0.0 {
                                let tall = 9.0 + fbm(x / 31.0, z / 31.0, seed + 17, 3) * 9.0;
                                let wall = tall * (1.0 - (-foot / 2.6).exp()) + smoothstep(4.0, 34.0, foot) * (8.0 + fbm(x / 47.0, z / 47.0, seed + 18, 3) * 14.0);
                                let own = track.frame(track.locate(x, z).0).pos.y;
                                let fade = rock * (1.0 - smoothstep(26.0, 50.0, foot));
                                h = h.max(lerp(h, own + wall, fade));
                            }
                        }
                    }
                    let edge = x.abs().max(z.abs());
                    h = h.max(tunnel_hill(track, t, distance, x, z).unwrap_or(h));
                    let outer = track.land.as_ref().map_or(OUTER_Y, |l| l.outer(x, z));
                    h = lerp(outer, h, 1.0 - smoothstep(half - 120.0, half - 10.0, edge));
                    (h, distance)
                })
                .collect()
        });
        let (mut heights, distance): (Vec<f32>, Vec<f32>) = cells.into_iter().unzip();
        // Hard guarantee: around every point of the road the ground stays below its surface
        let radius = half_width + SHOULDER_WIDTH + GROUND_CELL * 1.5;
        for s in 0..n * 2 {
            let t = s as f32 / (n * 2) as f32;
            let p = track.frame(t).pos;
            let street = track.street_level(t);
            if street >= 0.999 {
                continue;
            }
            let limit = p.y - lerp(ROAD_CLEARANCE, STREET_DROP, street);
            let (rock, side) = track.cliff(t);
            let left = track.frame(t).left;
            let lo = |v: f32| (((v - radius + half) / GROUND_CELL).floor().max(0.0)) as usize;
            let hi = |v: f32| (((v + radius + half) / GROUND_CELL).ceil() as usize).min(segments);
            for iz in lo(p.z)..=hi(p.z) {
                for ix in lo(p.x)..=hi(p.x) {
                    let (vx, vz) = (ix as f32 * GROUND_CELL - half, iz as f32 * GROUND_CELL - half);
                    // The foot of a cliff comes closer
                    let beside = ((vx - p.x) * left.x + (vz - p.z) * left.z) * side;
                    if rock > 0.0 && beside > half_width + SHOULDER_WIDTH + 0.8 {
                        continue;
                    }
                    if (vx - p.x).powi(2) + (vz - p.z).powi(2) <= radius * radius {
                        let h = &mut heights[iz * row + ix];
                        *h = h.min(limit);
                    }
                }
            }
        }
        let mut terrain = Terrain { seed, size, segments, heights, distance, splat: vec![] };
        let splat = parallel_rows(row, |iz| (0..row).map(|ix| terrain.ground_type(ix, iz, half_width)).collect());
        terrain.splat = splat;
        terrain
    }

    /// Grades the land along a line of points (railway, lane): cut where it stands above, raised where it lies below,
    /// on `flat` metres each side, then sloping. `cut` and `fill` tell which of the two is done at each point.
    /// The surroundings of the road are left alone.
    pub fn grade(&mut self, track: &Track, line: &[(Vec3, bool, bool)], flat: f32) {
        const REACH: f32 = 17.0;
        let row = self.segments + 1;
        let keep = track.width() / 2.0 + SHOULDER_WIDTH + 9.0;
        // Nearest point of the line for each vertex around it
        let mut near: std::collections::HashMap<usize, (f32, usize)> = Default::default();
        let index = |v: f32| (v + self.size / 2.0) / GROUND_CELL;
        for (k, (p, ..)) in line.iter().enumerate() {
            let span = |v: f32| (index(v - REACH).ceil().max(0.0) as usize, (index(v + REACH).floor().max(0.0) as usize).min(self.segments));
            let ((x0, x1), (z0, z1)) = (span(p.x), span(p.z));
            for iz in z0..=z1 {
                for ix in x0..=x1 {
                    let (x, z) = (ix as f32 * GROUND_CELL - self.size / 2.0, iz as f32 * GROUND_CELL - self.size / 2.0);
                    let d = (x - p.x).hypot(z - p.z);
                    if d > REACH {
                        continue;
                    }
                    let e = near.entry(iz * row + ix).or_insert((d, k));
                    if d < e.0 {
                        *e = (d, k);
                    }
                }
            }
        }
        let mut touched = vec![];
        for (i, (d, k)) in near {
            let (p, cut, fill) = line[k];
            let out = (d - flat).max(0.0);
            let away = smoothstep(keep, keep + 6.0, self.distance[i]);
            let old = self.heights[i];
            let mut h = old;
            if cut {
                h = h.min(p.y + out * 0.95);
            }
            if fill {
                h = h.max(p.y - out * 0.62);
            }
            if h != old && away > 0.0 {
                self.heights[i] = lerp(old, h, away);
                touched.push(i);
            }
        }
        let half_width = track.width() / 2.0;
        for i in touched {
            self.splat[i] = self.ground_type(i % row, i / row, half_width);
        }
    }

    fn ground_type(&self, ix: usize, iz: usize, half_width: f32) -> Vec4 {
        let (x, z) = (ix as f32 * GROUND_CELL - self.size / 2.0, iz as f32 * GROUND_CELL - self.size / 2.0);
        let i = iz * (self.segments + 1) + ix;
        let h = self.heights[i];
        let seed = self.seed;
        let slope = 1.0 - self.normal_at_vertex(ix, iz).y;
        // Steep slopes are bare, and patches of the heights
        let bare = h + fbm(x / 48.0, z / 48.0, seed + 27, 3) * 34.0;
        let rock = (smoothstep(0.12, 0.3, slope) + smoothstep(40.0, 58.0, bare) * smoothstep(0.004, 0.05, slope) * 0.9).min(1.0);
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
        let at = |x: usize, z: usize| self.heights[z * (self.segments + 1) + x];
        let (x0, x1) = (ix.saturating_sub(1), (ix + 1).min(self.segments));
        let (z0, z1) = (iz.saturating_sub(1), (iz + 1).min(self.segments));
        Vec3::new(
            (at(x0, iz) - at(x1, iz)) / ((x1 - x0) as f32 * GROUND_CELL),
            1.0,
            (at(ix, z0) - at(ix, z1)) / ((z1 - z0) as f32 * GROUND_CELL),
        )
        .normalize()
    }

    fn cell(&self, x: f32, z: f32) -> Option<(usize, usize, f32, f32)> {
        let (fx, fz) = ((x + self.size / 2.0) / GROUND_CELL, (z + self.size / 2.0) / GROUND_CELL);
        if fx < 0.0 || fz < 0.0 || fx >= self.segments as f32 || fz >= self.segments as f32 {
            return None;
        }
        Some((fx as usize, fz as usize, fx.fract(), fz.fract()))
    }
    /// Height of the land, on the very triangles that are drawn
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let Some((ix, iz, sx, sz)) = self.cell(x, z) else { return OUTER_Y };
        let row = self.segments + 1;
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
        match self.cell(x, z) {
            Some((ix, iz, sx, sz)) => self.splat[(iz + (sz > 0.5) as usize) * (self.segments + 1) + ix + (sx > 0.5) as usize],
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

/// Height of the shoulders of the hill that a tunnel goes through: they carry on the mound laid over its vault
fn tunnel_hill(track: &Track, t: f32, distance: f32, x: f32, z: f32) -> Option<f32> {
    if !(8.8..46.0).contains(&distance) {
        return None;
    }
    let tunnel = track.tunnels.iter().find(|u| wrap(t - u.start) <= u.len)?;
    let along = wrap(t - tunnel.start);
    let into = along.min(tunnel.len - along) * track.length;
    // Clear of the roads in the open
    let n = track.samples.len();
    let open = (0..n)
        .filter(|&i| !track.in_tunnel(i as f32 / n as f32))
        .map(|i| (track.samples[i].x - x).hypot(track.samples[i].z - z))
        .fold(f32::MAX, f32::min);
    let there = smoothstep(3.0, 16.0, into) * smoothstep(10.0, 27.0, open);
    let road = track.frame(t).pos.y;
    let bumps = fbm(x / 17.0, z / 17.0, 71, 2) * 1.4;
    (there > 0.0).then(|| road + lerp(-5.0, lerp(-4.0, 6.3 + bumps, smoothstep(46.0, 9.0, distance)), there))
}

/// The relief makes room for the scenes along the road: wide gentle land where it is open, crags where it is rocky
fn scened(track: &Track, far: f32, distance: f32, seed: i32, x: f32, z: f32) -> f32 {
    let s = track.scenery.at(x, z);
    let near = smoothstep(250.0, 120.0, distance);
    // Long swells, lower than the road, that let the eye go far
    let swell = s.level - 1.8 + fbm(x / 95.0, z / 95.0, seed + 23, 2) * 5.5 + fbm(x / 34.0, z / 34.0, seed + 24, 2) * 1.3;
    let mut h = lerp(far, swell.max(WATER_LEVEL + 1.4), s.open * (1.0 - s.rock) * near * 0.88);
    // Slabs of rock that come out of the slope in steps, steep on one side
    let rock = s.rock * smoothstep(13.0, 27.0, distance) * smoothstep(150.0, 85.0, distance);
    if rock > 0.0 {
        let k = fbm(x / 31.0, z / 31.0, seed + 25, 3) + fbm(x / 9.0, z / 9.0, seed + 26, 2) * 0.16;
        h += rock * (smoothstep(0.02, 0.10, k) * 3.6 + smoothstep(0.17, 0.24, k) * 4.2 + smoothstep(0.31, 0.37, k) * 4.6);
    }
    h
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
