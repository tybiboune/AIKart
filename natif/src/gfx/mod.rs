//! Everything that is drawn.

pub mod boards;
pub mod camera;
pub mod country;
pub mod fx;
pub mod kart;
pub mod land;
pub mod lens;
pub mod life;
pub mod masonry;
pub mod materials;
pub mod nursery;
pub mod grove;
pub mod plants;
pub mod powers;
pub mod props;
pub mod road;
pub mod shafts;
pub mod shape;
pub mod glints;
pub mod rock;
pub mod site;
pub mod street;
pub mod sky;
pub mod textures;
pub mod village;
pub mod winter;

use crate::game::{Level, Race};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::DirectionalLightShadowMap;
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::prelude::*;
use materials::*;

/// Textures shared by the materials
#[derive(Resource, Clone)]
pub struct Library {
    pub albedo: Handle<Image>,
    pub surface: Handle<Image>,
    pub noise: Handle<Image>,
    pub cloud_shape: Handle<Image>,
    pub cloud_detail: Handle<Image>,
    pub foliage: Handle<Image>,
    pub foliage_surface: Handle<Image>,
    /// The same leaves in winter
    pub frosted: Handle<Image>,
    pub frosted_surface: Handle<Image>,
    pub bark: Handle<Image>,
    pub bark_surface: Handle<Image>,
    pub mossy: Handle<Image>,
    pub birch: Handle<Image>,
    pub birch_surface: Handle<Image>,
    pub adverts: Handle<Image>,
    pub logo: Handle<Image>,
}
impl FromWorld for Library {
    fn from_world(world: &mut World) -> Self {
        let start = std::time::Instant::now();
        let set = textures::build_all();
        info!("textures computed in {:.2} s", start.elapsed().as_secs_f32());
        let mut images = world.resource_mut::<Assets<Image>>();
        Self {
            albedo: images.add(set.albedo),
            surface: images.add(set.surface),
            noise: images.add(set.noise),
            cloud_shape: images.add(set.cloud_shape),
            cloud_detail: images.add(set.cloud_detail),
            foliage: images.add(set.foliage),
            foliage_surface: images.add(set.foliage_surface),
            frosted: images.add(set.frosted),
            frosted_surface: images.add(set.frosted_surface),
            bark: images.add(set.bark),
            bark_surface: images.add(set.bark_surface),
            mossy: images.add(set.mossy),
            birch: images.add(set.birch),
            birch_surface: images.add(set.birch_surface),
            adverts: images.add(textures::adverts()),
            logo: images.add(textures::logo()),
        }
    }
}

/// The weather as the materials see it
#[derive(Resource, Default)]
pub struct WorldClimate(pub Climate);
/// Rain and snow between the eye and the distance: colour (cd/m2) and density (1/m)
#[derive(Resource, Default)]
pub struct Haze(pub Vec3, pub f32);

