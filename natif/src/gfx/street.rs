//! The village street: houses standing on the pavement, planters, railings, ivy and geraniums.
//!
//! Everything is laid along the stretches that the simulation keeps level with the road (`Track::streets`).

use super::masonry::*;
use super::shape::Shape;
use super::site::{Building, Plot, Site};
use aikart_sim::noise::smoothstep;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::Terrain;
use aikart_sim::track::{bank_profile, wrap, Style, Track, BANK_DROP, BANK_REACH, PAVEMENT, SHOULDER_DROP};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// The façades stand this far behind the line that stops the karts: room for a pot, a step, a lantern
const SETBACK: f32 = 0.55;
/// Depth of the planted beds
const BED: f32 = 1.5;
/// Extra leaf-like material: matt, soft in the light
const LEAF: f32 = MATT;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Border {
    /// A bed of flowers behind a low stone wall
    Bed,
    /// Stone posts and wrought iron, a garden behind
    Railing,
}

/// A stretch of pavement without a house: from `start`, for `len` (both in t), left (+1) or right (-1)
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub start: f32,
    pub len: f32,
    pub side: f32,
    pub border: Border,
    pub seed: u32,
}

/// Distance from the centre line to the façades
fn line(track: &Track) -> f32 {
    track.width() / 2.0 + PAVEMENT + SETBACK
}

/// Houses, church square, beds and railings of every street
pub fn plan(track: &Track, terrain: &Terrain, site: &mut Site) {
    let front = line(track);
    let metre = 1.0 / track.length;
    for (number, street) in track.streets.iter().enumerate() {
        let mut rng = Rng::new(track.spec.look().wrapping_mul(6151) + number as u32 * 31 + 5);
        let metres = street.len * track.length;
        let level = |s: f32| track.on_street(wrap(street.start + s * metre));
        let Some(from) = (0..metres as usize).map(|s| s as f32).find(|s| level(*s)) else { continue };
        let Some(to) = (0..metres as usize).rev().map(|s| s as f32).find(|s| level(*s)) else { continue };
        // The church closes the view: outside the bend, in the second half
        let heading = |s: f32| track.frame(wrap(street.start + s * metre)).heading;
        let square = from + (to - from) * 0.66;
        let turn = heading(square - 25.0).cross(heading(square)).y;
        let church_side = if turn > 0.0 { -1.0 } else { 1.0 };
        let mountain = track.style == Style::Mountain;
        for side in [1.0f32, -1.0] {
            // In a harbour the sea takes one side
            if super::coast::seaside(track, wrap(street.start + (from + to) * 0.5 * metre)) == Some(side) {
                continue;
            }
            let church = side == church_side && to - from > 80.0;
            let mut s = from + rng.range(0.5, 4.0);
            let mut open = from;
            let close = |site: &mut Site, a: f32, b: f32, rng: &mut Rng| {
                if b - a < 2.6 {
                    return;
                }
                let border = if rng.chance(0.55) { Border::Bed } else { Border::Railing };
                site.edges.push(Edge { start: wrap(street.start + a * metre), len: (b - a) * metre, side, border, seed: rng.next_u32() });
            };
            let mut since = 0;
            while s < to {
                if church && s + 10.0 > square - 11.0 && s < square + 11.0 {
                    let t = wrap(street.start + square * metre);
                    let f = track.frame(t);
                    let out = f.left * side;
                    let at = f.pos + out * (front + 19.0);
                    if track.closest(at.x, at.z).1 > front + 14.0 {
                        let stand = Vec3::new(at.x, terrain.height(at.x, at.z).max(f.pos.y - 1.0), at.z);
                        site.plots.push(Plot { kind: Building::Church, at: facing(stand, -out), seed: rng.next_u32(), size: Vec3::ZERO });
                    }
                    s = square + 11.0;
                    since = 0;
                    continue;
                }
                let chalet = mountain && rng.chance(0.5);
                let size = if chalet { Vec3::new(11.6, 2.0, 8.0) } else { Vec3::new(rng.range(7.2, 11.2), if rng.chance(0.28) { 3.0 } else { 2.0 }, rng.range(7.0, 8.6)) };
                if s + size.x > to {
                    break;
                }
                let t = wrap(street.start + (s + size.x / 2.0) * metre);
                let f = track.frame(t);
                let out = f.left * side;
                // In a bend, the corners must not come over the pavement
                let mut away = front + if chalet { 1.5 } else { 0.0 };
                for _ in 0..12 {
                    let clear = [-0.5, 0.0, 0.5].iter().all(|k| {
                        let p = f.pos + out * away + f.heading * size.x * *k;
                        track.closest(p.x, p.z).1 > front - 0.12
                    });
                    if clear {
                        break;
                    }
                    away += 0.12;
                }
                let centre = f.pos + out * (away + size.z / 2.0);
                let fits = [(-0.5, 0.0), (0.5, 0.0), (-0.5, 0.5), (0.5, 0.5)].iter().all(|(a, b)| {
                    let p = centre + f.heading * size.x * *a + out * size.z * *b;
                    let (_, d) = track.closest(p.x, p.z);
                    d > front + 1.0 && (terrain.height(p.x, p.z) - f.pos.y).abs() < 2.4
                }) && site.plots.iter().all(|o| o.at.translation.distance(centre) > (size.x + if o.kind == Building::Church { 20.0 } else { o.size.x }) * 0.5 - 0.4);
                if !fits || away > front + 2.6 {
                    s += 3.0;
                    continue;
                }
                close(site, open, s + 0.1, &mut rng);
                site.plots.push(Plot {
                    kind: if chalet { Building::Chalet } else { Building::Townhouse },
                    at: facing(centre.with_y(f.pos.y + 0.03), -out),
                    seed: rng.next_u32(),
                    size,
                });
                open = s + size.x - 0.1;
                since += 1;
                s = open + if since < 3 && rng.chance(0.42) { 0.25 } else { since = 0; rng.range(5.0, 11.0) };
                if chalet {
                    // Its front stands back: the bed goes on before it, up to the door
                    open -= size.x;
                    let door = size.x / 2.0;
                    close(site, open, open + door - 1.4, &mut rng);
                    open += door + 1.4;
                }
            }
            close(site, open, to, &mut rng);
        }
        // Lamp posts, only where there is no house to carry a lantern
        let mut s = from + 6.0;
        let mut side = 1.0;
        while s < to {
            let t = wrap(street.start + s * metre);
            let f = track.frame(t);
            // clear of the walls and of their capping stones
            let foot = f.pos + f.left * side * (front - 0.62);
            if site.edges.iter().any(|e| e.side == side && wrap(t - e.start) * track.length > 0.8 && wrap(t - e.start) < e.len - 0.8 * metre) {
                let to_road = -f.left * side;
                site.lamps.push(facing(foot, to_road));
                side = -side;
                s += 19.0;
            } else {
                s += 2.0;
                side = if s as usize % 4 < 2 { -side } else { side };
            }
        }
    }
    // Shrubs and small trees in the gardens
    let mut rng = Rng::new(track.spec.look() ^ 0x5747);
    for e in site.edges.clone() {
        let metres = e.len * track.length;
        let mut s = 1.0;
        while s < metres - 0.8 {
            let f = track.frame(wrap(e.start + s * metre));
            let away = front + if e.border == Border::Bed { BED + 0.9 } else { 0.9 } + rng.f() * 1.4;
            let p = f.pos + f.left * e.side * away;
            site.shrubs.push((Vec3::new(p.x, terrain.height(p.x, p.z) - 0.05, p.z), rng.range(0.7, 1.7)));
            s += rng.range(1.3, 3.0);
        }
        // Trees whose shade falls across the road
        let mut s = rng.range(2.0, 4.0);
        while s < metres - 1.5 {
            let f = track.frame(wrap(e.start + s * metre));
            let p = f.pos + f.left * e.side * (front + rng.range(3.2, 4.6));
            let free = site.plots.iter().all(|o| {
                let q = o.at.rotation.inverse() * (p - o.at.translation);
                let reach = if o.kind == Building::Church { Vec2::new(6.5, 14.0) } else { Vec2::new(o.size.x.max(8.0), o.size.z.max(7.0)) * 0.5 + 1.4 };
                q.x.abs() > reach.x || q.z.abs() > reach.y
            });
            if free {
                site.trees.push((Vec3::new(p.x, terrain.height(p.x, p.z) - 0.05, p.z), rng.range(0.55, 0.85)));
            }
            s += rng.range(6.0, 9.0);
        }
    }
}

