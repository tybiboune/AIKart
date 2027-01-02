//! Particles, tyre marks, rain and snow.

use super::shape::Shape;
use super::sky::Daylight;
use super::Library;
use crate::game::{Happened, Race};
use aikart_sim::noise::lerp;
use aikart_sim::rng::Rng;
use aikart_sim::world::{Event, Phase};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct ParticleSettings {
    options: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Particle {
    #[texture(100)]
    #[sampler(101)]
    noise: Handle<Image>,
    #[uniform(102)]
    settings: ParticleSettings,
    /// Sixteen splashes, for puffs whose seed is two and more
    #[texture(103)]
    #[sampler(104)]
    foam: Handle<Image>,
}
impl MaterialExtension for Particle {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/particles.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
pub type ParticleMaterial = ExtendedMaterial<StandardMaterial, Particle>;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct RainSettings {
    fall: Vec4,
    wind: Vec4,
    speed: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct RainMaterial {
    #[uniform(0, visibility(vertex, fragment))]
    settings: RainSettings,
}
impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/rain.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/rain.wesl".into()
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
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// One puff or one spark
#[derive(Clone, Copy)]
struct Puff {
    pos: Vec3,
    vel: Vec3,
    color: Vec4,
    size: f32,
    grow: f32,
    age: f32,
    life: f32,
    gravity: f32,
    drag: f32,
    seed: f32,
    glow: bool,
    /// Sparks are stretched along their path
    stretch: f32,
}

/// One track of rubber on the road: a point every few centimetres
#[derive(Clone, Copy)]
struct Mark {
    pos: Vec3,
    side: Vec3,
    strength: f32,
    joined: bool,
}

#[derive(Resource)]
pub struct Effects {
    /// Where the camera was at the last picture
    seen: Option<Vec3>,
    puffs: Vec<Puff>,
    marks: Vec<Mark>,
    next_mark: usize,
    last: Vec<Option<Vec3>>,
    owed: Vec<f32>,
    rng: Rng,
    changed: bool,
    /// The last lightning: its number, its age, and its pieces (ends and thickness)
    bolt: (u32, f32, Vec<(Vec3, Vec3, f32)>),
}
impl Default for Effects {
    fn default() -> Self {
        Self { seen: None, puffs: vec![], marks: vec![], next_mark: 0, last: vec![], owed: vec![], rng: Rng::new(77), changed: false, bolt: (0, 9.0, vec![]) }
    }
}
const MARKS: usize = 6000;
const PUFFS: usize = 4600;

#[derive(Component)]
pub(crate) struct Smoke;
#[derive(Component)]
pub(crate) struct Glow;
#[derive(Component)]
pub(crate) struct Rubber;
#[derive(Component)]
pub(crate) struct Rain;

fn empty() -> Mesh {
    let n = 4;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; n])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
}

pub fn setup(
    mut commands: Commands,
    library: Res<Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut particles: ResMut<Assets<ParticleMaterial>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut rains: ResMut<Assets<RainMaterial>>,
) {
    let mut material = |glow: f32| {
        particles.add(ParticleMaterial {
            base: StandardMaterial { alpha_mode: AlphaMode::Premultiplied, double_sided: true, cull_mode: None, ..default() },
            extension: Particle { foam: library.foam.clone(), noise: library.noise.clone(), settings: ParticleSettings { options: Vec4::new(glow, 0.0, 0.0, 0.0) } },
        })
    };
    let still = (NoFrustumCulling, NotShadowCaster);
    commands.spawn((Smoke, Mesh3d(meshes.add(empty())), MeshMaterial3d(material(0.0)), still.clone(), Transform::default()));
    commands.spawn((Glow, Mesh3d(meshes.add(empty())), MeshMaterial3d(material(1.0)), still.clone(), NotShadowReceiver, Transform::default()));
    let rubber = standard.add(StandardMaterial {
        base_color: Color::srgb(0.02, 0.02, 0.022),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.62,
        reflectance: 0.3,
        depth_bias: 40.0,
        ..default()
    });
    commands.spawn((Rubber, Mesh3d(meshes.add(empty())), MeshMaterial3d(rubber), still.clone(), Transform::default()));

    let mut rng = Rng::new(9);
    let mut drops = Shape::default();
    for _ in 0..52_000 {
        let random = Vec4::new(rng.f(), rng.f(), rng.f(), rng.f());
        let ids = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| drops.vertex(Vec3::new(x, y, 0.0), Vec3::Y, Vec2::ZERO, random));
        drops.quad(ids[0], ids[1], ids[2], ids[3]);
    }
    commands.spawn((Rain, Mesh3d(meshes.add(drops.mesh())), MeshMaterial3d(rains.add(RainMaterial { settings: default() })), still, Visibility::Hidden));
}

