//! The land: terrain in tiles, embankments, distant hills.

use super::grove::Canopy;
use super::materials::*;
use super::shape::Shape;
use super::textures::{Layer, Summits};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::noise::{fbm, lerp, smoothstep};
use aikart_sim::crossing::Crossing;
use aikart_sim::terrain::{Terrain, GROUND_CELL, OUTER_Y};
use aikart_sim::track::{bank_profile, wrap, Style, Track, BANK_DROP, BANK_REACH, SHOULDER_DROP};
use bevy::prelude::*;
use std::f32::consts::TAU;

const TILE: usize = 60;

/// Colour of the rock: pale and warm on the island
/// Colour of the stone, and how much of its own it keeps (w)
pub fn rock_tint(track: &Track) -> Vec4 {
    if track.land.is_some() || track.spec.number == 5 { Vec4::new(1.90, 1.82, 1.68, 0.42) } else { Vec4::new(1.06, 1.02, 0.96, 0.46) }
}
/// The rock of the country: limestone on the island, granite elsewhere
pub fn rock_layer(track: &Track) -> Layer {
    if track.land.is_some() || track.spec.number == 5 { Layer::Limestone } else { Layer::Rock }
}

pub fn ground_material(library: &Library, layers: [Layer; 4], scale: [f32; 4], vegetation: f32, snow: f32) -> GroundMaterial {
    GroundMaterial {
        base: StandardMaterial { perceptual_roughness: 1.0, ..default() },
        extension: Ground {
            albedo: library.albedo.clone(),
            surface: library.surface.clone(),
            noise: library.noise.clone(),
            contact: library.contact.clone(),
            bounce: library.bounce.clone(),
            settings: GroundSettings {
                climate: default(),
                layers: UVec4::from_array(layers.map(|l| l as u32)),
                scale: Vec4::from_array(scale),
                options: Vec4::new(vegetation, snow, 0.0, 0.0),
                rock: Vec4::ONE,
            },
        },
    }
}

/// Fourth option of a ground that stands high above the land: what lies on the land does not shade it
pub const ALOFT: f32 = 0.5;

/// Grass, meadow, earth and rock of the country the race is in
pub fn country_material(race: &Race, library: &Library) -> GroundMaterial {
    let track = &race.world.track;
    let earth = if super::season::country(race) == super::season::Country::Provence { Layer::Ochre } else { Layer::Dirt };
    let mut land = ground_material(library, [Layer::Grass, Layer::Meadow, earth, rock_layer(track)], [0.34, 0.27, 0.3, 0.15], 1.0, 1.0);
    land.extension.settings.rock = rock_tint(track);
    {
        // One stone for the slopes, the cliffs and the gorge: great grey walls with rusty beds;
        // by the sea and in Provence great split blocks (bleached, the dark runs of the other look like a stretched picture)
        land.extension.settings.layers.w = if rock_layer(track) == Layer::Limestone { Layer::Rock } else { Layer::Gorge } as u32;
        land.extension.settings.scale.w = 0.125;
    }
    land
}