fn facing(at: Vec3, front: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)))
}

// --- Plants made of small faces -------------------------------------------------------------------------------------

/// One leaf or petal: a folded lozenge around `c`, looking towards `n`
fn blade(s: &mut Shape, c: Vec3, n: Vec3, soft: Vec3, roll: f32, long: f32, wide: f32, color: Vec4) {
    let turn = Quat::from_rotation_arc(Vec3::Z, n) * Quat::from_rotation_z(roll);
    let light = (n * 0.45 + soft).normalize_or(n);
    // Rounded, folded along its midrib, which is paler than the edges
    let pale = (color.truncate() * 1.16).extend(color.w);
    let dark = (color.truncate() * 0.86).extend(color.w);
    let mut put = |x: f32, y: f32, z: f32, c_: Vec4| s.vertex(c + turn * Vec3::new(x * wide, y * long, z * wide), light, Vec2::ZERO, c_);
    let (foot, tip) = (put(0.0, -0.96, 0.0, pale), put(0.0, 0.90, 0.0, pale));
    let (a, b) = (put(0.84, -0.46, -0.35, dark), put(0.78, 0.56, -0.35, dark));
    let (d, e) = (put(-0.78, 0.56, -0.35, dark), put(-0.84, -0.46, -0.35, dark));
    s.quad(foot, a, b, tip);
    s.quad(foot, tip, d, e);
}
/// A leaf of ivy, with its lobes
fn lobed(s: &mut Shape, c: Vec3, n: Vec3, soft: Vec3, roll: f32, size: f32, color: Vec4) {
    let turn = Quat::from_rotation_arc(Vec3::Z, n) * Quat::from_rotation_z(roll);
    let light = (n * 0.6 + soft).normalize_or(n);
    const HALF: [(f32, f32, f32); 5] = [(0.0, -0.34, 0.0), (0.52, -0.66, -0.16), (0.94, 0.02, -0.26), (0.42, 0.24, -0.06), (0.0, 1.06, -0.20)];
    let vein = (color.truncate() * 1.34 + Vec3::new(0.012, 0.018, 0.004)).extend(color.w);
    let mut put = |x: f32, y: f32, z: f32, c_: Vec4| s.vertex(c + turn * Vec3::new(x, y, z) * size, light, Vec2::ZERO, c_);
    let heart = put(0.0, 0.05, 0.05, vein);
    let rim = |k: usize| (color.truncate() * [1.15, 0.84, 0.80, 1.02, 0.88][k]).extend(color.w);
    let right: Vec<u32> = (0..5).map(|k| put(HALF[k].0, HALF[k].1, HALF[k].2, rim(k))).collect();
    let left: Vec<u32> = (1..4).map(|k| put(-HALF[k].0, HALF[k].1, HALF[k].2, rim(k))).collect();
    s.quad(heart, right[0], right[1], right[2]);
    s.quad(heart, right[2], right[3], right[4]);
    s.quad(heart, right[4], left[2], left[1]);
    s.quad(heart, left[1], left[0], right[0]);
}
fn tone(c: u32, k: f32, kind: f32) -> Vec4 {
    let c = hex(c, kind);
    (c.truncate() * k).extend(kind)
}
fn anywhere(rng: &mut Rng) -> Vec3 {
    let (y, a) = (rng.centered() * 2.0, rng.f() * TAU);
    let r = (1.0 - y * y).max(0.0).sqrt();
    Vec3::new(r * a.cos(), y, r * a.sin())
}

#[derive(Clone, Copy)]
struct Bloom {
    colors: [u32; 3],
    /// Radius of a head, petals on it, and how many heads per square metre of foliage
    head: f32,
    petals: usize,
    density: f32,
}
const GERANIUM: Bloom = Bloom { colors: [0xe0201c, 0xc81418, 0xf23a2a], head: 0.08, petals: 12, density: 30.0 };
const HYDRANGEA: Bloom = Bloom { colors: [0xe89ac8, 0xd878b4, 0xf6b8d8], head: 0.15, petals: 40, density: 8.5 };
const SNOWBALL: Bloom = Bloom { colors: [0xf6f2e2, 0xe9ecd2, 0xfffaf0], head: 0.15, petals: 40, density: 8.5 };

/// A cushion of leaves with round heads of flowers on it. `near`: 1 close by, less from afar
fn cushion(s: &mut Shape, rng: &mut Rng, t: Transform, radii: Vec3, leaves: &[u32], leaf: f32, bloom: Option<Bloom>, near: bool) {
    let area = 2.0 * PI * ((radii.x * radii.y + radii.x * radii.z + radii.y * radii.z) / 3.0);
    let (share, grown) = if near { (1.0, 1.25) } else { (0.1, 3.4) };
    // A dark heart, so that one never sees through it
    let mut heart = Shape::sphere(1.0, if near { 8 } else { 5 }).tinted(tone(0x34541f, 0.8, LEAF));
    heart.vertices.iter_mut().for_each(|v| v.uv = Vec2::ZERO);
    s.add(&heart, t * Transform::from_scale(radii * if near { 0.68 } else { 0.56 }));
    let count = (area / (leaf * leaf * 1.75) * share) as usize;
    let place = |rng: &mut Rng, low: f32| {
        let mut d = anywhere(rng);
        if d.y < low {
            d.y = -d.y;
        }
        let out = t.rotation * (d / radii).normalize();
        (t.transform_point(d * radii * (0.9 + rng.f() * 0.18)), out)
    };
    for _ in 0..count {
        let (c, out) = place(rng, -0.45);
        let n = (out + anywhere(rng) * 0.55).normalize_or(out);
        let shade = 0.55 + 0.6 * rng.f();
        blade(s, c, n, out, rng.f() * TAU, leaf * grown, leaf * 0.62 * grown, tone(*rng.pick(leaves), shade, LEAF));
    }
    let Some(b) = bloom else { return };
    for _ in 0..(area * b.density).max(1.0) as usize {
        let (c, out) = place(rng, -0.25);
        let c = c + out * b.head * 0.55;
        let color = *rng.pick(&b.colors);
        let petals = if near { b.petals } else { 3 };
        let size = b.head * if near { (9.0 / b.petals as f32).sqrt() * 0.62 } else { 0.75 };
        for _ in 0..petals {
            let d = (anywhere(rng) + out * 0.45).normalize_or(out);
            blade(s, c + d * b.head * 0.9, d, d, rng.f() * TAU, size, size * 0.85, tone(color, 0.72 + rng.f() * 0.45, LEAF));
        }
    }
}

const GREENS: [u32; 4] = [0x5e8c2c, 0x47762a, 0x7aa53a, 0x3b6324];