impl Effects {
    /// A bolt between the clouds and the ground, broken at every step, with its branches
    fn strike(&mut self, eye: Vec3, ahead: Vec3) {
        let rng = &mut self.rng;
        let turn = Quat::from_rotation_y((0.10 + rng.f() * 0.22) * rng.sign());
        let flat = (turn * ahead.with_y(0.0)).normalize_or(Vec3::Z);
        let foot = eye.with_y(-20.0) + flat * rng.range(520.0, 900.0);
        let mut pieces = vec![];
        let mut todo = vec![(foot + Vec3::new(rng.centered() * 260.0, 840.0, rng.centered() * 260.0), foot, 3.2f32, 0)];
        while let Some((from, to, thick, depth)) = todo.pop() {
            let steps = if depth == 0 { 34 } else { 11 };
            let mut at = from;
            for k in 1..=steps {
                let f = k as f32 / steps as f32;
                let jitter = Vec3::new(rng.centered(), rng.centered() * 0.4, rng.centered()) * from.distance(to) / steps as f32 * 1.7;
                let next = if k == steps { to } else { from.lerp(to, f) + jitter * (1.0 - f * 0.4) };
                pieces.push((at, next, thick * (1.0 - f * if depth == 0 { 0.35 } else { 0.85 })));
                if depth < 2 && rng.chance(if depth == 0 { 0.34 } else { 0.12 }) {
                    let away = Vec3::new(rng.centered(), -rng.range(0.35, 0.9), rng.centered()).normalize_or(Vec3::NEG_Y);
                    todo.push((next, next + away * rng.range(80.0, 260.0), thick * 0.42, depth + 1));
                }
                at = next;
            }
        }
        self.bolt.1 = 0.0;
        self.bolt.2 = pieces;
    }
    fn emit(&mut self, p: Puff) {
        if self.puffs.len() < PUFFS {
            self.puffs.push(p);
        }
    }
    fn dir(&mut self) -> Vec3 {
        Vec3::new(self.rng.centered(), self.rng.centered(), self.rng.centered()) * 2.0
    }
    fn smoke(&mut self, pos: Vec3, vel: Vec3, color: Vec4, size: f32, life: f32) {
        let d = self.dir();
        let (seed, k) = (self.rng.f(), self.rng.range(0.75, 1.25));
        self.emit(Puff { pos: pos + d * 0.08, vel: vel + d * 0.5, color, size: size * k, grow: size * 1.9, age: 0.0, life: life * k, gravity: -0.5, drag: 1.8, seed, glow: false, stretch: 0.0 });
    }
    fn spark(&mut self, pos: Vec3, vel: Vec3, color: Vec3, size: f32, life: f32, stretch: f32) {
        let k = self.rng.range(0.6, 1.3);
        self.emit(Puff { pos, vel, color: color.extend(1.0), size, grow: 0.0, age: 0.0, life: life * k, gravity: if stretch > 0.0 { 9.0 } else { 0.0 }, drag: 0.6, seed: if stretch > 0.0 { -1.0 } else { 0.0 }, glow: true, stretch });
    }
    fn burst(&mut self, pos: Vec3, vel: Vec3, count: usize, speed: f32, color: Vec3, size: f32) {
        for _ in 0..count {
            // No two alike: most are faint and quick, a few fly far
            let d = self.dir() * self.rng.range(0.35, 1.5);
            let far = self.rng.f().powi(2);
            self.spark(pos, vel + (d + Vec3::Y * 0.5) * speed, color * (0.35 + 1.5 * far), size * (0.55 + 0.5 * far), 0.22 + 0.4 * far, 0.03);
        }
    }

