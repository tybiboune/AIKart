//! What the air does with light: the halos of lamps and lit windows at night, and the mist that lies on the ground.

use super::{Haze, Level, Library, WorldClimate};
use crate::game::Race;
use aikart_sim::noise::{fbm, lerp, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::track::wrap;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

const SHADER: &str = "embedded://aikart/gfx/shaders/air.wesl";

#[derive(ShaderType, Debug, Clone, Copy, PartialEq)]
pub struct Air {
    light: Vec4,
    gold: Vec4,
    to_sun: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct AirMaterial {
    #[uniform(0, visibility(vertex, fragment))]
    air: Air,
    #[texture(1)]
    #[sampler(2)]
    noise: Handle<Image>,
}
impl Material for AirMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // Mist hides as much as it shines; a halo only shines
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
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

/// A lamp, or a lit window, that deserves a halo. It is drawn where the entity stands
#[derive(Component, Clone, Copy)]
pub struct Halo {
    pub radius: f32,
    pub strength: f32,
    pub hue: Vec3,
}
impl Halo {
    /// The amber of a room
    pub const ROOM: Halo = Halo { radius: 1.0, strength: 0.55, hue: Vec3::new(1.0, 0.46, 0.12) };
    /// A lantern on a wall
    pub const LANTERN: Halo = Halo { radius: 1.0, strength: 1.1, hue: Vec3::new(1.0, 0.58, 0.24) };
    /// A lamp on its post
    pub const POST: Halo = Halo { radius: 1.3, strength: 0.8, hue: Vec3::new(1.0, 0.62, 0.28) };
    pub const TAIL: Halo = Halo { radius: 0.45, strength: 0.32, hue: Vec3::new(1.0, 0.05, 0.02) };
}
#[derive(Component)]
pub struct Mist;

#[derive(Default)]
struct Cards {
    at: Vec<Vec3>,
    uv: Vec<Vec2>,
    data: Vec<Vec4>,
    hue: Vec<Vec3>,
    ids: Vec<u32>,
}
impl Cards {
    fn add(&mut self, at: Vec3, low: f32, data: Vec4, hue: Vec3) {
        let first = self.at.len() as u32;
        for (x, y) in [(-1.0, low), (1.0, low), (1.0, 1.0), (-1.0, 1.0)] {
            self.at.push(at);
            self.uv.push(Vec2::new(x, y));
            self.data.push(data);
            self.hue.push(hue);
        }
        self.ids.extend([0, 1, 2, 0, 2, 3].map(|k| first + k));
    }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.at.iter().map(|v| v.to_array()).collect::<Vec<_>>())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.hue.iter().map(|v| v.to_array()).collect::<Vec<_>>())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv.iter().map(|v| v.to_array()).collect::<Vec<_>>())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.data.iter().map(|v| v.to_array()).collect::<Vec<_>>())
            .with_inserted_indices(Indices::U32(self.ids))
    }
}

/// The halos of a new race: one mesh for all the lamps that never move, one for each of the others
pub fn halos(mut commands: Commands, library: Option<Res<Library>>, script: Res<crate::capture::Script>, new: Query<(Entity, &Halo, &Transform, Option<&ChildOf>), Added<Halo>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<AirMaterial>>) {
    let Some(library) = library else { return };
    if new.is_empty() || script.off.iter().any(|o| o == "halos") {
        return;
    }
    let air = Air { light: Vec4::new(10.0, 10.0, 10.0, 1.0), gold: Vec4::ZERO, to_sun: Vec4::Y };
    let material = materials.add(AirMaterial { air, noise: library.noise.clone() });
    let mut still = Cards::default();
    let drawn = |mesh: Handle<Mesh>| (Mesh3d(mesh), MeshMaterial3d(material.clone()), NoFrustumCulling, NotShadowCaster, NotShadowReceiver);
    for (e, h, at, parent) in &new {
        let data = Vec4::new(h.radius, h.strength, 0.0, -1.0);
        if parent.is_some() {
            let mut one = Cards::default();
            one.add(Vec3::ZERO, -1.0, data, h.hue);
            commands.entity(e).with_child((drawn(meshes.add(one.mesh())), Transform::default()));
        } else {
            still.add(at.translation, -1.0, data, h.hue);
        }
    }
    info!("{} halos", new.iter().count());
    if !still.at.is_empty() {
        commands.spawn((Level, drawn(meshes.add(still.mesh())), Transform::default()));
    }
}

