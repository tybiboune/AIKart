//! Cones, straw bales, crates and tyres beside the road, that fly when they are hit (see loose.rs of the simulation).

use super::masonry::{hex, MATT, PAINT, STRAW, WOOD};
use super::materials::BuildingMaterial;
use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::loose::Sort;
use aikart_sim::rng::Rng;
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Its number among the things of the race
#[derive(Component)]
pub struct Loose(usize);

fn cone() -> Shape {
    let (orange, white, black) = (hex(0xf04a12, PAINT), hex(0xf2efe8, PAINT), hex(0x1b1b1d, MATT));
    let mut s = Shape::rounded_box(Vec3::new(0.42, 0.05, 0.42), 0.018).tinted(black).at(0.0, -0.335, 0.0);
    // Bands of two colours, each with its own edge
    let at = |y: f32| 0.155 + (0.030 - 0.155) * ((y + 0.31) / 0.67);
    for (from, to, c) in [(-0.31, -0.13, orange), (-0.13, 0.02, white), (0.02, 0.11, orange), (0.11, 0.21, white), (0.21, 0.36, orange)] {
        let mut band = vec![(from, at(from)), (to, at(to))];
        if to > 0.35 {
            band.extend([(to, 0.018), (to - 0.05, 0.016)]);
        }
        s.add(&Shape::lathe_y(&band, 28).smooth(0.7).tinted(c), Transform::IDENTITY);
    }
    s.add(&Shape::lathe_y(&[(-0.315, 0.185), (-0.300, 0.178), (-0.295, 0.150)], 28).smooth(0.7).tinted(orange), Transform::IDENTITY);
    s
}

fn bale(rng: &mut Rng) -> Shape {
    let half = Sort::Bale.half();
    let straws = [0xb79a63, 0xcdb47f, 0x8f7443, 0xc2a670, 0x6f5832];
    let mut s = Shape::default();
    s.block(half * 2.0 - Vec3::splat(0.03), Transform::IDENTITY, hex(0xffffff, STRAW) * Vec4::new(0.92, 0.90, 0.95, 1.0));
    // Pressed stalks all over it, most of them lying along its length, their ends out at both sides
    for _ in 0..420 {
        let c = hex(*rng.pick(&straws), MATT);
        let c = (c.truncate() * rng.range(0.72, 1.15)).extend(c.w);
        let face = rng.below(5);
        let (u, v) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        let (p, along, out) = match face {
            0 => (Vec3::new(u * half.x, half.y, v * half.z), Vec3::X, Vec3::Y),
            1 => (Vec3::new(u * half.x, v * half.y, half.z), Vec3::X, Vec3::Z),
            2 => (Vec3::new(u * half.x, v * half.y, -half.z), Vec3::X, Vec3::NEG_Z),
            3 => (Vec3::new(half.x, u * half.y, v * half.z), Vec3::Y, Vec3::X),
            _ => (Vec3::new(-half.x, u * half.y, v * half.z), Vec3::Y, Vec3::NEG_X),
        };
        let p = p.clamp(-half + 0.03, half - 0.03) - out * 0.004;
        let lean = Vec3::new(rng.centered(), rng.centered(), rng.centered()) * if face > 2 { 1.6 } else { 0.55 };
        let way = (along + lean - out * (along + lean).dot(out)).normalize_or(along) * rng.range(0.05, 0.14);
        let lift = out * if rng.chance(0.14) { rng.range(0.02, 0.06) } else { 0.006 };
        s.add(&Shape::tube(&[p - way, p + way + lift], |_| 0.0055, 4).tinted(c), Transform::IDENTITY);
    }
    // Two strings that bite into it
    for x in [-0.24f32, 0.24] {
        let (y, z) = (half.y - 0.006, half.z - 0.006);
        let ring: Vec<Vec3> = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(a, b): (f32, f32)| Vec3::new(x, a * y, b * z)).to_vec();
        for side in ring.windows(2) {
            s.add(&Shape::tube(&[side[0], side[1]], |_| 0.011, 6).tinted(hex(0xb5412c, MATT)), Transform::IDENTITY);
        }
    }
    s
}

