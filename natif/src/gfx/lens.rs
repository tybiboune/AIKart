//! What the weather leaves on the glass of the camera: drops that blur the view, run down and dry,
//! flakes that settle, melt, then run down in their turn.

use crate::game::{Race, View};
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::rng::Rng;
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::core_pipeline::Core3dSystems;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::RenderApp;
use bevy::shader::ShaderRef;

const DROPS: usize = 72;

/// Lengths are in heights of the screen, y goes down
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType)]
#[extract_app(RenderApp)]
pub struct Lens {
    /// x: rain falling now, y: snow falling now, z: fine beads left on the glass, w: time
    state: Vec4,
    /// x: middle of the path, y: height reached, z: radius, w: strength of the trail
    drops: [Vec4; DROPS],
    /// x: where the trail starts, y: seed, z: 0 fresh flake .. 1 water, w: slant of the path
    tails: [Vec4; DROPS],
    /// x: contrast of the print, y: how far the deepest shadows stay open, z: colour left in the shade, w: speed
    grade: Vec4,
}
impl Default for Lens {
    fn default() -> Self {
        Self { state: Vec4::ZERO, drops: [Vec4::ZERO; DROPS], tails: [Vec4::ZERO; DROPS], grade: Vec4::new(1.0, 0.01, 0.0, 0.0) }
    }
}
impl FullscreenMaterial for Lens {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/lens.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        // On the glass, in front of the glare and of the blur of speed
        system
            .in_set(Core3dSystems::PostProcess)
            .after(bevy::post_process::bloom::bloom)
            .before(tonemapping)
    }
}

/// Black point, white point and colour of the finished picture
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType)]
#[extract_app(RenderApp)]
pub struct Print {
    levels: Vec4,
}
impl Default for Print {
    fn default() -> Self {
        Self { levels: Vec4::new(0.0, 1.0, 1.0, 0.0) }
    }
}
impl FullscreenMaterial for Print {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/print.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping)
    }
}

/// The levels follow the scene: a night keeps its shadows, a wood in the haze has none that are deep by itself
pub fn develop(race: Option<Res<Race>>, view: Res<View>, look: Res<super::camera::Look>, woods: Option<Res<super::plants::Passages>>, time: Res<Time>, mut print: Single<&mut Print>) {
    let Some(race) = race else { return };
    let world = &race.world;
    let night = race.daylight.night;
    let inside = world.track.in_tunnel(world.karts[view.kart].body.t) as u32 as f32;
    let under = woods.map_or(0.0, |w| w.depth) * (1.0 - night) * (1.0 - inside);
    let black = lerp(lerp(look.black, look.black * 0.62, inside) + 0.03 * under + 0.05 * world.weather.sky.fog * (1.0 - inside) - 0.045 * world.weather.snow_cover - 0.045 * world.weather.sky.storm * (1.0 - world.weather.snow_cover), look.black * 0.5, night);
    let white = lerp(lerp(look.white, look.white - 0.05, under.max(world.weather.sky.rain * 0.9)), 0.80, night * (1.0 - inside));
    let goal = Vec4::new(black, white, look.colour, 1.0);
    let ease = if view.snap || print.levels.w == 0.0 { 1.0 } else { 1.0 - (-3.0 * time.delta_secs()).exp() };
    let step = (goal - print.levels) * ease;
    print.levels += step;
}

#[derive(Clone, Copy)]
struct Drop {
    x: f32,
    y: f32,
    radius: f32,
    speed: f32,
    top: f32,
    seed: f32,
    slant: f32,
    age: f32,
    /// How long a flake holds before it melts
    hold: f32,
    melt: f32,
    trail: f32,
}
/// A drop heavier than this runs down
const HEAVY: f32 = 0.0105;

/// The path of a drop is never straight. The shader draws the same curve.
fn wander(y: f32, seed: f32) -> f32 {
    0.006 * (y * 23.0 + seed * 40.0).sin() + 0.0032 * (y * 57.0 + seed * 91.0).sin()
}
impl Drop {
    fn across(&self) -> f32 {
        self.x + self.slant * self.y + wander(self.y, self.seed)
    }
}