    fn react(&mut self, race: &Race, events: &[Event]) {
        let world = &race.world;
        let gold = Vec3::new(1.0, 0.62, 0.16) * 60_000.0;
        for e in events {
            match e {
                Event::Scrape { point, away, vel, strength } => {
                    for _ in 0..(1.0 + strength * 3.0) as usize {
                        let d = self.dir();
                        self.spark(*point, *vel * 0.5 + *away * 2.5 + d * 2.2 + Vec3::Y * 1.2, gold * 1.6, 0.02, 0.45, 0.045);
                    }
                }
                Event::Bump { point, strength, .. } => self.burst(*point, Vec3::ZERO, (4.0 + strength * 14.0) as usize, 3.5, gold * 1.4, 0.022),
                Event::Knock { point, vel, sort, strength, .. } => {
                    use aikart_sim::loose::Sort;
                    // Straw, splinters, or only the dust it stood in
                    let (chips, tint, size) = match sort {
                        Sort::Bale => (30.0, Vec3::new(0.62, 0.43, 0.15), 0.030),
                        Sort::Crate => (12.0, Vec3::new(0.40, 0.26, 0.13), 0.026),
                        _ => (0.0, Vec3::ZERO, 0.0),
                    };
                    for _ in 0..(chips * (0.35 + strength)) as usize {
                        let (d, k, seed) = (self.dir(), self.rng.range(0.6, 1.4), self.rng.f());
                        self.emit(Puff { pos: *point + d * 0.2, vel: *vel * 0.55 + d * 2.6 + Vec3::Y * 1.8, color: (tint * k).extend(0.95), size: size * k, grow: 0.0, age: 0.0, life: 1.1 * k, gravity: 7.0, drag: 1.5, seed, glow: false, stretch: 0.02 });
                    }
                    for _ in 0..(2.0 + strength * 5.0) as usize {
                        let d = self.dir() * Vec3::new(1.6, 0.4, 1.6);
                        self.smoke(*point + d * 0.2, *vel * 0.25 + d, Vec4::new(0.46, 0.40, 0.31, 0.30), 0.28, 0.8);
                    }
                }
                Event::BoxTaken { pos, .. } => {
                    self.burst(*pos, Vec3::ZERO, 26, 4.5, Vec3::new(0.62, 0.25, 1.0) * 55_000.0, 0.035);
                    self.burst(*pos, Vec3::ZERO, 14, 3.0, Vec3::new(0.3, 0.6, 1.0) * 55_000.0, 0.03);
                }
                Event::Coin { pos, .. } => self.burst(*pos, Vec3::Y, 9, 2.0, gold, 0.024),
                Event::CoinLoss { pos, .. } => self.burst(*pos + Vec3::Y, Vec3::Y * 2.0, 14, 3.0, gold, 0.03),
                Event::Land { kart, strength } => {
                    let k = &world.karts[*kart];
                    for _ in 0..(3.0 + strength * 12.0) as usize {
                        let d = self.dir() * Vec3::new(2.4, 0.4, 2.4);
                        self.smoke(k.body.pos + d * 0.3, k.body.vel * 0.3 + d, Vec4::new(0.5, 0.46, 0.4, 0.35), 0.35, 0.9);
                    }
                }
                Event::Explosion { pos } => {
                    self.burst(*pos, Vec3::Y * 2.0, 34, 7.0, Vec3::new(1.0, 0.42, 0.08) * 80_000.0, 0.026);
                    // Small dense balls that roll upwards, rather than one veil over the race
                    for k in 0..20 {
                        let d = self.dir();
                        if k % 2 == 0 {
                            self.spark(*pos + d * 0.5, d * 3.0 + Vec3::Y * 1.5, Vec3::new(1.0, 0.36, 0.06) * 20_000.0, 0.5, 0.20, 0.0);
                        }
                        self.smoke(*pos + d * 0.5 + Vec3::Y * 0.5, d * 1.9 + Vec3::Y * (2.4 + 2.6 * (k as f32 / 20.0)), Vec4::new(0.085, 0.08, 0.078, 0.92), 0.36, 0.80);
                    }
                }
                Event::ShieldBreak { kart } => self.burst(world.karts[*kart].body.pos + Vec3::Y * 0.7, world.karts[*kart].body.vel * 0.6, 30, 5.0, Vec3::new(0.25, 0.7, 1.0) * 60_000.0, 0.035),
                Event::Trick { kart } => {
                    let k = &world.karts[*kart];
                    for tint in [Vec3::new(1.0, 0.75, 0.2), Vec3::new(0.3, 0.8, 1.0), Vec3::new(1.0, 0.3, 0.7)] {
                        self.burst(k.body.pos + Vec3::Y * 0.7, k.body.vel * 0.95, 9, 4.5, tint * 70_000.0, 0.03);
                    }
                }
                Event::MiniTurbo { kart } | Event::Launch { kart, .. } | Event::Slipstream { kart } | Event::Boost { kart } | Event::Pad { kart } => {
                    let k = &world.karts[*kart];
                    let back = k.body.rot * Vec3::NEG_Z;
                    self.burst(k.body.pos + back * 1.5 + Vec3::Y * 0.4, k.body.vel * 0.7, 18, 3.0, Vec3::new(1.0, 0.5, 0.1) * 70_000.0, 0.03);
                }
                _ => {}
            }
        }
    }