fn geranium_box(s: &mut Shape, rng: &mut Rng, t: Transform, w: f32, near: bool) {
    s.beam(Vec3::new(w, 0.2, 0.22), t, hex(0xa8593a, PLASTER));
    let count = (w / 0.34).ceil() as usize;
    for k in 0..count {
        let x = (k as f32 + 0.5) / count as f32 * w - w / 2.0;
        let r = Vec3::new(0.24, rng.range(0.17, 0.24), 0.2);
        cushion(s, rng, t * at(x, 0.17, 0.05), r, &GREENS, 0.05, Some(GERANIUM), near);
    }
}
fn pot(s: &mut Shape, rng: &mut Rng, t: Transform, near: bool) {
    let mut clay = Shape::lathe_y(&[(0.0, 0.0), (0.0, 0.17), (0.38, 0.27), (0.42, 0.31), (0.5, 0.31), (0.5, 0.25), (0.44, 0.0)], if near { 18 } else { 8 }).smooth(0.5).tinted(hex(0xb8653f, PLASTER));
    clay.vertices.iter_mut().for_each(|v| v.uv = Vec2::new(v.pos.x + v.pos.z, v.pos.y));
    s.add(&clay, t);
    cushion(s, rng, t * at(0.0, 0.72, 0.0), Vec3::new(0.36, 0.3, 0.36), &GREENS, 0.055, Some(GERANIUM), near);
}
/// Lavender: a sheaf of thin stems, their tips purple
fn lavender(s: &mut Shape, rng: &mut Rng, t: Transform, r: f32, near: bool) {
    cushion(s, rng, t * at(0.0, r * 0.35, 0.0), Vec3::new(r, r * 0.6, r), &[0x7d8f68, 0x687d55, 0x8e9f78], 0.05, None, near);
    let count = if near { 38 } else { 12 };
    for _ in 0..count {
        let lean = Vec3::new(rng.centered() * 1.3, 1.0, rng.centered() * 1.3).normalize();
        let foot = Vec3::new(lean.x, 0.2, lean.z) * r * 0.8;
        let tip = foot + lean * r * rng.range(1.3, 1.75);
        let color = *rng.pick(&[0x7a5cc0, 0x6a4ab4, 0x9478d4]);
        let steps = if near { 4 } else { 1 };
        for k in 0..steps {
            let c = t.transform_point(tip.lerp(foot, k as f32 * 0.085));
            let n = (Vec3::new(rng.centered(), 0.35, rng.centered()) * 2.0).normalize_or(Vec3::Y);
            let size = if near { 0.042 } else { 0.095 };
            blade(s, c, n, Vec3::Y * 0.6 + n * 0.4, rng.centered(), size * 1.6, size, tone(color, 0.7 + rng.f() * 0.5, LEAF));
        }
    }
}
/// Yellow daisies with a dark heart
fn daisies(s: &mut Shape, rng: &mut Rng, t: Transform, r: f32, near: bool) {
    cushion(s, rng, t * at(0.0, r * 0.45, 0.0), Vec3::new(r, r * 0.75, r), &GREENS, 0.06, None, near);
    for _ in 0..if near { 20 } else { 14 } {
        let mut d = anywhere(rng);
        d.y = d.y.abs() + 0.15;
        let d = d.normalize();
        let c = t.transform_point(Vec3::Y * r * 0.45 + d * Vec3::new(r, r * 0.95, r) * 1.1);
        let n = (d + Vec3::Y * 0.5).normalize();
        let turn = Quat::from_rotation_arc(Vec3::Z, n);
        let color = *rng.pick(&[0xf6b81c, 0xf2a614, 0xffcc3a]);
        if near {
            for k in 0..9 {
                let a = k as f32 / 9.0 * TAU;
                let out = turn * Vec3::new(a.cos(), a.sin(), 0.0);
                blade(s, c + out * 0.052, n, d, a - FRAC_PI_2, 0.046, 0.017, tone(color, 0.85 + rng.f() * 0.25, LEAF));
            }
            blade(s, c + n * 0.012, n, d, 0.0, 0.026, 0.026, tone(0x3a2010, 1.0, LEAF));
        } else {
            blade(s, c, n, d, 0.0, 0.1, 0.1, tone(color, 0.9, LEAF));
        }
    }
}

/// Climbing plant on a wall that looks along +z: stems that wander upwards, leaves all along them
pub(super) fn ivy(s: &mut Shape, rng: &mut Rng, t: Transform, foot: f32, spread: f32, top: f32, holes: &[Opening], near: bool) {
    let greens = [0x62802e, 0x50702a, 0x3d5d22, 0x76923c, 0x31501e];
    let stems = (spread * 9.0) as usize + 4;
    for k in 0..stems {
        let mut p = Vec2::new(foot + (k as f32 / stems as f32 - 0.5) * spread * 0.8, 0.0);
        // Tongues of unequal height, lower and lower towards the sides: a creeper is never a rectangle
        let side = ((k as f32 + 0.5) / stems as f32 * 2.0 - 1.0).abs();
        let height = top * rng.range(0.55, 1.0) * if spread > 1.6 { 1.0 - 0.72 * side.powf(1.4) } else { 1.0 };
        let lean = (k as f32 / stems as f32 - 0.5) * 0.6;
        let mut wander = 0.0;
        while p.y < height {
            wander = (wander + rng.centered() * 0.5) * 0.9;
            p += Vec2::new((lean + wander) * 0.1, 0.1);
            // Fuller at the foot and under the eaves than in the middle
            let f = p.y / top;
            let reach = 0.24 + 0.26 * (f * 2.0 - 1.0).powi(2);
            let count = if near { 6 } else { 2 };
            for _ in 0..count {
                let q = p + Vec2::new(rng.centered() * 2.0 * reach, rng.centered() * 0.3);
                if q.y > top || holes.iter().any(|o| q.x > o.x - 0.1 && q.x < o.x + o.w + 0.1 && q.y > o.y - 0.05 && q.y < o.y + o.h + 0.05) {
                    continue;
                }
                let out = rng.f() * rng.f() * 0.22 + 0.05;
                let n = Vec3::new(rng.centered() * 1.2, rng.f() * 0.9, 1.0).normalize();
                let size = rng.range(0.055, 0.115) * if near { 1.0 } else { 1.8 };
                let shade = 0.55 + out * 2.2 + rng.f() * 0.25;
                let c = t.transform_point(Vec3::new(q.x, q.y, out));
                let (n, soft) = (t.rotation * n, t.rotation * Vec3::new(0.0, 0.35, 0.9));
                let color = tone(*rng.pick(&greens), shade, LEAF);
                if near {
                    // They hang: their tips point to the ground, more or less
                    lobed(s, c, n, soft, PI + rng.centered() * 2.4, size, color);
                } else {
                    blade(s, c, n, soft, rng.f() * TAU, size, size * 0.8, color);
                }
            }
        }
    }
}

// --- The house -------------------------------------------------------------------------------------------------------

const IRON: u32 = 0x1d2022;

/// Wrought-iron balustrade along x, its foot at the origin of `t`
fn balustrade(s: &mut Shape, t: Transform, w: f32, h: f32, near: bool) {
    let iron = hex(IRON, LACQUER);
    for (y, r) in [(0.05, 0.03), (h - 0.14, 0.022), (h, 0.045)] {
        s.beam(Vec3::new(w, r, r.max(0.03)), t * at(0.0, y, 0.0), iron);
    }
    if !near {
        return;
    }
    let count = (w / 0.125).round() as usize;
    for k in 0..=count {
        let x = (k as f32 / count as f32 - 0.5) * (w - 0.02);
        s.beam(Vec3::new(0.017, h, 0.017), t * at(x, h / 2.0, 0.0), iron);
        if k < count {
            // Rings between the two upper rails, and a scroll low down
            let ring = Shape::torus(0.05, 0.008, 10, 4).tinted(iron);
            let up = Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2));
            s.add(&ring, t * at(x + 0.0625, h - 0.07, 0.0) * up);
            if k % 2 == 0 {
                s.add(&ring, t * at(x + 0.0625, h * 0.42, 0.0) * up);
            }
        }
    }
}

/// Lantern on a scrolled bracket; its light is at the returned point of the wall's frame
pub fn lantern(s: &mut Shape, t: Transform, near: bool) -> Vec3 {
    let iron = hex(IRON, LACQUER);
    if near {
        s.beam(Vec3::new(0.05, 0.55, 0.03), t * at(0.0, 0.0, 0.015), iron);
        let arm: Vec<Vec3> = (0..=10).map(|k| { let a = k as f32 / 10.0 * PI * 0.62; Vec3::new(0.0, -0.22 + a.sin() * 0.46, 0.02 + (1.0 - a.cos()) * 0.44) }).map(|p| t.transform_point(p)).collect();
        s.add(&Shape::tube(&arm, |_| 0.016, 6).tinted(iron), Transform::IDENTITY);
        s.beam(Vec3::new(0.022, 0.022, 0.62), t * at(0.0, 0.25, 0.31), iron);
    }
    let head = t * at(0.0, 0.02, 0.6);
    // Four slanted panes under a small roof
    let (lo, hi, h) = (0.085, 0.145, 0.17);
    for k in 0..4 {
        let r = head * yaw(k as f32 * FRAC_PI_2);
        let p = [(-lo, -h, lo), (lo, -h, lo), (hi, h, hi), (-hi, h, hi)].map(|(x, y, z)| r.transform_point(Vec3::new(x, y, z)));
        s.board(p, hex(0xffcf8a, LAMP));
        s.tri([(-hi - 0.03, h, hi + 0.03), (hi + 0.03, h, hi + 0.03), (0.0, h + 0.17, 0.0)].map(|(x, y, z)| r.transform_point(Vec3::new(x, y, z))), [Vec2::ZERO; 3], iron);
        s.beam(Vec3::new(0.02, h * 2.05, 0.02), r * at((lo + hi) / 2.0, 0.0, (lo + hi) / 2.0) * Transform::from_rotation(Quat::from_rotation_x(0.17)), iron);
    }
    s.beam(Vec3::new(0.2, 0.03, 0.2), head * at(0.0, -h - 0.015, 0.0), iron);
    s.beam(Vec3::new(0.03, 0.12, 0.03), head * at(0.0, h + 0.2, 0.0), iron);
    Vec3::new(0.0, 0.02, 0.6)
}

