//! The countries crossed: green hills, woods in autumn, Provence. What grows in the fields,
//! and the dead leaves that lie along the road or fly over it.

use super::feet::stand;
use super::materials::{Foliage, FoliageMaterial, FoliageSettings, GroundMaterial};
use super::shape::Shape;
use super::sight::Sight;
use super::site::Site;
use super::textures::{plate_cell, Layer};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::fbm;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::WATER_LEVEL;
use aikart_sim::track::{wrap, Style};
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Country {
    Green,
    Autumn,
    Provence,
}
/// Each circuit has its own country; the snow makes them all alike
pub fn country(race: &Race) -> Country {
    let track = &race.world.track;
    match track.spec.number {
        _ if race.world.weather.winter() || track.arena => Country::Green,
        4 | 7 => Country::Autumn,
        5 => Country::Provence,
        _ => Country::Green,
    }
}

/// Rows of one crop on a flat piece of land, seen from the road
pub struct Field {
    at: Vec3,
    /// Along the rows
    along: Vec3,
    across: Vec3,
    size: Vec2,
    crop: Crop,
    /// Never seen from close by: flat pictures turned to the road are enough
    flat: Option<Vec3>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Crop {
    Lavender,
    Vines,
    Sunflowers,
    Wheat,
    Corn,
    Pumpkins,
}
impl Crop {
    /// (pictures, height of the picture, between two plants, between two rows)
    fn habit(self) -> (&'static [usize], f32, f32, f32) {
        match self {
            Crop::Lavender => (&[0, 1, 0], 1.05, 0.72, 1.75),
            Crop::Vines => (&[2, 3], 1.95, 1.15, 2.3),
            Crop::Sunflowers => (&[4, 5], 2.0, 0.62, 1.05),
            Crop::Wheat => (&[6, 7, 7, 6, 7, 9], 1.25, 0.72, 0.8),
            Crop::Corn => (&[8], 2.3, 0.66, 1.1),
            Crop::Pumpkins => (&[10, 10, 11], 0.72, 1.7, 2.1),
        }
    }
}

/// The fields lie where the road leads the eye
pub fn fields(race: &Race, site: &Site, sight: &Sight) -> Vec<Field> {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if race.world.weather.winter() || track.arena {
        return vec![];
    }
    let crops: &[Crop] = match (country(race), track.style) {
        (Country::Provence, _) => &[Crop::Lavender, Crop::Vines, Crop::Lavender, Crop::Sunflowers],
        (Country::Autumn, _) => &[Crop::Pumpkins, Crop::Vines, Crop::Corn],
        (_, Style::Mountain) => &[Crop::Wheat],
        _ if track.land.is_some() => &[Crop::Lavender, Crop::Vines, Crop::Wheat, Crop::Sunflowers],
        _ => &[Crop::Sunflowers, Crop::Wheat, Crop::Wheat, Crop::Corn],
    };
    let mut rng = Rng::new(track.spec.look() ^ 0x6f1d);
    let half = track.width() / 2.0;
    let mut places: Vec<(f32, Vec3, Vec3, Vec3, Vec2)> = vec![];
    for k in 0..(track.length / 8.0) as usize {
        let f = track.frame(wrap(k as f32 * 8.0 / track.length));
        for side in [1.0f32, -1.0] {
            for away in [9.5f32, 17.0, 27.0, 42.0, 62.0] {
                for size in [Vec2::new(46.0, 27.0), Vec2::new(31.0, 19.0), Vec2::new(20.0, 13.0)] {
                    let at = f.pos + f.left * side * (half + away + size.y / 2.0);
                    let mut looked = 0.0;
                    // No farmer ploughs a dome: the middle is no higher than its borders by more than a man
                    let height = |i: f32, j: f32| {
                        let p = at + f.heading * (i * size.x / 2.0) + f.left * (j * size.y / 2.0);
                        terrain.height(p.x, p.z)
                    };
                    let rim = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)].iter().map(|(i, j)| height(*i, *j)).sum::<f32>() / 8.0;
                    if height(0.0, 0.0) - rim > 1.1 {
                        continue;
                    }
                    let good = (-2..=2).all(|i| {
                        (-1..=1).all(|j| {
                            let p = at + f.heading * (i as f32 * size.x / 4.0) + f.left * (j as f32 * size.y / 2.0);
                            let h = terrain.height(p.x, p.z);
                            looked += sight.score(p.x, p.z) / 15.0;
                            h > WATER_LEVEL + 0.8
                                && terrain.normal(p.x, p.z).y > 0.925
                                && (h - f.pos.y).abs() < 14.0
                                && track.closest(p.x, p.z).1 > half + 8.2
                                && site.clear.iter().all(|(c, r)| c.distance(p.xz()) > r + 2.0)
                        })
                    });
                    if good && looked > 0.10 {
                        let at = at.with_y(terrain.height(at.x, at.z));
                        places.push((looked * (size.x * size.y).sqrt() * rng.range(0.8, 1.2), at, f.heading, f.left, size));
                        break;
                    }
                }
            }
        }
    }
    places.sort_by(|a, b| b.0.total_cmp(&a.0));
    let most = (track.length / if track.style == Style::Mountain { 420.0 } else { 150.0 }).clamp(2.0, 34.0) as usize;
    let mut out: Vec<Field> = vec![];
    let first = rng.below(crops.len());
    for (_, at, heading, left, size) in places {
        if out.len() >= most {
            break;
        }
        if out.iter().any(|o| o.at.distance(at) < (o.size.max_element() + size.x) / 2.0 + 4.0) {
            continue;
        }
        // The rows run away from those who look, or along the road
        let turned = rng.chance(0.35);
        let (along, across, size) = if turned { (left, heading, size.yx()) } else { (heading, left, size) };
        let flat = (sight.near(at.x, at.z) > 42.0).then(|| sight.towards(at.x, at.z));
        out.push(Field { at, along, across, size, crop: crops[(first + out.len()) % crops.len()], flat });
    }
    info!("fields: {:?}", out.iter().map(|f| (f.crop, f.flat.is_some())).collect::<Vec<_>>());
    out
}
impl Field {
    /// The ground that no tree may take
    pub fn ground(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        let n = |l: f32| (l / 5.0).ceil() as i32;
        (0..=n(self.size.x)).flat_map(move |i| (0..=n(self.size.y)).map(move |j| (i, j))).map(move |(i, j)| {
            let p = self.at + self.along * (i as f32 * 5.0 - self.size.x / 2.0) + self.across * (j as f32 * 5.0 - self.size.y / 2.0);
            (p.xz(), 4.2)
        })
    }
}