    /// Smoke, dust, spray and marks that the wheels produce continuously
    fn wheels(&mut self, race: &Race, eye: Vec3, dt: f32) {
        let world = &race.world;
        let n = world.karts.len();
        self.last.resize(n * 2, None);
        self.owed.resize(n, 0.0);
        let (wet, snow) = (world.weather.wet.max(world.weather.sky.rain * 0.8), world.weather.snow_cover);
        for i in 0..n {
            let k = &world.karts[i];
            let b = &k.body;
            if k.out || b.falling || k.respawn > 0.0 {
                self.last[i * 2] = None;
                self.last[i * 2 + 1] = None;
                continue;
            }
            let pose = race.pose(i);
            let rot = pose.rot * b.tilt * Quat::from_rotation_y(b.swing);
            let (left, back, up) = (rot * Vec3::X, rot * Vec3::NEG_Z, rot * Vec3::Y);
            let sheltered = world.track.in_tunnel(b.t);
            // The drops of the others are only worth it close by
            let drops = match pose.pos.distance(eye) {
                d if d < 9.0 => 34,
                d if d < 30.0 => 7,
                d if d < 60.0 => 2,
                _ => 0,
            };
            let speed = b.vel.length();
            let pace = (speed / 26.0).min(1.4);
            let grounded = !b.airborne;
            let track = if b.vehicle == aikart_sim::vehicle::VehicleKind::Buggy { 1.15 } else { 0.84 };
            self.owed[i] += dt * 60.0;
            let rounds = self.owed[i].floor().min(4.0);
            self.owed[i] -= self.owed[i].floor();
            for side in 0..2 {
                let s = if side == 0 { 1.0 } else { -1.0 };
                let contact = pose.pos + left * s * track + back * 1.0 + up * 0.02;
                let sliding = grounded && b.slide > 0.25 && !b.off_road;
                // Marks
                let slot = i * 2 + side;
                if sliding {
                    let moved = self.last[slot].map(|l| l.distance(contact));
                    if moved.is_none_or(|d| d > 0.22) {
                        let joined = moved.is_some_and(|d| d < 2.5);
                        let mark = Mark { pos: contact + up * 0.012, side: left * 0.14, strength: ((b.slide - 0.2) * 1.1).min(0.8) * (1.0 - wet * 0.7) * (1.0 - snow * 0.6), joined };
                        if self.marks.len() < MARKS { self.marks.push(mark) } else { self.marks[self.next_mark] = mark }
                        self.next_mark = (self.next_mark + 1) % MARKS;
                        self.last[slot] = Some(contact);
                        self.changed = true;
                    }
                } else {
                    self.last[slot] = None;
                }
                for round in 0..rounds as usize {
                    // Spread along the way covered since the last picture, or the smoke comes out in beads
                    let wheel = contact;
                    let contact = contact - b.vel * dt * (round as f32 + self.rng.f()) / rounds;
                    // Mist and powder leave by the outer side of the tyre: before it, they would rub it out
                    let beside = contact + left * s * 0.46 + back * 0.55;
                    if grounded && b.slide > 0.35 && !b.off_road && wet < 0.4 && snow < 0.3 && self.rng.chance(0.4 + b.slide * 0.6) {
                        self.smoke(contact + up * 0.16 + back * 0.55, b.vel * 0.3 + up * 0.5 + left * s * 0.5, Vec4::new(0.74, 0.74, 0.76, 0.03 + b.slide * 0.09), 0.30, 0.85);
                    }
                    if grounded && b.off_road && self.rng.chance(pace * 0.8) {
                        let dust = if snow > 0.3 { Vec4::new(1.84, 1.90, 2.0, 0.34) } else { Vec4::new(0.36, 0.29, 0.19, 0.34 * (1.0 - wet * 0.8)) };
                        self.smoke(contact + up * 0.15 + back * 0.55, b.vel * 0.3 + up * 1.0, dust, 0.42, 1.25);
                    }
                    // Powder thrown up by the wheels, and the grains that fall back
                    if grounded && snow > 0.3 && !sheltered && self.rng.chance((pace * (1.0 + b.slide * 0.6)).min(1.0)) {
                        let thrown = b.vel * 0.45 + up * (1.2 + pace * 2.3) + left * s * (0.7 + b.slide * 1.4);
                        self.smoke(beside + up * 0.08, thrown + left * s * 1.3, Vec4::new(1.84, 1.90, 2.0, 0.22 + 0.22 * pace + b.slide * 0.12), 0.26 + 0.30 * pace, 1.2);
                        // Torn sheets of powder, drawn, that give the plume its body right behind the tyre
                        let force = (0.45 + 0.55 * pace + b.slide * 0.3).min(1.3);
                        for _ in 0..3 {
                            let cell = *self.rng.pick(&[2usize, 7, 9, 11, 12, 1, 15]);
                            let (seed, k, carried) = (self.rng.f(), self.rng.range(0.7, 1.3), self.rng.range(0.62, 0.90));
                            self.emit(Puff { pos: beside + up * (0.05 + 0.12 * k), vel: b.vel * carried + up * (1.5 + 2.0 * k) * force + left * s * (0.7 + 1.5 * k), color: Vec4::new(1.86, 1.92, 2.0, 0.88 * force.min(1.0)), size: 0.26 + 0.24 * k * force, grow: 1.9, age: 0.0, life: 0.44 + 0.22 * k, gravity: 6.5, drag: 0.9, seed: 2.0 + cell as f32 + seed * 0.98, glow: false, stretch: 0.0 });
                        }
                        for _ in 0..26 {
                            let d = self.dir();
                            let (seed, k, carried) = (self.rng.f(), self.rng.range(0.6, 1.4), self.rng.range(0.40, 0.85));
                            self.emit(Puff { pos: contact + up * 0.06 + d * 0.10, vel: b.vel * carried + up * (1.4 + 1.8 * k) * pace.max(0.3) + left * s * (0.8 * k) + d * 0.9, color: Vec4::new(1.88, 1.92, 2.0, 0.95), size: 0.014 + 0.030 * k * seed * seed, grow: 0.0, age: 0.0, life: 0.55 * k, gravity: 9.0, drag: 0.4, seed, glow: false, stretch: 0.016 });
                        }
                    }
                    if grounded && (wet > 0.25 || b.puddle > 0.2) && drops > 0 && self.rng.chance(pace * (0.35 + wet * 0.4 + b.puddle)) {
                        // Torn sheets of water, drawn: they give the plume its body, the drops its edge
                        let force = (0.35 + wet * 0.35 + b.puddle).min(1.0) * pace;
                        if self.rng.chance(0.75) {
                            let cell = *self.rng.pick(&[2usize, 7, 9, 11, 12, 1, 15]);
                            let (seed, k, carried) = (self.rng.f(), self.rng.range(0.7, 1.3), self.rng.range(0.45, 0.72));
                            self.emit(Puff { pos: beside + up * (0.06 + 0.10 * k), vel: b.vel * carried + up * (1.3 + 1.9 * k) * force + left * s * (0.9 + 1.5 * k), color: Vec4::new(0.90, 0.94, 0.98, 0.72 * force), size: 0.17 + 0.16 * k * force, grow: 1.5, age: 0.0, life: 0.30 + 0.16 * k, gravity: 7.5, drag: 0.9, seed: 2.0 + cell as f32 + seed * 0.98, glow: false, stretch: 0.0 });
                        }
                        let throw = up * (1.4 + b.puddle * 2.2) * pace + left * s * b.puddle * 2.4;
                        // Born well behind the tyre: on it, the mist would whiten the rubber down to a hard line on the road
                        self.smoke(beside + up * 0.22 + back * 0.6, b.vel * 0.42 + throw + left * s * 1.1, Vec4::new(0.76, 0.81, 0.86, 0.05 + wet * 0.09 + b.puddle * 0.10), 0.30 + wet * 0.16, 0.75 + wet * 0.45);
                    }
                    // The fan of water torn from the road by the tyre: sheets first, then the drops they break into
                    if grounded && wet > 0.3 && !sheltered && pace > 0.25 {
                        let strength = (wet * 0.8 + b.puddle).min(1.4) * pace;
                        for part in 0..drops {
                            let d = self.dir();
                            let (seed, k) = (self.rng.f(), self.rng.range(0.35, 1.2));
                            // A leaning curtain: what leaves furthest to the side also rises the most
                            let out = left * s * (0.4 + 3.6 * k) + up * (0.5 + 1.7 * k + 1.1 * seed);
                            let vel = b.vel * (0.74 - 0.22 * k) + out * strength.min(1.1) + d * 0.22;
                            let pos = contact + up * 0.04 + left * s * 0.12 + d * 0.05;
                            let (color, size, stretch, life) = if part * 4 < drops {
                                (Vec4::new(0.84, 0.89, 0.94, 0.36 * strength.min(1.0)), 0.045 + 0.07 * k, 0.060, 0.42)
                            } else {
                                (Vec4::new(0.92, 0.96, 1.0, 0.70), 0.005 + 0.009 * k * seed * seed, 0.030, 0.5)
                            };
                            self.emit(Puff { pos, vel, color, size, grow: if part * 4 < drops { 0.6 } else { 0.0 }, age: 0.0, life: life * (0.6 + 0.6 * seed), gravity: 9.0, drag: 0.5, seed, glow: false, stretch });
                        }
                    }
                    // Drift sparks: their colour tells the level of the coming turbo
                    if b.drift != 0.0 && grounded && b.drift_level > 0 {
                        let color = [Vec3::new(0.2, 0.55, 1.0), Vec3::new(1.0, 0.45, 0.06), Vec3::new(0.85, 0.2, 1.0)][(b.drift_level - 1).min(2)] * 80_000.0;
                        let d = self.dir();
                        self.spark(contact + up * 0.05, b.vel * 0.62 + back * 2.0 + left * s * 1.6 + up * 2.4 + d * 1.5, color, 0.03, 0.42, 0.045);
                        // The glow of the sparks under the wheel
                        self.spark(wheel + up * 0.1, b.vel, color * 0.05 * b.drift_level as f32, 0.34, 0.035, 0.0);
                    }
                }
            }
            // In the wake of another kart the air streams past, faster and faster
            if b.draft > 0.15 && self.rng.chance(b.draft * 0.5) {
                for _ in 0..rounds as usize {
                    let a = self.rng.f() * std::f32::consts::TAU;
                    let from = pose.pos + rot * Vec3::new(a.cos() * 1.75, 0.9 + a.sin() * 0.85, 2.6);
                    self.spark(from, b.vel * 0.45 - rot * Vec3::Z * 9.0, Vec3::new(0.75, 0.9, 1.0) * 1_500.0 * b.draft, 0.012, 0.22, 0.05);
                }
            }
            if k.boosting() {
                // A few embers fly off; the flame itself is drawn on the mouth of the pipe
                for (mouth, way) in super::kart::pipes(b.vehicle) {
                    if self.rng.chance(0.35) {
                        let d = self.dir();
                        self.spark(pose.pos + rot * (mouth + way * 0.5), b.vel * 0.8 + rot * way * 7.0 + d * 1.6, Vec3::new(1.0, 0.42, 0.08) * 30_000.0, 0.012, 0.25, 0.04);
                    }
                }
            }
        }
        // Fireworks for a win
        if world.phase == Phase::Finished && world.final_rank == Some(1) && self.rng.chance(dt * 2.2) {
            let ahead = race.pose(0).rot * Vec3::Z;
            let d = self.dir();
            let at = race.pose(0).pos + ahead * self.rng.range(45.0, 80.0) + Vec3::new(d.x * 34.0, self.rng.range(20.0, 38.0), d.z * 20.0);
            let tint = [Vec3::new(1.0, 0.2, 0.3), Vec3::new(1.0, 0.7, 0.15), Vec3::new(0.25, 0.6, 1.0), Vec3::new(0.6, 0.25, 1.0), Vec3::new(0.3, 1.0, 0.4)][self.rng.below(5)];
            for _ in 0..110 {
                let d = self.dir().normalize_or(Vec3::Y);
                let speed = self.rng.range(11.0, 14.0);
                self.emit(Puff { pos: at, vel: d * speed, color: (tint * 70_000.0).extend(1.0), size: 0.13, grow: 0.0, age: 0.0, life: 1.9, gravity: 3.0, drag: 0.9, seed: 0.0, glow: true, stretch: 0.09 });
            }
        }
        for c in &world.items.clouds {
            let vel = world.karts[c.target].body.vel;
            for _ in 0..2 {
                let d = self.dir() * Vec3::new(0.75, 0.2, 0.75);
                self.emit(Puff { pos: c.pos + d, vel: vel * 1.02 + d * 0.3, color: Vec4::new(0.085, 0.09, 0.115, 0.5), size: 0.5, grow: 0.5, age: 0.0, life: 0.55, gravity: 0.0, drag: 0.0, seed: d.x + 0.5, glow: false, stretch: 0.0 });
                let e = self.dir() * Vec3::new(0.8, 0.0, 0.8);
                self.spark(c.pos + e - Vec3::Y * 0.25, vel - Vec3::Y * 5.0, Vec3::new(0.55, 0.75, 1.0) * 5000.0, 0.012, 0.22, 0.05);
            }
        }
        for m in &world.items.missiles {
            let at = m.prev.lerp(m.pos, race.blend) - m.vel.normalize_or_zero() * 0.6;
            self.smoke(at, m.vel * 0.05, Vec4::new(0.6, 0.6, 0.6, 0.4), 0.2, 0.9);
            self.spark(at, m.vel * 0.8, Vec3::new(1.0, 0.45, 0.1) * 35_000.0, 0.16, 0.08, 0.0);
        }
    }
}

