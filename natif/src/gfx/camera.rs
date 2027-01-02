//! The camera: it chases the kart, and carries the whole chain of effects.

use super::sky::Daylight;
use crate::game::{Race, View};
use aikart_sim::follow::Follow;
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::track::wrap;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight, EnvironmentMapLight, GeneratedEnvironmentMapLight, ShadowFilteringMethod, VolumetricFog};
use bevy::pbr::{AtmosphereSettings, ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceReflections};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::motion_blur::MotionBlur;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal};

/// The settings of the picture as a whole: how the light of the scene becomes the colours of the screen
#[derive(Resource, Clone, Copy, Debug)]
pub struct Look {
    /// Tone curve: 0 AgX, 1 ACES, 2 Tony McMapface, 3 Khronos neutral, 4 Blender filmic
    pub curve: f32,
    /// Correction of the exposure, in stops: more is darker
    pub darker: f32,
    pub saturation: f32,
    pub contrast: f32,
    /// Black point, white point and colour of the finished picture
    pub black: f32,
    pub white: f32,
    pub colour: f32,
    pub warmth: f32,
    /// Thickness of the air, 1 on Earth: a thin air has a deep sky and clear distances
    pub air: f32,
    /// How much of the sky a polarising filter takes away, high above the horizon
    pub filter: f32,
    /// Strength of the light that the ground sends back into the shade
    pub fill: f32,
}
impl Default for Look {
    fn default() -> Self {
        Self { curve: 2.0, darker: 0.42, saturation: 1.34, contrast: 1.46, black: 0.112, white: 0.87, colour: 0.98, warmth: 0.0, air: 0.6, filter: 0.12, fill: 3.8 }
    }
}
impl Look {
    pub fn from_values(v: [f32; 8]) -> Self {
        let [curve, darker, saturation, contrast, warmth, air, filter, fill] = v;
        Self { curve, darker, saturation, contrast, warmth, air, filter, fill, ..default() }
    }
    fn tone_curve(&self) -> Tonemapping {
        match self.curve as u32 {
            1 => Tonemapping::AcesFitted,
            2 => Tonemapping::TonyMcMapface,
            3 => Tonemapping::KhronosPbrNeutral,
            4 => Tonemapping::BlenderFilmic,
            _ => Tonemapping::AgX,
        }
    }
}

#[derive(Component, Default)]
pub struct Chase {
    /// Pulled along behind the kart, which leads
    follow: Follow,
    /// Height of the kart as the eye follows it
    height: f32,
    fov: f32,
    pub tunnel: f32,
    /// In a street, under its lamps
    street: f32,
    /// Lean into the bends, and its speed
    roll: f32,
    /// Sinks when the kart lands, then comes back
    bob: Vec2,
    shake: f32,
    look: f32,
    /// Slope of the road along the way the eye looks
    slope: f32,
    boost: f32,
    ready: bool,
}

pub fn spawn(mut commands: Commands, script: Res<crate::capture::Script>, canvas: Option<Res<crate::capture::Canvas>>, look: Res<Look>, mut mediums: ResMut<Assets<ScatteringMedium>>) {
    // One air for the whole game. Were it to leave with each race, the light of the sky would stay that of the first one:
    // the engine keeps reading the tables of the air it began with
    commands.spawn(Atmosphere::earth(mediums.add(ScatteringMedium::earth(256, 256).with_density_multiplier(look.air))));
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
            AtmosphereEnvironmentMapLight { size: UVec2::splat(128), ..default() },
            VolumetricFog { ambient_intensity: 0.0, step_count: 13, jitter: 2.5, ..default() },
            Exposure { ev100: 13.0 },
        ),
        (
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High,
                // The widest of its scales; the finer ones are in `lighting.wesl`
                radius: 2.0,
                constant_object_thickness: 0.35,
            },
            ContactShadows { linear_steps: 14, thickness: 0.32, length: 1.5 },
            ScreenSpaceReflections {
                min_perceptual_roughness: 0.0..0.0,
                max_perceptual_roughness: 0.38..0.5,
                // Towards the edges of the screen the reflection gives way to the sky, it never stops on a line
                edge_fadeout: 0.0..0.16,
                linear_steps: 32,
                bisection_steps: 6,
                ..default()
            },
            ShadowFilteringMethod::Temporal,
        ),
        (
            TemporalAntiAliasing::default(),
            MotionBlur { shutter_angle: 0.010, samples: 7 },
            Bloom { intensity: 0.12, ..Bloom::NATURAL },
            Tonemapping::AgX,
            DebandDither::Enabled,
            (super::lens::Lens::default(), super::lens::Print::default()),
            ColorGrading {
                // The zones are graded by the lens shader, without the hard line the engine leaves between them
                global: ColorGradingGlobal { exposure: 0.0, post_saturation: 1.06, ..default() },
                ..default()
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
            "contact" => c.remove::<ContactShadows>(),
            "ssao" => c.remove::<ScreenSpaceAmbientOcclusion>(),
            "ssr" => c.remove::<ScreenSpaceReflections>(),
            "print" => c.remove::<super::lens::Print>(),
            "lens" => c.remove::<super::lens::Lens>(),
            "fog" => c.remove::<VolumetricFog>(),
            "sky" => c.remove::<(AtmosphereSettings, AtmosphereEnvironmentMapLight)>(),
            "ibl" => c.remove::<AtmosphereEnvironmentMapLight>(),
            _ => &mut c,
        };
    }
}

