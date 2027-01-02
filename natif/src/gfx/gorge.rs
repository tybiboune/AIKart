//! The gorge: on the longest cliff of a circuit the road runs between two walls of rock, under a rope bridge,
//! past a waterfall, then through a natural arch. The rock is carved out of a field of distances, which allows
//! the overhangs that the land, a simple map of heights, cannot have. Nothing here touches the race:
//! every stone stands behind the limits that already hold the karts in.

use super::feet::Perch;
use super::masonry::*;
use super::shape::Shape;
use super::{Level, Library};
use crate::game::Race;
use aikart_sim::noise::{fbm, lerp, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{parallel_rows, Terrain, GROUND_CELL};
use aikart_sim::track::{wrap, Track, SHOULDER_WIDTH};
use bevy::camera::visibility::VisibilityRange;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

/// Metres of road between the walls, and the places along them of the bridge, the waterfall and the arch
const LONG: f32 = 66.0;
const BRIDGE: f32 = 39.0;
const FALL: f32 = 28.0;
const ARCH: f32 = 52.0;
/// Height of the opening of the arch, and of the walkway of the bridge
const CROWN: f32 = 7.9;
const WALKWAY: f32 = 11.2;
/// Side of a cell of the field, in metres
const CELL: f32 = 0.42;
/// The line is known this far beyond both ends
const BEYOND: f32 = 14.0;

const SHADER: &str = "embedded://aikart/gfx/shaders/fall.wesl";

/// Falling water, its pool and its mist
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct FallMaterial {
    /// x: frozen
    #[uniform(0)]
    pub settings: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub water: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    pub noise: Handle<Image>,
}
impl Material for FallMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Where the gorge stands, and the road inside it
#[derive(Clone, Debug)]
pub struct Gorge {
    /// Place of its beginning along the circuit
    pub start: f32,
    /// A point of the road every metre, and the direction towards the mountain
    pub line: Vec<(Vec3, Vec3)>,
    /// How high the mountain stands behind the near wall, every metre
    shoulder: Vec<f32>,
    /// From the middle of the road to the foot of the rock
    pub inner: f32,
    seed: i32,
}

/// The largest of several values, with rounded edges
fn join(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + h * h * k * 0.25
}
fn merge(a: f32, b: f32, k: f32) -> f32 {
    -join(-a, -b, k)
}
/// Takes away the stones that hold on to nothing: only what can be reached from the ground, below `floor`, is kept
fn settle(field: &mut [f32], nx: usize, ny: usize, floor: usize) {
    let mut held = vec![false; field.len()];
    let mut todo: Vec<usize> = (0..field.len()).filter(|i| i % ny < floor && field[*i] < 0.0).collect();
    todo.iter().for_each(|i| held[*i] = true);
    while let Some(i) = todo.pop() {
        let (y, x) = (i % ny, i / ny % nx);
        let next = [(y > 0, i.wrapping_sub(1)), (y + 1 < ny, i + 1), (x > 0, i.wrapping_sub(ny)), (x + 1 < nx, i + ny), (true, i.wrapping_sub(nx * ny)), (true, i + nx * ny)];
        for (inside, j) in next {
            if inside && j < field.len() && !held[j] && field[j] < 0.0 {
                held[j] = true;
                todo.push(j);
            }
        }
    }
    field.iter_mut().zip(held).filter(|(v, held)| **v < 0.0 && !held).for_each(|(v, _)| *v = 0.2);
}

impl Gorge {
    /// On the cliff from which its arch is best seen, far from the sea, the tunnels and the other stretches of road
    pub fn plan(track: &Track, terrain: &Terrain) -> Option<Gorge> {
        if track.arena {
            return None;
        }
        let inner = track.width() / 2.0 + SHOULDER_WIDTH + 0.55;
        let mut best: Option<(f32, Gorge)> = None;
        for c in track.cliffs.iter().filter(|c| c.len * track.length > LONG + 4.0) {
            let spare = c.len * track.length - LONG;
            for part in 0..=8 {
                let start = wrap(c.start + spare * part as f32 / 8.0 / track.length);
                let at = |u: f32| wrap(start + u / track.length);
                // A driver who enters it looks at the arch: the road must lead the eye there
                let straight: f32 = [-10.0, 2.0, 14.0].map(|u| (track.frame(at(ARCH)).pos - track.frame(at(u)).pos).with_y(0.0).normalize_or(Vec3::Z).dot(track.frame(at(u)).heading)).iter().sum();
                if best.as_ref().is_some_and(|b| b.0 >= straight) {
                    continue;
                }
                let free = (0..=(LONG / 4.0) as usize).all(|k| {
                    let t = at(k as f32 * 4.0);
                    let p = [-1.0, 1.0].map(|side| track.road_point(t, side * (inner + 11.0)));
                    !track.coastal(t) && !track.walled(t) && p.iter().all(|p| track.closest(p.x, p.z).1 > inner + 7.0)
                });
                if !free {
                    continue;
                }
                let count = (LONG + BEYOND * 2.0) as usize;
                let line: Vec<(Vec3, Vec3)> = (0..=count)
                    .map(|k| {
                        let f = track.frame(at(k as f32 - BEYOND));
                        (f.pos, f.left * c.side)
                    })
                    .collect();
                let shoulder = line
                    .iter()
                    .map(|(p, out)| {
                        let q = *p + *out * (inner + 11.0);
                        (terrain.height(q.x, q.z) - p.y).clamp(10.0, 17.5)
                    })
                    .collect();
                best = Some((straight, Gorge { start, line, shoulder, inner, seed: terrain.seed + 131 }));
            }
        }
        best.map(|b| b.1)
    }

    /// Metres along the gorge, metres away from the middle of the road (positive towards the mountain), height of the road
    fn place(&self, x: f32, z: f32) -> (f32, f32, f32) {
        let q = Vec3::new(x, 0.0, z);
        let near = |k: usize| (self.line[k].0.with_y(0.0) - q).length_squared();
        let k = (0..self.line.len()).min_by(|a, b| near(*a).total_cmp(&near(*b))).unwrap_or(0);
        let ahead = (self.line[(k + 1).min(self.line.len() - 1)].0 - self.line[k.max(1) - 1].0).with_y(0.0).normalize_or(Vec3::Z);
        let along = (q - self.line[k].0.with_y(0.0)).dot(ahead).clamp(-1.0, 1.0);
        let u = (k as f32 + along).clamp(0.0, self.line.len() as f32 - 1.0);
        let (p, out, _) = self.on(u - BEYOND);
        (u - BEYOND, (q - p.with_y(0.0)).dot(out), p.y)
    }
    /// The road at `u` metres, the direction of the mountain, the height of the mountain
    fn on(&self, u: f32) -> (Vec3, Vec3, f32) {
        let x = (u + BEYOND).clamp(0.0, self.line.len() as f32 - 1.001);
        let (k, f) = (x as usize, x.fract());
        let (a, b) = (self.line[k], self.line[k + 1]);
        (a.0.lerp(b.0, f), a.1.lerp(b.1, f).normalize_or(Vec3::X), lerp(self.shoulder[k], self.shoulder[k + 1], f))
    }
    fn at(&self, u: f32, d: f32, y: f32) -> Vec3 {
        let (p, out, _) = self.on(u);
        p + out * d + Vec3::Y * y
    }
    /// Whether a place belongs to the gorge: nothing else is built or planted there
    pub fn holds(&self, x: f32, z: f32) -> bool {
        let near = self.line[self.line.len() / 2].0;
        if (near.x - x).hypot(near.z - z) > LONG {
            return false;
        }
        let (u, d, _) = self.place(x, z);
        (-1.0..LONG + 1.0).contains(&u) && d > -(self.inner + 11.0) && d < self.inner + 9.0
    }
    /// Discs that the trees leave free
    pub fn clear(&self) -> Vec<(Vec2, f32)> {
        (0..=(LONG / 4.0) as usize).flat_map(|k| [-1.0, 1.0].map(|s| (self.at(k as f32 * 4.0, s * (self.inner + 4.5), 0.0).xz(), 6.0))).collect()
    }
    /// The land gives way to the rock of the gorge, which stands in front of it
    pub fn carve(&self, track: &Track, terrain: &mut Terrain) {
        let row = terrain.segments + 1;
        let half = terrain.size / 2.0;
        let middle = self.at(LONG / 2.0, self.inner, 0.0);
        let reach = (LONG * 0.62 / GROUND_CELL) as i32;
        let (cx, cz) = (((middle.x + half) / GROUND_CELL) as i32, ((middle.z + half) / GROUND_CELL) as i32);
        for iz in cz - reach..=cz + reach {
            for ix in cx - reach..=cx + reach {
                if iz < 0 || ix < 0 || iz as usize >= row || ix as usize >= row {
                    continue;
                }
                let (u, d, y) = self.place(ix as f32 * GROUND_CELL - half, iz as f32 * GROUND_CELL - half);
                if u > 2.0 && u < LONG - 2.0 && d > track.width() / 2.0 && d < self.inner + 6.0 {
                    let much = smoothstep(4.0, 11.0, u.min(LONG - u));
                    let h = &mut terrain.heights[iz as usize * row + ix as usize];
                    *h = lerp(*h, h.min(y - 1.3), much);
                }
            }
        }
    }

    /// How far the niche of the waterfall is hollowed out: in steps, down which the water leaps
    fn niche(&self, u: f32, y: f32) -> f32 {
        let wide = 4.5 + 0.9 * fbm(y / 3.0, 3.0, self.seed + 5, 2);
        let open = smoothstep(wide + 1.5, wide - 0.9, (u - FALL).abs());
        let step = |at: f32| smoothstep(at - 0.35, at + 0.35, y + 0.9 * fbm(u / 2.2, 1.0, self.seed + 6, 2));
        // The wall draws back before it, so that it is seen from the entrance
        let bay = smoothstep(5.0, 15.0, u) * smoothstep(FALL + 3.0, FALL - 2.0, u) * 1.7;
        bay.max(open * (2.0 + 0.8 * step(2.1) + 0.9 * step(5.0)))
    }
    /// Distance to the rock, negative inside, before it is broken into blocks
    fn smooth(&self, u: f32, d: f32, y: f32) -> f32 {
        let seed = self.seed;
        let ends = smoothstep(0.0, 13.0, u.min(LONG - u));
        let bulge = fbm(u / 8.5, y / 7.0 + d.signum() * 9.0, seed, 2);
        let wander = fbm(u / 15.0, d.signum() * 4.0, seed + 1, 2);
        // The wall on the side of the valley: towers of unequal height, the tallest where they carry the bridge and the arch
        let q = -d;
        let carries = smoothstep(7.5, 4.0, (u - BRIDGE).abs()).max(smoothstep(8.5, 5.0, (u - ARCH).abs()));
        let tall = lerp(5.6 + 7.0 * fbm(u / 9.0, 2.0, seed + 2, 2), 14.2 + 2.2 * wander, carries) * ends - 10.0 * (1.0 - ends);
        let face = self.inner + 0.75 + bulge * 1.5 + y.max(0.0) * 0.07 + (1.0 - ends) * 3.0;
        let back = self.inner + 7.2 + wander * 3.0 - y.max(0.0) * 0.14 + (-y).max(0.0) * 0.5;
        let valley = join(join(face - q, q - back, 1.6), y - tall, 1.8);
        // The wall of the mountain, which merges with its slope
        let (_, _, shoulder) = self.on(u);
        let lip = 1.3 * smoothstep(3.6, 2.1, (u - FALL).abs());
        let tall = (shoulder + 0.7 + 1.6 * wander - lip) * lerp(0.35, 1.0, ends);
        let face = self.inner + 0.75 + bulge * 1.5 + y.max(0.0) * 0.08 + (1.0 - ends) * 2.4 + self.niche(u, y);
        let mountain = join(join(face - d, d - self.inner - 14.0, 1.0), y - tall, 1.6);
        let mut rock = valley.min(mountain);
        // The arch: thicker at its feet, a little askew
        let away = u - ARCH - d * 0.10 - 1.1 * fbm(d / 7.0, y / 8.0, seed + 3, 2);
        if away.abs() < 9.0 {
            let over = d.abs() / self.inner;
            let thick = 2.7 + 1.5 * over * over + 0.8 * bulge;
            let open = (Vec2::new(d / (self.inner + 0.45), (y.max(0.0) + 0.5 * wander) / CROWN).length() - 1.0) * self.inner;
            let top = 10.9 + 0.055 * d * d + 1.5 * fbm(d / 5.0, 7.0, seed + 4, 2);
            let arch = join(join(away.abs() - thick, -open, 0.9), y - top, 1.4).max(d.abs() - self.inner - 6.0);
            rock = merge(rock, arch, 2.0);
        }
        // Boulders around the basin
        for (k, (du, out, r)) in [(-4.3, 0.55, 1.05), (-2.7, 0.25, 0.62), (-1.2, 0.30, 0.50), (0.9, 0.20, 0.58), (2.5, 0.35, 0.78), (4.2, 0.65, 1.15), (-1.9, 2.1, 0.7), (1.6, 2.3, 0.85)].into_iter().enumerate() {
            let to = Vec3::new(u - FALL - du, (y + 0.35) * 1.25, d - self.inner - out);
            rock = merge(rock, to.length() - r - 0.1 * (k as f32 * 2.4 + u * 1.7).sin(), 0.35);
        }
        rock
    }
    /// Distance to the rock, and how deep in a joint
    fn rock(&self, p: Vec3, u: f32, d: f32, road: f32) -> (f32, f32) {
        let y = p.y - road;
        let mut f = self.smooth(u, d, y);
        let mut dark = 0.0;
        if f.abs() < 2.6 {
            let (relief, joint) = super::rock::broken(p, self.seed as u32);
            // The small stones of the basin keep their shape
            let much = lerp(0.18, 0.66, smoothstep(0.6, 2.4, y)).max(0.66 * smoothstep(4.5, 7.0, (u - FALL).abs()));
            f -= (relief - 0.45) * much;
            dark = joint;
        }
        // Nothing ever comes over the road, nor under the height of the arch
        let way = (Vec2::new(d / (self.inner - 0.05), y.max(0.0) / (CROWN - 0.5)).length() - 1.0) * self.inner;
        if -way > f { (-way, dark * 0.4) } else { (f, dark) }
    }
    fn solid(&self, p: Vec3) -> bool {
        let (u, d, road) = self.place(p.x, p.z);
        self.rock(p, u, d, road).0 < 0.0
    }

    /// The whole of it: the rock, what grows on it, the water
    pub fn build(&self, terrain: &Terrain, winter: bool) -> Built {
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for u in 0..=(LONG as usize) {
            for d in [-(self.inner + 11.0), self.inner + 15.0] {
                let p = self.at(u as f32, d, 0.0);
                low = low.min(p - Vec3::Y * 13.0);
                high = high.max(p + Vec3::Y * 21.0);
            }
        }
        let size = ((high - low) / CELL).ceil().as_uvec3() + 1;
        let (nx, ny, nz) = (size.x as usize, size.y as usize, size.z as usize);
        let mut field: Vec<f32> = parallel_rows(nz, |z| {
            let mut out = Vec::with_capacity(nx * ny);
            for x in 0..nx {
                let (px, pz) = (low.x + x as f32 * CELL, low.z + z as f32 * CELL);
                let (u, d, road) = self.place(px, pz);
                let outside = !(-3.0..LONG + 3.0).contains(&u) || d < -(self.inner + 11.0) || d > self.inner + 15.0;
                for y in 0..ny {
                    out.push(if outside { 1.0 } else { self.rock(Vec3::new(px, low.y + y as f32 * CELL, pz), u, d, road).0 });
                }
            }
            out
        });
        settle(&mut field, nx, ny, (18.0 / CELL) as usize);
        let value = |x: usize, y: usize, z: usize| field[(z * nx + x) * ny + y];
        // One point per cell that the surface crosses, in the middle of its crossings
        let cells = |x: usize, y: usize, z: usize| (z * nx + x) * ny + y;
        let mut point = vec![u32::MAX; nx * ny * nz];
        let mut points: Vec<Vec3> = vec![];
        for z in 0..nz - 1 {
            for x in 0..nx - 1 {
                for y in 0..ny - 1 {
                    let v: [f32; 8] = std::array::from_fn(|k| value(x + (k & 1), y + (k >> 1 & 1), z + (k >> 2)));
                    let inside = v.iter().filter(|v| **v < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                    for a in 0..8usize {
                        for axis in [1usize, 2, 4] {
                            let b = a | axis;
                            if b != a && (v[a] < 0.0) != (v[b] < 0.0) {
                                let corner = |k: usize| Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32);
                                sum += corner(a).lerp(corner(b), v[a] / (v[a] - v[b]));
                                count += 1.0;
                            }
                        }
                    }
                    point[cells(x, y, z)] = points.len() as u32;
                    points.push(low + (Vec3::new(x as f32, y as f32, z as f32) + sum / count) * CELL);
                }
            }
        }
        // What the land hides is not drawn
        let hidden: Vec<bool> = points.iter().map(|p| p.y < terrain.height(p.x, p.z) - 0.7).collect();
        let mut quads: Vec<[u32; 4]> = vec![];
        for z in 1..nz - 1 {
            for x in 1..nx - 1 {
                for y in 1..ny - 1 {
                    let here = value(x, y, z) < 0.0;
                    for (axis, next) in [(0, value(x + 1, y, z)), (1, value(x, y + 1, z)), (2, value(x, y, z + 1))] {
                        if here == (next < 0.0) {
                            continue;
                        }
                        let q = match axis {
                            0 => [cells(x, y - 1, z - 1), cells(x, y, z - 1), cells(x, y, z), cells(x, y - 1, z)],
                            1 => [cells(x - 1, y, z - 1), cells(x - 1, y, z), cells(x, y, z), cells(x, y, z - 1)],
                            _ => [cells(x - 1, y - 1, z), cells(x, y - 1, z), cells(x, y, z), cells(x - 1, y, z)],
                        }
                        .map(|c| point[c]);
                        if q.contains(&u32::MAX) || q.iter().all(|k| hidden[*k as usize]) {
                            continue;
                        }
                        quads.push(if here { q } else { [q[3], q[2], q[1], q[0]] });
                    }
                }
            }
        }
        let mut normals = vec![Vec3::ZERO; points.len()];
        for q in &quads {
            let p = q.map(|k| points[k as usize]);
            let n = (p[2] - p[0]).cross(p[3] - p[1]);
            q.iter().for_each(|k| normals[*k as usize] += n);
        }
        normals.iter_mut().for_each(|n| *n = n.normalize_or(Vec3::Y));

        let places: Vec<(f32, f32, f32)> = points.iter().map(|p| self.place(p.x, p.z)).collect();
        let colour = |k: usize| {
            let (p, n, (u, d, road)) = (points[k], normals[k], places[k]);
            let dark = self.rock(p, u, d, road).1;
            let patch = fbm(p.x / 3.0, p.z / 3.0, self.seed + 21, 2) * 0.26;
            let green = smoothstep(0.66, 0.88, n.y + patch) * 0.94;
            let soil = smoothstep(0.46, 0.66, n.y + patch) * (1.0 - green) * 0.55;
            // The spray keeps the stone dark around the water
            let damp = smoothstep(7.5, 3.0, (u - FALL).abs() + (p.y - road) * 0.10) * smoothstep(-2.0, 2.0, d);
            Vec4::new(green * 0.7, green * 0.3, soil, (1.0 - green - soil).max(0.0)) * (1.0 - 0.85 * dark * (1.0 - green * 0.6)) * (1.0 - 0.42 * damp)
        };
        // In four pieces along the road
        let mut rock = vec![];
        for piece in 0..4 {
            let mut s = Shape::default();
            let mut moved = vec![u32::MAX; points.len()];
            for q in &quads {
                if ((places[q[0] as usize].0 / LONG * 4.0) as i32).clamp(0, 3) != piece {
                    continue;
                }
                let ids = q.map(|k| {
                    let to = &mut moved[k as usize];
                    if *to == u32::MAX {
                        *to = s.vertex(points[k as usize], normals[k as usize], Vec2::ZERO, colour(k as usize));
                    }
                    *to
                });
                let p = q.map(|k| points[k as usize]);
                if p[0].distance_squared(p[2]) < p[1].distance_squared(p[3]) {
                    s.triangle(ids[0], ids[1], ids[2]);
                    s.triangle(ids[0], ids[2], ids[3]);
                } else {
                    s.triangle(ids[0], ids[1], ids[3]);
                    s.triangle(ids[1], ids[2], ids[3]);
                }
            }
            if !s.is_empty() {
                rock.push(s);
            }
        }

        let mut built = Built { rock, ..default() };
        if !winter && !points.is_empty() {
            self.plant(&points, &normals, &hidden, &places, &mut built);
        }
        built.bridge = self.bridge();
        built.water = self.water(winter);
        built
    }

    /// Ferns in the spray, moss and creepers that hang from the edges, bushes on every ledge
    fn plant(&self, points: &[Vec3], normals: &[Vec3], hidden: &[bool], places: &[(f32, f32, f32)], built: &mut Built) {
        let mut rng = Rng::new(self.seed as u32 ^ 0x6e1f);
        let mut plants: Vec<(f32, (Vec3, Vec3, f32, Perch))> = vec![];
        for _ in 0..30_000 {
            if plants.len() > 900 {
                break;
            }
            let k = rng.below(points.len());
            let (p, n, (u, d, road)) = (points[k], normals[k], places[k]);
            let y = p.y - road;
            if hidden[k] || y < 0.1 || y < 1.6 && d.abs() < self.inner + 0.4 {
                continue;
            }
            // What turns its back to the road is seldom seen
            let (here, out_of, _) = self.on(u);
            let towards = n.dot(here + Vec3::Y * 2.0 - p);
            if towards < 0.0 && n.y < 0.6 {
                continue;
            }
            let wet = (u - FALL).abs() < 7.0 && d > 0.0;
            let falls = (u - FALL).abs() < 3.1 && d > 0.0;
            let out = n.with_y(0.0).normalize_or(-out_of * d.signum());
            if falls {
                continue;
            } else if n.y > 0.62 {
                if rng.chance(0.34) {
                    // Full on the brow, where there is earth, small on the ledges
                    built.bushes.push((p - Vec3::Y * 0.10, if y > 9.0 { rng.range(0.6, 1.3) } else { rng.range(0.30, 0.62) }));
                } else {
                    let sort = if wet || rng.chance(0.55) { Perch::Fern } else { Perch::Sun };
                    plants.push((u, (p, out, rng.range(0.7, 1.5), sort)));
                }
            } else if fbm(u / 5.0, y / 3.5 + d.signum() * 3.0, self.seed + 31, 2) < -0.03 {
                // They grow in colonies, and leave the bare stone between them
                continue;
            } else if n.y < 0.34 && y > 4.0 && !self.solid(p + out * 0.25 + Vec3::Y * 1.3) {
                // Right under an edge, or under the arch: curtains that hang
                plants.push((u, (p + Vec3::Y * 0.25, out, rng.range(1.1, 2.6), Perch::Moss)));
            } else if n.y < -0.35 && y > 5.0 && rng.chance(0.25) {
                plants.push((u, (p, out, rng.range(0.7, 1.5), Perch::Moss)));
            } else if n.y > 0.12 && rng.chance(if wet { 0.5 } else { 0.07 }) {
                plants.push((u, (p, out, rng.range(0.55, 1.1), Perch::Fern)));
            }
        }
        plants.sort_by(|a, b| a.0.total_cmp(&b.0));
        built.plants = plants.into_iter().map(|p| p.1).collect();
    }

    /// A footbridge of ropes and planks between the two walls
    fn bridge(&self) -> Shape {
        let mut s = Shape::default();
        let plank = [0x7a5a3a, 0x8a6844, 0x6c4f33, 0x94714c].map(|c| hex(c, WOOD));
        let rope = hex(0xa98a5c, MATT);
        let post = hex(0x5d4630, WOOD);
        let half = self.inner + 2.6;
        let (_, out, _) = self.on(BRIDGE);
        let along = (self.on(BRIDGE + 1.0).0 - self.on(BRIDGE - 1.0).0).with_y(0.0).normalize_or(Vec3::Z);
        let middle = self.on(BRIDGE).0 + Vec3::Y * WALKWAY;
        // `x` from -1 to 1 across the road, `w` metres along it
        let sag = |x: f32| -1.25 * (1.0 - x * x);
        let at = |x: f32, w: f32, up: f32| middle + out * x * half + along * w + Vec3::Y * (sag(x) + up);
        let turn = Quat::from_mat3(&Mat3::from_cols(out, Vec3::Y, out.cross(Vec3::Y)));
        let count = (half * 2.0 / 0.27) as usize;
        let mut rng = Rng::new(self.seed as u32 ^ 0xb21d);
        for k in 0..count {
            let x = (k as f32 + 0.5) / count as f32 * 2.0 - 1.0;
            // Some have slipped, one or two are missing
            if rng.chance(0.04) {
                continue;
            }
            let tilt = Quat::from_rotation_z((2.5 * x / half).atan()) * Quat::from_rotation_y(rng.centered() * 0.10) * Quat::from_rotation_x(rng.centered() * 0.05);
            let t = Transform::from_translation(at(x, rng.centered() * 0.07, 0.0)).with_rotation(turn * tilt);
            s.beam(Vec3::new(0.21, 0.045, 1.35 + rng.centered() * 0.16), t, *rng.pick(&plank));
        }
        for w in [-0.66, 0.66] {
            for (up, lift, thick) in [(-0.06, 0.0, 0.035), (1.05, 0.25, 0.032), (0.55, 0.1, 0.018)] {
                let path: Vec<Vec3> = (0..=26).map(|k| k as f32 / 13.0 - 1.0).map(|x| at(x, w, up + lift * x * x)).collect();
                s.add(&Shape::tube(&path, |_| thick, 6).tinted(rope), Transform::IDENTITY);
            }
            // Hangers, and the cords that cross between them
            let ties = 22;
            for k in 0..=ties {
                let x = k as f32 / ties as f32 * 2.0 - 1.0;
                s.add(&Shape::tube(&[at(x, w, -0.05), at(x, w, 1.05 + 0.25 * x * x)], |_| 0.014, 5).tinted(rope), Transform::IDENTITY);
                if k < ties {
                    let next = x + 2.0 / ties as f32;
                    s.add(&Shape::tube(&[at(x, w, 0.0), at(next, w, 0.56)], |_| 0.009, 4).tinted(rope), Transform::IDENTITY);
                }
            }
            for x in [-1.0, 1.0] {
                let foot = at(x, w * 1.08, 0.0);
                s.add(&Shape::tube(&[foot - Vec3::Y * 2.2, foot + Vec3::Y * 1.55 + out * x * 0.12], |_| 0.13, 10).tinted(post), Transform::IDENTITY);
                for up in [1.18, 1.28, 1.38] {
                    s.add(&Shape::torus(0.135, 0.028, 12, 6).tinted(rope), Transform::from_translation(foot + Vec3::Y * up));
                }
            }
        }
        s
    }

    /// Where the face of the rock is, from the road, at a height
    fn face(&self, u: f32, y: f32) -> f32 {
        let (p, out, _) = self.on(u);
        let mut d = self.inner - 0.3;
        while d < self.inner + 8.0 {
            if self.rock(p + out * d + Vec3::Y * y, u, d, p.y).0 < 0.0 {
                return d;
            }
            d += 0.10;
        }
        d
    }
    /// Sheets of water down the steps of the niche, the basin, and the mist above it.
    /// uv: metres across and along the fall. Colour: seed, kind (0 fall, 1 basin, 2 mist), then what the kind needs
    fn water(&self, winter: bool) -> Shape {
        let mut s = Shape::default();
        const FOOT: f32 = -0.42;
        let (_, _, shoulder) = self.on(FALL);
        let top = shoulder + 0.9;
        for (layer, (half, shift, seed)) in [(2.9, 0.14, 0.13), (2.1, 0.36, 0.57), (0.7, 0.55, 0.81)].into_iter().enumerate() {
            let columns = if layer == 2 { 4i32 } else { 12 };
            let middle = if layer == 2 { 1.7 } else { 0.0 };
            let rows = ((top - FOOT) / 0.33) as usize;
            let mut grid: Vec<Vec<(Vec3, f32, f32)>> = vec![];
            let along = |c: i32| FALL + middle + (c as f32 / columns as f32 * 2.0 - 1.0) * half;
            let level = |r: usize| lerp(top, FOOT, r as f32 / rows as f32);
            // The sheet is stretched over the steps: one stone does not fold it
            let faces: Vec<Vec<f32>> = (0..=columns).map(|c| (0..=rows).map(|r| self.face(along(c), level(r))).collect()).collect();
            let spread = |c: i32, r: usize| {
                let (mut sum, mut total) = (0.0, 0.0);
                for k in -3..=3i32 {
                    for j in -2..=2i32 {
                        let w = (-(k * k) as f32 / 4.0 - (j * j) as f32 / 3.0).exp();
                        sum += w * faces[(c + k).clamp(0, columns) as usize][(r as i32 + j).clamp(0, rows as i32) as usize];
                        total += w;
                    }
                }
                (sum / total).min(faces[c as usize][r] + 0.10)
            };
            for c in 0..=columns {
                let u = along(c);
                // From the top down: water leaps forward, it never turns back to the rock
                let mut ahead = f32::MAX;
                let (mut line, mut long, mut last) = (vec![], 0.0, None::<Vec3>);
                for r in 0..=rows {
                    let y = level(r);
                    let face = spread(c, r) - shift;
                    let own = if ahead == f32::MAX { face } else { ahead.min(face) };
                    // Thrown out by its speed between two steps
                    ahead = own - if ahead == f32::MAX { 0.0 } else { 0.012 };
                    let p = self.at(u, own, y);
                    long += last.map_or(0.0, |l| l.distance(p));
                    let flat = last.map_or(1.0, |l| 1.0 - ((l.y - p.y) / l.distance(p).max(0.01)).clamp(0.0, 1.0));
                    last = Some(p);
                    line.push((p, long, flat));
                }
                grid.push(line);
            }
            let (_, out, _) = self.on(FALL);
            let row = rows as u32 + 1;
            let first = s.vertices.len() as u32;
            for (c, line) in grid.iter().enumerate() {
                let x = c as f32 / columns as f32 * 2.0 - 1.0;
                for (r, (p, long, flat)) in line.iter().enumerate() {
                    let n = (-out + Vec3::Y * (0.25 + *flat)).normalize();
                    let near = smoothstep(2.6, 0.0, p.y - self.on(FALL).0.y) * 0.8;
                    let fade = (1.0 - x.abs()).min(1.0) * 2.6;
                    let born = smoothstep(0.0, 3.0, r as f32);
                    s.vertex(*p, n, Vec2::new((x * 0.5 + 0.5) * half * 2.0, *long), Vec4::new(seed, 0.0, fade.min(1.0) * born, flat.max(near)));
                }
            }
            for c in 0..columns as u32 {
                for r in 0..rows as u32 {
                    let i = first + c * row + r;
                    s.quad(i, i + 1, i + row + 1, i + row);
                }
            }
        }
        // The basin
        let first = s.vertices.len() as u32;
        let (across, deep) = (18u32, 8u32);
        for a in 0..=across {
            for b in 0..=deep {
                let u = a as f32 / across as f32 * 11.0 - 5.5;
                let d = b as f32 / deep as f32 * 4.6 - 0.62;
                let far = Vec2::new(u * 0.75, d - 2.3).length();
                s.vertex(self.at(FALL + u, self.inner + d, FOOT), Vec3::Y, Vec2::new(u, d), Vec4::new(0.3, 1.0, 1.0, smoothstep(3.4, 0.3, far)));
            }
        }
        for a in 0..across {
            for b in 0..deep {
                let i = first + a * (deep + 1) + b;
                s.quad(i, i + 1, i + deep + 2, i + deep + 1);
            }
        }
        if !winter {
            let mut rng = Rng::new(self.seed as u32 ^ 0x3157);
            for k in 0..26 {
                let low = k < 17;
                let p = self.at(FALL + rng.centered() * 5.0, self.inner + rng.range(0.4, 2.4), if low { rng.range(-0.1, 1.2) } else { rng.range(1.6, 5.6) });
                let size = if low { rng.range(1.1, 2.6) } else { rng.range(1.0, 1.7) };
                let seed = rng.f();
                let ids = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| s.vertex(p, Vec3::Y, Vec2::new(x, y), Vec4::new(seed, 2.0, size, if low { 0.17 } else { 0.08 })));
                s.quad(ids[0], ids[1], ids[2], ids[3]);
            }
        }
        s
    }
    /// Feet of the shafts of sun that come through the arch
    pub fn beams(&self) -> Vec<Vec3> {
        let mut rng = Rng::new(self.seed as u32 ^ 0x9a3);
        (0..16).map(|_| self.at(ARCH + rng.range(-5.0, 13.0), rng.centered() * 9.0, 0.0)).collect()
    }
}