pub fn plate(color: &Handle<Image>, surface: &Handle<Image>, light: f32, library: &Library, foliage: &mut Assets<FoliageMaterial>) -> Handle<FoliageMaterial> {
    foliage.add(FoliageMaterial {
        base: StandardMaterial { double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() },
        extension: Foliage {
            color: color.clone(),
            surface: surface.clone(),
            settings: FoliageSettings { climate: default(), tint: Vec4::new(light, light, light, 0.4) },
            mossy: library.mossy.clone(),
        },
    })
}

/// One flat picture on the ground, turned towards those who look
fn card(s: &mut Shape, at: Vec3, eye: Vec3, size: f32, uv: Rect, sway: f32, phase: f32) {
    let side = Vec3::Y.cross(eye) * size * 0.5;
    let foot = at - Vec3::Y * size * 0.085;
    let n = (eye + Vec3::Y * 0.9).normalize();
    let ids = [(foot - side, uv.min.x, uv.max.y, 0.0, 0.55), (foot + side, uv.max.x, uv.max.y, 0.0, 0.55), (foot + side + Vec3::Y * size, uv.max.x, uv.min.y, sway, 1.0), (foot - side + Vec3::Y * size, uv.min.x, uv.min.y, sway, 1.0)]
        .map(|(p, u, v, free, shade)| s.vertex(p, n, Vec2::new(u, v), Vec4::new(free, shade, phase, 1.0)));
    s.quad(ids[0], ids[1], ids[2], ids[3]);
}