/// Round-headed door of planks in a surround of cut stones
#[allow(clippy::too_many_arguments)]
fn portal(s: &mut Shape, rng: &mut Rng, t: Transform, x: f32, w: f32, h: f32, near: bool, wood: Vec4) {
    let stone = |rng: &mut Rng| hex(0xffffff, STONE) * Vec4::new(1.55, 1.4, 1.14, 1.0) * Vec4::splat(0.9 + rng.f() * 0.2).with_w(1.0);
    let r = w / 2.0;
    let spring = h - r;
    // The leaf, set back against the jambs that stand proud of the wall
    let mut rim = vec![Vec2::new(r, 0.0)];
    rim.extend((0..=12).map(|k| Vec2::from_angle(k as f32 / 12.0 * PI) * r + Vec2::Y * spring));
    rim.push(Vec2::new(-r, 0.0));
    let c = Vec2::new(0.0, h * 0.4);
    for k in 0..rim.len() {
        let (a, b) = (rim[k], rim[(k + 1) % rim.len()]);
        s.tri([c, a, b].map(|p| t.transform_point(Vec3::new(x + p.x, p.y, 0.012))), [c, a, b], wood);
    }
    if near {
        for m in [-1.0f32, 1.0] {
            for (y, tall) in [(0.55, 0.75), (1.4, 0.62)] {
                s.block(Vec3::new(r * 0.66, tall, 0.04), t * at(x + m * r * 0.48, y, 0.03), wood * Vec4::new(0.86, 0.86, 0.86, 1.0));
            }
            s.beam(Vec3::new(0.03, 0.22, 0.05), t * at(x + m * 0.07, 1.05, 0.06), hex(0x3a3228, METAL));
        }
        s.beam(Vec3::new(0.035, spring, 0.03), t * at(x, spring / 2.0, 0.03), wood * Vec4::new(0.5, 0.5, 0.5, 1.0));
        // Jambs, then the stones of the arch
        let rows = (spring / 0.34).round().max(1.0) as usize;
        let tall = spring / rows as f32;
        for m in [-1.0f32, 1.0] {
            for k in 0..rows {
                let long = if k % 2 == 0 { 0.44 } else { 0.3 };
                s.block(Vec3::new(long, tall - 0.015, 0.15), t * at(x + m * (r + long / 2.0), (k as f32 + 0.5) * tall, 0.06), stone(rng));
            }
        }
        let stones = 9;
        for k in 0..stones {
            let a = (k as f32 + 0.5) / stones as f32 * PI;
            let deep = 0.36 + if k == stones / 2 { 0.1 } else { 0.0 };
            let m = Vec2::from_angle(a) * (r + deep / 2.0);
            s.block(Vec3::new(deep, (r + deep * 0.5) * PI / stones as f32 - 0.012, 0.15), t * at(x + m.x, spring + m.y, 0.06) * Transform::from_rotation(Quat::from_rotation_z(a)), stone(rng));
        }
    }
    s.block(Vec3::new(w + 0.7, 0.13, 0.42), t * at(x, 0.0, 0.18), stone(rng));
}

/// Louvred shutter folded back on the wall
fn shutter(s: &mut Shape, t: Transform, w: f32, h: f32, color: Vec4, near: bool) {
    let dark = color * Vec4::new(0.72, 0.72, 0.72, 1.0);
    if !near {
        s.beam(Vec3::new(w, h, 0.05), t, color * Vec4::new(0.88, 0.88, 0.88, 1.0));
        return;
    }
    s.beam(Vec3::new(w - 0.02, h - 0.02, 0.02), t * at(0.0, 0.0, -0.012), dark);
    for x in [-1.0f32, 1.0] {
        s.beam(Vec3::new(0.065, h, 0.05), t * at(x * (w / 2.0 - 0.032), 0.0, 0.0), color);
    }
    for y in [-0.5f32, 0.0, 0.5] {
        s.beam(Vec3::new(w, 0.075, 0.05), t * at(0.0, y * (h - 0.075), 0.0), color);
    }
    let slats = (h / 0.075) as usize;
    for k in 0..slats {
        let y = (k as f32 + 0.5) / slats as f32 * h - h / 2.0;
        s.beam(Vec3::new(w - 0.1, 0.055, 0.012), t * at(0.0, y, 0.008) * Transform::from_rotation(Quat::from_rotation_x(0.6)), color);
    }
}

pub struct Built {
    pub shape: Shape,
    pub smoke: Vec3,
    /// Where the lanterns shine, in the frame of the house
    pub lanterns: Vec<Vec3>,
    /// Middle of the windows lit on the street side
    pub panes: Vec<Vec3>,
    /// Those of the other sides
    pub aside: Vec<Vec3>,
}

/// Width of the picture of a shop front, in metres
pub const SHOP_CELL: f32 = 3.72;
fn bays(size: Vec3) -> usize {
    ((size.x - 0.6) / 2.55).floor().max(2.0) as usize
}
fn door_bay(seed: u32, size: Vec3) -> usize {
    Rng::new(seed ^ 0x77d1).below(bays(size))
}
/// Where the door is, from the middle of the front
pub fn door_place(seed: u32, size: Vec3) -> f32 {
    (door_bay(seed, size) as f32 + 0.5) * size.x / bays(size) as f32 - size.x / 2.0
}
/// Which shop takes the ground floor, if any: its picture in the plate
pub fn shop(seed: u32, size: Vec3) -> Option<usize> {
    let mut rng = Rng::new(seed ^ 0x5e0b);
    (rng.chance(0.42) && size.x / bays(size) as f32 > 2.68).then(|| 8 + rng.below(8))
}