pub fn spawn(commands: &mut Commands, race: &Race, canopy: &Canopy, library: &Library, meshes: &mut Assets<Mesh>, materials: &mut Assets<GroundMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let earth = if super::season::country(race) == super::season::Country::Provence { Layer::Ochre } else { Layer::Dirt };
    let land = materials.add(country_material(race, library));
    let count = terrain.segments / TILE;
    for tz in 0..count {
        for tx in 0..count {
            commands.spawn((Level, Mesh3d(meshes.add(tile(terrain, canopy, tx * TILE, tz * TILE))), MeshMaterial3d(land.clone())));
        }
    }
    let mut stone = country_material(race, library);
    stone.extension.settings.options.w = ALOFT;
    let stone = materials.add(stone);
    let rocks = super::rock::cliffs(track, terrain);
    info!("rock: {} pieces, {} points", rocks.len(), rocks.iter().map(|s| s.vertices.len()).sum::<usize>());
    for s in rocks {
        // From afar the land beneath is enough
        commands.spawn((
            Level,
            Mesh3d(meshes.add(s.mesh())),
            MeshMaterial3d(stone.clone()),
            bevy::camera::visibility::VisibilityRange { start_margin: 0.0..0.0, end_margin: 150.0..172.0, use_aabb: true },
        ));
    }
    let bank = materials.add(ground_material(
        library,
        [Layer::Grass, Layer::Meadow, Layer::Gravel, earth],
        [0.34, 0.27, 0.42, 0.3],
        1.0,
        1.0,
    ));
    for mesh in embankments(track, terrain, canopy) {
        commands.spawn((Level, Mesh3d(meshes.add(mesh)), MeshMaterial3d(bank.clone())));
    }
    let mut far = ground_material(
        library,
        [Layer::Grass, Layer::Meadow, Layer::Rock, Layer::Snow],
        [0.05, 0.04, 0.012, 0.03],
        1.0,
        1.0,
    );
    // 1: the mountains of the mainland, 2: the bare green hills of an island
    far.extension.settings.options.z = if track.land.is_some() { 2.0 } else { 1.0 };
    let far = materials.add(far);
    let bare = if race.world.weather.winter() { 0.0 } else { 420.0 };
    for mesh in horizon(terrain, far_seed(track, terrain), track.land.as_ref(), bare) {
        commands.spawn((Level, Mesh3d(meshes.add(mesh)), MeshMaterial3d(far.clone()), bevy::light::NotShadowCaster));
    }
}

/// Far enough for the foothills to stand before them, in metres
const SUMMITS: f32 = 10_700.0;

/// The ranges that close the view, painted, on a ring around the country; an island has them on its landward side only
pub fn summits(commands: &mut Commands, race: &Race, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) {
    let track = &race.world.track;
    if track.arena {
        return;
    }
    let which = if race.world.weather.winter() {
        Summits::Snowy
    } else if track.land.is_some() || super::season::country(race) == super::season::Country::Provence {
        Summits::Limestone
    } else if track.style == Style::Mountain || super::season::country(race) != super::season::Country::Autumn {
        // The great snowy range above the villages
        Summits::High
    } else {
        Summits::Wooded
    };
    let picture = images.add(super::textures::summits(which));
    // The air between is added by `veil_summits`: the fog of the engine would drown them
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(picture),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        alpha_mode: AlphaMode::Mask(0.5),
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    const TILES: usize = 8;
    const PARTS: usize = 24;
    let spin = (track.spec.look() % 360) as f32 / 360.0;
    // In winter they stand higher and steeper: they are the whole view above the white country
    let high = TAU * SUMMITS / TILES as f32 / 4.0 * match which { Summits::Snowy => 1.55, Summits::High => 1.45, _ => 1.0 };
    for tile in 0..TILES {
        let mut s = Shape::default();
        for k in 0..=PARTS {
            let part = k as f32 / PARTS as f32;
            let turn = ((tile as f32 + part) / TILES as f32 + spin) * TAU;
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            let p = out * SUMMITS;
            let inland = track.land.as_ref().map_or(1.0, |land| land.inland(p.x, p.z) * land.inland(p.x * 0.55, p.z * 0.55));
            let u = if tile % 2 == 0 { part } else { 1.0 - part };
            let n = (Vec3::Y * 0.80 - out * 0.60).normalize();
            s.vertex(p.with_y(-260.0), n, Vec2::new(u, 1.0), Vec4::ONE);
            s.vertex(p.with_y(-260.0 + high * inland), n, Vec2::new(u, 0.0), Vec4::ONE);
        }
        for k in 0..PARTS as u32 {
            let a = k * 2;
            s.quad(a, a + 2, a + 3, a + 1);
        }
        commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone()), bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver, Range));
    }
    commands.insert_resource(Painted(material));
}
/// A stretch of the painted ranges
#[derive(Component)]
pub struct Range;
#[derive(Resource)]
pub struct Painted(Handle<StandardMaterial>);