pub fn spawn(commands: &mut Commands, race: &Race, sight: &Sight, fields: &[Field], library: &Library, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let crops = plate(&library.crops, &library.crops_surface, 0.92, library, foliage);
    let mut rng = Rng::new(track.spec.look() ^ 0x1f37);
    for field in fields {
        let (pictures, tall, step, between) = field.crop.habit();
        let step = if field.flat.is_some() { step * 1.25 } else { step };
        let rows = (field.size.y / between) as i32;
        let plants = (field.size.x / step) as i32;
        // In strips, so that those behind the camera are not drawn
        for strip in 0..4 {
            let mut s = Shape::default();
            for r in 0..rows {
                for k in (plants * strip / 4)..(plants * (strip + 1) / 4) {
                    if rng.chance(0.05) {
                        continue;
                    }
                    let p = field.at
                        + field.along * ((k as f32 + rng.centered() * 0.5) * step - field.size.x / 2.0)
                        + field.across * (r as f32 * between + rng.centered() * 0.16 - field.size.y / 2.0);
                    let y = terrain.ground(track, p.x, p.z);
                    let (at, size, uv) = (Vec3::new(p.x, y, p.z) - field.at, tall * rng.range(0.82, 1.14), plate_cell(*rng.pick(pictures)));
                    match field.flat {
                        Some(eye) => card(&mut s, at, eye, size * 1.1, uv, 0.10, rng.f()),
                        None => stand(&mut s, at, size, uv, 0.10, &mut rng),
                    }
                }
            }
            if !s.is_empty() {
                commands.spawn((Level, Transform::from_translation(field.at), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(crops.clone()), VisibilityRange::abrupt(0.0, 230.0)));
            }
        }
        // What the farmer left at the edge
        let mut s = Shape::default();
        let left: &[(usize, f32)] = if matches!(field.crop, Crop::Wheat) { &[(12, 1.5), (13, 1.2), (12, 1.5)] } else { &[(14, 2.1), (15, 0.9), (13, 1.1)] };
        for (cell, size) in left {
            let p = field.at + field.along * (rng.centered() * field.size.x * 0.8) - field.across * (field.size.y / 2.0 + 1.3) * rng.sign();
            if track.closest(p.x, p.z).1 > track.width() / 2.0 + 5.0 {
                let eye = Quat::from_rotation_y(rng.centered() * 0.5) * sight.towards(p.x, p.z);
                card(&mut s, Vec3::new(p.x, terrain.ground(track, p.x, p.z), p.z) - field.at, eye, *size, plate_cell(*cell), 0.0, 0.5);
            }
        }
        if !s.is_empty() {
            commands.spawn((Level, Transform::from_translation(field.at), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(crops.clone()), VisibilityRange::abrupt(0.0, 150.0)));
        }
    }
    animals(commands, race, sight, library, meshes, foliage);
    butterflies(commands, race, sight, library, meshes, images, foliage);
    drifts(commands, race, sight, fields, library, meshes, foliage);
    if country(race) != Country::Autumn {
        return;
    }
    let leaves = plate(&library.dead_leaves, &library.dead_leaves_surface, 1.0, library, foliage);
    // Along the borders of the road, where the karts sweep them
    let half = track.width() / 2.0;
    let stretch = 24.0;
    for k in 0..(track.length / stretch) as usize {
        let origin = track.frame(wrap(k as f32 * stretch / track.length)).pos;
        let mut s = Shape::default();
        for side in [1.0f32, -1.0] {
            let thick = rng.f();
            for _ in 0..(150.0 + 560.0 * thick * thick) as usize {
                let t = wrap((k as f32 + rng.f()) * stretch / track.length);
                if track.in_tunnel(t) {
                    continue;
                }
                let f = track.frame(t);
                // Most lie against the kerb, a few on the way of the wheels
                let out = if rng.chance(0.86) { half + 0.2 + rng.f() * rng.f() * 2.0 } else { half - 0.3 - rng.f() * rng.f() * half * 0.9 };
                let p = f.pos + f.left * side * out;
                let y = if out > half + 0.6 { terrain.ground(track, p.x, p.z) } else { f.pos.y };
                let (size, a, phase) = (rng.range(0.08, 0.165), rng.f() * TAU, rng.f());
                let (u, v) = (Vec3::new(a.cos(), 0.0, a.sin()) * size / 2.0, Vec3::new(-a.sin(), 0.0, a.cos()) * size / 2.0);
                let at = Vec3::new(p.x, y + 0.03, p.z) - origin;
                let (curl, uv) = (Vec3::Y * rng.range(0.01, 0.07), plate_cell(rng.below(16)));
                let ids = [(at - u - v, uv.min.x, uv.max.y), (at + u - v + curl, uv.max.x, uv.max.y), (at + u + v, uv.max.x, uv.min.y), (at - u + v + curl, uv.min.x, uv.min.y)]
                    .map(|(p, a, b)| s.vertex(p, Vec3::Y, Vec2::new(a, b), Vec4::new(0.0, 1.0, phase, 1.0)));
                s.quad(ids[0], ids[1], ids[2], ids[3]);
            }
        }
        if !s.is_empty() {
            commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(leaves.clone()), VisibilityRange::abrupt(0.0, 85.0), NotShadowCaster));
        }
    }
    // Those that fly
    let shapes: Vec<Handle<Mesh>> = (0..16)
        .map(|k| {
            let uv = plate_cell(k);
            let mut s = Shape::default();
            let ids = [(-0.5, -0.5, uv.min.x, uv.max.y), (0.5, -0.5, uv.max.x, uv.max.y), (0.5, 0.5, uv.max.x, uv.min.y), (-0.5, 0.5, uv.min.x, uv.min.y)]
                .map(|(x, y, u, v): (f32, f32, f32, f32)| s.vertex(Vec3::new(x, y, (x * y) * 0.8), Vec3::Z, Vec2::new(u, v), Vec4::new(0.0, 1.0, 0.5, 1.0)));
            s.quad(ids[0], ids[1], ids[2], ids[3]);
            meshes.add(s.textured())
        })
        .collect();
    for k in 0..220 {
        let place = Vec3::new(rng.f(), rng.f(), rng.f());
        commands.spawn((Level, Flying { place, seed: rng.f() }, Transform::from_scale(Vec3::splat(rng.range(0.075, 0.145))), Mesh3d(shapes[k % 16].clone()), MeshMaterial3d(leaves.clone()), NotShadowCaster));
    }
}