/// A house on the street, its front towards +z, its door at the level of the pavement
/// `coast`: in the pinks and creams of the harbour
pub fn townhouse(seed: u32, size: Vec3, near: bool, coast: bool) -> Built {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let (w, d, floors) = (size.x, size.z, size.y as usize);
    // One family of colours for the whole village
    let walls = [0xefd0a8u32, 0xf1dcc2, 0xe6b596, 0xefe0cc, 0xdba184, 0xcfd0c8, 0xeec6ae, 0xefe6da, 0xe6c098, 0xc6c9c0, 0xd98f78];
    let walls = if coast { [0xf0b8a8, 0xf5e0cc, 0xe89c86, 0xf2c8a2, 0xf6eadb, 0xf0c0b4, 0xf5e0cc, 0xe8a890, 0xf2d8a8, 0xc8d6d4, 0xf6eadb] } else { walls };
    // One house in five shows its stones
    let bare = !coast && rng.chance(0.2);
    let walls = if bare { hex(0xffffff, STONE) * Vec4::new(1.42, 1.32, 1.14, 1.0) } else { hex(*rng.pick(&walls), PLASTER) * Vec4::new(1.12, 1.10, 1.06, 1.0) };
    let joinery = [0x4f8a7cu32, 0x5f8f7e, 0x4a7f86, 0x3f6f92, 0x6f8f5c, 0x7d3a33, 0x6d7f8c, 0xd8d2c0, 0x5a6f4e, 0x8a5a34, 0x6f97a6];
    let blind = hex(*rng.pick(&joinery), PAINT);
    let entrance = hex(*rng.pick(&[0x8c5228, 0x8c5228, 0x3c6484, 0x7c2e2a, 0x5f7d4c, 0x7a4a28, 0x3f7a78, 0x4f6a5a]), WOOD);
    let roof = hex(*rng.pick(&[0xb9775c, 0xa9694f, 0xc08d72, 0x9a6350, 0xae8470, 0x8c6a5c]), TILES);
    let shop = shop(seed, size).is_some();
    let timber = hex(0x7a4e2c, WOOD);
    let stone = hex(0xffffff, STONE) * Vec4::new(1.5, 1.34, 1.08, 1.0);
    let dressed = hex(0xe8dabc, DRESSED) * Vec4::new(1.15, 1.15, 1.15, 1.0);
    let frame = hex(*rng_pick(seed, &[0xbdb7a9, 0xc9c2b2, 0xa9b0ad, 0xb7ab97]), PAINT);
    let storeys = [2.95f32, 2.75, 2.6];
    let base = 0.08;
    let height = base + storeys[..floors].iter().sum::<f32>() + 0.15;
    let rise = d * rng.range(0.2, 0.26);
    let over = 0.75;
    let mut lanterns = vec![];
    let (mut panes, mut aside) = (vec![], vec![]);

    let bays = bays(size);
    let door_bay = door_bay(seed, size);
    let climbs = rng.chance(0.72);
    let climb_side = if door_bay * 2 < bays { 1.0f32 } else { -1.0 };
    for side in 0..4 {
        let (len, off) = if side % 2 == 0 { (w, d / 2.0) } else { (d, w / 2.0) };
        let t = yaw(side as f32 * FRAC_PI_2) * at(-len / 2.0, 0.0, off);
        let gable = side % 2 == 1;
        let count = if side == 0 { bays } else { ((len - 0.8) / 3.2).floor().max(1.0) as usize };
        let mut holes: Vec<(Opening, usize, bool)> = vec![];
        for floor in 0..floors {
            let y = base + storeys[..floor].iter().sum::<f32>();
            for k in 0..count {
                let x = (k as f32 + 0.5) * len / count as f32;
                if side == 0 && floor == 0 && k == door_bay || side != 0 && rng.chance(if gable { 0.12 } else { 0.4 }) {
                    continue;
                }
                // Tall windows open on the balcony of the first floor
                let tall = side == 0 && floor == 1 && !shop && (k == door_bay || k + 1 == door_bay || door_bay == 0 && k == 1);
                let (ow, oh, oy) = if tall { (0.98, 2.05, y + 0.06) } else if floor == 2 { (0.82, 1.05, y + 0.85) } else { (0.92, 1.3, y + 0.92) };
                holes.push((Opening { x: x - ow / 2.0, y: oy, w: ow, h: oh }, floor, tall));
            }
        }
        s.wall(t * at(0.0, -2.6, 0.0), len, 2.6, -2.6, &[], 0.0, stone);
        let cut: Vec<Opening> = holes.iter().map(|h| h.0).collect();
        // What stands out of this front, and the shade it leaves on the wall
        let mut ledges = vec![];
        if !gable {
            ledges.push(Ledge { x0: -over, x1: len + over, y: height - 0.16, h: 0.3, out: over });
        } else {
            ledges.push(Ledge { x0: 0.0, x1: len, y: height + 0.1, h: 0.2, out: 0.35 });
        }
        for (o, floor, tall) in &holes {
            let c = o.x + o.w / 2.0;
            let (half, out) = if side == 0 && !tall && *floor > 0 { (o.w / 2.0 + 0.15, 0.42) } else { (o.w / 2.0 + 0.1, 0.15) };
            if near {
                ledges.push(Ledge { x0: c - half, x1: c + half, y: o.y - 0.16, h: 0.14, out });
                // The lintel and the two leaves folded back
                let leaf = o.w * 0.52 + 0.03;
                if side != 2 {
                    ledges.push(Ledge { x0: o.x - leaf, x1: o.x + o.w + leaf, y: o.y, h: o.h + 0.04, out: 0.075 });
                }
            }
        }
        if side == 0 && floors > 1 && !shop {
            let door = (door_bay as f32 + 0.5) * len / count as f32;
            let doors: Vec<(f32, f32)> = holes.iter().filter(|h| h.2).map(|h| (h.0.x, h.0.x + h.0.w)).chain([(door - 0.5, door + 0.5)]).collect();
            let left = doors.iter().map(|o| o.0).fold(f32::MAX, f32::min) - 0.62;
            let right = doors.iter().map(|o| o.1).fold(f32::MIN, f32::max) + 0.62;
            ledges.push(Ledge { x0: left, x1: right, y: base + storeys[0] - 0.09, h: 0.16, out: 0.86 });
        }
        s.shaded_wall(t, len, height, 0.0, &cut, 0.24, walls, &ledges);
        if gable {
            s.pediment(t * at(0.0, height, 0.0), len, rise, height, walls);
        }
        // Foot of rubble, stones at the corners that climb irregularly
        s.block(Vec3::new(len + 0.1, 0.62, 0.1), t * at(len / 2.0, 0.24, 0.015), stone);
        if near && side != 2 {
            for end in [0.0f32, 1.0] {
                let mut y = 0.56;
                while y < height * if (side + end as usize) % 2 == 0 { 0.98 } else { 0.55 } {
                    let (tall, long) = (rng.range(0.24, 0.4), rng.range(0.22, 0.58));
                    let x = end * len + (0.5 - end) * 2.0 * (long / 2.0 - 0.03);
                    s.block(Vec3::new(long, tall - 0.02, 0.07), t * at(x, y + tall / 2.0, 0.012), stone * Vec4::splat(rng.range(0.85, 1.12)).with_w(1.0));
                    y += tall;
                }
            }
        }
        for (o, floor, tall) in &holes {
            let (room, lit) = (rng.f(), rng.chance(0.80));
            s.window(t, *o, room, lit, frame, None, dressed, near);
            let c = o.x + o.w / 2.0;
            if lit {
                let list = if side == 0 { &mut panes } else { &mut aside };
                list.push(t.transform_point(Vec3::new(c, o.y + o.h / 2.0, 0.1)));
            }
            if side != 2 {
                for m in [-1.0f32, 1.0] {
                    let leaf = o.w * 0.52;
                    shutter(&mut s, t * at(c + m * (o.w / 2.0 + leaf / 2.0 + 0.03), o.y + o.h / 2.0, 0.05), leaf, o.h + 0.04, blind, near);
                }
                if near {
                    // Stone lintel, slightly proud
                    s.block(Vec3::new(o.w + 0.24, 0.2, 0.06), t * at(c, o.y + o.h + 0.1, 0.0), dressed);
                }
            }
            if side == 0 && !tall && (*floor > 0 || rng.chance(0.35)) {
                let y = o.y + 0.02;
                if *floor > 0 {
                    s.block(Vec3::new(o.w + 0.3, 0.09, 0.42), t * at(c, y - 0.12, 0.2), dressed);
                    balustrade(&mut s, t * at(c, y - 0.08, 0.38), o.w + 0.24, 0.42, near);
                }
                geranium_box(&mut s, &mut rng, t * at(c, y + 0.06, 0.2), o.w + 0.1, near);
            }
        }
        if side != 0 {
            continue;
        }
        // --- What makes the front: door, balcony, lantern, pots ---
        let door = (door_bay as f32 + 0.5) * len / count as f32;
        if shop {
            // The joinery of the shop stands out of the wall; a striped awning shades it
            s.block(Vec3::new(3.16, 2.86, 0.16), t * at(door, 1.45, 0.08), hex(0x5a4632, WOOD));
            if rng.chance(0.62) {
                let cloth = hex(*rng.pick(&[0xb8392e, 0x2f6a8a, 0x3f7a4c, 0xd09a2c, 0x7a3550]), CLOTH);
                let (top, low, out, long) = (2.98f32, 2.42f32, 1.18f32, 3.3f32);
                {
                    let (c, a, b) = (cloth, door - long / 2.0, door + long / 2.0);
                    let p = |x: f32, y: f32, z: f32| t.transform_point(Vec3::new(x, y, z));
                    s.board([p(a, low, out), p(b, low, out), p(b, top, 0.2), p(a, top, 0.2)], c);
                    s.board([p(b, low - 0.012, out), p(a, low - 0.012, out), p(a, top - 0.012, 0.2), p(b, top - 0.012, 0.2)], c * Vec4::new(0.7, 0.7, 0.7, 1.0));
                    s.board([p(a, low - 0.2, out), p(b, low - 0.2, out), p(b, low, out), p(a, low, out)], c);
                }
                for x in [-1.0f32, 1.0] {
                    s.beam(Vec3::new(0.025, 0.025, out - 0.1), t * at(door + x * long * 0.48, low + 0.01, out / 2.0 + 0.05), hex(IRON, LACQUER));
                }
            }
        } else {
            portal(&mut s, &mut rng, t, door, 1.24, 2.42, near, entrance);
        }
        let doors: Vec<Opening> = holes.iter().filter(|h| h.2).map(|h| h.0).chain([Opening { x: door - 0.5, y: 0.0, w: 1.0, h: 1.0 }]).collect();
        let left = doors.iter().map(|o| o.x).fold(f32::MAX, f32::min) - 0.62;
        let right = doors.iter().map(|o| o.x + o.w).fold(f32::MIN, f32::max) + 0.62;
        if floors > 1 && !shop {
            let (c, bw, y, out) = ((left + right) / 2.0, right - left, base + storeys[0] - 0.02, 0.86);
            s.block(Vec3::new(bw, 0.14, out), t * at(c, y, out / 2.0), dressed);
            s.block(Vec3::new(bw + 0.08, 0.05, out + 0.05), t * at(c, y + 0.085, out / 2.0), dressed);
            let consoles = (bw / 1.3).round().max(2.0) as usize;
            for k in 0..consoles {
                let x = left + 0.25 + k as f32 * (bw - 0.5) / (consoles - 1) as f32;
                s.block(Vec3::new(0.2, 0.2, 0.62), t * at(x, y - 0.16, 0.3), dressed);
                s.block(Vec3::new(0.19, 0.17, 0.34), t * at(x, y - 0.33, 0.17), dressed);
            }
            let rail = 0.95;
            balustrade(&mut s, t * at(c, y + 0.1, out - 0.05), bw - 0.06, rail, near);
            for x in [left + 0.04, right - 0.04] {
                balustrade(&mut s, t * at(x, y + 0.1, out / 2.0 - 0.02) * yaw(FRAC_PI_2), out - 0.1, rail, near);
            }
            // Boxes hung on the rail
            let boxes = (bw / 1.25).floor().max(1.0) as usize;
            for k in 0..boxes {
                if rng.chance(0.85) {
                    let x = left + (k as f32 + 0.5) * bw / boxes as f32;
                    geranium_box(&mut s, &mut rng, t * at(x, y + 0.82, out + 0.1), bw / boxes as f32 - 0.16, near);
                }
            }
        }
        let beside = if door > len / 2.0 { -1.0f32 } else { 1.0 };
        let hook = t * at((door - beside * if shop { 1.95 } else { 1.12 }).clamp(0.35, len - 0.35), if shop { 2.75 } else { 2.35 }, 0.0);
        let shine = lantern(&mut s, hook, near);
        lanterns.push(hook.transform_point(shine));
        for (k, m) in [1.0f32, -1.0].iter().enumerate() {
            let x = door + m * 1.3;
            if !shop && (k == 0 || rng.chance(0.5)) && x > 0.4 && x < len - 0.4 {
                let grown = rng.range(0.85, 1.1);
                pot(&mut s, &mut rng, t * at(x, 0.0, 0.34) * Transform::from_scale(Vec3::splat(grown)), near);
            }
        }
        if climbs {
            let foot = if climb_side > 0.0 { len - 0.55 } else { 0.55 };
            let mut keep = cut.clone();
            keep.push(if shop { Opening { x: door - 1.75, y: 0.0, w: 3.5, h: 3.1 } } else { Opening { x: door - 0.95, y: 0.0, w: 1.9, h: 2.9 } });
            // It does not grow past the corners, into the air
            keep.extend([Opening { x: -20.0, y: -1.0, w: 20.0, h: 40.0 }, Opening { x: len + 0.1, y: -1.0, w: 20.0, h: 40.0 }]);
            ivy(&mut s, &mut rng, t, foot, rng_range(seed, 1.0, 1.9), height - 0.1, &keep, near);
        }
    }
    if climbs {
        // It turns the corner
        let side = if climb_side > 0.0 { 1 } else { 3 };
        let t = yaw(side as f32 * FRAC_PI_2) * at(-d / 2.0, 0.0, w / 2.0);
        ivy(&mut s, &mut rng, t, if side == 1 { 0.6 } else { d - 0.6 }, 1.5, height * 0.9, &[Opening { x: -20.0, y: -1.0, w: 20.0, h: 40.0 }, Opening { x: d + 0.1, y: -1.0, w: 20.0, h: 40.0 }], near);
    }

    s.gable_roof(at(0.0, height, 0.0), w, d, rise, over, roof, timber);
    let x = -climb_side * w * 0.3;
    let top = height + rise + 0.95;
    s.block(Vec3::new(0.8, top - height, 0.62), at(x, (top + height) / 2.0, -d * 0.1), walls);
    s.block(Vec3::new(1.0, 0.1, 0.82), at(x, top + 0.02, -d * 0.1), dressed);
    for k in [-0.3f32, 0.3] {
        s.block(Vec3::new(0.12, 0.3, 0.62), at(x + k, top + 0.2, -d * 0.1), walls);
    }
    s.block(Vec3::new(1.0, 0.08, 0.84), at(x, top + 0.38, -d * 0.1), roof);

    if near {
        let slope = Vec2::new(d / 2.0, rise).normalize();
        let zinc = hex(0x8a7c6a, PAINT);
        for z in [1.0f32, -1.0] {
            let eave = Vec3::new(0.0, height + 0.05 - slope.y * over, (d / 2.0 + slope.x * over + 0.09) * z);
            let half = w / 2.0 + over * 0.75;
            s.add(&Shape::tube(&[eave - Vec3::X * half, eave + Vec3::X * half], |_| 0.075, 8).tinted(zinc), Transform::IDENTITY);
            let x = -climb_side * (w / 2.0 - 0.14);
            let wall = d / 2.0 + 0.09;
            let path = [Vec3::new(x, eave.y, eave.z), Vec3::new(x, eave.y - 0.22, eave.z), Vec3::new(x, height - 0.62, wall * z), Vec3::new(x, 0.1, wall * z)];
            s.add(&Shape::tube(&path, |_| 0.05, 8).tinted(zinc), Transform::IDENTITY);
            for k in 0..(w / 0.62) as usize {
                let x = -w / 2.0 + 0.3 + k as f32 * 0.62;
                let t = at(x, height - slope.y * over * 0.5 - 0.02, (d / 2.0 + slope.x * over * 0.5) * z) * Transform::from_rotation(Quat::from_rotation_x(slope.y.atan2(slope.x) * z));
                s.beam(Vec3::new(0.1, 0.15, over + 0.25), t, timber);
            }
        }
    }
    Built { shape: s, smoke: Vec3::new(x, top + 0.5, -d * 0.1), lanterns, panes, aside }
}
fn rng_pick<T>(seed: u32, from: &[T]) -> &T {
    Rng::new(seed ^ 0x77a1).pick(from)
}
fn rng_range(seed: u32, a: f32, b: f32) -> f32 {
    Rng::new(seed ^ 0x1f35).range(a, b)
}

