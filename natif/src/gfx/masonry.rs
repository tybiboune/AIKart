//! What the houses are built from: walls with real openings, tiled roofs, windows, beams.

use super::shape::Shape;
use bevy::prelude::*;

/// Materials understood by the shader of the buildings (alpha of the vertex colour)
pub const PAINT: f32 = 0.0;
pub const PLASTER: f32 = 1.0;
pub const STONE: f32 = 2.0;
pub const TILES: f32 = 3.0;
pub const WOOD: f32 = 4.0;
pub const GLASS: f32 = 5.0;
pub const METAL: f32 = 6.0;
pub const LAMP: f32 = 7.0;
pub const LACQUER: f32 = 8.0;
pub const TAIL: f32 = 9.0;
pub const GRAVEL: f32 = 10.0;
pub const ASPHALT: f32 = 11.0;
/// Hide with black or brown patches
pub const PATCH_BLACK: f32 = 12.0;
pub const PATCH_BROWN: f32 = 13.0;
/// Wool, cloth, rubber, skin
pub const MATT: f32 = 14.0;
/// A lamp that burns day and night, under a vault
pub const FLAME: f32 = 17.0;
/// Old paving stones
pub const PAVING: f32 = 18.0;
/// Dressed stone, with the marks of the tool
pub const DRESSED: f32 = 19.0;
pub const STRAW: f32 = 22.0;
/// Rough stones that stand out of the wall, inside a tunnel
pub const VAULT: f32 = 20.0;
/// Striped cloth of an awning
pub const CLOTH: f32 = 21.0;

pub fn hex(c: u32, kind: f32) -> Vec4 {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear().to_vec3().extend(kind)
}
/// Something that stands out of a wall: its box on the wall, and how far it comes out
#[derive(Clone, Copy)]
pub struct Ledge {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub h: f32,
    pub out: f32,
}
/// How much of the light of the sky these hide from a point of the wall, 0..1
fn shade_of(ledges: &[Ledge], p: Vec2) -> f32 {
    use aikart_sim::noise::smoothstep;
    let mut open = 1.0;
    for l in ledges {
        // Close around it, in the corner that it makes with the wall
        let d = Vec2::new((l.x0 - p.x).max(p.x - l.x1).max(0.0), (l.y - p.y).max(p.y - l.y - l.h).max(0.0)).length();
        open *= 1.0 - 0.55 * smoothstep(l.out * 1.6, 0.0, d);
        // Below it the whole top of the sky is missing
        let under = l.y - p.y;
        if under > 0.0 {
            let soft = 0.05 + under * 0.45;
            let across = smoothstep(l.x0 - soft, l.x0 + soft, p.x) * smoothstep(l.x1 + soft, l.x1 - soft, p.x);
            open *= 1.0 - 0.80 * across * (1.0 - under / under.hypot(l.out * 1.5));
        }
    }
    1.0 - open
}
pub fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}
pub fn yaw(a: f32) -> Transform {
    Transform::from_rotation(Quat::from_rotation_y(a))
}