/// The haze in front of the painted summits follows the weather
pub fn veil_summits(painted: Option<Res<Painted>>, haze: Res<super::Haze>, camera: Query<&bevy::camera::Exposure, With<Camera3d>>, mut materials: ResMut<Assets<StandardMaterial>>, mut ranges: Query<&mut Visibility, With<Range>>) {
    let Some(mut m) = painted.and_then(|p| materials.get_mut(&p.0)) else { return };
    // The picture holds the blue of a fine day already
    // (even then some air is added: seen pure, its blue would pass for glass)
    let share = 1.0 - 0.74 * (-(haze.1 - 0.00027).max(0.0) * 7_000.0).exp();
    // Behind thick snow or rain they are gone, rather than a flat shape cut out of the sky
    let seen = if share > 0.94 { Visibility::Hidden } else { Visibility::Inherited };
    for mut v in &mut ranges {
        v.set_if_neq(seen);
    }
    // Deferred rendering leaves the exposure out of what a material emits
    let air = haze.0 * share * camera.iter().next().map_or(0.0, |e| e.exposure());
    (m.base_color, m.emissive) = (Color::linear_rgb(1.0 - share, 1.0 - share, 1.0 - share), LinearRgba::rgb(air.x, air.y, air.z));
}

/// Colours that add up to more than one: the excess is the share of dead leaves
fn tile(terrain: &Terrain, canopy: &Canopy, x0: usize, z0: usize) -> Mesh {
    let mut s = Shape::default();
    let row = TILE as u32 + 1;
    for iz in z0..=z0 + TILE {
        for ix in x0..=x0 + TILE {
            let i = iz * (terrain.segments + 1) + ix;
            let p = Vec3::new(
                ix as f32 * GROUND_CELL - terrain.size / 2.0,
                terrain.heights[i],
                iz as f32 * GROUND_CELL - terrain.size / 2.0,
            );
            let ground = terrain.splat[i];
            s.vertex(p, terrain.normal_at_vertex(ix, iz), Vec2::ZERO, ground * (1.0 + canopy.at(p.x, p.z) * (1.0 - ground.w)));
        }
    }
    for z in 0..TILE as u32 {
        for x in 0..TILE as u32 {
            let a = z * row + x;
            // Split along the (1,0)-(0,1) diagonal, like the simulation
            s.triangle(a, a + row, a + 1);
            s.triangle(a + 1, a + row, a + row + 1);
        }
    }
    s.mesh()
}

/// Shoulder of gravel then a grassy slope, on both sides, where the road is not walled
fn embankments(track: &Track, terrain: &Terrain, canopy: &Canopy) -> Vec<Mesh> {
    let half = track.width() / 2.0;
    let steps = (track.length / 1.5).ceil() as usize;
    // (distance past the shoulder as a fraction of the bank, -1..0 on the shoulder)
    let columns: Vec<f32> = [-1.0, -0.84, -0.66, -0.42, 0.0].into_iter().chain((1..=9).map(|k| k as f32 / 9.0)).collect();
    let mut out = vec![];
    for side in [1.0f32, -1.0] {
        let mut s = Shape::default();
        let mut previous: Option<u32> = None;
        for k in 0..=steps {
            let t = wrap(k as f32 / steps as f32);
            let shoulder = track.shoulder(t);
            if shoulder <= 0.0 || track.on_street(t) {
                previous = None;
                continue;
            }
            let base = s.vertices.len() as u32;
            for &c in &columns {
                let (edge, drop) = if c <= 0.0 {
                    ((c + 1.0) * shoulder, SHOULDER_DROP * (c + 1.0))
                } else {
                    (shoulder + c * BANK_REACH, SHOULDER_DROP + BANK_DROP * bank_profile(c))
                };
                let lateral = (half + edge) * side;
                let mut p = track.road_point(t, lateral) - Vec3::Y * (0.02 + drop);
                let rough = fbm(p.x / 3.0, p.z / 3.0, terrain.seed + 90, 3);
                if c > 0.0 {
                    // Lumps and hollows, or the slope is a smooth trough
                    p.y += rough * (0.22 + 0.55 * smoothstep(0.25, 0.6, c)) * smoothstep(0.0, 0.3, c);
                }
                // Half a metre of gravel, then the turf comes back with a ragged edge
                let ragged = fbm(p.x / 1.7, p.z / 1.7, terrain.seed + 92, 2);
                let stones = 1.0 - smoothstep(-0.94, -0.58, c + rough * 0.30 + ragged * 0.34);
                let bare = smoothstep(0.25, 0.6, fbm(p.x / 11.0, p.z / 11.0, terrain.seed + 91, 3)) * 0.42 * (1.0 - stones);
                let meadow = smoothstep(-0.15, 0.3, fbm(p.x / 55.0, p.z / 55.0, terrain.seed + 31, 3));
                let grass = 1.0 - stones - bare;
                s.vertex(p, Vec3::Y, Vec2::ZERO, Vec4::new(grass * (1.0 - meadow), grass * meadow, stones, bare) * (1.0 + canopy.at(p.x, p.z) * (1.0 - stones * 0.7)));
            }
            if let Some(last) = previous {
                for c in 0..columns.len() as u32 - 1 {
                    let (a, b, d, e) = (last + c, last + c + 1, base + c + 1, base + c);
                    if side > 0.0 { s.quad(a, e, d, b) } else { s.quad(a, b, d, e) }
                }
            }
            previous = Some(base);
            // Pieces of a hundred metres, so that those behind the camera are skipped
            if s.vertices.len() > 70 * columns.len() {
                let tail: Vec<_> = s.vertices[base as usize..].to_vec();
                out.push(std::mem::take(&mut s).with_grid_normals().mesh());
                s.vertices = tail;
                previous = Some(0);
            }
        }
        if !s.is_empty() {
            out.push(s.with_grid_normals().mesh());
        }
    }
    out
}

