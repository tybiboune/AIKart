//! Keeps alive only the trees and ferns close to the camera, each at the level of detail its distance calls for.
//! Farther away, the simplest trees are melted into one mesh per tile: the engine has a few hundred objects
//! to sort for each picture instead of tens of thousands.

use super::materials::FoliageMaterial;
use super::shafts::hash21;
use super::shape::Shape;
use crate::game::Level;
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::collections::HashMap;

/// Metres of advance on the distance where a level of detail starts to show
const AHEAD: f32 = 7.0;
/// Over how much of its distance a level of detail melts into the next one
const BLEND: f32 = 1.12;

/// From this distance to its centre, a tile shows its simplest trees
const HORIZON: f32 = 215.0;

/// A model of plant: at each distance, its meshes and the material of each
pub struct Kit {
    pub details: Vec<Vec<(Handle<Mesh>, Handle<FoliageMaterial>, bool)>>,
    /// Where each level of detail ends
    pub ends: Vec<f32>,
    /// Shapes and materials for the melted tiles; none for what is not seen from afar
    pub distant: Vec<(Shape, Handle<FoliageMaterial>)>,
    /// The same, still simpler, for the tiles beyond `HORIZON`
    pub horizon: Vec<(Shape, Handle<FoliageMaterial>)>,
}

struct Plant {
    at: Transform,
    kit: usize,
    /// Living parts of each level of detail
    alive: [Vec<Entity>; 3],
}

struct Tile {
    centre: Vec2,
    plants: Vec<Plant>,
    melted: Vec<Entity>,
    near: bool,
}

#[derive(Resource, Default)]
pub struct Nursery {
    kits: Vec<Kit>,
    tiles: Vec<Tile>,
    side: f32,
    reach: f32,
}

/// The shade of a tree, as `foliage.wesl` draws it from its place: 0 to 63
fn tone(at: Vec3) -> f32 {
    let step = |x: f32| (x * 8.0).floor().min(7.0);
    let own = hash21((Vec2::new(at.x, at.z) * 3.0).floor());
    let warm = hash21((Vec2::new(at.z, at.x) * 5.0).floor() + 9.0);
    step(own) + step(warm) * 8.0
}

/// Melts plants into one mesh per tile and per material
pub fn melt<'a>(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    plants: impl Iterator<Item = (Transform, &'a [(Shape, Handle<FoliageMaterial>)])>,
    centre: Vec3,
    casts: bool,
    range: Option<VisibilityRange>,
) -> Vec<Entity> {
    let mut whole: HashMap<AssetId<FoliageMaterial>, (Handle<FoliageMaterial>, Shape)> = Default::default();
    for (at, parts) in plants {
        let shade = 2.0 + tone(at.translation);
        for (shape, material) in parts {
            let all = &mut whole.entry(material.id()).or_insert_with(|| (material.clone(), Shape::default())).1;
            let from = all.vertices.len();
            all.add(shape, at.with_translation(at.translation - centre));
            for v in &mut all.vertices[from..] {
                v.color.w = if v.color.w > 0.5 { shade } else { -shade };
            }
        }
    }
    whole
        .into_values()
        .filter(|(_, shape)| !shape.is_empty())
        .map(|(material, shape)| {
            let mut tile = commands.spawn((Level, Mesh3d(meshes.add(shape.packed())), MeshMaterial3d(material), Transform::from_translation(centre), Visibility::default()));
            if !casts {
                tile.insert(NotShadowCaster);
            }
            if let Some(range) = &range {
                tile.insert(range.clone());
            }
            tile.id()
        })
        .collect()
}