/// Banks of mist on both sides of the road, and thin ones across it. They gather in the hollows
pub fn mist(commands: &mut Commands, race: &Race, library: &Library, sun: Vec3, meshes: &mut Assets<Mesh>, materials: &mut Assets<AirMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if track.arena {
        return;
    }
    let mut rng = Rng::phase(track.spec.look(), "mist");
    let mut cards = Cards::default();
    let mut s = 0.0;
    while s < track.length {
        let t = wrap(s / track.length);
        s += rng.range(4.5, 8.0);
        if track.in_tunnel(t) {
            continue;
        }
        let away = 110.0 * rng.centered() * 2.0 * rng.f().sqrt();
        let p = track.road_point(t, away);
        let ground = terrain.ground(track, p.x, p.z);
        let across = away.abs() < track.width() * 0.5 + 6.0;
        // The cold air flows down: more of it below the road than above
        let hollow = smoothstep(7.0, -3.0, ground - p.y);
        let drift = smoothstep(-0.28, 0.18, fbm(p.x / 70.0, p.z / 70.0, 771, 2));
        let strength = hollow * drift * if across { 0.34 } else { 0.80 };
        if strength < 0.05 {
            continue;
        }
        let (wide, high) = if across { (rng.range(10.0, 17.0), rng.range(1.1, 2.0)) } else { (rng.range(15.0, 33.0), rng.range(2.4, 5.6)) };
        cards.add(Vec3::new(p.x, ground - 0.25, p.z), 0.0, Vec4::new(wide, high, rng.f(), strength), Vec3::Y);
    }
    info!("{} banks of mist", cards.at.len() / 4);
    let air = Air { light: Vec4::ZERO, gold: Vec4::ZERO, to_sun: sun.extend(0.0) };
    commands.spawn((Level, Mist, Mesh3d(meshes.add(cards.mesh())), MeshMaterial3d(materials.add(AirMaterial { air, noise: library.noise.clone() })), Transform::default(), Visibility::Hidden, NoFrustumCulling, NotShadowCaster, NotShadowReceiver));
}

/// It rises and melts with the weather, and takes the light of the day
pub fn update(race: Option<Res<Race>>, climate: Res<WorldClimate>, haze: Res<Haze>, sun: Single<&DirectionalLight, With<super::sky::Sun>>, mut banks: Query<(&MeshMaterial3d<AirMaterial>, &mut Visibility), With<Mist>>, mut materials: ResMut<Assets<AirMaterial>>) {
    let Some(race) = race else { return };
    let s = &race.world.weather.sky;
    let much = smoothstep(0.08, 0.7, s.fog) * (1.0 - 0.75 * s.rain) * (1.0 - s.storm) * (1.0 - 0.8 * s.snow);
    let light = (haze.0 * lerp(1.0, 1.05, climate.0.sun.w)).extend((much * 48.0).round() / 48.0);
    let gold = (haze.2 * sun.illuminance).extend(0.0);
    for (material, mut seen) in &mut banks {
        let wanted = if much > 0.02 { Visibility::Inherited } else { Visibility::Hidden };
        if *seen != wanted {
            *seen = wanted;
        }
        let same = materials.get(&material.0).is_none_or(|m| m.air.light.distance(light) < 20.0 && m.air.light.w == light.w && m.air.gold.distance(gold) < 60.0);
        if much > 0.02 && !same && let Some(mut m) = materials.get_mut(&material.0) {
            m.air.light = light;
            m.air.gold = gold;
        }
    }
}
