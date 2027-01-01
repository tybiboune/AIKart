//! What gathers at the foot of a tree and hides the line where the trunk meets the ground: moss, tall grass,
//! dead leaves, mushrooms, cones, fallen twigs, wild flowers.

use super::shape::Shape;
use super::textures::plate_cell;
use aikart_sim::rng::Rng;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Pictures of the plate of the forest floor
const CEPS: usize = 0;
const OAKLING: usize = 1;
const MOSSY_STONE: usize = 2;
const DEAD_BRANCH: usize = 3;
const CONES: usize = 4;
const OAK_LEAF: usize = 5;
const CHANTERELLES: usize = 6;
const SHOOTS: usize = 7;
const MOSS: usize = 8;
const LOG: usize = 9;
const PINE_CONE: usize = 10;
const DEAD_LEAVES: usize = 11;
const FLY_AGARIC: usize = 12;
const FIRLING: usize = 13;
const TWIG: usize = 14;
const MAPLE_LEAF: usize = 15;
/// Pictures of the plate of flowers: those that go with the shade, the meadow and the south
const SHADE: [usize; 4] = [13, 4, 13, 9];
const MEADOW: [usize; 8] = [13, 0, 13, 1, 10, 12, 6, 7];
const SOUTH: [usize; 6] = [8, 2, 5, 14, 3, 8];

/// Pictures of the plate made for the joint between trunk and ground
const GRASSES: [usize; 4] = [0, 1, 2, 3];
const CLOVER: [usize; 2] = [4, 5];
const IVY: [usize; 2] = [6, 7];
const CUSHIONS: [usize; 2] = [8, 9];
const STONES: [usize; 2] = [10, 11];
const LEAVES: [usize; 2] = [12, 13];
const BRAMBLES: [usize; 2] = [14, 15];
/// Pictures of the plate of what grows on walls
const FERNS: [usize; 6] = [0, 1, 2, 3, 6, 7];
/// Pictures of the plate of creepers: ivy, roots, long ferns, garlands
const CREEPERS: [usize; 15] = [0, 2, 4, 5, 15, 2, 0, 8, 9, 6, 7, 10, 11, 14, 12];
const STONECROP: [usize; 2] = [8, 9];
const WALLFLOWERS: [usize; 4] = [10, 11, 12, 13];

/// What grows at a point of a wall or of a cliff
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Perch {
    /// In the shade and the damp: ferns
    Fern,
    /// Under a coping or an arch: moss that hangs
    Moss,
    /// In full sun: stonecrop, wallflowers, grass
    Sun,
}

/// A plant that holds on a wall: two pictures leaning out of it, one to each side
pub fn perch(s: &mut Shape, at: Vec3, out: Vec3, size: f32, sort: Perch, rng: &mut Rng) {
    let k = match sort {
        Perch::Fern => *rng.pick(&FERNS),
        Perch::Moss => *rng.pick(&CREEPERS),
        Perch::Sun if rng.chance(0.4) => *rng.pick(&STONECROP),
        Perch::Sun => *rng.pick(&WALLFLOWERS),
    };
    let uv = plate_cell(k);
    let creeps = sort == Perch::Moss;
    let hangs = creeps || STONECROP.contains(&k);
    // Where the roots are, from the bottom of the picture
    let root = if creeps { 0.95 } else if hangs { 0.84 } else if k < 4 { 0.36 } else { 0.08 };
    let along = Vec3::Y.cross(out).normalize_or(Vec3::X);
    let phase = rng.f();
    let flip = rng.chance(0.5);
    let turns: &[f32] = if creeps { &[-0.22, 0.26] } else if hangs { &[0.0] } else { &[-0.55, 0.55] };
    for turn in turns {
        let side = (along * turn.cos() + out * turn.sin()) * size * 0.5;
        let lean = if hangs { Vec3::ZERO } else { out * size * 0.30 };
        let low = at + out * 0.045 - Vec3::Y * size * root;
        let high = low + Vec3::Y * size + lean;
        let (l, r) = if flip { (uv.max.x, uv.min.x) } else { (uv.min.x, uv.max.x) };
        let sway = if hangs { 0.0 } else { 0.15 };
        // Creepers swing by their lower end
        let loose = if creeps { 0.35 } else { 0.0 };
        let ids = [(low - side, l, uv.max.y, loose, 0.75), (low + side, r, uv.max.y, loose, 0.75), (high + side, r, uv.min.y, sway, 1.0), (high - side, l, uv.min.y, sway, 1.0)]
            .map(|(p, u, v, free, shade)| s.vertex(p, (out + Vec3::Y * 0.6).normalize(), Vec2::new(u, v), Vec4::new(free, shade, phase, 1.0)));
        s.quad(ids[0], ids[1], ids[2], ids[3]);
    }
}

