//! Shafts of sun under the trees: they fall through the same gaps of the crowns as the spots of light on the road.
//! See `foliage.wesl`, which opens those gaps in the shade.

use super::{plants, Level, Library, WorldClimate};
use crate::game::Race;
use aikart_sim::rng::Rng;
use aikart_sim::track::wrap;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

const SHADER: &str = "embedded://aikart/gfx/shaders/shaft.wesl";

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct ShaftMaterial {
    /// rgb: light (cd/m2)
    #[uniform(0)]
    pub light: Vec4,
    /// xyz: towards the sun
    #[uniform(3, visibility(vertex, fragment))]
    pub sun: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub noise: Handle<Image>,
}
impl Material for ShaftMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The noise of the shaders, to the bit or almost
pub fn hash21(p: Vec2) -> f32 {
    let fract = |v: Vec3| v - v.floor();
    let q = fract(Vec3::new(p.x, p.y, p.x) * 0.1031);
    let q = q + q.dot(Vec3::new(q.y, q.z, q.x) + 33.33);
    let r = (q.x + q.y) * q.z;
    r - r.floor()
}
fn value2(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let row = |y: f32| hash21(i + Vec2::new(0.0, y)).lerp(hash21(i + Vec2::new(1.0, y)), u.x);
    row(0.0).lerp(row(1.0), u.y)
}
/// How open the crowns are towards the sun, as in `foliage.wesl`
fn gap(p: Vec3, sun: Vec3) -> f32 {
    let across = Vec3::new(sun.z + 0.0001, 0.0, -sun.x).normalize();
    let q = Vec2::new(p.dot(across), p.dot(sun.cross(across)));
    value2(q * 0.23) * 0.68 + value2(q * 0.61 + 17.0) * 0.32
}

pub fn spawn(commands: &mut Commands, race: &Race, library: &Library, woods: &[(f32, f32)], beams: &[Vec3], sun: Vec3, meshes: &mut Assets<Mesh>, materials: &mut Assets<ShaftMaterial>) {
    if woods.is_empty() && beams.is_empty() || race.daylight.night > 0.5 {
        return;
    }
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut rng = Rng::phase(track.spec.look(), "shafts");
    let (mut at, mut uv, mut data, mut ids): (Vec<Vec3>, Vec<Vec2>, Vec<Vec4>, Vec<u32>) = default();
    let mut feet: Vec<Vec3> = vec![];
    for &(start, long) in woods {
        for _ in 0..(long * 9.0) as usize {
            let lateral = rng.centered() * 52.0;
            let p = track.road_point(wrap(start + rng.f() * long / track.length), lateral);
            let foot = Vec3::new(p.x, terrain.ground(track, p.x, p.z).max(p.y - 0.2) - 0.3, p.z);
            let open = gap(foot, sun);
            if open < 0.60 || feet.iter().any(|f| f.distance_squared(foot) < 2.2) {
                continue;
            }
            feet.push(foot);
            let first = at.len() as u32;
            let wide = rng.range(0.28, 1.15);
            let length = rng.range(11.0, 17.0);
            for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
                at.push(foot);
                uv.push(Vec2::new(x, y));
                data.push(Vec4::new(wide, length, rng.clone().f(), ((open - 0.58) * 9.0).min(1.0) * 0.8 + 0.2));
            }
            ids.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
        }
    }
    // Through the arch of the gorge: wider, and its shadow alone cuts them
    for foot in beams {
        let first = at.len() as u32;
        let (wide, length) = (rng.range(0.8, 1.9), rng.range(13.0, 19.0));
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)] {
            at.push(*foot);
            uv.push(Vec2::new(x, y));
            data.push(Vec4::new(wide, length, rng.clone().f(), 0.55));
        }
        ids.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
    }
    info!("{} shafts of sun", feet.len() + beams.len());
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(ids));
    commands.spawn((
        Level,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(ShaftMaterial { light: Vec4::ZERO, sun: sun.extend(0.0), noise: library.noise.clone() })),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// They fade with the sun, and when the camera leaves the wood
pub fn update(climate: Res<WorldClimate>, woods: Option<Res<plants::Passages>>, mut materials: ResMut<Assets<ShaftMaterial>>, mut last: Local<f32>) {
    let power = climate.0.sun.w * (1.0 - climate.0.wind.w) * (0.35 + 0.65 * woods.map_or(0.0, |w| w.depth));
    let missing = materials.iter().any(|(_, m)| m.light == Vec4::ZERO) && power > 0.01;
    if (power - *last).abs() < 0.01 && !missing {
        return;
    }
    *last = power;
    for (_, m) in materials.iter_mut() {
        // Gold through the leaves, pale over the snow
        let colour = Vec3::new(1.0, 0.86, 0.56).lerp(Vec3::new(0.50, 0.49, 0.46), climate.0.ground.y);
        m.light = (colour * 4700.0 * power).extend(1.0);
    }
}