/// A butterfly that goes from flower to flower around one place
#[derive(Component)]
pub struct Butterfly {
    home: Vec3,
    seed: f32,
}
/// One of its wings: 1 on the left, -1 on the right
#[derive(Component)]
pub struct Flap(f32);

/// On fine days, in small companies over the flowers of the verge
fn butterflies(commands: &mut Commands, race: &Race, sight: &Sight, library: &Library, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain, weather) = (&race.world.track, &race.world.terrain, &race.world.weather);
    if weather.winter() || track.arena || weather.sky.rain > 0.1 || weather.sky.storm > 0.2 || weather.wet > 0.4 {
        return;
    }
    let (color, surface) = (images.add(super::textures::butterflies()), images.add(super::textures::plain_surface()));
    let skin = plate(&color, &surface, 1.25, library, foliage);
    let mut rng = Rng::new(track.spec.look() ^ 0x6b1d);
    let wings: Vec<[Handle<Mesh>; 2]> = (0..16)
        .map(|k| {
            let uv = plate_cell(k);
            let middle = uv.center().x;
            [(1.0f32, uv.max.x), (-1.0, uv.min.x)].map(|(side, edge)| {
                let mut s = Shape::default();
                let ids = [(0.0, 1.0, middle, uv.max.y), (side, 1.0, edge, uv.max.y), (side, -1.0, edge, uv.min.y), (0.0, -1.0, middle, uv.min.y)]
                    .map(|(x, z, u, v)| s.vertex(Vec3::new(x, 0.0, z), Vec3::Y, Vec2::new(u, v), Vec4::new(0.0, 1.0, 0.5, 1.0)));
                s.quad(ids[0], ids[1], ids[2], ids[3]);
                meshes.add(s.textured())
            })
        })
        .collect();
    let half = track.width() / 2.0;
    let mut d = 15.0;
    while d < track.length {
        let t = wrap(d / track.length);
        d += rng.range(13.0, 30.0);
        if track.in_tunnel(t) || track.on_bridge(t) || track.on_street(t) {
            continue;
        }
        let f = track.frame(t);
        let side = |k: f32| f.pos + f.left * k * (half + 2.6);
        let (a, b) = (side(1.0), side(-1.0));
        let p = if sight.score(a.x, a.z) > sight.score(b.x, b.z) { a } else { b };
        let y = terrain.ground(track, p.x, p.z);
        if y < WATER_LEVEL + 0.3 || (y - f.pos.y).abs() > 2.0 {
            continue;
        }
        let kind = rng.below(16);
        for _ in 0..1 + rng.below(3) {
            let home = p.with_y(y) + Vec3::new(rng.centered() * 2.4, rng.range(0.75, 1.35), rng.centered() * 2.4);
            let size = rng.range(0.13, 0.18);
            commands.spawn((Level, Butterfly { home, seed: rng.f() }, Transform::from_translation(home).with_scale(Vec3::splat(size)), Visibility::default())).with_children(|c| {
                for (wing, side) in wings[kind].iter().zip([1.0f32, -1.0]) {
                    c.spawn((Flap(side), Mesh3d(wing.clone()), MeshMaterial3d(skin.clone()), VisibilityRange::abrupt(0.0, 42.0), NotShadowCaster));
                }
            });
        }
    }
}