pub struct Glass {
    drops: Vec<Drop>,
    beads: f32,
    owed: Vec2,
    rng: Rng,
    race: u32,
}
impl Default for Glass {
    fn default() -> Self {
        Self { drops: vec![], beads: 0.0, owed: Vec2::ZERO, rng: Rng::new(4242), race: u32::MAX }
    }
}
impl Glass {
    fn land(&mut self, aspect: f32, pace: f32, flake: bool) {
        let rng = &mut self.rng;
        let (mut across, y) = (rng.f() * aspect, rng.range(-0.02, 0.96));
        // The wind keeps the flakes away from the middle of the glass
        if flake && rng.chance(0.75) {
            across = aspect * if rng.chance(0.5) { rng.range(0.0, 0.2) } else { rng.range(0.8, 1.0) };
        }
        // The rain runs down the sides: the road ahead stays in clear view
        if !flake {
            let side = 0.13 * rng.f().powf(1.4);
            across = aspect * if rng.chance(0.5) { side } else { 1.0 - side };
        }
        let seed = rng.f();
        // The wind of the race pushes the water away from the middle
        let slant = (across / aspect - 0.5) * 0.55 * pace.min(1.2) + rng.centered() * 0.1;
        let radius = if flake { rng.range(0.012, 0.026) } else { 0.0062 + rng.f().powi(2) * 0.0125 };
        let x = across - slant * y - wander(y, seed);
        self.drops.push(Drop { x, y, radius, speed: 0.0, top: y, seed, slant, age: 0.0, hold: rng.range(0.7, 2.2), melt: if flake { 0.0 } else { 1.0 }, trail: 0.0 });
    }

    fn step(&mut self, dt: f32, rain: f32, snow: f32, pace: f32, aspect: f32) {
        self.owed += Vec2::new(rain * (1.5 + pace * 1.5), snow * (1.6 + pace * 1.8)) * dt;
        while self.owed.x >= 1.0 {
            self.owed.x -= 1.0;
            if self.drops.len() < DROPS {
                self.land(aspect, pace, false);
            }
        }
        while self.owed.y >= 1.0 {
            self.owed.y -= 1.0;
            if self.drops.len() < DROPS * 2 / 3 {
                self.land(aspect, pace, true);
            }
        }
        let beads = (rain * 1.1).min(1.0).max(snow * 0.1);
        self.beads = lerp(self.beads, beads, 1.0 - (-dt * if beads > self.beads { 0.7 } else { 0.22 }).exp());
        for d in &mut self.drops {
            d.age += dt;
            if d.melt < 1.0 {
                if d.age > d.hold {
                    d.melt += dt / 1.7;
                    if d.melt >= 1.0 {
                        // The water of a flake takes less room than the flake, but enough to run down
                        d.melt = 1.0;
                        d.radius = (d.radius * 0.5).max(HEAVY * 1.18);
                    }
                }
                continue;
            }
            let wanted = if d.radius > HEAVY {
                // It sticks, then lets go
                let grip = 0.5 + 0.5 * (d.age * (1.7 + d.seed * 2.0) + d.seed * 40.0).sin();
                (d.radius - HEAVY * 0.9) * lerp(6.0, 62.0, grip * grip)
            } else {
                0.0
            };
            d.speed += (wanted - d.speed) * (1.0 - (-dt * 5.0).exp());
            let went = d.speed * dt;
            d.y += went;
            d.radius -= went * 0.0075 + dt * if d.radius > HEAVY { 0.0 } else { 0.00075 };
            d.trail = lerp(d.trail, if d.speed > 0.012 { 1.0 } else { 0.0 }, 1.0 - (-dt * if d.speed > 0.012 { 9.0 } else { 0.55 }).exp());
            // The trail dries from the top
            d.top += (d.y - d.top) * (1.0 - (-dt * 0.55).exp());
        }
        // A drop that runs swallows those it meets
        for i in 0..self.drops.len() {
            let a = self.drops[i];
            if a.speed < 0.01 || a.radius <= 0.0 {
                continue;
            }
            for j in 0..self.drops.len() {
                let b = self.drops[j];
                if i == j || b.radius <= 0.0 || b.melt < 1.0 || b.radius > a.radius {
                    continue;
                }
                if (a.across() - b.across()).abs() < a.radius + b.radius * 0.5 && (a.y - b.y).abs() < a.radius + b.radius * 0.6 {
                    self.drops[i].radius = (self.drops[i].radius.powi(3) + b.radius.powi(3)).cbrt().min(0.03);
                    self.drops[j].radius = 0.0;
                }
            }
        }
        self.drops.retain(|d| d.radius > 0.0016 && d.top < 1.02);
    }
}