/// What creeps from the grass onto the edge of the road: tufts, clover, small stones, blown leaves
pub fn verge(seed: u32, soil: Soil) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let sorts: &[&[usize]] = match soil {
        Soil::Leaves | Soil::Needles => &[&LEAVES, &CUSHIONS, &GRASSES, &IVY, &STONES],
        Soil::Meadow => &[&[0, 1], &[1], &GRASSES, &CLOVER, &STONES],
        Soil::South => &[&GRASSES, &GRASSES, &STONES, &LEAVES],
    };
    for _ in 0..7 {
        let list: &[usize] = *rng.pick(sorts);
        let k = *rng.pick(list);
        let size = if k < 4 { rng.range(0.24, 0.46) } else if (10..12).contains(&k) { rng.range(0.14, 0.28) } else { rng.range(0.20, 0.34) };
        stand(&mut s, Vec3::new(rng.centered() * 0.9, if k < 4 { 0.0 } else { -size * 0.05 }, rng.centered() * 1.5), size, plate_cell(k), if k < 4 { 0.3 } else { 0.0 }, &mut rng);
    }
    s
}

/// A clump of wild flowers in the grass, one sort leading the others
pub fn bed(seed: u32, south: bool) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let sorts: &[usize] = if south { &SOUTH } else { &MEADOW };
    let lead = *rng.pick(sorts);
    for _ in 0..17 {
        let (a, r) = (rng.f() * TAU, 1.5 * rng.f().sqrt());
        let k = if rng.chance(0.6) { lead } else { *rng.pick(sorts) };
        stand(&mut s, Vec3::new(a.cos() * r, 0.0, a.sin() * r), rng.range(0.38, 0.72) * (1.0 - 0.25 * r / 1.5), plate_cell(k), 0.4, &mut rng);
    }
    s
}

/// The wreath of plants that hides the joint: grass and clover in the light, ivy, moss and leaves in the shade
pub fn skirt(soil: Soil, seed: u32, girth: f32, winter: bool) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    if winter {
        return s;
    }
    let (close, wide): (&[&[usize]], &[&[usize]]) = match soil {
        Soil::Leaves => (&[&CUSHIONS, &IVY, &LEAVES, &IVY], &[&LEAVES, &BRAMBLES, &STONES, &IVY, &GRASSES]),
        Soil::Needles => (&[&CUSHIONS, &CUSHIONS, &LEAVES], &[&STONES, &BRAMBLES, &CUSHIONS]),
        Soil::Meadow => (&[&GRASSES, &GRASSES, &CLOVER, &CUSHIONS], &[&CLOVER, &GRASSES, &STONES, &GRASSES]),
        Soil::South => (&[&GRASSES, &GRASSES, &LEAVES], &[&GRASSES, &STONES, &GRASSES]),
    };
    let put = |s: &mut Shape, sorts: &[usize], r: f32, a: f32, rng: &mut Rng| {
        let k = *rng.pick(sorts);
        let size = match k {
            0..=3 => rng.range(0.55, 0.95),
            4 | 5 => rng.range(0.36, 0.55),
            6 | 7 => rng.range(0.42, 0.72),
            8 | 9 => rng.range(0.36, 0.62),
            10 | 11 => rng.range(0.30, 0.55),
            12 | 13 => rng.range(0.40, 0.62),
            _ => rng.range(0.55, 0.95),
        };
        // Low things sink a little: their picture has a straight base
        let sunk = if k < 4 || k > 13 { 0.0 } else { size * 0.05 };
        stand(s, Vec3::new(a.cos() * r, -sunk, a.sin() * r), size, plate_cell(k), if k < 4 || k > 13 { 0.3 } else { 0.0 }, rng);
    };
    // Gaps are left, always in another place: a full ring would look planted
    let gap = rng.f() * TAU;
    let count = 13;
    for i in 0..count {
        let a = (i as f32 + rng.centered() * 0.8) / count as f32 * TAU;
        if (a - gap).cos() > 0.86 {
            continue;
        }
        let r = girth * rng.range(0.95, 1.35);
        let sorts: &[usize] = *rng.pick(close);
        put(&mut s, sorts, r, a, &mut rng);
    }
    for _ in 0..8 {
        let (a, r) = (gap + PI + rng.centered() * TAU * 0.8, girth + 0.35 + rng.f().powf(1.4) * 1.5);
        let sorts: &[usize] = *rng.pick(wide);
        put(&mut s, sorts, r, a, &mut rng);
    }
    s
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Soil {
    /// Under broad leaves, in a wood
    Leaves,
    /// Under firs
    Needles,
    /// A tree alone in the grass
    Meadow,
    /// Dry ground by the sea
    South,
}

