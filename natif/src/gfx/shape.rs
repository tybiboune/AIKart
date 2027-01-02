//! Mesh construction: a growing list of vertices with the primitives the game is modelled with.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{AttributeQuantization, Indices, MeshCompressionArgs, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub color: Vec4,
    /// For a picture that turns to the eye: the way to its middle, and its size (see `Shape::turning`)
    pub card: Vec2,
}

/// How a picture turns to the eye
#[derive(Clone, Copy, PartialEq)]
pub enum Turning {
    /// Its top leans away from the trunk
    Leaning,
    /// Its top stays above
    Upright,
    /// Twice as wide as high, from the trunk to the tip of a bough
    Bough,
    /// A whole tree, half as wide as high, that stays plumb
    Tree,
}

#[derive(Default, Clone)]
pub struct Shape {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Shape {
    pub fn vertex(&mut self, pos: Vec3, normal: Vec3, uv: Vec2, color: Vec4) -> u32 {
        self.vertices.push(Vertex { pos, normal, uv, color, card: Vec2::ZERO });
        self.vertices.len() as u32 - 1
    }
    /// Cuts every triangle that crosses the plane of this x, so that a colour can stop exactly there
    pub fn cut(&mut self, x: f32) {
        let old = std::mem::take(&mut self.indices);
        for t in old.chunks_exact(3) {
            let side = [0, 1, 2].map(|k| self.vertices[t[k] as usize].pos.x - x);
            // The corner that stands alone on its side of the plane
            let Some(k) = (0..3).find(|k| side[*k] * side[(k + 1) % 3] < -1e-9 && side[*k] * side[(k + 2) % 3] < -1e-9) else {
                self.indices.extend(t);
                continue;
            };
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let mut between = |i: u32, j: u32, f: f32| {
                let (p, q) = (self.vertices[i as usize], self.vertices[j as usize]);
                self.vertex(p.pos.lerp(q.pos, f), p.normal.lerp(q.normal, f), p.uv.lerp(q.uv, f), p.color.lerp(q.color, f))
            };
            let ab = between(a, b, side[k] / (side[k] - side[(k + 1) % 3]));
            let ac = between(a, c, side[k] / (side[k] - side[(k + 2) % 3]));
            self.indices.extend([a, ab, ac, ab, b, c, ab, c, ac]);
        }
    }
    /// The corner of a square picture that the shader turns to the eye around `middle`; for the sun it stays as it is.
    /// `right`: on that side of the picture
    pub fn turning(&mut self, corner: u32, middle: Vec3, size: f32, right: bool, kind: Turning) {
        let v = &mut self.vertices[corner as usize];
        let d = (middle - v.pos).normalize_or(Vec3::Y);
        let d = d / (d.x.abs() + d.y.abs() + d.z.abs());
        let flat = if d.y >= 0.0 { d.xz() } else { (1.0 - d.zx().abs()) * Vec2::new(1f32.copysign(d.x), 1f32.copysign(d.z)) };
        // Two numbers of 12 bits fit exactly in one
        let n = ((flat * 0.5 + 0.5) * 4095.0).round();
        v.card = Vec2::new(n.x + n.y * 4096.0, (size + kind as u32 as f32 * 32.0) * if right { 1.0 } else { -1.0 });
    }
    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }
    /// Counter-clockwise corners, seen from the front
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend([a, b, c, a, c, d]);
    }
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Adds another shape, moved by a transform
    pub fn add(&mut self, other: &Shape, at: Transform) -> &mut Self {
        let base = self.vertices.len() as u32;
        let m = at.to_matrix();
        let normal = Mat3::from_mat4(m).inverse().transpose();
        let flipped = Mat3::from_mat4(m).determinant() < 0.0;
        self.vertices.extend(other.vertices.iter().map(|v| Vertex {
            pos: m.transform_point3(v.pos),
            normal: (normal * v.normal).normalize_or_zero(),
            ..*v
        }));
        for t in other.indices.chunks_exact(3) {
            let (a, b, c) = (base + t[0], base + t[1], base + t[2]);
            self.indices.extend(if flipped { [a, c, b] } else { [a, b, c] });
        }
        self
    }
    pub fn moved(mut self, at: Transform) -> Self {
        let shape = std::mem::take(&mut self);
        self.add(&shape, at);
        self
    }
    pub fn at(self, x: f32, y: f32, z: f32) -> Self {
        self.moved(Transform::from_xyz(x, y, z))
    }
    pub fn tinted(mut self, color: Vec4) -> Self {
        self.vertices.iter_mut().for_each(|v| v.color = color);
        self
    }
    /// The shape and its mirror image across the x = 0 plane
    pub fn mirrored(mut self) -> Self {
        let half = self.clone();
        self.add(&half, Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)));
        self
    }

    /// Smooth normals, averaged over vertices that share a position within `angle`
    pub fn smooth(mut self, angle: f32) -> Self {
        let limit = angle.cos();
        let mut around: std::collections::HashMap<[i32; 3], Vec<(Vec3, f32)>> = Default::default();
        let key = |p: Vec3| [(p.x * 2e3).round() as i32, (p.y * 2e3).round() as i32, (p.z * 2e3).round() as i32];
        let mut split = Shape::default();
        for t in self.indices.chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|i| self.vertices[i as usize]);
            let n = (v[1].pos - v[0].pos).cross(v[2].pos - v[0].pos);
            let area = n.length();
            if area < 1e-9 {
                continue;
            }
            let n = n / area;
            for c in v {
                around.entry(key(c.pos)).or_default().push((n, area));
                let i = split.vertex(c.pos, n, c.uv, c.color);
                split.indices.push(i);
            }
        }
        for v in &mut split.vertices {
            let face = v.normal;
            v.normal = around[&key(v.pos)]
                .iter()
                .filter(|(n, _)| n.dot(face) > limit)
                .map(|(n, w)| *n * *w)
                .sum::<Vec3>()
                .normalize_or(face);
        }
        self = split.welded();
        self
    }
    /// Merges identical vertices
    fn welded(self) -> Self {
        let mut seen: std::collections::HashMap<[i32; 9], u32> = Default::default();
        let mut out = Shape::default();
        for i in &self.indices {
            let v = self.vertices[*i as usize];
            let q = |x: f32, s: f32| (x * s).round() as i32;
            let key = [
                q(v.pos.x, 4e3), q(v.pos.y, 4e3), q(v.pos.z, 4e3),
                q(v.normal.x, 200.0), q(v.normal.y, 200.0), q(v.normal.z, 200.0),
                q(v.uv.x, 4e3), q(v.uv.y, 4e3),
                q(v.color.dot(Vec4::new(1.0, 7.0, 49.0, 343.0)), 100.0),
            ];
            let k = *seen.entry(key).or_insert_with(|| out.vertex(v.pos, v.normal, v.uv, v.color));
            out.indices.push(k);
        }
        out
    }

    pub fn mesh(self) -> Mesh {
        self.build(false, true)
    }
    /// With texture coordinates and tangents, for normal-mapped materials
    pub fn textured(self) -> Mesh {
        self.build(true, true)
    }
    /// For the large meshes seen from afar: little more than half the memory of the others
    pub fn packed(self) -> Mesh {
        let mesh = self.build(true, true);
        let tight = MeshCompressionArgs { quantize_attributes: vec![].into(), ..MeshCompressionArgs::regular() };
        mesh.compressed_mesh(&tight).unwrap_or_else(|failed| failed.0)
    }
    fn build(self, uv: bool, color: bool) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.vertices.iter().map(|v| v.pos.to_array()).collect::<Vec<_>>());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.vertices.iter().map(|v| v.normal.to_array()).collect::<Vec<_>>());
        if uv {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.vertices.iter().map(|v| v.uv.to_array()).collect::<Vec<_>>());
        }
        if self.vertices.iter().any(|v| v.card.y != 0.0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.vertices.iter().map(|v| v.card.to_array()).collect::<Vec<_>>());
        }
        if color {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.vertices.iter().map(|v| v.color.to_array()).collect::<Vec<_>>());
        }
        mesh.insert_indices(Indices::U32(self.indices));
        // Half the memory of the colours and, for small meshes, of the triangles
        let lighter = MeshCompressionArgs { compress_indices: true, quantize_attributes: vec![(Mesh::ATTRIBUTE_COLOR.id, AttributeQuantization::Float16)].into(), ..MeshCompressionArgs::none() };
        mesh.compressed_mesh(&lighter).unwrap_or_else(|failed| failed.0)
    }

    // ---- Primitives ----

    /// A grid of points skinned with quads; `closed` joins the last column to the first
    pub fn grid(rows: &[Vec<Vec3>], closed: bool) -> Self {
        let mut s = Shape::default();
        let columns = rows[0].len();
        for (j, row) in rows.iter().enumerate() {
            for (i, p) in row.iter().enumerate() {
                s.vertex(*p, Vec3::Y, Vec2::new(i as f32 / columns as f32, j as f32 / rows.len() as f32), Vec4::ONE);
            }
        }
        let last = if closed { columns } else { columns - 1 };
        for j in 0..rows.len() - 1 {
            for i in 0..last {
                let k = (i + 1) % columns;
                let at = |j: usize, i: usize| (j * columns + i) as u32;
                s.quad(at(j, i), at(j, k), at(j + 1, k), at(j + 1, i));
            }
        }
        s
    }

    /// A box with rounded edges
    pub fn rounded_box(size: Vec3, radius: f32) -> Self {
        let half = size / 2.0;
        let r = radius.min(half.min_element() * 0.999).max(1e-4);
        let inner = half - Vec3::splat(r);
        let steps = 4usize;
        let mut s = Shape::default();
        for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0f32)] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            // Each face: a flat centre and a rounded rim that meets its neighbours at 45 degrees
            let mut ticks: Vec<(f32, f32)> = vec![];
            for k in 0..=steps {
                ticks.push((-1.0, -(1.0 - k as f32 / steps as f32) * PI / 4.0));
            }
            for k in 0..=steps {
                ticks.push((1.0, k as f32 / steps as f32 * PI / 4.0));
            }
            let n = ticks.len();
            let base = s.vertices.len() as u32;
            for (sv, av) in &ticks {
                for (su, au) in &ticks {
                    let mut dir = Vec3::ZERO;
                    dir[axis] = sign;
                    dir[u] = au.tan();
                    dir[v] = av.tan();
                    let dir = dir.normalize();
                    let mut centre = Vec3::ZERO;
                    centre[axis] = sign * inner[axis];
                    centre[u] = su * inner[u];
                    centre[v] = sv * inner[v];
                    let p = centre + dir * r;
                    s.vertex(p, dir, Vec2::new(p[u] / size[u] + 0.5, p[v] / size[v] + 0.5), Vec4::ONE);
                }
            }
            for j in 0..n - 1 {
                for i in 0..n - 1 {
                    let at = |j: usize, i: usize| base + (j * n + i) as u32;
                    let (a, b, c, d) = (at(j, i), at(j, i + 1), at(j + 1, i + 1), at(j + 1, i));
                    if sign > 0.0 { s.quad(a, b, c, d) } else { s.quad(a, d, c, b) }
                }
            }
        }
        s
    }

    /// Surface of revolution around the x axis: (x, radius) pairs
    pub fn lathe_x(profile: &[(f32, f32)], segments: usize) -> Self {
        let rows: Vec<Vec<Vec3>> = (0..=segments)
            .map(|k| {
                let a = k as f32 / segments as f32 * TAU;
                profile.iter().map(|(x, r)| Vec3::new(*x, r * a.cos(), r * a.sin())).collect()
            })
            .collect();
        Shape::grid(&rows, false).flipped()
    }
    /// Surface of revolution around the y axis: (y, radius) pairs, from the bottom up
    pub fn lathe_y(profile: &[(f32, f32)], segments: usize) -> Self {
        let rows: Vec<Vec<Vec3>> = (0..=segments)
            .map(|k| {
                let a = k as f32 / segments as f32 * TAU;
                profile.iter().map(|(y, r)| Vec3::new(r * a.cos(), *y, r * a.sin())).collect()
            })
            .collect();
        Shape::grid(&rows, false)
    }
    pub fn sphere(radius: f32, segments: usize) -> Self {
        let profile: Vec<(f32, f32)> = (0..=segments / 2)
            .map(|k| {
                let a = k as f32 / (segments / 2) as f32 * PI - PI / 2.0;
                (a.sin() * radius, (a.cos() * radius).max(0.0))
            })
            .collect();
        Shape::lathe_y(&profile, segments).smooth(3.0)
    }
    pub fn flipped(mut self) -> Self {
        for t in self.indices.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
        self
    }

    /// A tube along a path, with closed ends; `radius` may vary along it
    pub fn tube(path: &[Vec3], radius: impl Fn(f32) -> f32, sides: usize) -> Self {
        let n = path.len();
        let mut rows = vec![];
        let mut up = {
            let d = (path[1] - path[0]).normalize_or(Vec3::Y);
            if d.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }
        };
        for i in 0..n {
            let d = (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            let side = d.cross(up).normalize_or(Vec3::X);
            up = side.cross(d);
            let r = radius(i as f32 / (n - 1) as f32);
            rows.push(
                (0..sides)
                    .map(|k| {
                        let a = k as f32 / sides as f32 * TAU;
                        path[i] + (side * a.cos() + up * a.sin()) * r
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let mut s = Shape::grid(&rows, true).flipped();
        for (row, end) in [(0usize, true), (n - 1, false)] {
            let c = s.vertex(path[row], Vec3::Y, Vec2::splat(0.5), Vec4::ONE);
            for k in 0..sides {
                let (a, b) = ((row * sides + k) as u32, (row * sides + (k + 1) % sides) as u32);
                if end { s.triangle(c, b, a) } else { s.triangle(c, a, b) }
            }
        }
        s.outward(path).wrapped().smooth(0.9)
    }
    /// Lets a texture run past the seam of a closed grid, where it would be squeezed backwards into one face
    pub fn wrapped(mut self) -> Self {
        let mut twin: std::collections::HashMap<u32, u32> = Default::default();
        for t in 0..self.indices.len() / 3 {
            let u = [0, 1, 2].map(|k| self.vertices[self.indices[t * 3 + k] as usize].uv.x);
            if u.iter().cloned().fold(0.0, f32::max) - u.iter().cloned().fold(1.0, f32::min) <= 0.5 {
                continue;
            }
            for k in 0..3 {
                if u[k] < 0.25 {
                    let i = self.indices[t * 3 + k];
                    let vertices = &mut self.vertices;
                    self.indices[t * 3 + k] = *twin.entry(i).or_insert_with(|| {
                        let mut v = vertices[i as usize];
                        v.uv.x += 1.0;
                        vertices.push(v);
                        vertices.len() as u32 - 1
                    });
                }
            }
        }
        self
    }
    /// Turns the shape inside out if its faces look towards the path instead of away from it
    pub fn outward(self, path: &[Vec3]) -> Self {
        let t = &self.indices[0..3];
        let p = [t[0], t[1], t[2]].map(|i| self.vertices[i as usize].pos);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let middle = (p[0] + p[1] + p[2]) / 3.0;
        let axis = (path[0] + path[1]) / 2.0;
        let along = (path[1] - path[0]).normalize_or(Vec3::Y);
        let away = middle - axis;
        let away = away - along * away.dot(along);
        if n.dot(away) < 0.0 { self.flipped() } else { self }
    }

    /// A body lofted through cross-sections along z: (z, half width, bottom, top, squareness 2 = ellipse, 6 = boxy)
    pub fn loft(sections: &[(f32, f32, f32, f32, f32)], around: usize) -> Self {
        let mut rows: Vec<Vec<Vec3>> = sections
            .iter()
            .map(|&(z, w, y0, y1, e)| {
                (0..around)
                    .map(|k| {
                        let a = k as f32 / around as f32 * TAU;
                        let (s, c) = a.sin_cos();
                        let p = |x: f32| x.signum() * x.abs().powf(2.0 / e);
                        Vec3::new(p(c) * w, (y0 + y1) / 2.0 + p(s) * (y1 - y0) / 2.0, z)
                    })
                    .collect()
            })
            .collect();
        // Rounded caps
        for (end, dir) in [(0usize, -1.0f32), (rows.len() - 1, 1.0)] {
            let ring = rows[end].clone();
            let centre = ring.iter().sum::<Vec3>() / ring.len() as f32;
            let cap: Vec<Vec<Vec3>> = [0.55, 0.0]
                .iter()
                .map(|k| ring.iter().map(|p| centre + (*p - centre) * *k + Vec3::Z * dir * (1.0 - k) * 0.012).collect())
                .collect();
            if end == 0 {
                rows.splice(0..0, cap.into_iter().rev());
            } else {
                rows.extend(cap);
            }
        }
        Shape::grid(&rows, true).smooth(0.75)
    }

    pub fn torus(radius: f32, thickness: f32, segments: usize, sides: usize) -> Self {
        let mut rows = vec![];
        for j in 0..=segments {
            let a = j as f32 / segments as f32 * TAU;
            let c = Vec3::new(a.cos(), 0.0, a.sin());
            rows.push(
                (0..sides)
                    .map(|k| {
                        let b = k as f32 / sides as f32 * TAU;
                        c * (radius + b.cos() * thickness) + Vec3::Y * b.sin() * thickness
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let ring = [Vec3::X * radius, Vec3::new((TAU / segments as f32).cos(), 0.0, (TAU / segments as f32).sin()) * radius];
        Shape::grid(&rows, true).outward(&ring).smooth(3.0)
    }
}