pub fn update(
    race: Option<Res<Race>>,
    view: Res<View>,
    look: Res<super::camera::Look>,
    time: Res<Time>,
    mut camera: Single<(&Transform, &Projection, &mut Lens)>,
    (mut glass, mut vault): (Local<Glass>, Local<f32>),
) {
    let Some(race) = race else { return };
    let (at, projection, lens) = &mut *camera;
    let world = &race.world;
    let eye = at.translation;
    let (t, d) = world.track.closest(eye.x, eye.z);
    let open = if world.track.in_tunnel(t) && d < world.track.width() { 0.0 } else { 1.0 };
    // By night the eye needs what little light there is in the shadows. Under a vault the pools of light of the
    // lanterns stand out from the dark between them
    *vault += (1.0 - open - *vault) * if view.snap { 1.0 } else { 1.0 - (-3.0 * time.delta_secs()).exp() };
    let night = race.daylight.night;
    let contrast = lerp(look.contrast, 1.0 + (look.contrast - 1.0) * 1.05, night) + *vault * (1.0 - night) * 0.34;
    let grade = Vec4::new(contrast, lerp(lerp(0.045, 0.014, *vault), 0.015, night), lerp(0.76, 0.90, night), 0.0);
    let sky = &world.weather.sky;
    let (rain, snow) = (sky.rain * open, sky.snow * open);
    let pace = (world.karts[view.kart].body.vel.length() / 26.0).min(1.4);
    let aspect = if let Projection::Perspective(p) = projection { p.aspect_ratio } else { 16.0 / 9.0 };
    let glass = &mut *glass;
    if glass.race != race.id || view.snap {
        // The weather did not start with the picture
        *glass = Glass { race: race.id, rng: Rng::new(4242 ^ world.track.spec.look().wrapping_mul(7919) ^ (world.time * 977.0) as u32), ..default() };
        for _ in 0..240 {
            glass.step(1.0 / 30.0, rain, snow, pace, aspect);
        }
        if open < 0.5 {
            glass.drops.clear();
            glass.beads = 0.0;
        }
    }
    glass.step(time.delta_secs().min(0.05), rain, snow, pace, aspect);
    // Under a vault the wind of the race dries the glass at once
    if open < 0.5 {
        let dry = (-3.2 * time.delta_secs()).exp();
        glass.beads *= dry;
        glass.drops.iter_mut().for_each(|d| d.radius *= dry);
    }
    let mut next = Lens { state: Vec4::new(rain, snow, glass.beads, time.elapsed_secs()), grade: grade.with_w(((pace - 0.40) / 0.55).clamp(0.0, 1.0)), ..default() };
    for (i, d) in glass.drops.iter().take(DROPS).enumerate() {
        // It spreads as it lands
        let born = smoothstep(0.0, 0.07, d.age);
        let size = if d.melt < 1.0 { d.radius * lerp(1.0, 0.5, d.melt) } else { d.radius };
        next.drops[i] = Vec4::new(d.x, d.y, size * born, d.trail);
        next.tails[i] = Vec4::new(d.top, d.seed, d.melt, d.slant);
    }
    **lens = next;
}