impl Shape {
    /// Normals averaged over the triangles that share a vertex
    pub fn with_grid_normals(mut self) -> Self {
        let mut sum = vec![Vec3::ZERO; self.vertices.len()];
        for t in self.indices.chunks_exact(3) {
            let p = [t[0], t[1], t[2]].map(|i| self.vertices[i as usize].pos);
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            t.iter().for_each(|&i| sum[i as usize] += n);
        }
        for (v, n) in self.vertices.iter_mut().zip(sum) {
            v.normal = n.normalize_or(Vec3::Y);
        }
        self
    }
}

/// Mountain relief: sharp crests that branch, smooth valley floors. Each octave only roughens what the
/// previous ones raised, the way erosion does.
fn ridges(x: f32, z: f32, seed: i32) -> f32 {
    // The crests wander instead of following the grid of the noise
    // Gently: a stronger pull folds the land over itself, and the slopes turn into combs of parallel blades
    let wx = x + fbm(x / 2600.0, z / 2600.0, seed + 11, 2) * 520.0;
    let wz = z + fbm(x / 2600.0, z / 2600.0, seed + 12, 2) * 520.0;
    let (mut sum, mut weight, mut amplitude, mut scale) = (0.0, 1.0f32, 0.5, 1.0 / 3500.0);
    for octave in 0..7 {
        let crest = (1.0 - fbm(wx * scale, wz * scale, seed + 20 + octave, 1).abs() * 1.7).max(0.0);
        let crest = crest * crest * weight;
        sum += crest * amplitude;
        // The crests are worn: small ribs belong to the slopes, on a summit they would stand like the teeth of a comb
        weight = (crest * 1.9).clamp(0.0, 1.0) * (1.0 - 0.72 * smoothstep(0.55, 1.0, crest));
        amplitude *= 0.44;
        scale *= 2.07;
    }
    sum
}

/// Height of the land beyond the playable square: meadows, then forested hills, then mountains
pub fn horizon_height(seed: i32, size: f32, land: Option<&Crossing>, x: f32, z: f32) -> f32 {
    let d = x.abs().max(z.abs()) - size / 2.0;
    let r = x.hypot(z);
    let hills = (fbm(x / 420.0, z / 420.0, seed + 201, 5) * 0.5 + 0.5).powf(1.5) * 120.0;
    let range = smoothstep(-0.3, 0.4, fbm(x / 3600.0, z / 3600.0, seed + 203, 2));
    // They rise slowly with the distance: nothing may loom over the valley like a wall
    let foot = smoothstep(1300.0, 7800.0, r);
    // (the true summits are those of the picture that closes the view, see `summits`)
    let mountains = if foot > 0.0 { ridges(x, z, seed + 202).powf(1.12) * 560.0 * foot * lerp(0.35, 1.0, range) * lerp(0.50, 1.18, smoothstep(-0.28, 0.30, fbm(x / 1450.0, z / 1450.0, seed + 207, 2))) } else { 0.0 };
    match land {
        // An island has the open sea on one side
        Some(land) => land.outer(x, z) + (smoothstep(0.0, 700.0, d) * hills + mountains) * land.inland(x, z) + land.islands(x, z) * 1.05,
        None => OUTER_Y + smoothstep(0.0, 700.0, d) * hills + mountains,
    }
}