/// Snow that has settled on a thing: thickest in the middle, never quite even, its rim rounded over the edge.
/// `square`: a box rather than a round
fn powdered(mut s: Shape, half: Vec3, square: bool, seed: i32) -> Shape {
    const TURN: usize = 28;
    let edge = |a: f32| {
        let (c, n) = (a.cos(), a.sin());
        // Between an ellipse and a rectangle
        let k = if square { (c.abs().powi(6) + n.abs().powi(6)).powf(-1.0 / 6.0) } else { 1.0 };
        Vec3::new(c * k * half.x, 0.0, n * k * half.z)
    };
    let deep = half.y.min(0.2) * 0.42;
    let rows: Vec<Vec<Vec3>> = [(0.0f32, 1.0f32), (0.35, 0.97), (0.65, 0.88), (0.86, 0.68), (0.98, 0.38), (1.03, 0.06), (1.01, -0.24), (0.96, -0.30)]
        .iter()
        .map(|(out, up)| {
            (0..TURN)
                .map(|k| {
                    let p = edge(k as f32 / TURN as f32 * TAU) * *out;
                    let uneven = aikart_sim::noise::fbm(p.x * 5.0, p.z * 5.0, seed, 2);
                    Vec3::new(p.x * (1.0 - 0.10 * uneven.abs()), half.y - 0.01 + deep * up * (1.0 + 0.7 * uneven), p.z * (1.0 - 0.10 * uneven.abs()))
                })
                .collect()
        })
        .collect();
    s.add(&Shape::grid(&rows, true).smooth(3.0).tinted(Vec4::new(1.0, 1.0, 1.0, super::winter::SNOW)), Transform::IDENTITY);
    s
}

fn crate_(rng: &mut Rng) -> Shape {
    let h = Sort::Crate.half().x;
    let mut s = Shape::default();
    let wood = [0xb98a56, 0xa87a49, 0xc39a68];
    // Four boards on each side with the dark showing between them, a frame and a slanting brace
    s.block(Vec3::splat(h * 2.0 - 0.075), Transform::IDENTITY, hex(0x2a1f15, MATT));
    for side in 0..6 {
        let turn = match side { 0 => Quat::IDENTITY, 1 => Quat::from_rotation_y(TAU / 4.0), 2 => Quat::from_rotation_y(TAU / 2.0), 3 => Quat::from_rotation_y(-TAU / 4.0), 4 => Quat::from_rotation_x(-TAU / 4.0), _ => Quat::from_rotation_x(TAU / 4.0) };
        let mut put = |size: Vec3, at: Vec3, lean: f32, c: u32| s.block(size, Transform::from_rotation(turn) * Transform::from_translation(at).with_rotation(Quat::from_rotation_z(lean)), hex(c, WOOD));
        for k in 0..4 {
            put(Vec3::new(h * 2.0 - 0.05, 0.126, 0.018), Vec3::new(0.0, (k as f32 - 1.5) * 0.138, h - 0.030), rng.centered() * 0.02, *rng.pick(&wood));
        }
        for x in [-1.0f32, 1.0] {
            put(Vec3::new(0.075, h * 2.0 - 0.004, 0.022), Vec3::new(x * (h - 0.040), 0.0, h - 0.011), 0.0, 0x9a6f42);
        }
        if side < 4 {
            put(Vec3::new(0.070, 0.60, 0.018), Vec3::new(0.0, 0.0, h - 0.014), if side % 2 == 0 { 0.72 } else { -0.72 }, 0x9a6f42);
        }
    }
    s
}