/// The light of the sky, filtered for every roughness, costs a fifth of a picture and hardly ever changes:
/// it is made again when a race starts and when the sun does, then kept
pub fn keep_sky_light(
    mut commands: Commands,
    shaders: Res<super::Shaders>,
    race: Option<Res<Race>>,
    sun: Query<(&DirectionalLight, &Transform), (With<super::sky::Sun>, Without<Camera3d>)>,
    camera: Single<(Entity, Option<&GeneratedEnvironmentMapLight>, Has<EnvironmentMapLight>), With<Camera3d>>,
    mut kept: Local<Option<GeneratedEnvironmentMapLight>>,
    mut state: Local<(u32, u32, Vec4)>,
) {
    let (entity, active, filtered) = *camera;
    let (Some(race), Ok((light, at))) = (race, sun.single()) else { return };
    let (left, id, made_for) = &mut *state;
    let now = at.forward().extend(light.illuminance.max(1e-3).ln());
    if *id != race.id || shaders.waiting() > 0 || !filtered {
        (*id, *left) = (race.id, 90);
    } else if (now - *made_for).abs().max_element() > 0.02 {
        *left = (*left).max(3);
    }
    if *left > 0 {
        *left -= 1;
        *made_for = now;
        if active.is_none() && let Some(source) = kept.clone() {
            commands.entity(entity).insert(source);
        }
    } else if let Some(source) = active {
        *kept = Some(source.clone());
        commands.entity(entity).remove::<GeneratedEnvironmentMapLight>();
    }
}

