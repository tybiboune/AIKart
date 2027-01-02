//! Sun, atmosphere, clouds and air: everything that follows the weather and the hour.

use super::camera::Look;
use super::materials::Climate;
use super::{Haze, Library, WorldClimate};
use crate::game::{Level, Race};
use aikart_sim::noise::{lerp, smoothstep};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{
    light_consts::lux, CascadeShadowConfigBuilder, FogVolume, NotShadowCaster, NotShadowReceiver, SunDisk, VolumetricLight,
};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct CloudSettings {
    pub layer: Vec4,
    pub drift: Vec4,
    pub ambient: Vec4,
    pub sun: Vec4,
    pub night: Vec4,
    /// Light of the sun spread by the mist (cd/m2), and how thick the mist is
    pub mist: Vec4,
    /// Colour of the haze at the horizon under rain or snow (cd/m2), and its share
    pub haze: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct CloudMaterial {
    #[texture(0, dimension = "3d")]
    #[sampler(1)]
    pub shape: Handle<Image>,
    #[texture(2, dimension = "3d")]
    pub detail: Handle<Image>,
    #[texture(3)]
    pub noise: Handle<Image>,
    #[uniform(4)]
    pub settings: CloudSettings,
    #[texture(5)]
    #[sampler(6)]
    pub heaps: Handle<Image>,
    #[texture(7)]
    pub veils: Handle<Image>,
}
impl Material for CloudMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/clouds.wesl".into()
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
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
pub struct Sun;
#[derive(Component)]
pub struct CloudDome;
#[derive(Component)]
pub struct Air;

/// What the hour and the weather give at a moment
#[derive(Resource, Clone, Copy, Debug)]
pub struct Daylight {
    pub elevation: f32,
    pub azimuth: f32,
    pub night: f32,
    /// Exposure at which the scene is well lit
    pub ev100: f32,
}
impl Default for Daylight {
    fn default() -> Self {
        Self { elevation: 0.5, azimuth: 2.6, night: 0.0, ev100: 13.0 }
    }
}
impl Daylight {
    pub fn to_sun(self) -> Vec3 {
        let (se, ce) = self.elevation.sin_cos();
        let (sa, ca) = self.azimuth.sin_cos();
        Vec3::new(sa * ce, se, ca * ce)
    }
    /// What the disc of the sun, or of the moon, gives through a clear sky (lux)
    pub fn sunlight(self, air: f32) -> Vec3 {
        sun_colour(self.elevation, air) * lux::RAW_SUNLIGHT * lerp(1.0, 1.0e-4, self.night)
    }
}

/// The hour of the race. In a wood the sun must fall across the road
pub fn hour(race: &Race, passages: &[(f32, f32)]) -> Daylight {
    let mut daylight = race.daylight;
    // On the coast it shines from the open sea and from behind the driver, on the cliff and on the harbour
    if let Some((_, sea, back)) = race.world.track.land.as_ref().and_then(|l| l.harbour()) {
        if daylight.night < 0.5 {
            let from = sea * 0.85 + back * 0.5;
            let hour = crate::game::daylight(34.0, 0.0, false);
            return Daylight { azimuth: from.x.atan2(from.y), ..hour };
        }
    }
    // The sun stands ahead and to the left of the wood that the road goes through, high enough to pierce its crowns
    if let Some((start, long)) = passages.first() {
        let track = &race.world.track;
        let heading = track.frame(start + long * 0.4 / track.length).heading;
        daylight.azimuth = heading.x.atan2(heading.z) + 1.0;
        if daylight.night < 0.5 {
            let hour = crate::game::daylight(daylight.elevation.to_degrees().clamp(38.0, 46.0), 0.0, false);
            daylight = Daylight { azimuth: daylight.azimuth, ..hour };
        }
    }
    // In a village it comes from beside the street, low enough for the trees and the roofs to throw their shade
    // across the road, and lights one row of fronts in full
    if let (None, true, Some(street)) = (passages.first(), daylight.night < 0.5, race.world.track.streets.first()) {
        let heading = race.world.track.frame(aikart_sim::track::wrap(street.start + street.len * 0.5)).heading;
        let hour = crate::game::daylight(daylight.elevation.to_degrees().clamp(25.0, 31.0), 0.0, false);
        daylight = Daylight { azimuth: heading.x.atan2(heading.z) + 1.25, ..hour };
    }
    // The moon hangs low at the end of the village street, just beside the road
    if daylight.night > 0.5 {
        let track = &race.world.track;
        if let Some(street) = track.streets.first() {
            let heading = track.frame(aikart_sim::track::wrap(street.start + street.len * 0.45)).heading;
            daylight.azimuth = heading.x.atan2(heading.z) - 0.30;
            daylight.elevation = 21.0f32.to_radians();
        }
    }
    // A misty morning has its sun low, just above the trees: gold through the haze, and long shadows
    let s = &race.world.weather.sky;
    if daylight.night < 0.5 && s.fog * (1.0 - s.rain) * (1.0 - s.storm) * (1.0 - s.snow) > 0.4 {
        let hour = crate::game::daylight(15.0, 0.0, false);
        daylight = Daylight { azimuth: daylight.azimuth, ..hour };
    }
    daylight
}

pub fn spawn(
    commands: &mut Commands,
    race: &Race,
    library: &Library,
    meshes: &mut Assets<Mesh>,
    clouds: &mut Assets<CloudMaterial>,
    passages: &[(f32, f32)],
) {
    let daylight = hour(race, passages);
    commands.insert_resource(daylight);
    commands.spawn((
        Level,
        Sun,
        DirectionalLight {
            illuminance: lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            // Those of the screen copied the fins of the karts onto the road
            contact_shadows_enabled: false,
            soft_shadow_size: Some(9.0),
            shadow_depth_bias: 0.03,
            shadow_normal_bias: 1.2,
            ..default()
        },
        CascadeShadowConfigBuilder {
            // Those of the moon are lost in the dark a hundred metres away
            num_cascades: if daylight.night > 0.5 { 3 } else { 4 },
            minimum_distance: 0.3,
            first_cascade_far_bound: 14.0,
            maximum_distance: if daylight.night > 0.5 { 110.0 } else { 300.0 },
            overlap_proportion: 0.18,
        }
        .build(),
        Transform::default().looking_to(-daylight.to_sun(), Vec3::Y),
        SunDisk::EARTH,
        VolumetricLight,
        // It also sees the boughs of `dapple.rs`
        bevy::camera::visibility::RenderLayers::from_layers(&[0, super::dapple::SUN_ONLY]),
    ));
    // The light of the sky, from the side away from the sun: it gives a shape to what is in the shade. Its shadows are
    // those of small things on each other, read on the screen: eaves, sills, boughs, stones. See `lighting.wesl`
    commands.spawn((
        Level,
        Skylight,
        DirectionalLight { illuminance: 0.0, shadow_maps_enabled: false, contact_shadows_enabled: true, ..default() },
        Transform::default(),
        SunDisk::OFF,
    ));
    commands.spawn((
        Level,
        CloudDome,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(48, 24))),
        MeshMaterial3d(clouds.add(CloudMaterial {
            shape: library.cloud_shape.clone(),
            detail: library.cloud_detail.clone(),
            noise: library.noise.clone(),
            settings: default(),
            heaps: library.heaps.clone(),
            veils: library.veils.clone(),
        })),
        Transform::from_scale(Vec3::splat(18_000.0)),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.spawn((
        Level,
        Air,
        FogVolume { density_factor: 0.0, scattering: 0.6, absorption: 0.05, ..default() },
        Transform::from_scale(Vec3::new(900.0, 60.0, 900.0)),
    ));
}

#[derive(Component)]
pub struct Skylight;

/// Part of the light of the shade that comes from one side, the rest coming from everywhere
pub fn light_shade(race: Option<Res<Race>>, daylight: Res<Daylight>, ambient: Res<GlobalAmbientLight>, chase: Single<&super::camera::Chase>, mut sky: Single<(&mut DirectionalLight, &mut Transform), With<Skylight>>) {
    let Some(race) = race else { return };
    let w = &race.world.weather;
    let covered = overcast(&w.sky);
    let sun = daylight.to_sun();
    // Away from the sun, a little aside, so that no wall of a street is left without it. Closed skies light from above
    let away = Quat::from_rotation_y(0.62) * Vec3::new(-sun.x, 0.0, -sun.z).normalize_or(Vec3::X);
    let height = lerp(0.86, 1.25, covered);
    let from = away * height.cos() + Vec3::Y * height.sin();
    let c = ambient.color.to_linear();
    // (the sum of both must stay what the whole was: a face that looks at the sky gets more, the others less)
    let blue = Vec3::new(0.80, 0.94, 1.14).lerp(Vec3::ONE, covered.max(w.snow_cover * 0.5));
    let tint = Vec3::new(c.red, c.green, c.blue) * blue;
    sky.0.color = Color::linear_rgb(tint.x, tint.y, tint.z);
    sky.0.illuminance = ambient.brightness * std::f32::consts::PI * lerp(1.15, 0.95, covered) * (1.0 - 0.45 * w.sky.fog * (1.0 - covered)) * lerp(1.0, 0.8, daylight.night) * (1.0 - chase.tunnel);
    *sky.1 = Transform::default().looking_to(-from, Vec3::Y);
}

/// Light that crosses the air for a given height of the sun, per colour (thin at noon, red at dusk)
fn sun_colour(elevation: f32, thickness: f32) -> Vec3 {
    let air = 1.0 / (elevation.sin().max(0.0) + 0.15 * (elevation.to_degrees().max(-2.0) + 3.885).powf(-1.253));
    (Vec3::new(0.045, 0.108, 0.265) * -air.min(38.0) * thickness).exp()
}

/// What a wall or a hill already hides from the sun needs not be drawn in its shadow maps.
/// (The picture itself cannot be sorted in this way: the engine does not allow it with its deferred rendering)
pub fn sort_shadows(mut commands: Commands, suns: Query<Entity, Added<Sun>>, script: Res<crate::capture::Script>) {
    if script.off.iter().any(|o| o == "sort") {
        return;
    }
    for sun in &suns {
        commands.entity(sun).insert(bevy::render::occlusion_culling::OcclusionCulling);
    }
}

/// Hides the clouds, for tests
pub fn clear_sky(mut dome: Query<&mut Visibility, With<CloudDome>>) {
    dome.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
}

/// How much of the sun the clouds hide
pub fn overcast(s: &aikart_sim::weather::Sky) -> f32 {
    smoothstep(0.55, 1.0, s.cloud).max(s.snow * lerp(0.68, 1.0, (s.storm * 3.0).min(1.0)))
}

pub fn follow_weather(
    race: Option<Res<Race>>,
    daylight: Res<Daylight>,
    mut climate: ResMut<WorldClimate>,
    mut clouds: ResMut<Assets<CloudMaterial>>,
    mut sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut air: Single<(&mut FogVolume, &mut Transform), (With<Air>, Without<Sun>, Without<CloudDome>)>,
    mut dome: Single<&mut Transform, (With<CloudDome>, Without<Sun>, Without<Air>)>,
    camera: Single<(&GlobalTransform, &super::camera::Chase), With<Camera3d>>,
    mut drift: Local<Vec2>,
    time: Res<Time>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut haze: ResMut<Haze>,
    look: Res<Look>,
    woods: Option<ResMut<super::plants::Passages>>,
) {
    let Some(race) = race else { return };
    let w = &race.world.weather;
    let s = &w.sky;
    let wind = 1.0 + s.storm * 2.2 + s.rain * 0.6;
    let blow = Vec2::from_angle(0.7) * wind;
    *drift += blow * time.delta_secs() * 14.0;
    climate.0 = Climate {
        // Under a downpour the road shines at once, even if it only gets slippery little by little
        ground: Vec4::new(w.wet.max(s.rain * 0.8), w.snow_cover, w.puddles().max(smoothstep(0.55, 1.0, s.rain) * 0.7), s.rain * (1.0 - s.snow)),
        // In steps: every change is written to all the materials
        wind: Vec4::new(blow.x, blow.y, (s.storm * (1.0 - s.snow) * 24.0).round() / 24.0, daylight.night),
        sun: daylight.to_sun().extend(1.0 - overcast(s)),
        season: super::season::tone(&race).with_z(1.0 / race.world.terrain.size),
    };

    let overcast = overcast(s);
    let thunder = s.storm * (1.0 - s.snow);
    // The gaps of a stormy sky still give a side to the light
    // Mist hides the sky as a cloud would, but lets the disc of the sun through
    let mist = s.fog * (1.0 - s.rain) * (1.0 - s.storm) * (1.0 - s.snow);
    let through = (1.0 - 0.42 * mist * mist) * lerp(1.0, lerp(lerp(0.045, 0.012, s.snow), 0.085, thunder * (1.0 - daylight.night)), overcast);
    // By night the same light plays the moon, that shines through the breaks even when it rains
    let through = lerp(through, lerp(0.36, 0.17, overcast), daylight.night);
    let strength = lerp(1.0, 2.8e-4, daylight.night);
    sun.0.illuminance = lux::RAW_SUNLIGHT * through * strength;
    sun.0.color = if daylight.night > 0.5 { Color::srgb(0.72, 0.82, 1.0) } else {
        // The gold of a long afternoon, that the snow keeps white
        let gold = Vec3::new(1.15, 0.97, 0.77).lerp(Vec3::new(1.07, 0.99, 0.90), w.snow_cover);
        // Through a closed sky it comes as grey as the clouds
        let gold = gold.lerp(Vec3::new(0.90, 1.0, 1.10), overcast * (1.0 - w.snow_cover));
        // Through falling snow it comes low and golden, and leaves the shade to the blue of the sky
        let gold = gold.lerp(Vec3::new(1.13, 0.99, 0.84), s.snow * (1.0 - (s.storm * 3.0).min(1.0)) * 0.85);
        Color::linear_rgb(gold.x, gold.y, gold.z)
    };
    // Under a covered sky the light comes from everywhere; by night the stars leave a faint glow
    let covered = overcast * daylight.elevation.sin().max(0.05).powf(0.7) * lerp(1.0, lerp(0.66, 0.45, s.snow), s.storm);
    ambient.brightness = lerp(covered * lerp(5200.0, 7600.0, s.snow), 12.0, daylight.night);
    ambient.color = if daylight.night > 0.5 { Color::srgb(0.66, 0.78, 1.0) } else { Color::srgb(0.88, 0.94, 1.0) };
    *sun.1 = Transform::default().looking_to(-daylight.to_sun(), Vec3::Y);

    let colour = sun_colour(daylight.elevation, look.air);
    // In fine weather the sunlit ground sends warm light back into the shade, which the blue sky alone would turn navy
    if daylight.night <= 0.5 {
        // Snow sends back far more of it, and coloured by the sky
        let bounce = Vec3::new(1.0, 0.88, 0.70).lerp(Vec3::new(1.07, 1.13, 1.25), w.snow_cover);
        let warm = colour * bounce * lux::RAW_SUNLIGHT * daylight.elevation.sin().max(0.05).powf(0.8) * (1.0 - overcast) * (1.0 - daylight.night) * 0.085 * look.fill;
        let veil = Vec3::new(0.80, 0.89, 1.0) * covered * lerp(5200.0, 7600.0, s.snow);
        // Bright mist lights the ground from every side, in gold
        let sum = (warm + veil) * Vec3::ONE.lerp(Vec3::new(1.72, 1.62, 1.48), mist * (1.0 - overcast));
        let top = sum.max_element().max(1.0);
        ambient.brightness = top;
        ambient.color = Color::linear_rgb(sum.x / top, sum.y / top, sum.z / top);
    }
    // Lightning: for an instant the whole sky lights the scene
    let flash = w.flash * w.flash;
    if flash > 0.002 {
        let bolt = Vec3::new(0.78, 0.86, 1.0) * flash * lerp(1_900.0, 11.0, daylight.night);
        let c = ambient.color.to_linear();
        let sum = Vec3::new(c.red, c.green, c.blue) * ambient.brightness + bolt;
        let top = sum.max_element();
        ambient.brightness = top;
        ambient.color = Color::linear_rgb(sum.x / top, sum.y / top, sum.z / top);
    }
    let radiance = colour * lux::RAW_SUNLIGHT * strength;
    let height = daylight.elevation.sin().max(0.02);
    let clear = Vec3::new(0.42, 0.56, 0.82) * radiance * height.powf(0.55) * 0.085;
    // A covered sky is grey whatever the colour of the sun above it
    let grey = Vec3::new(0.9, 0.97, 1.06) * height.powf(0.7) * 2100.0 * lerp(1.0, strength, daylight.night);
    let grey = grey * Vec3::ONE.lerp(Vec3::new(0.42, 0.62, 1.15), daylight.night);
    // The sun is still in it: mist shines far more than a closed sky
    let gilded = mist * (1.0 - overcast) * (1.0 - daylight.night);
    let grey = grey * lerp(1.0, 7.0, gilded) * Vec3::ONE.lerp(Vec3::new(1.02, 0.98, 0.92), gilded);
    let spread = Vec3::new(1.0, 0.70, 0.40) * 17_000.0 * gilded * height.powf(0.35);
    // A night sky is never closed: the moon and the stars show between the clouds
    let veiled = overcast.max(smoothstep(0.0, 0.85, mist) * 0.97) * lerp(1.0, 0.46, daylight.night);
    // Heavy snow clouds: slate decks with cold gaps, as in a storm
    let gale = s.snow * smoothstep(0.02, 0.30, s.storm) * (1.0 - daylight.night);
    let sky = clear.lerp(grey, veiled) * Vec3::ONE.lerp(Vec3::new(1.02, 1.12, 1.24), gale)
        // A quiet snowfall comes from a pearl grey sky, that the white ground lights from below
        * lerp(1.0, 1.9, s.snow * (1.0 - gale) * (1.0 - daylight.night));
    // Under a covered sky no ray of light shows in the air: a plain haze is enough, and costs nothing
    // Snow in the air is pale and cold, and in the wind it closes the view
    let cold = Vec3::new(1.02, 1.13, 1.27) * lerp(1.0, 2.6, daylight.night);
    // A storm leaves the ranges in view, blue and dark
    let veil = grey * Vec3::ONE.lerp(Vec3::new(0.30, 0.38, 0.52), thunder) * Vec3::ONE.lerp(cold, s.snow);
    for (_, material) in clouds.iter_mut() {
        material.settings = CloudSettings {
            layer: Vec4::new((lerp(0.4, 0.86, s.cloud.max(mist * 0.9)) + veiled * 0.12) * lerp(1.0, 0.66, daylight.night), (0.0075 + s.storm * 0.006) * (1.0 - 0.96 * smoothstep(0.2, 0.9, mist)), 1500.0 - s.rain * 500.0, lerp(2500.0, 1900.0, overcast) + s.storm * 1800.0),
            drift: Vec4::new(drift.x, drift.y, s.rain.max(s.storm), w.flash * lerp(1_000.0, 3.5, daylight.night)),
            ambient: sky.extend(0.4 * (1.0 - veiled)),
            sun: (radiance.lerp(Vec3::splat(radiance.element_sum() / 3.0) * 0.05, veiled) * lerp(1.0, 0.22, daylight.night)).extend(lerp(lerp(50.0, 17.0, overcast.max(daylight.night)), 10.0, gilded).round()),
            night: Vec4::new(daylight.night, veiled, look.filter * (1.0 - veiled) * (1.0 - daylight.night), (thunder * overcast * (1.0 - daylight.night)).max(gale)),
            mist: spread.extend(gilded),
            haze: veil.extend(overcast * s.rain.max(s.snow) * (1.0 - thunder) * (1.0 - daylight.night)),
        };
    }
    dome.translation = camera.0.translation();

    let (fog, at) = &mut *air;
    // On a fine day too the air takes its share: each range of hills stands a little paler than the one before it
    let fair = (1.0 - overcast) * (1.0 - mist) * (1.0 - daylight.night);
    *haze = Haze(
        veil.lerp(clear * 1.25, fair),
        fair * 0.00034 + mist * 0.0098 * (1.0 - overcast) + overcast * (s.fog * lerp(0.0026, 0.00020, thunder) + s.rain * lerp(0.0014, 0.00014, thunder) + s.storm * 0.00006 + s.snow * (0.0022 + 0.0110 * s.storm)),
        (spread + Vec3::new(1.0, 0.74, 0.46).lerp(Vec3::new(0.62, 0.76, 1.0) * 0.55, w.snow_cover) * 3_200.0 * fair * height.powf(0.35)) / (lux::RAW_SUNLIGHT * through),
    );
    // Only a trace of it in the mist: over hundreds of metres this volume takes away more light than it gives
    let thick = (s.fog * 0.0009 + s.rain * 0.0015 + s.snow * s.snow * 0.006) * (1.0 - smoothstep(0.3, 0.7, overcast));
    let low = smoothstep(0.35, 0.12, daylight.elevation) * (1.0 - daylight.night) * (1.0 - overcast) * 0.0035 * (1.0 - 0.82 * w.snow_cover);
    // Under the crowns the air is damp: the sun draws shafts in it
    let (eye, chase) = *camera;
    let eye = eye.translation();
    let under = woods.map_or(0.0, |mut p| {
        let goal = p.at(&race.world.track, eye.x, eye.z);
        p.depth += (goal - p.depth) * (time.delta_secs() * 2.5).min(1.0);
        p.depth
    });
    // The leaves give their colour to the light of the shade
    let c = ambient.color.to_linear();
    let green = under * (1.0 - daylight.night) * (1.0 - overcast) * (1.0 - w.snow_cover);
    ambient.color = Color::linear_rgb(c.red * lerp(1.0, 0.95, green), c.green, c.blue * lerp(1.0, 0.78, green));
    fog.density_factor = thick + low + under * 0.0018 * (1.0 - 0.93 * w.snow_cover) * (1.0 - overcast) * (1.0 - s.snow * 0.6);
    // Spots of sun keep their edges, though the leaves that draw them are high above the road
    // A wide sun drowns the shadow of a kart in the penumbra of the houses, and blurs the play of the leaves
    // The moon keeps a wide one: on a wet road its shadows would cut black holes in the reflections
    sun.0.soft_shadow_size = Some(lerp(lerp(9.0, 3.0, under), 30.0, daylight.night));
    ambient.brightness *= lerp(1.0, 0.84, green);
    // The other half comes from one side: see `light_shade`
    ambient.brightness *= 0.56;
    // Nothing of the bright mist comes into a tunnel
    ambient.brightness *= 1.0 - 0.55 * mist * chase.tunnel;
    // Nor of the blue of the night: under a vault only the lanterns light the stones
    let vaulted = daylight.night * chase.tunnel;
    let c = ambient.color.to_linear();
    ambient.color = Color::linear_rgb(lerp(c.red, 1.0, vaulted), lerp(c.green, 0.62, vaulted), lerp(c.blue, 0.32, vaulted));
    ambient.brightness *= 1.0 - 0.45 * vaulted;
    fog.scattering_asymmetry = lerp(0.8, 0.42, under);
    // Milk-white in the open, gold under the leaves
    let tint = Vec3::new(6.6, 6.2, 5.2).lerp(Vec3::new(3.0, 3.0, 3.9), w.snow_cover);
    let tint = Vec3::ONE.lerp(tint, under);
    fog.light_tint = Color::linear_rgb(tint.x, tint.y, tint.z);
    // Only the air below the crowns: above them it is all in the sun, and would veil the shafts
    at.scale = Vec3::new(900.0, 60.0, 900.0).lerp(Vec3::new(120.0, 13.0, 120.0), under);
    let away = if fog.density_factor > 0.0006 { 0.0 } else { -50_000.0 };
    at.translation = eye * Vec3::new(1.0, 0.0, 1.0) + Vec3::Y * (lerp(eye.y + 16.0, eye.y + 2.8, under) + away);
}
