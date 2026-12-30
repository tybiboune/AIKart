//! The camera: it chases the kart, and carries the whole chain of effects.

use super::sky::Daylight;
use crate::game::{Race, View};
use aikart_sim::noise::{lerp, smoothstep};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::{AtmosphereEnvironmentMapLight, ShadowFilteringMethod, VolumetricFog};
use bevy::pbr::{AtmosphereSettings, ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceReflections};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::motion_blur::MotionBlur;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};

#[derive(Component, Default)]
pub struct Chase {
    heading: Vec3,
    position: Vec3,
    fov: f32,
    tunnel: f32,
    /// Lean into the bends, and its speed
    roll: f32,
    /// Sinks when the kart lands, then comes back
    bob: Vec2,
    shake: f32,
    look: f32,
    boost: f32,
    ready: bool,
}

pub fn spawn(mut commands: Commands, script: Res<crate::capture::Script>, canvas: Option<Res<crate::capture::Canvas>>) {
    let camera = commands.spawn((
        Camera3d::default(),
        Hdr,
        Msaa::Off,
        Projection::Perspective(PerspectiveProjection { fov: 62f32.to_radians(), near: 0.1, far: 30_000.0, ..default() }),
        Transform::from_xyz(0.0, 60.0, 0.0),
        Chase::default(),
        DistanceFog { color: Color::BLACK, falloff: FogFalloff::Exponential { density: 0.0 }, ..default() },
        (DepthPrepass, NormalPrepass, MotionVectorPrepass, DeferredPrepass),
        (
            AtmosphereSettings { aerial_view_lut_max_distance: 12_000.0, ..default() },
            AtmosphereEnvironmentMapLight { size: UVec2::splat(256), ..default() },
            VolumetricFog { ambient_intensity: 0.0, step_count: 20, jitter: 1.0, ..default() },
            Exposure { ev100: 13.0 },
        ),
        (
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Ultra,
                radius: 0.9,
                constant_object_thickness: 0.35,
            },
            ContactShadows { linear_steps: 24, thickness: 0.18, length: 0.6 },
            ScreenSpaceReflections {
                min_perceptual_roughness: 0.0..0.0,
                max_perceptual_roughness: 0.38..0.5,
                linear_steps: 32,
                bisection_steps: 6,
                ..default()
            },
            ShadowFilteringMethod::Temporal,
        ),
        (
            TemporalAntiAliasing::default(),
            MotionBlur { shutter_angle: 0.35, samples: 7 },
            Bloom { intensity: 0.12, ..Bloom::NATURAL },
            Tonemapping::AgX,
            DebandDither::Enabled,
            ColorGrading {
                global: ColorGradingGlobal { exposure: 0.0, post_saturation: 1.18, ..default() },
                shadows: ColorGradingSection { contrast: 1.05, saturation: 0.87, ..default() },
                midtones: ColorGradingSection { contrast: 1.1, saturation: 1.06, ..default() },
                highlights: ColorGradingSection { contrast: 1.04, ..default() },
            },
        ),
    )).id();
    if let Some(canvas) = canvas {
        commands.entity(camera).insert((bevy::camera::RenderTarget::Image(canvas.0.clone().into()), IsDefaultUiCamera, bevy::camera::ShadowLodOrigin));
    }
    for effect in &script.off {
        let mut c = commands.entity(camera);
        match effect.as_str() {
            "taa" => c.remove::<TemporalAntiAliasing>(),
            "blur" => c.remove::<MotionBlur>(),
            "bloom" => c.remove::<Bloom>(),
            "ssao" => c.remove::<ScreenSpaceAmbientOcclusion>(),
            "ssr" => c.remove::<ScreenSpaceReflections>(),
            "contact" => c.remove::<ContactShadows>(),
            "fog" => c.remove::<VolumetricFog>(),
            "sky" => c.remove::<(AtmosphereSettings, AtmosphereEnvironmentMapLight)>(),
            "ibl" => c.remove::<AtmosphereEnvironmentMapLight>(),
            _ => &mut c,
        };
    }
}