fn tyre(painted: Option<u32>) -> Shape {
    let (r, y) = (0.33f32, 0.12f32);
    let rubber = hex(0x232325, MATT);
    let side = painted.map_or(rubber, |c| hex(c, PAINT));
    let mut s = Shape::lathe_y(&[(-y * 0.62, 0.185), (-y * 0.95, 0.205), (-y, 0.245), (-y * 0.86, 0.300), (-y * 0.58, r - 0.006), (-y * 0.5, r)], 40).tinted(side);
    s.add(&Shape::lathe_y(&[(-y * 0.5, r), (-0.018, r), (-0.014, r - 0.014), (0.014, r - 0.014), (0.018, r), (y * 0.5, r)], 40).tinted(rubber), Transform::IDENTITY);
    s.add(&Shape::lathe_y(&[(y * 0.5, r), (y * 0.58, r - 0.006), (y * 0.86, 0.300), (y, 0.245), (y * 0.95, 0.205), (y * 0.62, 0.185)], 40).tinted(side), Transform::IDENTITY);
    // The inside, seen from above in a pile
    s.add(&Shape::lathe_y(&[(y * 0.62, 0.185), (y * 0.45, 0.262), (-y * 0.45, 0.262), (-y * 0.62, 0.185)], 40).tinted(hex(0x141415, MATT)), Transform::IDENTITY);
    let mut s = s.smooth(0.6);
    for k in 0..40 {
        let a = k as f32 / 40.0 * TAU;
        for (up, lean) in [(0.046, 0.35f32), (-0.046, -0.35)] {
            let at = Transform::from_rotation(Quat::from_rotation_y(a)) * Transform::from_xyz(r + 0.001, up, 0.0).with_rotation(Quat::from_rotation_x(lean));
            s.add(&Shape::rounded_box(Vec3::new(0.014, 0.058, 0.034), 0.003).tinted(rubber), at);
        }
    }
    s
}

pub fn spawn(commands: &mut Commands, race: &Race, meshes: &mut Assets<Mesh>, material: &Handle<BuildingMaterial>) {
    let things = &race.world.loose.things;
    if things.is_empty() {
        return;
    }
    let mut rng = Rng::new(race.world.track.spec.look() ^ 0x1005e);
    let models: Vec<(Sort, Vec<Handle<Mesh>>)> = Sort::ALL
        .into_iter()
        .filter(|sort| things.iter().any(|o| o.sort == *sort))
        .map(|sort| {
            let shapes = match sort {
                Sort::Cone => vec![cone()],
                Sort::Bale => vec![bale(&mut rng), bale(&mut rng)],
                Sort::Crate => vec![crate_(&mut rng), crate_(&mut rng)],
                Sort::Tyre => vec![tyre(None), tyre(Some(0xeeeae2)), tyre(Some(0xc8201c))],
            };
            let winter = race.world.weather.winter();
            let snowed = |(k, s): (usize, Shape)| if winter && sort != Sort::Cone { powdered(s, sort.half(), sort != Sort::Tyre, k as i32 * 31 + 5) } else { s };
            let shapes: Vec<Shape> = shapes.into_iter().enumerate().map(snowed).collect();
            (sort, shapes.into_iter().map(|s| meshes.add(s.textured())).collect())
        })
        .collect();
    for (i, o) in things.iter().enumerate() {
        let list = &models.iter().find(|m| m.0 == o.sort).expect("its model").1;
        commands.spawn((Level, Loose(i), Mesh3d(rng.pick(list).clone()), MeshMaterial3d(material.clone()), Transform::from_translation(o.pos).with_rotation(o.rot), VisibilityRange::abrupt(0.0, 190.0)));
    }
    info!("loose: {} things", things.len());
}

pub fn animate(race: Option<Res<Race>>, mut things: Query<(&Loose, &mut Transform)>) {
    let Some(race) = race else { return };
    for (i, mut at) in &mut things {
        let Some(o) = race.world.loose.things.get(i.0) else { continue };
        let pos = o.prev.0.lerp(o.pos, race.blend);
        // (what does not move must not be sent to the card again)
        if at.translation != pos || at.rotation != o.rot {
            at.translation = pos;
            at.rotation = if o.prev.1 == o.rot { o.rot } else { o.prev.1.slerp(o.rot, race.blend) };
        }
    }
}