// --- Along the pavement ----------------------------------------------------------------------------------------------

/// Pavement of flat stones on both sides, down to the ground behind it
pub fn pavement(track: &Track) -> Vec<Shape> {
    let half = track.width() / 2.0;
    let slab = hex(0xffffff, PAVING) * Vec4::new(1.25, 1.14, 0.98, 1.0);
    let kerb = hex(0xd8d0c0, DRESSED) * Vec4::new(1.15, 1.15, 1.15, 1.0);
    let mut out = vec![];
    for street in &track.streets {
        let metres = street.len * track.length;
        let steps = (metres / 1.5).ceil() as usize;
        for side in [1.0f32, -1.0] {
            let mut s = Shape::default();
            for k in 0..steps {
                let (a, b) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
                let (ta, tb) = (wrap(street.start + a * street.len), wrap(street.start + b * street.len));
                if !track.on_street(ta) || !track.on_street(tb) {
                    continue;
                }
                let (ua, ub) = (a * metres, b * metres);
                let edge = PAVEMENT + SETBACK + 0.45;
                // (metres beyond the road, height)
                let profile = [(0.0, 0.0, kerb), (0.02, 0.045, kerb), (0.2, 0.045, kerb), (0.22, 0.03, slab), (edge, 0.05, slab), (edge + 0.01, -1.4, slab)];
                for q in profile.windows(2) {
                    let ((x0, y0, _), (x1, y1, c)) = (q[0], q[1]);
                    let p = |t: f32, x: f32, y: f32| track.road_point(t, (half + x) * side) + Vec3::Y * y;
                    let (v0, v1) = (x0 + y0, x1 + (y0 - y1).abs());
                    let quad = [p(ta, x0, y0), p(tb, x0, y0), p(tb, x1, y1), p(ta, x1, y1)];
                    let uv = [Vec2::new(ua, v0), Vec2::new(ub, v0), Vec2::new(ub, v1), Vec2::new(ua, v1)];
                    if side > 0.0 { s.face(quad, uv, c) } else { s.face([quad[1], quad[0], quad[3], quad[2]], [uv[1], uv[0], uv[3], uv[2]], c) }
                }
                if s.vertices.len() > 3000 {
                    out.push(std::mem::take(&mut s));
                }
            }
            // At both ends of the street the pavement comes down to the verge in a slope of trodden gravel
            let gravel = hex(0xa08c70, GRAVEL);
            for (t, dir) in [(street.start, -1.0f32), (street.start + street.len, 1.0)] {
                // where there is a pavement to come down from
                if !track.on_street(wrap(t - dir * 1.5 / track.length)) {
                    continue;
                }
                let edge = PAVEMENT + SETBACK + 0.45;
                let point = |f: f32, x: f32| {
                    let low = -0.07 - 0.62 * x - 0.5 * smoothstep(0.7, 1.0, f);
                    let y = 0.045 + (low - 0.045) * smoothstep(0.0, 1.0, f);
                    track.road_point(wrap(t + dir * (f * 6.5 - 0.05) / track.length), (half + 0.02 + x * edge) * side) + Vec3::Y * y
                };
                for i in 0..6 {
                    for j in 0..5 {
                        let (f, g, x, z) = (i as f32 / 6.0, (i + 1) as f32 / 6.0, j as f32 / 5.0, (j + 1) as f32 / 5.0);
                        let quad = [point(f, x), point(g, x), point(g, z), point(f, z)];
                        let uv = [Vec2::new(f * 6.5, x * edge), Vec2::new(g * 6.5, x * edge), Vec2::new(g * 6.5, z * edge), Vec2::new(f * 6.5, z * edge)];
                        if side * dir > 0.0 { s.face(quad, uv, gravel) } else { s.face([quad[1], quad[0], quad[3], quad[2]], [uv[1], uv[0], uv[3], uv[2]], gravel) }
                    }
                }
            }
            // Where the paving stops, it runs down on the verge, and a low wall keeps people from falling beside it
            let paved = |k: usize| track.on_street(wrap(street.start + k as f32 / steps as f32 * street.len)) && track.on_street(wrap(street.start + (k + 1) as f32 / steps as f32 * street.len));
            let ends = [((0..steps).find(|k| paved(*k)), -1.0f32), ((0..steps).rev().find(|k| paved(*k)).map(|k| k + 1), 1.0)];
            for (k, dir) in ends.into_iter().filter_map(|(k, dir)| k.map(|k| (k, dir))) {
                let t = street.start + k as f32 / steps as f32 * street.len;
                let edge = PAVEMENT + SETBACK + 0.45;
                const RUN: f32 = 6.0;
                let point = |f: f32, x: f32, deep: f32| {
                    let t = wrap(t + dir * (f * RUN - 0.03) / track.length);
                    let shoulder = track.shoulder(t).max(0.3);
                    let bank = if x < shoulder { SHOULDER_DROP * x / shoulder } else { SHOULDER_DROP + BANK_DROP * bank_profile(((x - shoulder) / BANK_REACH).min(1.0)) };
                    let y = 0.045 + (-0.14 - bank - 0.045) * smoothstep(0.0, 1.0, f);
                    track.road_point(t, (half + 0.02 + x) * side) + Vec3::Y * (y - deep)
                };
                let earth = hex(0xd9c9a8, GRAVEL) * Vec4::new(1.75, 1.72, 1.62, 1.0);
                let wall = hex(0xffffff, STONE) * Vec4::new(1.5, 1.34, 1.08, 1.0);
                let mut lay = |p: [Vec3; 4], uv: [Vec2; 4], c: Vec4| if side * dir > 0.0 { s.face(p, uv, c) } else { s.face([p[1], p[0], p[3], p[2]], [uv[1], uv[0], uv[3], uv[2]], c) };
                for i in 0..8 {
                    let (f, g) = (i as f32 / 8.0, (i + 1) as f32 / 8.0);
                    for j in 0..6 {
                        let (x, z) = (j as f32 / 6.0 * edge, (j + 1) as f32 / 6.0 * edge);
                        lay([point(f, x, 0.0), point(g, x, 0.0), point(g, z, 0.0), point(f, z, 0.0)], [Vec2::new(f * RUN, x), Vec2::new(g * RUN, x), Vec2::new(g * RUN, z), Vec2::new(f * RUN, z)], earth);
                    }
                    // Its side goes down into the bank
                    lay([point(f, edge, 0.0), point(g, edge, 0.0), point(g, edge, 4.0), point(f, edge, 4.0)], [Vec2::new(f * RUN, 0.0), Vec2::new(g * RUN, 0.0), Vec2::new(g * RUN, 4.0), Vec2::new(f * RUN, 4.0)], wall);
                }
                // The wall: it begins against the last border and dies out in the slope
                let stones = 9;
                for i in 0..stones {
                    let d = (i as f32 - 2.5) * 0.95;
                    let at = wrap(t + dir * d / track.length);
                    let f = track.frame(at);
                    let fall = |d: f32| 1.5 * smoothstep(2.5, 6.5, d);
                    let sunk = fall(d);
                    let tall = 2.6;
                    let turn = Quat::from_mat3(&Mat3::from_cols(f.left, f.heading.cross(f.left), f.heading));
                    let foot = track.road_point(at, (half + edge + 0.20) * side) + Vec3::Y * (0.72 - sunk);
                    // Outside a bend the stones are longer, or daylight shows between them
                    let beside = |d: f32| track.road_point(wrap(at + d / track.length), (half + edge + 0.20) * side).xz();
                    let long = beside(0.475).distance(beside(-0.475)) + 0.06;
                    let first = s.vertices.len();
                    s.block(Vec3::new(0.40, tall, long), Transform::from_translation(foot - Vec3::Y * tall / 2.0).with_rotation(turn), wall);
                    for v in &mut s.vertices[first..] {
                        let from = v.pos - foot;
                        let end = v.normal.dot(f.heading).abs() > 0.7;
                        v.uv = Vec2::new(40.0 + dir * d + from.dot(if end { f.left } else { f.heading }), 4.0 + if v.normal.y.abs() > 0.7 { from.dot(f.left) } else { from.y });
                    }
                    s.block(Vec3::new(0.52, 0.10, long), Transform::from_translation(foot + Vec3::Y * 0.05).with_rotation(turn), hex(0xd8d0c0, DRESSED));
                    let ahead = track.road_point(wrap(at + 0.5 / track.length), half * side).y - track.road_point(wrap(at - 0.5 / track.length), half * side).y;
                    for v in &mut s.vertices[first..] {
                        v.pos.y += (v.pos - foot).dot(f.heading) * (ahead - dir * (fall(d + 0.5) - fall(d - 0.5)));
                    }
                }
            }
            if !s.is_empty() {
                out.push(s);
            }
        }
    }
    out
}