pub fn chase(
    race: Option<Res<Race>>,
    view: Res<View>,
    daylight: Res<Daylight>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Projection, &mut Chase, &mut Exposure, Option<&mut ScreenSpaceReflections>, &mut ColorGrading, &mut DistanceFog)>,
    haze: Res<super::Haze>,
) {
    let Some(race) = race else { return };
    let (at, projection, chase, exposure, mirrors, grading, fog) = &mut *camera;
    let chase = &mut **chase;
    let dt = time.delta_secs().min(0.1);
    let world = &race.world;
    let kart = &world.karts[view.kart];
    let pose = race.pose(view.kart);
    let speed = kart.body.vel.length();
    let pace = (speed / 26.0).clamp(0.0, 1.6);
    let forward = pose.rot * Vec3::Z;
    let flat = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);

    let inside = world.track.in_tunnel(kart.body.t) as u32 as f32;
    let boost = kart.boosting() as u32 as f32;
    if !chase.ready || view.snap {
        chase.heading = flat;
        chase.position = pose.pos;
        chase.fov = 62.0;
        chase.tunnel = inside;
        chase.ready = true;
    }
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    let b = &kart.body;
    // In a drift the eye keeps to where the kart goes, not where it points: the slide shows
    let going = b.vel.with_y(0.0).normalize_or(flat);
    let sliding = (b.drift.abs() * 0.75).max(if going.dot(flat) < 0.9 { 0.3 } else { 0.0 });
    let wanted = if speed > 5.0 && b.forward > 0.0 { flat.lerp(going, sliding).normalize_or(flat) } else { flat };
    chase.heading = chase.heading.lerp(wanted, ease(6.0)).normalize_or(flat);
    chase.boost = lerp(chase.boost, boost, ease(if boost > chase.boost { 9.0 } else { 2.6 }));
    let boost = chase.boost;
    let yaw_rate = b.steer_rate * pace.min(1.0);
    chase.roll = lerp(chase.roll, (yaw_rate * 0.022 + b.drift * 0.022) * (1.0 - chase.tunnel * 0.5), ease(3.5));
    chase.look = lerp(chase.look, yaw_rate * 1.1 + b.drift * 0.6, ease(3.0));
    if b.landing > 1.0 {
        chase.bob.y -= b.landing.min(10.0) * 0.16;
    }
    chase.bob.y += (-170.0 * chase.bob.x - 15.0 * chase.bob.y) * dt;
    chase.bob.x = (chase.bob.x + chase.bob.y * dt).clamp(-0.6, 0.6);
    let rough = b.off_road as u32 as f32 * pace * 0.35 + boost * 0.16;
    chase.shake = lerp(chase.shake, rough, ease(6.0)).max((b.impact * 0.09).min(1.0));
    let follow = Vec3::new(ease(26.0), ease(11.0), ease(26.0));
    chase.position += (pose.pos - chase.position) * follow;
    chase.tunnel = lerp(chase.tunnel, inside, ease(3.0));
    chase.fov = lerp(chase.fov, 60.0 + pace.min(1.2) * 11.0 + boost * 14.0, ease(6.0));

    let distance = lerp(view.distance, 4.8, chase.tunnel) - boost * 0.7;
    let height = lerp(0.9 + view.distance * 0.27, 2.2, chase.tunnel);
    let now = time.elapsed_secs();
    let tremor = Vec3::new((now * 61.0).sin() + (now * 37.0).sin(), (now * 53.0).sin() + (now * 71.0).cos(), 0.0) * 0.022 * chase.shake;
    let across = Vec3::Y.cross(chase.heading);
    let mut eye = chase.position - chase.heading * distance + Vec3::Y * (height + chase.bob.x) - across * chase.look * 0.35 + across * tremor.x + Vec3::Y * tremor.y;
    let floor = world.terrain.ground(&world.track, eye.x, eye.z) + 0.7;
    eye.y = eye.y.max(floor);
    let target = chase.position + chase.heading * (3.2 + pace * 1.5) + Vec3::Y * (1.0 + chase.bob.x * 0.6) + across * chase.look * 0.75 + across * tremor.y * 0.6;
    **at = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    at.rotate_local_z(chase.roll);
    if let Some(fixed) = view.fixed {
        **at = fixed;
    }
    if let Projection::Perspective(p) = &mut **projection {
        p.fov = chase.fov.to_radians();
    }
    // Dry, only the paint and the chrome mirror the scene; wet, the whole road does
    if let Some(mirrors) = mirrors {
        let wet = world.weather.wet;
        mirrors.max_perceptual_roughness = lerp(0.16, 0.38, wet)..lerp(0.24, 0.5, wet);
    }
    // Eyes lose their colours in the dark
    grading.global.post_saturation = lerp(1.14, 0.8, daylight.night);
    let dim = smoothstep(0.5, 1.0, world.weather.sky.cloud) * 2.1;
    exposure.ev100 = lerp(daylight.ev100 - dim * (1.0 - daylight.night), 11.2 - daylight.night * 6.9, chase.tunnel);
    let seen = haze.0 * exposure.exposure();
    fog.color = Color::linear_rgb(seen.x, seen.y, seen.z);
    fog.falloff = FogFalloff::Exponential { density: haze.1 };
}