/// They wander, flap in bursts and glide
#[allow(clippy::type_complexity)]
pub fn flutter(
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut all: Query<(&Butterfly, &mut Transform, &Children), Without<Flap>>,
    mut flaps: Query<(&Flap, &mut Transform), Without<Butterfly>>,
) {
    let (now, eye) = (time.elapsed_secs(), camera.translation());
    for (b, mut at, wings) in &mut all {
        if b.home.distance_squared(eye) > 50.0 * 50.0 {
            continue;
        }
        let a = b.seed * TAU;
        let path = |t: f32| b.home + Vec3::new((t * 0.63 + a).sin() * 1.1 + (t * 1.9 + a * 3.0).sin() * 0.35, (t * 2.3 + a * 2.0).sin() * 0.22 + (t * 5.1).sin() * 0.06, (t * 0.51 + a * 1.7).cos() * 1.1 + (t * 1.6 + a).cos() * 0.35);
        let (here, next) = (path(now), path(now + 0.08));
        at.translation = here;
        let way = next - here;
        at.rotation = Quat::from_rotation_y((-way.x).atan2(-way.z)) * Quat::from_rotation_x(0.35);
        let burst = ((now * 1.1 + a).sin() * 2.0 + 1.2).clamp(0.0, 1.0);
        let open = 0.35 + 0.85 * burst * (now * 46.0 + a * 9.0).sin();
        for wing in wings {
            if let Ok((side, mut turn)) = flaps.get_mut(*wing) {
                turn.rotation = Quat::from_rotation_z(side.0 * open);
            }
        }
    }
}