/// Each circuit has its own summits on the horizon
pub fn far_seed(track: &Track, terrain: &Terrain) -> i32 {
    terrain.seed + (track.spec.look() % 9973) as i32
}

/// Rings of quads widening from the edge of the terrain to the horizon, cut into sectors
/// `bare`: how much higher than in winter the snow begins
fn horizon(terrain: &Terrain, seed: i32, land: Option<&Crossing>, bare: f32) -> Vec<Mesh> {
    const RINGS: usize = 280;
    const SIDE: usize = 320; // points per side of the square
    const SECTORS: usize = 16;
    let around = SIDE * 4;
    let size = terrain.size;
    let half = size / 2.0;
    let radius = move |j: usize| half * (11_000.0f32 / half).powf((j as f32 / (RINGS - 1) as f32).powf(0.92));
    let point = move |j: usize, i: usize| {
        let i = i % around;
        let f = (i % SIDE) as f32 / SIDE as f32 * 2.0 - 1.0;
        let square = match i / SIDE {
            0 => Vec2::new(f, -1.0),
            1 => Vec2::new(1.0, f),
            2 => Vec2::new(-f, 1.0),
            _ => Vec2::new(-1.0, -f),
        };
        // From a square to a circle as the rings widen
        let round = smoothstep(0.0, 44.0, j as f32);
        let p = square.lerp(square.normalize(), round) * radius(j);
        Vec3::new(p.x, horizon_height(seed, size, land, p.x, p.y), p.y)
    };
    let step = around / SECTORS;
    let sector = move |k: usize| {
        let mut s = Shape::default();
        // One more ring and column on each side, for the normals only
        let row = step + 3;
        let grid: Vec<Vec3> = (0..RINGS + 1)
            .flat_map(|j| (0..row).map(move |i| (j, i)))
            .map(|(j, i)| point(j, k * step + around + i - 1))
            .collect();
        for j in 0..RINGS {
            for i in 1..=step + 1 {
                let at = |j: usize, i: usize| grid[j * row + i];
                let p = at(j, i);
                let mut n = (at(j + 1, i) - at(j.max(1) - 1, i)).cross(at(j, i + 1) - at(j, i - 1)).normalize();
                if n.y < 0.0 {
                    n = -n;
                }
                let patch = fbm(p.x / 90.0, p.z / 90.0, seed + 5, 3);
                let rock = smoothstep(0.14, 0.34, 1.0 - n.y + patch * 0.1 + smoothstep(250.0, 700.0, p.y) * 0.08);
                // Snow stays on the gentle slopes, lower on those turned away from the sun
                let line = p.y + fbm(p.x / 260.0, p.z / 260.0, seed + 6, 4) * 170.0 - n.z * 90.0;
                let white = smoothstep(430.0 + bare, 640.0 + bare * 1.3, line) * (1.0 - smoothstep(0.26, 0.5, 1.0 - n.y + patch * 0.08) * 0.92);
                let meadow = smoothstep(-0.1, 0.35, fbm(p.x / 240.0, p.z / 240.0, seed + 31, 3));
                let green = (1.0 - rock) * (1.0 - white);
                s.vertex(p, n, Vec2::ZERO, Vec4::new(green * (1.0 - meadow), green * meadow, rock * (1.0 - white), white));
            }
        }
        let row = step as u32 + 1;
        for j in 0..RINGS as u32 - 1 {
            for i in 0..step as u32 {
                let a = j * row + i;
                s.quad(a, a + 1, a + row + 1, a + row);
            }
        }
        // Faces up whatever the direction the perimeter is walked in
        let t = &s.indices[0..3];
        let p = [t[0], t[1], t[2]].map(|i| s.vertices[i as usize].pos);
        let up = (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0;
        if up { s.mesh() } else { s.flipped().mesh() }
    };
    std::thread::scope(|scope| {
        let work: Vec<_> = (0..4)
            .map(|w| scope.spawn(move || (w * SECTORS / 4..(w + 1) * SECTORS / 4).map(sector).collect::<Vec<_>>()))
            .collect();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    })
}