pub fn chase(
    race: Option<Res<Race>>,
    view: Res<View>,
    daylight: Res<Daylight>,
    time: Res<Time>,
    mut camera: Single<(&mut Transform, &mut Projection, &mut Chase, &mut Exposure, Option<&mut ScreenSpaceReflections>, &mut ColorGrading, &mut DistanceFog, &mut Tonemapping)>,
    haze: Res<super::Haze>,
    look: Res<Look>,
    woods: Option<Res<super::plants::Passages>>,
) {
    let Some(race) = race else { return };
    let (at, projection, chase, exposure, mirrors, grading, fog, tone) = &mut *camera;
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
        chase.follow = Follow::at(pose.pos, kart.body.vel, flat);
        chase.height = pose.pos.y;
        chase.fov = 54.0;
        chase.tunnel = inside;
        chase.street = world.track.on_street(kart.body.t) as u32 as f32;
        chase.ready = true;
    }
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    let b = &kart.body;
    // In a drift the eye keeps to where the kart goes, not where it points: the slide shows
    let going = b.vel.with_y(0.0).normalize_or(flat);
    let sliding = (b.drift.abs() * 0.75).max(if going.dot(flat) < 0.9 { 0.3 } else { 0.0 });
    let wanted = if speed > 5.0 && b.forward > 0.0 { flat.lerp(going, sliding).normalize_or(flat) } else { flat };
    // The kart moves first, the eye comes after it: see `follow.rs`
    chase.follow.step(pose.pos, b.vel, wanted, dt);
    let heading = chase.follow.heading();
    chase.boost = lerp(chase.boost, boost, ease(if boost > chase.boost { 9.0 } else { 2.6 }));
    let boost = chase.boost;
    let yaw_rate = b.steer_rate * pace.min(1.0);
    chase.roll = lerp(chase.roll, (yaw_rate * 0.022 + b.drift * 0.022) * (1.0 - chase.tunnel * 0.5), ease(3.5));
    chase.look = lerp(chase.look, yaw_rate * 0.9 + b.drift * 0.6, ease(2.2));
    if b.landing > 1.0 {
        chase.bob.y -= b.landing.min(10.0) * 0.16;
    }
    chase.bob.y += (-170.0 * chase.bob.x - 15.0 * chase.bob.y) * dt;
    chase.bob.x = (chase.bob.x + chase.bob.y * dt).clamp(-0.6, 0.6);
    let rough = b.off_road as u32 as f32 * pace * 0.35 + boost * 0.16;
    chase.shake = lerp(chase.shake, rough, ease(6.0)).max((b.impact * 0.09).min(1.0));
    chase.height += (pose.pos.y - chase.height) * ease(11.0);
    // It may leave the middle of the picture, not wander in it; under a vault there is less room
    let lead = chase.follow.lead(pose.pos);
    let soft = |x: f32, most: f32| most * (x / most).tanh();
    let lead = Vec2::new(soft(lead.x, lerp(1.15, 0.7, chase.tunnel)), soft(lead.y, if lead.y > 0.0 { 1.3 } else { 0.8 }));
    let position = pose.pos.with_y(chase.height) - heading * lead.y - Vec3::Y.cross(heading) * lead.x;
    // The eye gets used to the dark while the mouth of the tunnel grows in front of it
    let soon = world.track.in_tunnel(kart.body.t + 10.0 / world.track.length) as u32 as f32;
    chase.tunnel = lerp(chase.tunnel, inside.max(soon * 0.45).min(0.35 + soon * 0.65), ease(5.5));
    chase.street = lerp(chase.street, world.track.on_street(kart.body.t) as u32 as f32, ease(1.6));
    chase.fov = lerp(chase.fov, 52.0 + pace.min(1.2) * 8.5 + boost * 14.0, ease(6.0));

    let distance = lerp(view.distance, 4.4, chase.tunnel) - boost * 0.3;
    let height = lerp(0.85 + view.distance * 0.25, 2.0, chase.tunnel);
    let now = time.elapsed_secs();
    let tremor = Vec3::new((now * 61.0).sin() + (now * 37.0).sin(), (now * 53.0).sin() + (now * 71.0).cos(), 0.0) * 0.022 * chase.shake;
    let across = Vec3::Y.cross(heading);
    // On a climb the eye leans back with the road: it would otherwise look down on the kart and see nothing ahead
    let slope = {
        let (track, t) = (&world.track, kart.body.t);
        let rise = track.road_point((t + 9.0 / track.length).rem_euclid(1.0), 0.0) - track.road_point((t - 4.0 / track.length).rem_euclid(1.0), 0.0);
        (rise.y / rise.xz().length().max(1.0)).clamp(-0.22, 0.34) * rise.with_y(0.0).normalize_or(Vec3::ZERO).dot(heading)
    };
    chase.slope = lerp(chase.slope, slope, ease(3.5));
    let mut eye = position - heading * distance + Vec3::Y * (height + chase.bob.x - chase.slope * distance * 0.75) - across * chase.look * 0.35 + across * tremor.x + Vec3::Y * tremor.y;
    let floor = world.terrain.ground(&world.track, eye.x, eye.z) + 0.7;
    eye.y = eye.y.max(floor);
    // Under a vault, and just outside its gates, the eye stays between the walls whatever way the kart is thrown
    let track = &world.track;
    let (t, d) = track.closest(eye.x, eye.z);
    let margin = 3.5 / track.length;
    let middle = track.road_point(t, 0.0);
    if [-margin, 0.0, margin].iter().any(|m| track.in_tunnel((t + m).rem_euclid(1.0))) && (eye.y - middle.y).abs() < 7.0 {
        let room = track.width() / 2.0 + 0.7;
        if d > room {
            let side = (eye - middle).with_y(0.0).normalize_or(across);
            eye = (middle + side * room).with_y(eye.y);
        }
        eye.y = eye.y.min(middle.y + 3.6);
    } else if let Some(beyond) = track.barrier(t).filter(|_| (eye.y - middle.y).abs() < 7.0) {
        // Nor does it go through a house or into the rock when a kart is turned round against them
        let room = track.width() / 2.0 + (beyond - 0.35).max(0.5);
        if d > room {
            let side = (eye - middle).with_y(0.0).normalize_or(across);
            eye = (middle + side * room).with_y(eye.y);
        }
    }
    let target = position + heading * (3.2 + pace * 1.5) + Vec3::Y * (1.0 + chase.bob.x * 0.6 + chase.slope * (3.2 + pace * 1.5) * 0.9) + across * chase.look * 0.75 + across * tremor.y * 0.6;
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
        // By night the lamps are drawn in the road by its own shader: what the screen could add is dim, and speckled
        if daylight.night > 0.5 {
            mirrors.max_perceptual_roughness = 0.04..0.07;
        }
    }
    // Mist takes the colours away with the distance, and a little of them everywhere
    let misty = world.weather.sky.fog * (1.0 - super::sky::overcast(&world.weather.sky));
    grading.global.post_saturation = look.saturation * lerp(1.0, 0.86, daylight.night) * lerp(1.0, 0.86, misty);
    grading.global.temperature = look.warmth * (1.0 - daylight.night);
    let curve = look.tone_curve();
    if **tone != curve {
        **tone = curve;
    }
    let dim = smoothstep(0.5, 1.0, world.weather.sky.cloud).max(super::sky::overcast(&world.weather.sky)) * 2.1;
    // A sun that pierces a light snowfall already dazzles on the white ground
    let pierced = world.weather.sky.snow * (1.0 - (world.weather.sky.storm * 3.0).min(1.0));
    let dim = dim * (1.0 - 0.50 * pierced);
    // Under a dark sky the eye turns to the daylight before the way out, or the country beyond would be black
    let t = world.karts[view.kart].body.t;
    let way = track.tunnels.iter().filter(|s| wrap(t - s.start) <= s.len).map(|s| (s.len - wrap(t - s.start)) * track.length).fold(1000.0f32, f32::min);
    let used = chase.tunnel * (1.0 - 0.52 * smoothstep(48.0, 8.0, way) * dim / 2.1 * (1.0 - daylight.night));
    exposure.ev100 = lerp(daylight.ev100 - dim * (1.0 - daylight.night), 13.2 - daylight.night * 9.5, used);
    // and closes before a sunny one, which would be a white hole: all the more when the country is under snow
    let glare = (1.0 - super::sky::overcast(&world.weather.sky)) * (1.0 - daylight.night) * (0.55 + 1.00 * world.weather.snow_cover);
    exposure.ev100 += chase.tunnel * glare * smoothstep(60.0, 12.0, way);
    // The eye opens up in the shade of the trees
    exposure.ev100 -= woods.as_ref().map_or(0.0, |w| w.depth) * 0.22 * (1.0 - daylight.night) * (1.0 - chase.tunnel);
    // A storm is dark, never blind
    exposure.ev100 -= world.weather.sky.storm * (1.0 - world.weather.sky.snow) * 0.38 * (1.0 - daylight.night) * (1.0 - chase.tunnel);
    // The mist under the trees is luminous
    exposure.ev100 -= world.weather.sky.fog * (1.0 - super::sky::overcast(&world.weather.sky)) * 0.32 * (1.0 - daylight.night) * (1.0 - chase.tunnel);
    exposure.ev100 += look.darker * (1.0 - daylight.night) * (1.0 - chase.tunnel);
    // By night the eye closes a little among the lamps, and the sky stays deep
    exposure.ev100 += chase.street * daylight.night * 1.9 * (1.0 - chase.tunnel);
    // Under the snow even the moon would be enough to light the whole country
    exposure.ev100 += daylight.night * world.weather.snow_cover * 0.85 * (1.0 - chase.tunnel);
    // Snow sends back so much light that it would burn the picture
    exposure.ev100 += world.weather.snow_cover * (0.55 + 0.80 * (1.0 - super::sky::overcast(&world.weather.sky))) * (1.0 - daylight.night) * (1.0 - chase.tunnel);
    let seen = haze.0 * exposure.exposure();
    fog.color = Color::linear_rgb(seen.x, seen.y, seen.z);
    let dense = haze.1 * (1.0 - 0.93 * chase.tunnel);
    // Mist leaves what is near in its own colours, then closes the view: a wall of pearl behind dark trunks
    fog.falloff = if misty > 0.25 { FogFalloff::ExponentialSquared { density: dense * 1.5 } } else { FogFalloff::Exponential { density: dense } };
    fog.directional_light_color = Color::linear_rgba(haze.2.x, haze.2.y, haze.2.z, if haze.2.x > 0.0 { 1.0 } else { 0.0 });
    // In the mist the gold of the sun spreads over a third of the sky
    fog.directional_light_exponent = if world.weather.sky.fog > 0.3 { 6.0 } else { 5.0 };
}
