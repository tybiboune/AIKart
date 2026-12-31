//! What surrounds the karts: shield bubble, magnet waves, and the ghost of the best lap.

use super::kart::phantom;
use super::shape::Shape;
use crate::game::{Level, Race};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct AuraSettings {
    color: Vec4,
    options: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct AuraMaterial {
    #[uniform(0)]
    settings: AuraSettings,
}
impl Material for AuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/aura.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum Power {
    Shield(usize),
    /// Number of the magnet, then of the wave
    Wave(usize, usize),
    Ghost,
}
#[derive(Resource)]
pub struct Powers {
    bubble: Handle<Mesh>,
    ring: Handle<Mesh>,
    light: [Handle<AuraMaterial>; 2],
    ghost: Handle<AuraMaterial>,
}
const WAVES: usize = 4;

impl FromWorld for Powers {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let bubble = meshes.add(Shape::sphere(1.0, 48).mesh());
        let ring = meshes.add(Shape::torus(1.0, 0.045, 48, 8).mesh());
        let mut materials = world.resource_mut::<Assets<AuraMaterial>>();
        let mut aura = |r: f32, g: f32, b: f32, light: f32, hides: f32, kind: f32| {
            materials.add(AuraMaterial { settings: AuraSettings { color: (Vec3::new(r, g, b) * light).extend(hides), options: Vec4::new(kind, 1.0, 0.0, 0.0) } })
        };
        Self { bubble, ring, light: [aura(0.22, 0.62, 1.0, 14_000.0, 0.25, 0.0), aura(1.0, 0.16, 0.3, 16_000.0, 0.2, 2.0)], ghost: aura(0.45, 0.8, 1.0, 9000.0, 0.45, 1.0) }
    }
}

pub fn animate(
    mut commands: Commands,
    race: Option<Res<Race>>,
    stock: Res<Powers>,
    time: Res<Time>,
    daylight: Res<super::sky::Daylight>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<AuraMaterial>>,
    mut here: Query<(Entity, &Power, &mut Transform)>,
) {
    let Some(race) = race else { return };
    let world = &race.world;
    // The exposure of the night would turn these lights into lamps
    let strength = lerp_night(daylight.night);
    for handle in stock.light.iter().chain([&stock.ghost]) {
        if materials.get(handle).is_some_and(|m| (m.settings.options.y - strength).abs() > 0.001) {
            if let Some(m) = materials.get_mut(handle) {
                m.into_inner().settings.options.y = strength;
            }
        }
    }
    let mut wanted: Vec<(Power, Transform)> = vec![];
    for (i, k) in world.karts.iter().enumerate() {
        let left = k.body.shield;
        // It flickers when it is about to end
        if left > 0.0 && !k.out && (left > 1.2 || (left * 7.0).fract() < 0.65) {
            let pose = race.pose(i);
            wanted.push((Power::Shield(i), Transform::from_translation(pose.pos + pose.rot * Vec3::new(0.0, 0.62, 0.05)).with_rotation(pose.rot).with_scale(Vec3::new(1.78, 1.58, 2.30))));
        }
    }
    for (i, m) in world.items.magnets.iter().enumerate() {
        let from = race.pose(m.owner).pos + Vec3::Y * 0.6;
        let to = m.target.map_or(from + race.pose(m.owner).rot * Vec3::Z * 9.0, |t| race.pose(t).pos + Vec3::Y * 0.6);
        let way = (to - from).normalize_or(Vec3::Z);
        for w in 0..WAVES {
            // The waves run from the target towards the magnet
            let f = 1.0 - (time.elapsed_secs() * 1.6 + w as f32 / WAVES as f32).fract();
            let size = 0.35 + 0.75 * (f * std::f32::consts::PI).sin();
            wanted.push((Power::Wave(i, w), Transform::from_translation(from.lerp(to, f)).with_rotation(Quat::from_rotation_arc(Vec3::Y, way)).with_scale(Vec3::splat(size))));
        }
    }
    if let Some(at) = world.ghost.as_ref().and_then(|g| g.at(world.time - world.lap_start)) {
        // It fades from sight when the player drives through it
        if at.pos.distance(world.karts[0].body.pos) > 1.6 {
            wanted.push((Power::Ghost, Transform::from_translation(at.pos).with_rotation(at.rot)));
        }
    }
    for (entity, power, mut at) in &mut here {
        match wanted.iter().position(|w| w.0 == *power) {
            Some(i) => *at = wanted.swap_remove(i).1,
            None => commands.entity(entity).despawn(),
        }
    }
    for (power, at) in wanted {
        let (mesh, material) = match power {
            Power::Shield(_) => (stock.bubble.clone(), &stock.light[0]),
            Power::Wave(..) => (stock.ring.clone(), &stock.light[1]),
            Power::Ghost => (meshes.add(phantom(world.config.vehicle).mesh()), &stock.ghost),
        };
        commands.spawn((Level, power, at, Mesh3d(mesh), MeshMaterial3d(material.clone()), NotShadowCaster));
    }
}
fn lerp_night(night: f32) -> f32 {
    1.0 - night * 0.9975
}