pub struct GraphicsPlugin;
impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "shaders/common.wesl");
        bevy::asset::embedded_asset!(app, "shaders/ground.wesl");
        bevy::asset::embedded_asset!(app, "shaders/aura.wesl");
        bevy::asset::embedded_asset!(app, "shaders/building.wesl");
        bevy::asset::embedded_asset!(app, "shaders/road.wesl");
        bevy::asset::embedded_asset!(app, "shaders/clouds.wesl");
        bevy::asset::embedded_asset!(app, "shaders/grass.wesl");
        bevy::asset::embedded_asset!(app, "shaders/particles.wesl");
        bevy::asset::embedded_asset!(app, "shaders/rain.wesl");
        bevy::asset::embedded_asset!(app, "shaders/shaft.wesl");
        bevy::asset::embedded_asset!(app, "shaders/water.wesl");
        bevy::asset::embedded_asset!(app, "shaders/foliage.wesl");
        bevy::asset::embedded_asset!(app, "shaders/lens.wesl");
        app.add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<lens::Lens>::default());
        let shaders = Shaders::default();
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            // A block of meshes that grows exists twice for a moment: small blocks keep that affordable
            let blocks = bevy::render::mesh::allocator::MeshAllocatorSettings {
                slab_allocator_settings: bevy::render::slab_allocator::SlabAllocatorSettings { max_slab_size: 96 << 20, large_threshold: 48 << 20, ..default() },
                ..default()
            };
            render.insert_resource(blocks);
            render.insert_resource(shaders.clone()).add_systems(bevy::render::Render, count_shaders.in_set(bevy::render::RenderSystems::Cleanup));
        }
        app.insert_resource(shaders);
        app.insert_resource(DefaultOpaqueRendererMethod::deferred())
            .insert_resource(ClearColor(Color::BLACK))
            .insert_resource(GlobalAmbientLight::NONE)
            .insert_resource(DirectionalLightShadowMap { size: 4096 })
            .init_resource::<Redress>()
            .init_resource::<WorldClimate>()
            .init_resource::<Haze>()
            .init_resource::<camera::Look>()
            .init_resource::<sky::Daylight>()
            .init_resource::<fx::Effects>()
            .add_plugins((
                MaterialPlugin::<GroundMaterial>::default(),
                MaterialPlugin::<BuildingMaterial>::default(),
                MaterialPlugin::<powers::AuraMaterial>::default(),
                MaterialPlugin::<RoadMaterial>::default(),
                MaterialPlugin::<GrassMaterial>::default(),
                MaterialPlugin::<WaterMaterial>::default(),
                MaterialPlugin::<fx::ParticleMaterial>::default(),
                MaterialPlugin::<fx::RainMaterial>::default(),
                MaterialPlugin::<shafts::ShaftMaterial>::default(),
                MaterialPlugin::<FoliageMaterial>::default(),
                MaterialPlugin::<sky::CloudMaterial>::default(),
            ))
            .add_systems(Update, sky::clear_sky.run_if(|s: Res<crate::capture::Script>| s.off.iter().any(|o| o == "clouds")))
            .add_systems(Update, (spare_reflections, lens::update.after(camera::chase), glints::update.after(camera::chase), shafts::update.after(sky::follow_weather), camera::keep_sky_light.after(sky::follow_weather)))
            .add_systems(Startup, (prepare, camera::spawn, fx::setup).chain())
            .add_systems(
                Update,
                (
                    build_level.run_if(resource_exists::<Race>),
                    redress.run_if(resource_exists_and_changed::<Redress>),
                    (kart::pose, kart::cast, camera::chase, plants::mow, nursery::tend, sky::follow_weather, props::animate, powers::animate, life::animate, village::animate, village::furnish, country::vehicles, country::creatures, fx::update).chain(),
                    (weather_materials::<GroundMaterial>, weather_materials::<RoadMaterial>, weather_materials::<GrassMaterial>, weather_materials::<WaterMaterial>, weather_materials::<FoliageMaterial>, weather_materials::<BuildingMaterial>),
                )
                    .chain()
                    .after(crate::game::advance),
            );
    }
}

/// The player changed vehicle or colour
#[derive(Resource, Default)]
pub struct Redress(pub bool);

fn redress(
    mut commands: Commands,
    mut wanted: ResMut<Redress>,
    race: Res<Race>,
    library: Res<Library>,
    finishes: Res<kart::Finishes>,
    old: Query<Entity, With<kart::KartRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
) {
    if std::mem::take(&mut wanted.0) {
        old.iter().for_each(|e| commands.entity(e).despawn());
        kart::spawn(&mut commands, &race, &library, &finishes, &mut meshes, &mut standard);
    }
}

fn prepare(world: &mut World) {
    world.init_resource::<Library>();
    world.init_resource::<kart::Finishes>();
    world.init_resource::<props::Arsenal>();
    world.init_resource::<powers::Powers>();
}

