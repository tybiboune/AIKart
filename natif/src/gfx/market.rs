//! What makes a village live: shop fronts, market stalls, benches and barrels along the houses,
//! linen and garlands stretched across the street. All of it painted on cut-out plates.

use super::materials::{Foliage, FoliageMaterial, FoliageSettings};
use super::shape::Shape;
use super::site::{Building as Kind, Site};
use super::textures::plate_cell;
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::rng::Rng;
use aikart_sim::track::{wrap, PAVEMENT};
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;

/// Pictures of the plate of the market: (cell, width in metres)
const STALLS: [(usize, f32); 7] = [(0, 2.7), (1, 2.7), (2, 2.6), (3, 2.7), (4, 2.6), (5, 2.6), (14, 1.7)];
const THINGS: [(usize, f32); 8] = [(8, 1.05), (9, 1.5), (10, 1.35), (11, 1.7), (13, 1.75), (15, 1.75), (6, 1.05), (7, 1.35)];
const CART: (usize, f32) = (12, 2.7);
/// Pictures of the plate of linen
const TRIM: f32 = 0.82;
const LINEN: [usize; 6] = [0, 1, 2, 3, 4, 5];

/// A picture standing on the ground, `wide` metres for the whole cell. `sway`: how much the wind takes its top
fn card(s: &mut Shape, t: Transform, wide: f32, cell: usize, sway: f32, phase: f32, hung: bool) {
    let uv = plate_cell(cell);
    // The knots at both ends of a painted rope are left out: it goes on to the next picture
    let trim = if hung { TRIM } else { 1.0 };
    let uv = Rect::from_center_size(uv.center(), uv.size() * Vec2::new(trim, 1.0));
    let (h, foot) = (wide * trim / 2.0, if hung { -wide } else { -0.05 * wide });
    let n = t.rotation * Vec3::new(0.0, 0.25, 1.0).normalize();
    let (low, high) = if hung { (sway, 0.0) } else { (0.0, sway) };
    let ids = [(-h, 0.0, uv.min.x, uv.max.y, low, 0.86), (h, 0.0, uv.max.x, uv.max.y, low, 0.86), (h, wide, uv.max.x, uv.min.y, high, 1.0), (-h, wide, uv.min.x, uv.min.y, high, 1.0)]
        .map(|(x, y, u, v, free, shade)| s.vertex(t.transform_point(Vec3::new(x, y + foot, 0.0)), n, Vec2::new(u, v), Vec4::new(free, shade, phase, 1.0)));
    s.quad(ids[0], ids[1], ids[2], ids[3]);
}

/// The board of each shop, in the order of their fronts: bread, rose, book, cutlery, cup, lemon, grapes, candle
const SIGNS: [usize; 8] = [0, 4, 5, 10, 3, 11, 7, 13];
/// Fish, key, boot, scissors, hammer, horseshoe, clock, violin
const WORKSHOPS: [usize; 8] = [1, 2, 6, 8, 9, 12, 14, 15];

/// Corners of the pennants on the plate of linen (left, right, tip), in 1536ths; two sets of five
const PENNANTS: [[f32; 6]; 10] = [
    [41.0, 48.0, 88.0, 72.0, 33.0, 125.0],
    [99.0, 78.0, 154.0, 91.0, 106.0, 154.0],
    [165.0, 92.0, 220.0, 92.0, 192.0, 165.0],
    [231.0, 93.0, 286.0, 79.0, 277.0, 155.0],
    [293.0, 73.0, 342.0, 49.0, 350.0, 124.0],
    [427.0, 46.0, 475.0, 71.0, 417.0, 128.0],
    [482.0, 79.0, 537.0, 89.0, 492.0, 157.0],
    [547.0, 91.0, 601.0, 91.0, 574.0, 165.0],
    [614.0, 88.0, 669.0, 75.0, 657.0, 155.0],
    [678.0, 69.0, 729.0, 47.0, 735.0, 127.0],
];