/// A leaf carried by the wind, in a box that follows the camera
#[derive(Component)]
pub struct Flying {
    place: Vec3,
    seed: f32,
}
const BOX: Vec3 = Vec3::new(46.0, 13.0, 46.0);

pub fn fly(time: Res<Time>, climate: Res<super::WorldClimate>, camera: Single<&GlobalTransform, With<Camera3d>>, race: Option<Res<Race>>, mut leaves: Query<(&Flying, &mut Transform, &mut Visibility)>) {
    let Some(race) = race else { return };
    if leaves.is_empty() {
        return;
    }
    let t = time.elapsed_secs();
    let eye = camera.translation();
    let covered = race.world.track.in_tunnel(race.world.track.closest(eye.x, eye.z).0);
    let wind = climate.0.wind;
    let middle = eye + camera.forward() * 15.0;
    for (leaf, mut at, mut seen) in &mut leaves {
        let a = leaf.seed * TAU;
        let sway = Vec3::new((t * 1.3 + a).sin() * 0.7, (t * 2.1 + a * 2.0).sin() * 0.25, (t * 1.1 + a * 3.0).cos() * 0.7);
        let path = leaf.place * BOX + Vec3::new(wind.x * 1.1, -(0.75 + leaf.seed * 0.5), wind.y * 1.1) * t + sway;
        // The box is endless: what leaves by one side comes back by the other
        let low = middle - Vec3::new(BOX.x / 2.0, 3.0, BOX.z / 2.0);
        at.translation = low + Vec3::new((path.x - low.x).rem_euclid(BOX.x), (path.y - low.y).rem_euclid(BOX.y), (path.z - low.z).rem_euclid(BOX.z));
        // One that flies past the eye would be a dark rag across the picture
        *seen = if covered || at.translation.distance_squared(eye) < 9.0 { Visibility::Hidden } else { Visibility::Inherited };
        at.rotation = Quat::from_euler(EulerRot::YXZ, a + t * (0.6 + leaf.seed), t * (1.7 + leaf.seed * 2.0) + a, (t * 1.9 + a).sin() * 0.8);
    }
}
/// Drifts of flowers in the meadows and on the slopes, where the road looks at them longest
fn drifts(commands: &mut Commands, race: &Race, sight: &Sight, fields: &[Field], library: &Library, meshes: &mut Assets<Mesh>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if race.world.weather.winter() || track.arena {
        return;
    }
    let alpine = plate(&library.alpine, &library.alpine_surface, 1.12, library, foliage);
    let crops = plate(&library.crops, &library.crops_surface, 0.92, library, foliage);
    let mut rng = Rng::new(track.spec.look() ^ 0x4e19);
    let half = track.width() / 2.0;
    // (from the plate of the fields, pictures, height, how many to the square metre)
    type Drift = (bool, &'static [usize], f32, f32);
    let mountain: [Drift; 6] = [(false, &[1, 13], 1.15, 0.35), (false, &[0, 10], 0.55, 1.6), (false, &[3, 12], 0.75, 1.3), (false, &[4], 0.75, 1.3), (false, &[9], 0.7, 0.7), (false, &[5, 14], 0.95, 0.9)];
    let plain: [Drift; 5] = [(true, &[9], 0.95, 1.3), (false, &[4], 0.75, 1.4), (false, &[1], 1.2, 0.35), (true, &[9], 0.9, 1.3), (false, &[10], 0.6, 1.5)];
    let dry: [Drift; 4] = [(true, &[0, 1], 0.85, 0.9), (true, &[9], 0.9, 1.3), (false, &[5, 14], 0.95, 0.9), (true, &[0], 0.8, 0.9)];
    let sorts: &[Drift] = if country(race) == Country::Provence || track.land.is_some() { &dry } else if track.style == Style::Mountain { &mountain } else { &plain };
    let mut places: Vec<(f32, Vec3)> = (0..(track.length / 4.0) as usize)
        .filter_map(|k| {
            let f = track.frame(wrap(k as f32 * 4.0 / track.length));
            let p = f.pos + f.left * rng.sign() * (half + rng.range(6.0, 48.0));
            let h = terrain.height(p.x, p.z);
            let good = h > WATER_LEVEL + 0.7
                && track.closest(p.x, p.z).1 > half + 5.5
                && terrain.splat_at(p.x, p.z).truncate().truncate().element_sum() > 0.6
                && fields.iter().all(|f| f.at.distance(p.with_y(f.at.y)) > f.size.max_element() * 0.62);
            good.then(|| (sight.score(p.x, p.z) * rng.range(0.7, 1.3), p.with_y(h)))
        })
        .collect();
    places.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<Vec3> = vec![];
    for (looked, p) in places {
        if looked < 0.06 || kept.len() as f32 > track.length / 16.0 {
            break;
        }
        if kept.iter().any(|o| o.distance(p) < 10.0) {
            continue;
        }
        kept.push(p);
        let (from_fields, pictures, tall, many) = *rng.pick(sorts);
        let (near, eye) = (sight.near(p.x, p.z), sight.towards(p.x, p.z));
        let (long, wide, turn) = (rng.range(4.0, 8.5), rng.range(1.8, 3.6), Vec2::from_angle(rng.f() * TAU));
        let mut s = Shape::default();
        for _ in 0..(long * wide * 3.1 * many).min(110.0) as usize {
            // Thick in the middle, thinner and thinner outwards, and a few that the wind has sown far from it
            let astray = rng.chance(0.16);
            let q = Vec2::from_angle(rng.f() * TAU) * if astray { rng.range(0.9, 2.1) } else { rng.f() * rng.range(0.45, 1.25) };
            let q = turn.rotate(q * Vec2::new(long, wide));
            let (x, z) = (p.x + q.x, p.z + q.y);
            // in clumps, with the grass between them
            if track.closest(x, z).1 < half + 3.2 || !astray && fbm(x / 1.9, z / 1.9, 83, 2) < -0.10 {
                continue;
            }
            let at = Vec3::new(x, terrain.ground(track, x, z), z) - p;
            let (size, uv) = (tall * rng.range(0.7, 1.2), plate_cell(*rng.pick(pictures)));
            if near > 26.0 {
                card(&mut s, at, eye, size, uv, 0.08, rng.f());
            } else {
                stand(&mut s, at, size, uv, 0.08, &mut rng);
            }
        }
        if !s.is_empty() {
            let skin = if from_fields { &crops } else { &alpine };
            commands.spawn((Level, Transform::from_translation(p), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(skin.clone()), VisibilityRange::abrupt(0.0, 120.0), NotShadowCaster));
        }
    }
    info!("{} drifts of flowers", kept.len());
}

/// Between the stalks of a wheat field the eye meets other stalks, never the soil: a golden floor lies at half their height
pub fn floors(commands: &mut Commands, race: &Race, fields: &[Field], library: &Library, meshes: &mut Assets<Mesh>, grounds: &mut Assets<GroundMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let wheat: Vec<&Field> = fields.iter().filter(|f| matches!(f.crop, Crop::Wheat)).collect();
    if wheat.is_empty() {
        return;
    }
    let gold = grounds.add(super::land::ground_material(library, [Layer::Wheat, Layer::Wheat, Layer::Wheat, Layer::Wheat], [0.34, 0.34, 0.34, 0.34], 0.0, 0.0));
    for field in wheat {
        let (n, m) = ((field.size.x / 2.0).ceil() as usize, (field.size.y / 2.0).ceil() as usize);
        let tall = field.crop.habit().1;
        let mut rng = Rng::new(field.at.x.to_bits() ^ 0x7a);
        let rows: Vec<Vec<Vec3>> = (0..=m)
            .map(|j| {
                (0..=n)
                    .map(|i| {
                        let p = field.at + field.along * (i as f32 / n as f32 - 0.5) * field.size.x + field.across * (j as f32 / m as f32 - 0.5) * field.size.y;
                        // The edge falls to the ground
                        let rim = i == 0 || j == 0 || i == n || j == m;
                        p.with_y(terrain.ground(track, p.x, p.z) + if rim { -0.05 } else { tall * rng.range(0.34, 0.50) })
                    })
                    .collect()
            })
            .collect();
        let mut s = Shape::grid(&rows, false);
        for v in &mut s.vertices {
            (v.color, v.normal) = (Vec4::new(1.0, 0.0, 0.0, 0.0), Vec3::Y);
        }
        let up = {
            let [a, b, c] = [0, 1, 2].map(|k| s.vertices[s.indices[k] as usize].pos);
            (b - a).cross(c - a).y > 0.0
        };
        let s = if up { s } else { s.flipped() };
        commands.spawn((Level, Mesh3d(meshes.add(s.mesh())), MeshMaterial3d(gold.clone()), VisibilityRange::abrupt(0.0, 600.0), NotShadowCaster));
    }
}

/// Small animals beside the road, where the eye falls
fn animals(commands: &mut Commands, race: &Race, sight: &Sight, library: &Library, meshes: &mut Assets<Mesh>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if race.world.weather.winter() || track.arena {
        return;
    }
    let skin = plate(&library.animals, &library.animals_surface, 1.05, library, foliage);
    let mut rng = Rng::new(track.spec.look() ^ 0x2ab7);
    let half = track.width() / 2.0;
    // (picture, size): cats, pigeons and hens in the street; rabbits, squirrels, hedgehogs in the grass
    let streets: [(usize, f32); 7] = [(0, 0.55), (1, 0.62), (2, 0.6), (3, 0.36), (4, 0.36), (8, 0.55), (9, 0.62)];
    let meadows: &[(usize, f32)] = if track.style == Style::Mountain { &[(12, 0.78), (13, 0.7), (12, 0.72), (15, 0.95)] } else { &[(10, 0.55), (11, 0.45), (10, 0.6), (14, 0.42), (15, 0.95)] };
    let mut d = 40.0;
    while d < track.length - 20.0 {
        let t = wrap(d / track.length);
        d += rng.range(16.0, 34.0);
        if track.in_tunnel(t) || track.on_bridge(t) {
            continue;
        }
        let f = track.frame(t);
        let town = track.on_street(t);
        let best = (0..6)
            .map(|k| f.pos + f.left * (if k % 2 == 0 { 1.0 } else { -1.0 }) * (half + if town { rng.range(1.0, 1.9) } else { rng.range(2.3, 6.5) }))
            .max_by(|a, b| sight.score(a.x, a.z).total_cmp(&sight.score(b.x, b.z)));
        let Some(p) = best else { continue };
        let y = terrain.ground(track, p.x, p.z);
        if y < WATER_LEVEL + 0.2 || (y - f.pos.y).abs() > 2.6 || track.closest(p.x, p.z).1 < half + 0.8 {
            continue;
        }
        let mut s = Shape::default();
        let origin = p.with_y(y);
        for _ in 0..if rng.chance(0.4) { 3 } else { 1 } {
            let (cell, size) = if town { *rng.pick(&streets) } else { *rng.pick(meadows) };
            let q = origin + f.heading * rng.centered() * 2.4 + f.left * rng.centered() * 0.6;
            let q = q.with_y(terrain.ground(track, q.x, q.z));
            let eye = Quat::from_rotation_y(rng.centered() * 0.7) * -f.heading;
            card(&mut s, q - origin, eye, size, plate_cell(cell), 0.0, 0.5);
        }
        commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(skin.clone()), VisibilityRange::abrupt(0.0, 70.0)));
    }
}

/// How dry and how red the country is, for the materials: x autumn, y Provence
pub fn tone(race: &Race) -> Vec4 {
    match country(race) {
        Country::Green => Vec4::ZERO,
        Country::Autumn => Vec4::X,
        Country::Provence => Vec4::Y,
    }
}