#[allow(clippy::type_complexity)]
pub fn update(
    race: Option<Res<Race>>,
    happened: Res<Happened>,
    time: Res<Time>,
    daylight: Res<Daylight>,
    mut fx: ResMut<Effects>,
    mut built: Local<u32>,
    camera: Single<&Transform, With<Camera3d>>,
    smoke: Single<&Mesh3d, (With<Smoke>, Without<Glow>, Without<Rubber>)>,
    glow: Single<&Mesh3d, (With<Glow>, Without<Rubber>)>,
    rubber: Single<&Mesh3d, With<Rubber>>,
    mut rain: Single<(&mut Visibility, &MeshMaterial3d<RainMaterial>), With<Rain>>,
    mut rains: ResMut<Assets<RainMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut before: Local<Option<Vec3>>,
    mut chimneys: Query<(&Transform, &mut super::village::Chimney), Without<Camera3d>>,
    bodies: Query<(&super::kart::Sprung, &Transform), Without<Camera3d>>,
) {
    let Some(race) = race else { return };
    let dt = time.delta_secs().min(0.05);
    let fx = &mut *fx;
    if *built != race.id {
        *built = race.id;
        *fx = Effects { changed: true, ..default() };
    }
    fx.react(&race, &happened.0);
    fx.wheels(&race, camera.translation, dt);
    let gust = 0.7 + race.world.weather.sky.storm * 2.5;
    for (t, mut chimney) in &mut chimneys {
        let away = t.translation.distance(camera.translation);
        // Many thin puffs that melt together: a few thick ones float off like balls
        chimney.owed += dt * chimney.rate * if chimney.size > 1.5 { 1.0 } else { 2.4 };
        while chimney.owed >= 1.0 {
            chimney.owed -= 1.0;
            if chimney.size > 1.5 && away < 420.0 {
                // The steam engine: thick puffs thrown up, that the wind then carries off
                let d = fx.dir();
                let (seed, k) = (fx.rng.f(), fx.rng.range(0.75, 1.25));
                // Beyond one: steam in the open sky, that no shadow of the ground reaches
                let grey = fx.rng.range(1.45, 1.80);
                fx.emit(Puff { pos: t.translation + d * 0.12, vel: Vec3::new(0.9 * gust, 6.5, 0.5 * gust) + d * 0.7, color: Vec4::new(grey, grey, grey * 1.02, 0.42), size: 0.4, grow: 1.5, age: 0.0, life: 3.6 * k, gravity: -0.25, drag: 1.1, seed, glow: false, stretch: 0.0 });
            } else if away < 190.0 {
                let d = fx.dir();
                let (seed, k) = (fx.rng.f(), fx.rng.range(0.8, 1.2));
                fx.emit(Puff { pos: t.translation + d * 0.06, vel: Vec3::new(0.5 * gust, 1.5, 0.3 * gust) + d * 0.16, color: Vec4::new(1.28, 1.28, 1.32, 0.12), size: 0.26, grow: 0.80, age: 0.0, life: 4.6 * k, gravity: -0.12, drag: 0.16, seed, glow: false, stretch: 0.0 });
            }
        }
    }

    let world = &race.world;
    let mut i = 0;
    while i < fx.puffs.len() {
        let p = &mut fx.puffs[i];
        p.age += dt;
        if p.age >= p.life {
            fx.puffs.swap_remove(i);
            continue;
        }
        p.vel.y -= p.gravity * dt;
        p.vel *= (-p.drag * dt).exp();
        p.pos += p.vel * dt;
        p.size += p.grow * dt * (1.0 - p.age / p.life);
        i += 1;
    }
    let eye = camera.translation;
    let eye_vel = fx.seen.map_or(Vec3::ZERO, |old| ((eye - old) / dt.max(0.001)).clamp_length_max(60.0));
    fx.seen = Some(eye);
    if world.weather.strikes != fx.bolt.0 {
        fx.bolt.0 = world.weather.strikes;
        fx.strike(eye, camera.forward().as_vec3());
    }
    fx.bolt.1 += dt;
    let (right, up) = (camera.right().as_vec3(), camera.up().as_vec3());
    fx.puffs.sort_unstable_by(|a, b| b.pos.distance_squared(eye).total_cmp(&a.pos.distance_squared(eye)));
    for (glowing, handle) in [(false, &smoke.0), (true, &glow.0)] {
        let mut s = Sheets::default();
        for p in fx.puffs.iter().filter(|p| p.glow == glowing) {
            let f = p.age / p.life;
            // Water is whole as soon as it leaves the tyre; smoke takes time to show
            let fade = if glowing { 1.0 - f * f } else { (f * if p.stretch > 0.0 { 60.0 } else { 7.0 }).min(1.0) * (1.0 - f) };
            // By night the lens is wide open: the same flame would burn a white hole in the picture
            let dim = if glowing { lerp(1.0, 0.16, daylight.night) } else { 1.0 };
            let color = [p.color.x * dim, p.color.y * dim, p.color.z * dim, p.color.w * fade];
            let (a, b) = if p.stretch > 0.0 {
                // Water streaks as the camera sees it go by
                let along = if glowing { p.vel - eye_vel * 0.55 } else { p.vel - eye_vel * 0.8 } * p.stretch;
                let across = along.cross(eye - p.pos).normalize_or(right) * p.size;
                (across, along * 0.5 + along.normalize_or(up) * p.size)
            } else {
                (right * p.size, up * p.size)
            };
            s.quad([p.pos - a - b, p.pos + a - b, p.pos + a + b, p.pos - a + b], [color; 4], [p.seed, f]);
        }
        if glowing {
            // Flames of the boosts: a tongue of fire on each pipe, and the light it throws around its root
            let dim = lerp(1.0, 0.034, daylight.night);
            for (i, k) in world.karts.iter().enumerate().filter(|(_, k)| k.boosting()) {
                let pose = race.pose(i);
                let stance = super::kart::stance(pose.pos, pose.rot, &k.body);
                // The body leans and dips on its springs, and its pipes with it
                let lean = bodies.iter().find(|(b, _)| b.0 == i).map_or(Transform::IDENTITY, |(_, t)| *t);
                for (mouth, way) in super::kart::pipes(k.body.vehicle) {
                    let (mouth, way) = (lean.transform_point(mouth), lean.rotation * way);
                    let long = fx.rng.range(0.85, 1.2);
                    let root = stance.transform_point(mouth - way * 0.03);
                    let along = stance.rotation * way * long * 0.46;
                    let middle = root + along;
                    // Seen from behind, a flame is a small hot ring, not a disc as wide as the wheel
                    let aside = along.cross(eye - middle).length() / (along.length() * eye.distance(middle)).max(0.01);
                    let across = along.cross(eye - middle).normalize_or(right) * lerp(0.17, 0.28, aside);
                    let power = 44_000.0 * dim * lerp(0.02, 1.0, aside);
                    let light = [power, power, power, 1.0];
                    s.quad([middle - along - across, middle - along + across, middle + along + across, middle + along - across], [light; 4], [-2.0 - fx.rng.f(), (time.elapsed_secs() * 1.7).fract()]);
                    let glow = 9_000.0 * lerp(1.0, 0.0065, daylight.night);
                    // The jet has a body from every side: beads of fire that overlap, blue at the pipe, gold, then red,
                    // and that the wind shakes more and more towards the tip
                    let beat = time.elapsed_secs() * 38.0 + i as f32 * 1.7 + mouth.x * 9.0;
                    // Seen along its axis it is short, or its tip would hang in front of the bumper like a drop
                    let along = along * lerp(0.38, 1.0, (aside * 1.3).min(1.0));
                    // From behind one looks into the burner: a white heart in the pipe, a blue ring, a little gold around
                    let facing = 1.0 - (aside * 1.6).min(1.0);
                    let flick = 0.85 + 0.15 * (beat * 1.9).sin();
                    for (size, tint) in [(0.052, Vec3::new(4.2, 3.7, 3.2)), (0.085, Vec3::new(0.55, 0.85, 2.2)), (0.19, Vec3::new(0.62, 0.30, 0.09))] {
                        let light = (tint * glow * facing * flick * lerp(1.0, 0.30, daylight.night)).extend(1.0).to_array();
                        let (r, u) = (right * size * long, up * size * long);
                        let at = root + along * 0.15;
                        s.quad([at - r - u, at + r - u, at + r + u, at - r + u], [light; 4], [0.0, 0.0]);
                    }
                    for j in 0..10 {
                        let g = j as f32 / 9.0;
                        let shake = (right * (beat - g * 7.0).sin() + up * (beat * 1.3 - g * 5.0).cos()) * 0.045 * g;
                        let at = root + along * 2.0 * g + up * 0.20 * g * g + shake;
                        let size = (0.085 + 0.095 * (std::f32::consts::PI * (0.12 + 0.72 * g)).sin()) * (1.0 - 0.72 * g * g) * long;
                        let tint = if g < 0.15 { Vec3::new(0.60, 0.95, 2.3) } else { Vec3::new(1.75, 0.86, 0.24).lerp(Vec3::new(1.15, 0.20, 0.016), ((g - 0.15) / 0.6).min(1.0)) };
                        let light = (tint * glow * lerp(0.16, 0.95, (aside * 1.3).min(1.0)) * (1.0 - g).powf(1.25)).extend(1.0).to_array();
                        let (r, u) = (right * size, up * size);
                        s.quad([at - r - u, at + r - u, at + r + u, at - r + u], [light; 4], [0.0, 0.0]);
                    }
                }
            }
        }
        if glowing && fx.bolt.1 < 0.5 {
            // It flickers two or three times before it goes out
            let life = (1.0 - fx.bolt.1 / 0.5) * (0.55 + 0.45 * (fx.bolt.1 * 95.0).cos());
            let light = Vec3::new(0.72, 0.82, 1.0) * if daylight.night > 0.5 { 1_600.0 } else { 900_000.0 } * life;
            for (a, b, thick) in &fx.bolt.2 {
                let along = (*b - *a) * 0.85;
                let across = along.cross(eye - *a).normalize_or(right);
                let middle = (*a + *b) / 2.0;
                for (wide, share) in [(1.0, 1.0), (4.0, 0.10), (14.0, 0.022)] {
                    let w = across * *thick * wide;
                    s.quad([middle - along - w, middle - along + w, middle + along + w, middle + along - w], [(light * share).extend(1.0).to_array(); 4], [0.0, 0.0]);
                }
            }
        }
        if let Some(mesh) = meshes.get_mut(handle) {
            s.write(mesh.into_inner());
        }
    }
    if fx.changed {
        fx.changed = false;
        let mut s = Sheets::default();
        for i in 1..fx.marks.len() {
            let m = fx.marks[i];
            if !m.joined {
                continue;
            }
            // The previous point of the same wheel is a few places back
            let Some(l) = (i.saturating_sub(16)..i).rev().map(|j| fx.marks[j]).find(|l| l.pos.distance_squared(m.pos) < 2.0 && l.side.dot(m.side) > 0.0 && (l.pos - m.pos).dot(m.side).abs() < 0.03) else { continue };
            let c = |k: f32| [1.0, 1.0, 1.0, k];
            s.quad([l.pos - l.side, l.pos + l.side, m.pos + m.side, m.pos - m.side], [c(l.strength), c(l.strength), c(m.strength), c(m.strength)], [0.0, 0.0]);
        }
        if let Some(mesh) = meshes.get_mut(&rubber.0) {
            s.write(mesh.into_inner());
        }
    }

    // Rain or snow around the camera, but not under a tunnel
    let sky = &world.weather.sky;
    let (t, d) = world.track.closest(eye.x, eye.z);
    // From the porch on: the drops ahead would fall under the vault
    let sheltered = (world.track.in_tunnel(t) || world.track.in_tunnel(aikart_sim::track::wrap(t + 7.0 / world.track.length))) && d < world.track.width();
    let fall = if sheltered { 0.0 } else { sky.rain.max(sky.snow) };
    let speed = before.map_or(Vec3::ZERO, |b| (eye - b) / time.delta_secs().max(0.001));
    *before = Some(eye);
    rain.0.set_if_neq(if fall > 0.01 { Visibility::Visible } else { Visibility::Hidden });
    if fall > 0.01 {
        if let Some(m) = rains.get_mut(&rain.1 .0) {
            // In the sun a flake shines far more than the grey sky behind it
            let bright = if daylight.night > 0.5 { if sky.snow > sky.rain { 1.9 } else { 0.4 } } else { 5200.0 + 13_000.0 * (1.0 - super::sky::overcast(sky)) };
            let gale = 1.0 + 1.6 * sky.snow * sky.storm;
            m.into_inner().settings = RainSettings {
                fall: Vec4::new(fall * if sky.snow > sky.rain { lerp(0.65, 1.0, (sky.storm * 3.0).min(1.0)) } else { 0.65 }, (sky.snow > sky.rain * 0.5) as u32 as f32, 26.0, bright),
                wind: Vec4::new(2.6, 0.0, 1.9, 0.0) * (0.6 + sky.storm * 2.0) * gale,
                speed: if speed.length() < 80.0 { speed.extend(0.0) } else { Vec4::ZERO },
            };
        }
    }
}

#[derive(Default)]
struct Sheets {
    pos: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    data: Vec<[f32; 2]>,
    color: Vec<[f32; 4]>,
    index: Vec<u32>,
}
impl Sheets {
    fn quad(&mut self, p: [Vec3; 4], c: [[f32; 4]; 4], data: [f32; 2]) {
        let b = self.pos.len() as u32;
        self.pos.extend(p.map(|p| p.to_array()));
        self.uv.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        self.data.extend([data; 4]);
        self.color.extend(c);
        self.index.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    fn write(mut self, mesh: &mut Mesh) {
        if self.pos.is_empty() {
            self.quad([Vec3::NEG_Y * 1000.0; 4], [[0.0; 4]; 4], [0.0; 2]);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; self.pos.len()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.data);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.color);
        mesh.insert_indices(Indices::U32(self.index));
    }
}