/// One rope from wall to wall, and the pennants or the bulbs that hang from it one by one
fn garland(s: &mut Shape, rng: &mut Rng, back: Quat, reach: f32, high: f32) {
    let sheet = |u: f32, v: f32| Vec2::new(u / 1536.0, 0.5 + v / 1536.0);
    let depth = rng.range(0.9, 1.35);
    let rope = |x: f32| Vec3::new(x, high - depth * (1.0 - (x / reach).powi(2)), 0.0);
    const PARTS: usize = 28;
    let path: Vec<Vec3> = (0..=PARTS).map(|k| back * rope((k as f32 / PARTS as f32 * 2.0 - 1.0) * reach)).collect();
    // The rope takes its colour from the brown wood of a flower box
    let mut line = Shape::tube(&path, |_| 0.014, 5);
    for p in &mut line.vertices {
        p.uv = sheet(600.0, 625.0);
        p.color = Vec4::new(0.0, 0.8, 0.0, 1.0);
    }
    s.add(&line, Transform::IDENTITY);
    let n = back * Vec3::new(0.0, 0.2, 1.0).normalize();
    let bulbs = rng.chance(0.28);
    let (pitch, set) = if bulbs { (0.95, 0) } else { (0.47, rng.below(2) * 5) };
    let count = (2.0 * reach / pitch) as usize;
    for k in 1..count {
        let x = (k as f32 / count as f32 * 2.0 - 1.0) * reach;
        let phase = rng.f();
        let hang = |u: f32, y: f32, out: f32| rope(x + u) + Vec3::new(0.0, y, out);
        if bulbs {
            // Red, yellow, green, blue
            let (l, r, up, low) = [(1182.0, 1228.0, 44.0, 120.0), (1277.0, 1323.0, 62.0, 143.0), (1371.0, 1417.0, 62.0, 143.0), (1462.0, 1508.0, 43.0, 120.0)][k % 4];
            let (w, h) = (0.085, 0.29);
            let ids = [(-w, -h, l, low), (w, -h, r, low), (w, 0.02, r, up), (-w, 0.02, l, up)]
                .map(|(a, b, u, v)| s.vertex(back * hang(a, b, 0.0), n, sheet(u, v), Vec4::new(0.05, 1.0, phase, 1.0)));
            s.quad(ids[0], ids[1], ids[2], ids[3]);
        } else {
            let c = PENNANTS[set + k % 5];
            let turn = rng.centered() * 0.22;
            let ids = [(-0.20, 0.01, 0.0, c[0], c[1], 0.0), (0.0, -0.52, turn, c[4], c[5], 0.45), (0.20, 0.01, 0.0, c[2], c[3], 0.0)]
                .map(|(a, b, out, u, v, free): (f32, f32, f32, f32, f32, f32)| s.vertex(back * hang(a, b, out), n, sheet(u, v), Vec4::new(free, 1.0, phase, 1.0)));
            s.triangle(ids[0], ids[1], ids[2]);
        }
    }
}