/// A hole in a wall: left, bottom, width, height
#[derive(Clone, Copy)]
pub struct Opening {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Shape {
    /// A flat face; corners counter-clockwise, uv in metres
    pub fn face(&mut self, p: [Vec3; 4], uv: [Vec2; 4], c: Vec4) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        let i = [0, 1, 2, 3].map(|k| self.vertex(p[k], n, uv[k], c));
        self.quad(i[0], i[1], i[2], i[3]);
    }
    /// A flat face whose uv are measured from its first corner
    pub fn board(&mut self, p: [Vec3; 4], c: Vec4) {
        let u = (p[1] - p[0]).normalize_or(Vec3::X);
        let n = u.cross(p[2] - p[0]).normalize_or(Vec3::Z);
        let v = n.cross(u);
        self.face(p, p.map(|q| Vec2::new((q - p[0]).dot(u), (q - p[0]).dot(v))), c);
    }
    pub fn tri(&mut self, p: [Vec3; 3], uv: [Vec2; 3], c: Vec4) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
        let i = [0, 1, 2].map(|k| self.vertex(p[k], n, uv[k], c));
        self.triangle(i[0], i[1], i[2]);
    }
    /// A box with sharp edges; its boards run along the longest side
    pub fn beam(&mut self, size: Vec3, t: Transform, c: Vec4) {
        let h = size / 2.0;
        for (axis, sign) in [(0, 1.0f32), (0, -1.0), (1, 1.0), (1, -1.0), (2, 1.0), (2, -1.0)] {
            let mut n = Vec3::ZERO;
            n[axis] = sign;
            let (mut a, mut b) = ((axis + 1) % 3, (axis + 2) % 3);
            // The grain (v) follows the longer of the two sides
            if size[a] > size[b] {
                std::mem::swap(&mut a, &mut b);
            }
            let (mut u, mut v) = (Vec3::ZERO, Vec3::ZERO);
            u[a] = 1.0;
            v[b] = 1.0;
            if u.cross(v).dot(n) < 0.0 {
                u = -u;
            }
            let (hu, hv) = (h[a], h[b]);
            let centre = n * h[axis];
            let p = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0f32)].map(|(i, j)| (centre + u * hu * i + v * hv * j, Vec2::new((i + 1.0) * hu, (j + 1.0) * hv)));
            let shift = Vec2::new(t.translation.x + t.translation.z, t.translation.y * 0.37);
            self.face(p.map(|q| t.transform_point(q.0)), p.map(|q| q.1 + shift), c);
        }
    }
    /// A box whose edges are broken, for what is seen close
    pub fn block(&mut self, size: Vec3, t: Transform, c: Vec4) {
        let mut s = Shape::rounded_box(size, (size.min_element() * 0.12).min(0.03));
        // A quoin or a lintel is one dressed stone, not a small wall with its joints
        let middle = size.element_sum() - size.max_element() - size.min_element();
        let c = if c.w == STONE && middle < 0.75 && size.max_element() < 2.2 { (c.truncate() * Vec3::new(0.76, 0.73, 0.69)).extend(DRESSED) } else { c };
        // Each one is cut from another place of the picture, above the damp foot of the walls
        let p = t.translation;
        let place = Vec2::new((p.x * 3.17 + p.y * 7.31 + p.z * 1.93).rem_euclid(5.0), 2.0 + (p.x * 2.11 + p.y * 1.37 + p.z * 5.53).rem_euclid(5.0));
        for v in &mut s.vertices {
            let a = v.normal.abs();
            v.uv = if a.y > a.x && a.y > a.z { Vec2::new(v.pos.x, v.pos.z) } else if a.x > a.z { Vec2::new(v.pos.z, v.pos.y) } else { Vec2::new(v.pos.x, v.pos.y) } + size.xy() * 0.5 + place;
            v.color = c;
        }
        self.add(&s, t);
    }

    /// The same wall with the shade of what stands out of it, worked out once and for all: the eaves, the sills, the
    /// balconies, the shutters. It is kept in the fraction of the code of its matter, 0 to 0.45
    #[allow(clippy::too_many_arguments)]
    pub fn shaded_wall(&mut self, t: Transform, w: f32, h: f32, foot: f32, holes: &[Opening], thick: f32, c: Vec4, ledges: &[Ledge]) {
        let (mut xs, mut ys) = (vec![0.0, w], vec![0.0, h]);
        for o in holes {
            xs.extend([o.x, o.x + o.w]);
            ys.extend([o.y, o.y + o.h]);
        }
        for l in ledges {
            let reach = l.out * 1.6;
            xs.extend([l.x0 - reach, l.x0, l.x0 + reach.min(0.2), l.x1 - reach.min(0.2), l.x1, l.x1 + reach]);
            ys.extend([l.y + l.h, l.y + l.h + reach.min(0.2), l.y]);
            ys.extend([0.35, 0.9, 1.8, 3.2].map(|k| l.y - l.out * k));
        }
        let tidy = |v: &mut Vec<f32>, top: f32| {
            v.retain(|x| (0.0..=top).contains(x));
            v.sort_by(f32::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 0.015);
        };
        // The edges of the openings must stay exact: they win over the lines of the shade
        let exact = |v: &mut Vec<f32>, edges: Vec<f32>| {
            v.retain(|x| edges.iter().all(|e| (x - e).abs() > 0.03 || x == e));
        };
        exact(&mut xs, holes.iter().flat_map(|o| [o.x, o.x + o.w]).chain([0.0, w]).collect());
        exact(&mut ys, holes.iter().flat_map(|o| [o.y, o.y + o.h]).chain([0.0, h]).collect());
        tidy(&mut xs, w);
        tidy(&mut ys, h);
        for y in ys.windows(2) {
            let mut from: Option<f32> = None;
            for x in xs.windows(2) {
                let m = Vec2::new((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
                let solid = !holes.iter().any(|o| m.x > o.x && m.x < o.x + o.w && m.y > o.y && m.y < o.y + o.h);
                let corners = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
                // Just inside the cell: the shade stops dead on the edge of what casts it
                let dark = corners.map(|(a, b)| shade_of(ledges, Vec2::new(a, b).lerp(m, 0.02)));
                let plain = solid && dark.iter().all(|d| *d < 0.015);
                let mut lay = |a: f32, b: f32, dark: [f32; 4]| {
                    let q = [(a, y[0]), (b, y[0]), (b, y[1]), (a, y[1])];
                    let first = self.vertices.len();
                    self.face(q.map(|(x, y)| t.transform_point(Vec3::new(x, y, 0.0))), q.map(|(x, y)| Vec2::new(x, y + foot)), c);
                    for (v, d) in self.vertices[first..].iter_mut().zip(dark) {
                        v.color.w += 0.45 * d;
                    }
                };
                // Cells in full light are joined
                if let Some(a) = from.filter(|_| !plain) {
                    lay(a, x[0], [0.0; 4]);
                    from = None;
                }
                if plain {
                    from = from.or(Some(x[0]));
                } else if solid {
                    lay(x[0], x[1], dark);
                }
            }
            if let Some(a) = from {
                let q = [(a, y[0]), (w, y[0]), (w, y[1]), (a, y[1])];
                self.face(q.map(|(x, y)| t.transform_point(Vec3::new(x, y, 0.0))), q.map(|(x, y)| Vec2::new(x, y + foot)), c);
            }
        }
        self.reveals(t, holes, thick, c);
    }

    /// A wall `w` wide and `h` high standing on the x axis of `t` and looking along its +z, with its openings
    /// cut out. Returns nothing behind the holes: windows and doors close them.
    pub fn wall(&mut self, t: Transform, w: f32, h: f32, foot: f32, holes: &[Opening], thick: f32, c: Vec4) {
        let mut xs = vec![0.0, w];
        let mut ys = vec![0.0, h];
        for o in holes {
            xs.extend([o.x, o.x + o.w]);
            ys.extend([o.y, o.y + o.h]);
        }
        let tidy = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        };
        tidy(&mut xs);
        tidy(&mut ys);
        for y in ys.windows(2) {
            // Neighbouring cells without a hole are joined
            let mut from = None;
            for k in 0..xs.len() {
                let solid = k + 1 < xs.len() && {
                    let m = Vec2::new((xs[k] + xs[k + 1]) / 2.0, (y[0] + y[1]) / 2.0);
                    !holes.iter().any(|o| m.x > o.x && m.x < o.x + o.w && m.y > o.y && m.y < o.y + o.h)
                };
                match (solid, from) {
                    (true, None) => from = Some(xs[k]),
                    (false, Some(a)) => {
                        let q = [(a, y[0]), (xs[k], y[0]), (xs[k], y[1]), (a, y[1])];
                        self.face(q.map(|(x, y)| t.transform_point(Vec3::new(x, y, 0.0))), q.map(|(x, y)| Vec2::new(x, y + foot)), c);
                        from = None;
                    }
                    _ => {}
                }
            }
        }
        self.reveals(t, holes, thick, c);
    }
    /// The thickness of the wall, seen in its openings: no light comes straight there
    fn reveals(&mut self, t: Transform, holes: &[Opening], thick: f32, c: Vec4) {
        for o in holes {
            let (l, r, b, u) = (o.x, o.x + o.w, o.y, o.y + o.h);
            let side = |s: &mut Shape, p: [(f32, f32, f32); 4]| {
                let first = s.vertices.len();
                s.board(p.map(|(x, y, z)| t.transform_point(Vec3::new(x, y, z))), c * Vec4::new(0.93, 0.93, 0.93, 1.0));
                for (v, q) in s.vertices[first..].iter_mut().zip(p) {
                    v.color.w += if q.2 < 0.0 { 0.36 } else { 0.12 };
                }
            };
            // They look into the opening: the other way round they vanish, and one sees through the house
            side(self, [(l, b, 0.0), (l, b, -thick), (l, u, -thick), (l, u, 0.0)]);
            side(self, [(r, b, -thick), (r, b, 0.0), (r, u, 0.0), (r, u, -thick)]);
            side(self, [(l, b, 0.0), (r, b, 0.0), (r, b, -thick), (l, b, -thick)]);
            side(self, [(l, u, -thick), (r, u, -thick), (r, u, 0.0), (l, u, 0.0)]);
        }
    }

    /// Two tiled slopes around a ridge along x, centred on `t`, resting on walls `depth` apart
    pub fn gable_roof(&mut self, t: Transform, width: f32, depth: f32, height: f32, over: f32, tint: Vec4, timber: Vec4) {
        let half = depth / 2.0;
        let slope = Vec2::new(half, height).normalize();
        let run = Vec2::new(half, height).length() + over;
        let thick = 0.16;
        let w = width / 2.0 + over * 0.75;
        for s in [1.0f32, -1.0] {
            let ridge = Vec3::new(0.0, height + 0.06, 0.0);
            let down = Vec3::new(0.0, -slope.y, slope.x * s);
            let up = Vec3::new(0.0, slope.x, slope.y * s);
            let (a, b) = (Vec3::X * -w * s, Vec3::X * w * s);
            let eave = ridge + down * run;
            let p = |v: Vec3| t.transform_point(v);
            // Tiles on top, boards underneath, fascias around
            self.face(
                [p(eave + a + up * thick), p(eave + b + up * thick), p(ridge + b + up * thick), p(ridge + a + up * thick)],
                [Vec2::ZERO, Vec2::new(2.0 * w, 0.0), Vec2::new(2.0 * w, run), Vec2::new(0.0, run)],
                tint,
            );
            self.board([p(eave + b), p(eave + a), p(ridge + a), p(ridge + b)], timber);
            self.board([p(eave + a), p(eave + b), p(eave + b + up * thick), p(eave + a + up * thick)], timber * Vec4::new(0.8, 0.8, 0.8, 1.0));
            for (x, front) in [(a, false), (b, true)] {
                let (e, r) = (eave + x, ridge + x);
                let q = if front { [e, r, r + up * thick, e + up * thick] } else { [r, e, e + up * thick, r + up * thick] };
                self.board(q.map(p), timber * Vec4::new(0.8, 0.8, 0.8, 1.0));
            }
        }
        // Ridge tiles
        let count = (2.0 * w / 0.42).ceil() as usize;
        for k in 0..count {
            let x = -w + (k as f32 + 0.5) * 2.0 * w / count as f32;
            let mut cap = Shape::tube(&[Vec3::X * -0.24, Vec3::X * 0.24], |f| 0.13 + f * 0.018, 8).tinted((tint.truncate() * (0.62 + 0.1 * (k % 3) as f32)).extend(PAINT));
            cap.vertices.iter_mut().for_each(|v| v.uv = Vec2::new(v.pos.x, v.pos.y));
            self.add(&cap, t * at(x, height + 0.16, 0.0));
        }
    }

    /// The triangle of wall under a gable, looking along +z
    pub fn pediment(&mut self, t: Transform, w: f32, h: f32, foot: f32, c: Vec4) {
        let q = [Vec2::ZERO, Vec2::new(w, 0.0), Vec2::new(w / 2.0, h)];
        self.tri(q.map(|p| t.transform_point(p.extend(0.0))), q.map(|p| p + Vec2::Y * foot), c);
    }

    /// What closes a window opening: frame, panes, sill, and shutters folded back on the wall
    #[allow(clippy::too_many_arguments)]
    pub fn window(&mut self, t: Transform, o: Opening, room: f32, lit: bool, frame: Vec4, shutters: Option<Vec4>, sill: Vec4, near: bool) {
        let c = Vec3::new(o.x + o.w / 2.0, o.y + o.h / 2.0, 0.0);
        let put = |x: f32, y: f32, z: f32| t * Transform::from_translation(c + Vec3::new(x, y, z));
        // The shader needs the size of the opening to hang the curtains
        let pane = Vec4::new(room, lit as u32 as f32, o.w * 0.2, GLASS - 0.4 + (o.h / 3.0).min(1.0) * 0.8);
        let (w, h) = (o.w / 2.0, o.h / 2.0);
        let q = [(-w, -h), (w, -h), (w, h), (-w, h)];
        self.face(q.map(|(x, y)| put(x, y, -0.13).translation), q.map(|(x, y)| Vec2::new(x, y)), pane);
        self.beam(Vec3::new(o.w + 0.2, 0.09, 0.3), put(0.0, -h - 0.04, 0.0), sill);
        if near {
            for s in [-1.0, 1.0] {
                self.beam(Vec3::new(0.06, o.h, 0.07), put(s * (w - 0.03), 0.0, -0.11), frame);
                self.beam(Vec3::new(o.w, 0.06, 0.07), put(0.0, s * (h - 0.03), -0.11), frame);
            }
            self.beam(Vec3::new(0.05, o.h, 0.06), put(0.0, 0.0, -0.11), frame);
        }
        if let Some(color) = shutters {
            for s in [-1.0f32, 1.0] {
                let leaf = put(s * (w + o.w * 0.26 + 0.02), 0.0, 0.05);
                self.beam(Vec3::new(o.w * 0.5, o.h, 0.045), leaf, color);
                if near {
                    for y in [-0.32, 0.32] {
                        self.beam(Vec3::new(o.w * 0.46, 0.08, 0.03), leaf * at(0.0, y * o.h, 0.035), color * Vec4::new(0.85, 0.85, 0.85, 1.0));
                    }
                }
            }
        }
    }
}