impl Nursery {
    pub fn new(side: f32) -> Self {
        Self { side, ..default() }
    }
    pub fn kit(&mut self, kit: Kit) -> usize {
        // The tile must still be melted when only its simplest trees would be drawn
        let start = if kit.distant.is_empty() { kit.ends[kit.ends.len() - 1] } else { kit.ends[kit.ends.len() - 2] };
        self.reach = self.reach.max(start * BLEND + AHEAD);
        self.kits.push(kit);
        self.kits.len() - 1
    }
    /// Sorts the plants by tiles and melts those that are seen from afar
    pub fn settle(&mut self, commands: &mut Commands, meshes: &mut Assets<Mesh>, plants: Vec<(Transform, usize)>) {
        let mut tiles: HashMap<IVec2, Vec<Plant>> = Default::default();
        for (at, kit) in plants {
            let key = (Vec2::new(at.translation.x, at.translation.z) / self.side).floor().as_ivec2();
            tiles.entry(key).or_default().push(Plant { at, kit, alive: default() });
        }
        for (key, plants) in tiles {
            let centre = (key.as_vec2() + 0.5) * self.side;
            let height = plants.iter().map(|p| p.at.translation.y).sum::<f32>() / plants.len() as f32;
            let parts = plants.iter().map(|p| (p.at, self.kits[p.kit].distant.as_slice()));
            let centre3 = Vec3::new(centre.x, height, centre.y);
            let swap = HORIZON..HORIZON * BLEND;
            let mut melted = melt(commands, meshes, parts, centre3, true, Some(VisibilityRange { start_margin: 0.0..0.0, end_margin: swap.clone(), use_aabb: false }));
            let parts = plants.iter().map(|p| (p.at, self.kits[p.kit].horizon.as_slice()));
            melted.extend(melt(commands, meshes, parts, centre3, false, Some(VisibilityRange { start_margin: swap, end_margin: 1.0e6..1.1e6, use_aabb: false })));
            self.tiles.push(Tile { centre, plants, melted, near: false });
        }
    }
    pub fn count(&self) -> usize {
        self.tiles.iter().map(|t| t.melted.len()).sum()
    }
    /// Vertices of the distant trees: by kit, one plant
    pub fn weights(&self) -> Vec<usize> {
        self.kits.iter().map(|k| k.distant.iter().map(|(s, _)| s.vertices.len()).sum()).collect()
    }
}

/// Raises the plants the camera comes close to, at the right level of detail, and lets go of the others
pub fn tend(mut commands: Commands, nursery: Option<ResMut<Nursery>>, camera: Single<&Transform, With<Camera3d>>, mut shown: Query<&mut Visibility>) {
    let Some(mut nursery) = nursery else { return };
    let Nursery { kits, tiles, side, reach } = &mut *nursery;
    let eye = camera.translation;
    for tile in tiles {
        let gap = ((Vec2::new(eye.x, eye.z) - tile.centre).abs() - *side / 2.0).max(Vec2::ZERO).length();
        let near = gap < *reach + if tile.near { 8.0 } else { 0.0 };
        if !near && !tile.near {
            continue;
        }
        if near != tile.near {
            tile.near = near;
            for e in &tile.melted {
                if let Ok(mut v) = shown.get_mut(*e) {
                    *v = if near { Visibility::Hidden } else { Visibility::Inherited };
                }
            }
        }
        for plant in &mut tile.plants {
            let kit = &kits[plant.kit];
            let d = eye.distance(plant.at.translation);
            for (k, parts) in kit.details.iter().enumerate() {
                let start = if k == 0 { 0.0 } else { kit.ends[k - 1] };
                let end = kit.ends[k];
                let wanted = near && d > start - AHEAD && d < end * BLEND + AHEAD;
                let alive = &mut plant.alive[k];
                if wanted && alive.is_empty() {
                    let range = VisibilityRange {
                        start_margin: if k == 0 { 0.0..0.0 } else { start..start * BLEND },
                        end_margin: end..end * BLEND,
                        use_aabb: false,
                    };
                    for (mesh, material, casts) in parts {
                        let mut part = commands.spawn((Level, Mesh3d(mesh.clone()), MeshMaterial3d(material.clone()), plant.at, range.clone()));
                        if !casts {
                            part.insert(NotShadowCaster);
                        }
                        alive.push(part.id());
                    }
                } else if !wanted && !alive.is_empty() {
                    alive.drain(..).for_each(|e| commands.entity(e).try_despawn());
                }
            }
        }
    }
}