/// Two pictures that cross, standing in the ground. The pictures stop a little above the bottom of their cell.
pub fn stand(s: &mut Shape, at: Vec3, size: f32, uv: Rect, sway: f32, rng: &mut Rng) {
    let spin = rng.f() * TAU;
    let phase = rng.f();
    let lean = Vec3::new(rng.centered(), 0.0, rng.centered()) * 0.3 * size;
    for k in 0..2 {
        let a = spin + k as f32 * FRAC_PI_2 + rng.centered() * 0.4;
        let side = Vec3::new(a.cos(), 0.0, a.sin()) * size * 0.5;
        let foot = at - Vec3::Y * size * 0.085;
        let top = foot + Vec3::Y * size + lean;
        let ids = [
            (foot - side, Vec2::new(uv.min.x, uv.max.y), 0.0, 0.55),
            (foot + side, Vec2::new(uv.max.x, uv.max.y), 0.0, 0.55),
            (top + side, Vec2::new(uv.max.x, uv.min.y), sway, 1.0),
            (top - side, Vec2::new(uv.min.x, uv.min.y), sway, 1.0),
        ]
        .map(|(p, uv, free, shade)| s.vertex(p, (Vec3::Y * 1.4 + (p - at) / size).normalize(), uv, Vec4::new(free, shade, phase, 1.0)));
        s.quad(ids[0], ids[1], ids[2], ids[3]);
    }
}

/// A picture that lies on the ground, one of its sides a little raised
fn lie(s: &mut Shape, at: Vec3, size: f32, uv: Rect, raised: f32, rng: &mut Rng) {
    let a = rng.f() * TAU;
    let (u, v) = (Vec3::new(a.cos(), 0.0, a.sin()) * size * 0.5, Vec3::new(-a.sin(), 0.0, a.cos()) * size * 0.5);
    let up = Vec3::Y * raised * size;
    let phase = rng.f();
    let ids = [
        (at - u - v, Vec2::new(uv.min.x, uv.max.y)),
        (at + u - v + up * rng.f() * 0.4, Vec2::new(uv.max.x, uv.max.y)),
        (at + u + v + up, Vec2::new(uv.max.x, uv.min.y)),
        (at - u + v + up * rng.f(), Vec2::new(uv.min.x, uv.min.y)),
    ]
    .map(|(p, uv)| s.vertex(p, (Vec3::Y + v * raised * 0.4).normalize(), uv, Vec4::new(0.0, 0.85, phase, 1.0)));
    s.quad(ids[0], ids[1], ids[2], ids[3]);
}