pub fn spawn(commands: &mut Commands, race: &Race, site: &Site, library: &Library, meshes: &mut Assets<Mesh>, foliage: &mut Assets<FoliageMaterial>) {
    let track = &race.world.track;
    let winter = race.world.weather.winter();
    let mut plate = |color: &Handle<Image>, surface: &Handle<Image>| {
        foliage.add(FoliageMaterial {
            base: StandardMaterial { double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() },
            extension: Foliage {
                color: color.clone(),
                surface: surface.clone(),
                settings: FoliageSettings { climate: default(), tint: Vec4::new(1.18, 1.18, 1.18, 0.4) },
                mossy: library.mossy.clone(),
            },
        })
    };
    let (fronts, market, linen) = (plate(&library.fronts, &library.fronts_surface), plate(&library.market, &library.market_surface), plate(&library.linen, &library.linen_surface));
    let signs = plate(&library.signs, &library.signs_surface);
    let mut put = |commands: &mut Commands, origin: Vec3, s: Shape, material: &Handle<FoliageMaterial>, far: f32| {
        if !s.is_empty() {
            commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone()), VisibilityRange::abrupt(0.0, far)));
        }
    };
    let mut rng = Rng::new(track.spec.look() ^ 0x3a71);
    for plot in site.plots.iter().filter(|p| p.kind == Kind::Townhouse) {
        let origin = plot.at.translation;
        let here = Transform { translation: Vec3::ZERO, ..plot.at };
        let (t, _) = track.closest(origin.x, origin.z);
        // Turned a little towards those who arrive
        let way = (plot.at.rotation.inverse() * track.frame(t).heading).x.signum();
        let turned = |x: f32, z: f32, by: f32| here * Transform::from_xyz(x, 0.02, z).with_rotation(Quat::from_rotation_y(-way * by));
        let half = plot.size.x / 2.0;
        let front = plot.size.z / 2.0;
        let shop = super::street::shop(plot.seed, plot.size);
        let door = super::street::door_place(plot.seed, plot.size);
        let mut shown = Shape::default();
        if let Some(sort) = shop {
            card(&mut shown, here * Transform::from_xyz(door, 0.05, front + 0.19), super::street::SHOP_CELL, sort, 0.0, 0.0, false);
        }
        put(commands, origin, shown, &fronts, 260.0);
        // A painted board hangs across the pavement: that of the trade, or of a workshop behind a plain door
        let trade = match shop {
            Some(sort) => Some(SIGNS[sort - 8]),
            None => rng.chance(0.28).then(|| *rng.pick(&WORKSHOPS)),
        };
        if let Some(cell) = trade {
            let away = if door > 0.0 { -1.0 } else { 1.0 };
            let wide = rng.range(0.98, 1.12);
            let x = (door + away * if shop.is_some() { 1.98 } else { 1.18 }).clamp(0.3 - half, half - 0.3);
            let mut board = Shape::default();
            // Its iron arm is on the left of the picture, against the wall
            let t = here * Transform::from_xyz(x, if shop.is_some() { 2.72 } else { 2.50 }, front + 0.02 + wide * 0.5).with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
            card(&mut board, t, wide, cell, 0.0, 0.0, false);
            put(commands, origin, board, &signs, 120.0);
        }
        // Goods on both sides of the door
        let mut goods = Shape::default();
        for side in [-1.0f32, 1.0] {
            let keep = if shop.is_some() { 1.75 } else { 1.65 };
            let mut x = door + side * keep;
            while (x - 0.2 * side).abs() < half - 0.7 {
                let room = half - x.abs().min(half) + if x * side < 0.0 { 2.0 * x.abs() } else { 0.0 };
                let (cell, wide) = if shop.is_some() && room > 2.6 && rng.chance(0.6) && !winter {
                    *rng.pick(&STALLS)
                } else if room > 3.0 && rng.chance(0.10) {
                    CART
                } else {
                    *rng.pick(&THINGS)
                };
                if wide * 0.86 > room {
                    break;
                }
                if rng.chance(0.62) {
                    let deep = if wide > 2.2 { 0.62 } else { 0.42 };
                    card(&mut goods, turned(x + side * wide * 0.43, front + deep, if wide > 2.2 { 0.22 } else { 0.42 }), wide * rng.range(0.94, 1.06), cell, 0.0, 0.0, false);
                }
                x += side * (wide * 0.92 + rng.range(0.2, 1.2));
            }
        }
        put(commands, origin, goods, &market, 130.0);
    }
    // Garlands and linen from one house to the other, high above the road
    let held = |p: Vec3| {
        site.plots.iter().any(|o| {
            let q = o.at.rotation.inverse() * (p - o.at.translation);
            o.kind == Kind::Townhouse && q.x.abs() < o.size.x / 2.0 - 0.3 && q.z.abs() < o.size.z / 2.0 + 1.3
        })
    };
    let reach = track.width() / 2.0 + PAVEMENT + 0.62;
    for street in &track.streets {
        let metres = street.len * track.length;
        let mut d = 9.0;
        while d < metres - 6.0 {
            let t = wrap(street.start + d / track.length);
            let f = track.frame(t);
            let (a, b) = (f.pos + f.left * reach, f.pos - f.left * reach);
            if !track.on_street(t) || !held(a + f.left * 0.7) || !held(b - f.left * 0.7) {
                d += 1.5;
                continue;
            }
            let washing = rng.chance(0.30);
            let back = Quat::from_mat3(&Mat3::from_cols(f.left * -1.0, Vec3::Y, (f.left * -1.0).cross(Vec3::Y)));
            if !washing {
                let mut s = Shape::default();
                garland(&mut s, &mut rng, back, reach, 5.75);
                put(commands, f.pos, s, &linen, 190.0);
                d += rng.range(17.0, 30.0);
                continue;
            }
            let count = 5;
            let wide = 2.0 * reach / count as f32;
            let high = 6.1;
            let mut s = Shape::default();
            let mut rope: Vec<Vec3> = vec![];
            let first = rng.below(LINEN.len());
            for k in 0..count {
                let along = (k as f32 + 0.5) / count as f32;
                // The rope hangs: each picture is tilted along it
                let sag = |u: f32| -1.05 * (1.0 - (2.0 * u - 1.0).powi(2));
                let (l, r) = (sag(k as f32 / count as f32), sag((k + 1) as f32 / count as f32));
                let place = f.left * (reach - 2.0 * reach * along) + Vec3::Y * (high + (l + r) / 2.0);
                let cell = LINEN[(first + k * 5) % LINEN.len()];
                let tilt = Quat::from_rotation_z((r - l).atan2(wide));
                let hung = Transform::from_translation(place).with_rotation(back * tilt);
                card(&mut s, hung, wide / TRIM, cell, 0.22, rng.f(), true);
                // The painted rope is hidden by the real one, that follows its curve
                rope.extend([(-0.40f32, -0.098f32), (-0.22, -0.135), (0.0, -0.155), (0.22, -0.135), (0.40, -0.098)].map(|(x, y)| hung.transform_point(Vec3::new(x, y, 0.0) * wide / TRIM)));
            }
            rope.insert(0, f.left * (reach + 0.25) + Vec3::Y * (high + 0.10));
            rope.push(f.left * -(reach + 0.25) + Vec3::Y * (high + 0.10));
            let mut line = Shape::tube(&rope, |_| 0.030, 6);
            for v in &mut line.vertices {
                // A dark spot of wood on the plate gives it its colour
                v.uv = Vec2::new(930.0, 415.0) / 1536.0;
                v.color = Vec4::new(0.0, 1.0, 0.0, 1.0);
            }
            s.add(&line, Transform::IDENTITY);
            put(commands, f.pos, s, &linen, 170.0);
            d += rng.range(17.0, 30.0);
        }
    }
}
