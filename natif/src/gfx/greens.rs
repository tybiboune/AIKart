//! Plants in masses: shrubs in families along the meadows, large leaves at the bottom of the gorge,
//! ferns, grass and mossy pebbles along the walls of the tunnels.

use super::feet::stand;
use super::season::{country, plate, Country};
use super::shape::Shape;
use super::sight::Sight;
use super::site::Site;
use super::textures::{plain_surface, plate_cell, plate_color};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::WATER_LEVEL;
use aikart_sim::track::{wrap, Style};
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use super::materials::FoliageMaterial;

/// Pictures of the plate of the wall foot
const LUSH: [usize; 9] = [0, 1, 2, 3, 7, 8, 4, 6, 12];
const DIM: [usize; 6] = [9, 10, 9, 14, 15, 2];

/// Groups of plants, spawned by stretches of road so that those out of sight cost nothing
struct Groups {
    shapes: Vec<(Vec3, Shape, u32)>,
}
impl Groups {
    fn new() -> Self {
        Self { shapes: vec![] }
    }
    fn at(&mut self, place: Vec3, rooms: f32, most: u32) -> (Vec3, &mut Shape) {
        let fits = self.shapes.last().is_some_and(|(o, _, n)| *n < most && o.distance_squared(place) < rooms * rooms);
        if !fits {
            self.shapes.push((place, Shape::default(), 0));
        }
        let (o, s, n) = self.shapes.last_mut().expect("a group");
        *n += 1;
        (*o, s)
    }
    fn spawn(self, commands: &mut Commands, meshes: &mut Assets<Mesh>, skin: &Handle<FoliageMaterial>, far: f32, shadows: bool) {
        for (origin, shape, _) in self.shapes {
            let mut e = commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(shape.textured())), MeshMaterial3d(skin.clone()), VisibilityRange::abrupt(0.0, far)));
            if !shadows {
                e.insert(NotShadowCaster);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(commands: &mut Commands, race: &Race, site: &Site, sight: &Sight, library: &Library, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, foliage: &mut Assets<FoliageMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if race.world.weather.winter() {
        return;
    }
    let surface = images.add(plain_surface());
    let half = track.width() / 2.0;
    let mut rng = Rng::new(track.spec.look() ^ 0x93e5);

    // Along the walls of the tunnels: in families, full in the light, moss and pebbles in the dark
    if !track.tunnels.is_empty() {
        let skin = plate(&images.add(plate_color(include_bytes!("../../art/textures/planche-pied-mur.png"))), &surface, 1.0, library, foliage);
        let mut groups = Groups::new();
        for tunnel in &track.tunnels {
            let metres = tunnel.len * track.length;
            for side in [1.0f32, -1.0] {
                let count = (metres * 2.6) as usize;
                for k in 0..count {
                    let d = metres * (k as f32 + rng.f()) / count as f32;
                    let light = (1.0 - smoothstep(2.0, 18.0, d.min(metres - d))).max(super::tunnel::lantern_light(d));
                    let clump = smoothstep(-0.16, 0.24, fbm(d * 0.24, side * 47.0, 91, 2));
                    if !rng.chance(clump * (0.30 + 0.70 * light)) {
                        continue;
                    }
                    let f = track.frame(wrap(tunnel.start + d / track.length));
                    // The pictures are broad: they stand a little off the stones, or their back half would be lost in them
                    let p = f.pos + f.left * side * (super::tunnel::foot() - 0.34 - 0.40 * rng.f().powi(2)) + Vec3::Y * 0.09;
                    let cell = if rng.chance(0.25 + 0.60 * light) { *rng.pick(&LUSH) } else { *rng.pick(&DIM) };
                    let size = rng.range(0.44, 0.86) * (0.72 + 0.50 * light);
                    let (origin, s) = groups.at(p, 9.0, 40);
                    stand(s, p - origin, size, plate_cell(cell), if cell < 9 { 0.2 } else { 0.0 }, &mut rng);
                }
            }
        }
        groups.spawn(commands, meshes, &skin, 70.0, false);
    }

    // At the bottom of the gorge, where it is warm and wet
    if let Some((gorge, _)) = &site.gorge {
        let skin = plate(&images.add(plate_color(include_bytes!("../../art/textures/planche-gorges.png"))), &surface, 1.0, library, foliage);
        let mut groups = Groups::new();
        let long = gorge.line.len() as f32;
        for side in [1.0f32, -1.0] {
            let count = (long * 2.2) as usize;
            for k in 0..count {
                let u = (long - 1.0) * (k as f32 + rng.f()) / count as f32;
                let clump = smoothstep(-0.12, 0.20, fbm(u * 0.11, side * 13.0, 57, 2));
                if !rng.chance(0.15 + 0.75 * clump) {
                    continue;
                }
                let (here, out) = gorge.line[u as usize];
                // Low ones by the road, tall ones against the rock
                let back = rng.f().sqrt();
                let p = here + out * side * (half + 1.9 + (gorge.inner - half - 2.1).max(0.2) * back);
                let y = terrain.ground(track, p.x, p.z);
                if (y - here.y).abs() > 1.6 || y < WATER_LEVEL + 0.1 {
                    continue;
                }
                let family = ((fbm(u * 0.06, side * 5.0, 23, 2) + 0.5).clamp(0.0, 0.999) * 4.0) as usize;
                let cell = if back > 0.62 { [[0, 3, 4, 8], [1, 5, 0, 9], [3, 4, 2, 11], [0, 1, 5, 10]][family][rng.below(4)] } else { [[12, 13, 2, 6], [13, 14, 7, 12], [14, 15, 6, 2], [12, 15, 7, 13]][family][rng.below(4)] };
                // In an autumn wood nothing from the tropics: berries, yellowing leaves, a few ferns and creepers
                let cell = match country(race) { Country::Autumn if back > 0.62 => [10, 8, 4, 9][cell % 4], Country::Autumn => [14, 15, 12][cell % 3], _ => cell };
                let size = if back > 0.62 { rng.range(1.3, 2.5) } else { rng.range(0.55, 1.05) };
                let (origin, s) = groups.at(p.with_y(y), 14.0, 40);
                stand(s, p.with_y(y) - origin, size, plate_cell(cell), 0.25, &mut rng);
            }
        }
        groups.spawn(commands, meshes, &skin, 190.0, true);
    }

    // Shrubs in families of one or two sorts, a few metres behind the verge
    let land = country(race);
    if track.arena || track.land.is_some() || land == Country::Provence {
        return;
    }
    let mountain = track.style == Style::Mountain;
    let sorts: &[[usize; 3]] = match (land, mountain) {
        (Country::Autumn, _) => &[[13, 14, 7], [15, 14, 0], [14, 13, 1], [15, 7, 4]],
        (_, true) => &[[4, 5, 0], [4, 7, 4], [5, 2, 4]],
        _ => &[[10, 0, 5], [11, 1, 2], [3, 0, 6], [12, 5, 1], [7, 2, 11], [10, 11, 0]],
    };
    let skin = plate(&images.add(plate_color(include_bytes!("../../art/textures/planche-massifs.png"))), &surface, 1.0, library, foliage);
    let mut groups = Groups::new();
    let mut d = 20.0;
    while d < track.length {
        let t = wrap(d / track.length);
        d += rng.range(17.0, 44.0);
        if track.in_tunnel(t) || track.on_bridge(t) || track.on_street(t) {
            continue;
        }
        let f = track.frame(t);
        let reach = half + rng.range(6.2, 13.0);
        let spot = |side: f32| f.pos + f.left * side * reach;
        let (a, b) = (spot(1.0), spot(-1.0));
        let c = if sight.score(a.x, a.z) > sight.score(b.x, b.z) { a } else { b };
        if site.clear.iter().any(|(q, r)| q.distance(c.xz()) < r + 2.0) {
            continue;
        }
        let kinds = rng.pick(sorts);
        let tall = rng.range(1.0, 1.7);
        for k in 0..4 + rng.below(6) {
            // One leads in the middle, the smaller ones lean on it, in a mass drawn out along the road
            let lead = k == 0;
            let p = c + if lead { Vec3::ZERO } else { f.heading * rng.centered() * 5.6 + f.left * rng.centered() * 2.4 };
            if track.closest(p.x, p.z).1 < half + 4.4 {
                continue;
            }
            let (y, n) = (terrain.ground(track, p.x, p.z), terrain.normal(p.x, p.z));
            if y < WATER_LEVEL + 0.4 || n.y < 0.78 {
                continue;
            }
            let size = tall * if lead { 1.25 } else { rng.range(0.55, 1.0) };
            let cell = kinds[if lead { 0 } else { rng.below(3) }];
            let p = p.with_y(y - size * 0.04);
            let (origin, s) = groups.at(p, 9.0, 24);
            stand(s, p - origin, size, plate_cell(cell), 0.12, &mut rng);
            stand(s, p - origin + Vec3::new(rng.centered(), 0.0, rng.centered()) * size * 0.34, size * 0.86, plate_cell(cell), 0.12, &mut rng);
        }
    }
    info!("families of shrubs: {}", groups.shapes.len());
    groups.spawn(commands, meshes, &skin, 230.0, true);
}