#[derive(Default, Clone)]
pub struct Built {
    rock: Vec<Shape>,
    bridge: Shape,
    water: Shape,
    /// Foot, direction out of the rock, size
    pub plants: Vec<(Vec3, Vec3, f32, Perch)>,
    pub bushes: Vec<(Vec3, f32)>,
}

pub fn spawn(
    commands: &mut Commands,
    race: &Race,
    built: &Built,
    library: &Library,
    meshes: &mut Assets<Mesh>,
    grounds: &mut Assets<super::materials::GroundMaterial>,
    falls: &mut Assets<FallMaterial>,
    masonry: &Handle<super::materials::BuildingMaterial>,
) {
    let mut stone = super::land::country_material(race, library);
    stone.extension.settings.options.w = super::land::ALOFT;
    let stone = grounds.add(stone);
    info!("gorge: {} points, {} plants", built.rock.iter().map(|s| s.vertices.len()).sum::<usize>(), built.plants.len() + built.bushes.len());
    for s in &built.rock {
        commands.spawn((Level, Mesh3d(meshes.add(s.clone().mesh())), MeshMaterial3d(stone.clone())));
    }
    commands.spawn((Level, Mesh3d(meshes.add(built.bridge.clone().textured())), MeshMaterial3d(masonry.clone()), VisibilityRange::abrupt(0.0, 260.0)));
    let water = falls.add(FallMaterial {
        settings: Vec4::new(race.world.weather.winter() as u32 as f32, 0.0, 0.0, 0.0),
        water: library.fall.clone(),
        noise: library.noise.clone(),
    });
    commands.spawn((Level, Mesh3d(meshes.add(built.water.clone().textured())), MeshMaterial3d(water), NotShadowCaster, NotShadowReceiver, VisibilityRange::abrupt(0.0, 240.0)));
}