/// Builds the scenery when a new race replaces the previous one
#[allow(clippy::too_many_arguments)]
fn build_level(
    mut commands: Commands,
    mut race: ResMut<Race>,
    library: Res<Library>,
    finishes: Res<kart::Finishes>,
    old: Query<Entity, With<Level>>,
    (mut built, mut rest): (Local<u32>, Local<u32>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut roads: ResMut<Assets<RoadMaterial>>,
    mut clouds: ResMut<Assets<sky::CloudMaterial>>,
    (mut grass, mut foliage, mut water): (ResMut<Assets<GrassMaterial>>, ResMut<Assets<FoliageMaterial>>, ResMut<Assets<WaterMaterial>>),
    (mut mediums, script, mut buildings, look, mut beams): (ResMut<Assets<ScatteringMedium>>, Res<crate::capture::Script>, ResMut<Assets<BuildingMaterial>>, Res<camera::Look>, ResMut<Assets<shafts::ShaftMaterial>>),
) {
    if *built == race.id {
        return;
    }
    // The graphics card has no room for two sceneries: the old one leaves first, and its memory comes back a few pictures later
    if !old.is_empty() {
        old.iter().for_each(|e| commands.entity(e).despawn());
        commands.remove_resource::<nursery::Nursery>();
        commands.remove_resource::<plants::Lawn>();
        *rest = 4;
        return;
    }
    if *rest > 0 {
        *rest -= 1;
        return;
    }
    *built = race.id;
    let start = std::time::Instant::now();
    let on = |part: &str| !script.off.iter().any(|o| o == part);
    let race = race.bypass_change_detection();
    let site = site::Site::plan(race);
    let masonry = buildings.add(village::building_material(&library));
    let grove = plants::plan(race, &site);
    let woods = grove.passages.clone();
    commands.insert_resource(plants::Passages { list: woods.clone(), depth: 0.0 });
    land::spawn(&mut commands, &race, &grove.canopy, &library, &mut meshes, &mut grounds);
    if on("road") {
        road::spawn(&mut commands, &race, &library, &mut meshes, &mut images, &mut roads, &mut grounds, &mut standard);
    }
    commands.remove_resource::<nursery::Nursery>();
    if on("plants") {
        plants::spawn(&mut commands, &race, &site, grove, &library, &mut meshes, &mut images, &mut foliage, &mut grass, &mut water, &mut grounds);
    }
    if on("props") {
        props::spawn(&mut commands, &race, &mut meshes, &mut standard);
    }
    if on("karts") {
        kart::spawn(&mut commands, &race, &library, &finishes, &mut meshes, &mut standard);
    }
    if on("village") {
        village::spawn(&mut commands, &race, &site, &mut meshes, &masonry);
    }
    commands.remove_resource::<country::Traffic>();
    if on("country") && !race.world.track.arena {
        country::spawn(&mut commands, &race, &site, &mut meshes, &masonry);
    }
    if on("boards") {
        boards::spawn(&mut commands, &race, &site, &library, &mut meshes, &mut standard, &masonry);
    }
    if on("life") {
        life::spawn(&mut commands, &race, &finishes, &mut meshes, &mut standard);
    }
    sky::spawn(&mut commands, &race, &library, &look, &mut mediums, &mut meshes, &mut clouds, &woods);
    if on("shafts") {
        shafts::spawn(&mut commands, &race, &library, &woods, sky::hour(race, &woods).to_sun(), &mut meshes, &mut beams);
    }
    info!("level built in {:.2} s", start.elapsed().as_secs_f32());
}

/// How many shaders are still being compiled, and how many there are. Until the first number has stayed
/// at zero, parts of the picture are missing: the loading screen waits for it.
#[derive(Resource, Clone, Default)]
pub struct Shaders(std::sync::Arc<(std::sync::atomic::AtomicUsize, std::sync::atomic::AtomicUsize)>);
impl Shaders {
    pub fn waiting(&self) -> usize {
        self.0.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn total(&self) -> usize {
        self.0.1.load(std::sync::atomic::Ordering::Relaxed)
    }
}
fn count_shaders(cache: Res<bevy::render::render_resource::PipelineCache>, shaders: Res<Shaders>) {
    let order = std::sync::atomic::Ordering::Relaxed;
    shaders.0.0.store(cache.waiting_pipelines().count(), order);
    shaders.0.1.store(cache.pipelines().count(), order);
}

/// The engine looks for reflections in every pixel, even in grass and sky where it then throws the
/// result away. Its shader is corrected once loaded, so that those pixels cost nothing.
fn spare_reflections(mut shaders: ResMut<Assets<Shader>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    const FROM: &str = "let ssr_specular = evaluate_ssr(R_stochastic, world_position, raymarch_jitter);";
    const TO: &str = "var ssr_specular = vec4(0.0, 0.0, 0.0, 1.0);\n    if (fade > 0.001) { ssr_specular = evaluate_ssr(R_stochastic, world_position, raymarch_jitter); }";
    let Some((id, path, text)) = shaders.iter().find_map(|(id, s)| match &s.source {
        bevy::shader::Source::Wesl(text) if s.path.ends_with("bevy_pbr/ssr.wesl") => Some((id, s.path.clone(), text.to_string())),
        _ => None,
    }) else {
        return;
    };
    *done = true;
    if text.contains(FROM) {
        let _ = shaders.insert(id, Shader::from_wesl(text.replace(FROM, TO), path));
        info!("reflections: useless pixels are skipped");
    } else {
        warn!("reflections: the shader of the engine has changed, it is used as it is");
    }
}