/// Pieces of about ten metres of what borders the pavement: (middle, shape)
pub fn borders(track: &Track, edges: &[Edge], near: bool) -> Vec<(Vec3, Shape)> {
    let front = line(track) - 0.3;
    let mut out = vec![];
    for e in edges {
        let mut rng = Rng::new(e.seed);
        let metres = e.len * track.length;
        let pieces = (metres / 10.0).round().max(1.0) as usize;
        let planted = rng.below(3);
        for piece in 0..pieces {
            let (a, b) = (piece as f32 / pieces as f32 * metres, (piece + 1) as f32 / pieces as f32 * metres);
            let mut s = Shape::default();
            // `s` metres along, `x` metres behind the front of the wall, relative to the middle of the piece
            let origin = track.frame(wrap(e.start + (a + b) / 2.0 / track.length)).pos;
            let place = |along: f32, x: f32, y: f32| {
                let f = track.frame(wrap(e.start + along / track.length));
                f.pos + f.left * e.side * (front + x) + Vec3::Y * y - origin
            };
            let frame_at = |along: f32, x: f32, y: f32| {
                let f = track.frame(wrap(e.start + along / track.length));
                facing(place(along, x, y), -f.left * e.side)
            };
            match e.border {
                Border::Bed => bed(&mut s, &mut rng, a, b, metres, &place, &frame_at, planted, e.side, near),
                Border::Railing => {
                    let stone = hex(0xffffff, STONE) * Vec4::new(1.5, 1.34, 1.08, 1.0);
                    let count = ((b - a) / 2.7).round().max(1.0) as usize;
                    let step = (b - a) / count as f32;
                    for k in 0..=count {
                        let along = a + k as f32 * step;
                        if k == count && piece + 1 < pieces {
                            continue;
                        }
                        let t = frame_at(along, 0.2, 0.0);
                        s.block(Vec3::new(0.44, 1.5, 0.44), t * at(0.0, 0.33, 0.0), stone);
                        s.block(Vec3::new(0.54, 0.1, 0.54), t * at(0.0, 1.12, 0.0), hex(0xe4d8c0, PLASTER));
                        if rng.chance(0.22) {
                            pot(&mut s, &mut rng, t * at(0.0, 1.17, 0.0) * Transform::from_scale(Vec3::splat(0.62)), near);
                        }
                    }
                    for k in 0..count {
                        let middle = frame_at(a + (k as f32 + 0.5) * step, 0.2, 0.12);
                        let (p, q) = (place(a + k as f32 * step, 0.2, 0.0), place(a + (k + 1) as f32 * step, 0.2, 0.0));
                        let lean = ((q.y - p.y) / step).atan() * -e.side;
                        balustrade(&mut s, middle * Transform::from_rotation(Quat::from_rotation_z(lean)), step - 0.42, 0.78, near);
                        // Flowers of the garden come through the bars
                        let bloom = match rng.below(6) { 0 => Some(HYDRANGEA), 1 => Some(SNOWBALL), 2 => Some(GERANIUM), _ => None };
                        let r = rng.range(0.42, 0.62);
                        let there = frame_at(a + (k as f32 + 0.3 + rng.f() * 0.4) * step, 0.95, 0.28);
                        cushion(&mut s, &mut rng, there, Vec3::new(r * 1.25, r, r), &GREENS, 0.07, bloom, near);
                    }
                }
            }
            out.push((origin, s));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn bed(s: &mut Shape, rng: &mut Rng, a: f32, b: f32, metres: f32, place: &impl Fn(f32, f32, f32) -> Vec3, frame_at: &impl Fn(f32, f32, f32) -> Transform, planted: usize, side: f32, near: bool) {
    let stone = hex(0xffffff, STONE) * Vec4::new(1.45, 1.3, 1.05, 1.0);
    let cap = hex(0xffffff, STONE) * Vec4::new(1.22, 1.12, 0.94, 1.0);
    let earth = hex(0x3a2a1c, MATT);
    let high = 0.72;
    let steps = ((b - a) / 1.1).ceil() as usize;
    let back = BED;
    let put = |s: &mut Shape, q: [Vec3; 4], uv: [Vec2; 4], c: Vec4| {
        if side > 0.0 { s.face([q[1], q[0], q[3], q[2]], [uv[1], uv[0], uv[3], uv[2]], c) } else { s.face(q, uv, c) }
    };
    for k in 0..steps {
        let (u, v) = (a + (b - a) * k as f32 / steps as f32, a + (b - a) * (k + 1) as f32 / steps as f32);
        // Front of the wall, seen from the road
        let q = [place(u, 0.0, -0.4), place(v, 0.0, -0.4), place(v, 0.0, high), place(u, 0.0, high)];
        put(s, q, [Vec2::new(u, -0.4), Vec2::new(v, -0.4), Vec2::new(v, high), Vec2::new(u, high)], stone);
        // Earth, then the back wall seen from the gardens
        let q = [place(u, 0.3, high - 0.07), place(v, 0.3, high - 0.07), place(v, back, high - 0.03), place(u, back, high - 0.03)];
        put(s, q, [Vec2::ZERO; 4], earth);
        let q = [place(v, back + 0.02, -1.2), place(u, back + 0.02, -1.2), place(u, back + 0.02, high), place(v, back + 0.02, high)];
        put(s, q, [Vec2::new(v, -1.2), Vec2::new(u, -1.2), Vec2::new(u, high), Vec2::new(v, high)], stone);
        // Flat stones on top, each a little different
        let long = (v - u) * 0.985;
        let t = frame_at((u + v) / 2.0, 0.16, high + 0.035 + rng.centered() * 0.012);
        s.block(Vec3::new(long, 0.1, 0.42 + rng.centered() * 0.03), t * yaw(rng.centered() * 0.02), cap * Vec4::splat(rng.range(0.72, 1.08)).with_w(1.0));
    }
    for (end, there) in [(a, a < 0.05), (b, b > metres - 0.05)] {
        if there {
            let inward = if end == a { 0.2 } else { -0.2 };
            let t = frame_at(end + inward, 0.2, 0.0);
            // Courses of cut stone, none quite like the one under it, over a dark core that shows in the joints
            s.block(Vec3::new(0.44, 1.66, 0.44), t * at(0.0, 0.3, 0.0), stone * Vec4::new(0.34, 0.33, 0.32, 1.0));
            let mut foot = -0.5;
            while foot < 1.10 {
                let tall = rng.range(0.24, 0.36).min(1.15 - foot).max(0.06);
                let tone = rng.range(0.62, 0.90) * (0.72 + 0.28 * smoothstep(-0.1, 0.5, foot));
                let turned = yaw(rng.centered() * 0.03 + if rng.chance(0.5) { PI } else { 0.0 });
                let size = Vec3::new(0.49 + rng.centered() * 0.025, tall - 0.014, 0.49 + rng.centered() * 0.025);
                s.block(size, t * at(rng.centered() * 0.012, foot + tall / 2.0, rng.centered() * 0.012) * turned, stone * Vec4::new(tone, tone * (0.98 + rng.centered() * 0.04), tone * (0.96 + rng.centered() * 0.06), 1.0));
                foot += tall;
            }
            s.block(Vec3::new(0.62, 0.11, 0.62), t * at(0.0, 1.2, 0.0), cap);
            s.block(Vec3::new(0.36, 1.9, back), t * at(0.0, 0.0, -back / 2.0 + 0.2), stone);
        }
    }
    // Plants in groups that follow each other, two rows deep
    let mut along = a + 0.5;
    while along < b - 0.35 {
        for (x, up) in [(0.55, 0.0), (1.12, 0.12)] {
            let t = frame_at(along + rng.centered() * 0.3, x, high - 0.08 + up) * yaw(rng.f() * TAU);
            let kind = ((along / 3.2) as usize + planted + (x > 1.0) as usize) % 5;
            let grown = rng_size(rng, 0.36);
            match kind {
                0 => lavender(s, rng, t, grown, near),
                1 => daisies(s, rng, t, grown, near),
                2 | 3 => {
                    let r = rng_size(rng, 0.42);
                    cushion(s, rng, t * at(0.0, r * 0.45, 0.0), Vec3::new(r, r * 0.8, r), &GREENS, 0.07, Some(if kind == 2 { HYDRANGEA } else { SNOWBALL }), near);
                }
                _ => {
                    let r = rng_size(rng, 0.34);
                    cushion(s, rng, t * at(0.0, r * 0.4, 0.0), Vec3::new(r, r * 0.75, r), &GREENS, 0.055, Some(GERANIUM), near);
                }
            }
        }
        // Green that hangs over the wall
        if rng.chance(0.5) {
            let r = rng.range(0.16, 0.28);
            cushion(s, rng, frame_at(along, 0.02, high - 0.05), Vec3::new(r * 1.3, r, 0.14), &GREENS, 0.045, None, near);
        }
        along += rng.range(0.6, 0.78);
    }
}
fn rng_size(rng: &mut Rng, r: f32) -> f32 {
    r * rng.range(0.85, 1.25)
}