/// (things of the forest floor, flowers and grass) around a trunk of about `girth` metres of radius
pub fn dress(soil: Soil, seed: u32, girth: f32, winter: bool) -> (Shape, Shape) {
    let mut rng = Rng::new(seed);
    let (mut floor, mut flowers) = (Shape::default(), Shape::default());
    // More close to the bark, fewer as one walks away. Things come in groups, on the sides that suit them.
    let sunny = rng.f() * TAU;
    let place = |rng: &mut Rng, near: f32, far: f32| {
        let a = sunny + (rng.f() + rng.f() - 1.0) * TAU * 0.5;
        let r = girth + near + (far - near) * rng.f().powf(1.5);
        Vec3::new(a.cos() * r, 0.0, a.sin() * r)
    };
    let wood = matches!(soil, Soil::Leaves | Soil::Needles);
    if winter {
        for _ in 0..3 {
            let p = place(&mut rng, 0.2, 1.2);
            lie(&mut floor, p + Vec3::Y * 0.05, rng.range(0.3, 0.6), plate_cell(*rng.pick(&[DEAD_BRANCH, TWIG, CONES])), 0.12, &mut rng);
        }
        return (floor, flowers);
    }
    // Cushions of moss and leaves blown against the bark
    let skirt: &[usize] = match soil {
        Soil::Leaves => &[MOSS, DEAD_LEAVES, MOSS, DEAD_LEAVES, MOSSY_STONE],
        Soil::Needles => &[MOSS, MOSS, MOSSY_STONE, DEAD_LEAVES],
        Soil::Meadow => &[MOSS, DEAD_LEAVES, MOSSY_STONE],
        Soil::South => &[DEAD_LEAVES, MOSSY_STONE],
    };
    let around = match soil { Soil::Leaves => 9, Soil::Needles => 8, Soil::Meadow => 6, Soil::South => 4 };
    for k in 0..around {
        let a = (k as f32 + rng.centered() * 0.9) / around as f32 * TAU;
        let r = girth * rng.range(0.95, 1.5);
        stand(&mut floor, Vec3::new(a.cos() * r, 0.0, a.sin() * r), rng.range(0.26, 0.52), plate_cell(*rng.pick(skirt)), 0.0, &mut rng);
    }
    // Mushrooms, in families
    let families = match soil { Soil::Leaves | Soil::Needles => 2, Soil::Meadow => 1, Soil::South => 0 };
    for _ in 0..families {
        if rng.chance(0.7) {
            let sort = if soil == Soil::Needles { *rng.pick(&[FLY_AGARIC, FLY_AGARIC, CHANTERELLES]) } else { *rng.pick(&[CEPS, CHANTERELLES, CEPS]) };
            let heart = place(&mut rng, 0.15, 0.9);
            for _ in 0..2 + rng.below(3) {
                let p = heart + Vec3::new(rng.centered(), 0.0, rng.centered()) * 0.7;
                stand(&mut floor, p, rng.range(0.14, 0.28), plate_cell(sort), 0.0, &mut rng);
            }
        }
    }
    let young = match soil { Soil::Leaves => [OAKLING, SHOOTS], Soil::Needles => [FIRLING, SHOOTS], _ => [SHOOTS, OAKLING] };
    for _ in 0..if wood { 3 } else { 1 } {
        let p = place(&mut rng, 0.3, 1.8);
        stand(&mut floor, p, rng.range(0.22, 0.46), plate_cell(*rng.pick(&young)), 0.2, &mut rng);
    }
    // What has fallen
    let cones: &[usize] = match soil { Soil::Leaves => &[TWIG, LOG, DEAD_BRANCH], Soil::Needles => &[CONES, PINE_CONE, TWIG, DEAD_BRANCH], Soil::Meadow => &[TWIG, DEAD_BRANCH], Soil::South => &[PINE_CONE, CONES, TWIG, PINE_CONE] };
    for _ in 0..if wood { 4 } else { 3 } {
        let p = place(&mut rng, 0.2, 1.9);
        let sort = *rng.pick(cones);
        let size = if matches!(sort, CONES | PINE_CONE) { rng.range(0.13, 0.2) } else { rng.range(0.35, 0.75) };
        lie(&mut floor, p + Vec3::Y * 0.045, size, plate_cell(sort), 0.14, &mut rng);
    }
    let litter = match soil { Soil::Leaves => 46, Soil::Needles => 14, Soil::Meadow => 24, Soil::South => 10 };
    for _ in 0..litter {
        let p = place(&mut rng, 0.0, 2.3);
        lie(&mut floor, p + Vec3::Y * 0.03, rng.range(0.09, 0.17), plate_cell(*rng.pick(&[OAK_LEAF, OAK_LEAF, MAPLE_LEAF])), 0.35, &mut rng);
    }
    // Tall grass leans on the trunk where nothing mows it
    let tufts = match soil { Soil::Leaves => 5, Soil::Needles => 4, Soil::Meadow => 17, Soil::South => 11 };
    let sorts: &[usize] = match soil { Soil::Leaves | Soil::Needles => &SHADE, Soil::Meadow => &MEADOW, Soil::South => &SOUTH };
    for _ in 0..tufts {
        let p = place(&mut rng, -0.05, if wood { 1.4 } else { 1.1 });
        let near = 1.0 - ((p.length() - girth) / 1.6).clamp(0.0, 0.6);
        stand(&mut flowers, p, rng.range(0.34, 0.68) * near, plate_cell(*rng.pick(sorts)), 0.35, &mut rng);
    }
    (floor, flowers)
}
