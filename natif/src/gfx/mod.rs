//! Everything that is drawn.

pub mod boards;
pub mod bounce;
pub mod camera;
pub mod coast;
pub mod contact;
pub mod willow;
pub mod greens;
pub mod lake;
pub mod country;
mod dapple;
pub mod feet;
pub mod fx;
pub mod kart;
pub mod land;
pub mod lens;
pub mod loose;
pub mod life;
pub mod folk;
pub mod market;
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
pub mod air;
pub mod glints;
pub mod gorge;
pub mod rock;
pub mod season;
pub mod sight;
pub mod site;
pub mod street;
pub mod sky;
pub mod textures;
pub mod tunnel;
pub mod village;
pub mod winter;

use crate::game::{Level, Race};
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
    /// Shadows of closeness on the ground of the circuit, filled when it is laid
    pub contact: Handle<Image>,
    /// Light sent back by the sunlit walls and rocks of the circuit, filled at the same time
    pub bounce: Handle<Image>,
    pub cloud_shape: Handle<Image>,
    pub cloud_detail: Handle<Image>,
    pub foliage: Handle<Image>,
    pub foliage_surface: Handle<Image>,
    /// The same leaves in winter
    pub frosted: Handle<Image>,
    pub frosted_surface: Handle<Image>,
    pub south: Handle<Image>,
    pub south_surface: Handle<Image>,
    pub floor: Handle<Image>,
    pub floor_surface: Handle<Image>,
    pub flowers: Handle<Image>,
    pub flowers_surface: Handle<Image>,
    pub skirt: Handle<Image>,
    pub skirt_surface: Handle<Image>,
    pub walls: Handle<Image>,
    pub walls_surface: Handle<Image>,
    pub hanging: Handle<Image>,
    pub autumn: Handle<Image>,
    pub autumn_surface: Handle<Image>,
    pub provence: Handle<Image>,
    pub provence_surface: Handle<Image>,
    pub crops: Handle<Image>,
    pub crops_surface: Handle<Image>,
    pub alpine: Handle<Image>,
    pub alpine_surface: Handle<Image>,
    pub animals: Handle<Image>,
    pub animals_surface: Handle<Image>,
    pub dead_leaves: Handle<Image>,
    pub dead_leaves_surface: Handle<Image>,
    pub fronts: Handle<Image>,
    pub fronts_surface: Handle<Image>,
    pub market: Handle<Image>,
    pub market_surface: Handle<Image>,
    pub linen: Handle<Image>,
    pub linen_surface: Handle<Image>,
    pub pine: Handle<Image>,
    pub pine_surface: Handle<Image>,
    pub fir: Handle<Image>,
    pub fir_surface: Handle<Image>,
    pub bark: Handle<Image>,
    pub beech: Handle<Image>,
    pub beech_surface: Handle<Image>,
    pub dead_wood: Handle<Image>,
    pub dead_wood_surface: Handle<Image>,
    pub firs: Handle<Image>,
    pub firs_surface: Handle<Image>,
    pub white_firs: Handle<Image>,
    pub white_firs_surface: Handle<Image>,
    pub plane: Handle<Image>,
    pub plane_surface: Handle<Image>,
    pub signs: Handle<Image>,
    pub signs_surface: Handle<Image>,
    pub veils: Handle<Image>,
    pub foam: Handle<Image>,
    pub bark_surface: Handle<Image>,
    pub mossy: Handle<Image>,
    pub birch: Handle<Image>,
    pub birch_surface: Handle<Image>,
    pub adverts: Handle<Image>,
    pub logo: Handle<Image>,
    pub heaps: Handle<Image>,
    pub fall: Handle<Image>,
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
            contact: images.add(contact::blank()),
            bounce: images.add(bounce::blank()),
            cloud_shape: images.add(set.cloud_shape),
            cloud_detail: images.add(set.cloud_detail),
            foliage: images.add(set.foliage),
            foliage_surface: images.add(set.foliage_surface),
            frosted: images.add(set.frosted),
            frosted_surface: images.add(set.frosted_surface),
            south: images.add(set.south),
            south_surface: images.add(set.south_surface),
            floor: images.add(set.floor),
            floor_surface: images.add(set.floor_surface),
            flowers: images.add(set.flowers),
            flowers_surface: images.add(set.flowers_surface),
            skirt: images.add(set.skirt),
            skirt_surface: images.add(set.skirt_surface),
            walls: images.add(set.walls),
            walls_surface: images.add(set.walls_surface),
            hanging: images.add(textures::plate_color(include_bytes!("../../art/textures/planche-lianes.png"))),
            autumn: images.add(set.autumn),
            autumn_surface: images.add(set.autumn_surface),
            provence: images.add(set.provence),
            provence_surface: images.add(set.provence_surface),
            crops: images.add(set.crops),
            crops_surface: images.add(set.crops_surface),
            alpine: images.add(set.alpine),
            alpine_surface: images.add(set.alpine_surface),
            animals: images.add(set.animals),
            animals_surface: images.add(set.animals_surface),
            dead_leaves: images.add(set.dead_leaves),
            dead_leaves_surface: images.add(set.dead_leaves_surface),
            fronts: images.add(set.fronts),
            fronts_surface: images.add(set.fronts_surface),
            market: images.add(set.market),
            market_surface: images.add(set.market_surface),
            linen: images.add(set.linen),
            linen_surface: images.add(set.linen_surface),
            pine: images.add(set.pine),
            pine_surface: images.add(set.pine_surface),
            fir: images.add(set.fir),
            fir_surface: images.add(set.fir_surface),
            bark: images.add(set.bark),
            beech: images.add(set.beech),
            beech_surface: images.add(set.beech_surface),
            dead_wood: images.add(set.dead_wood),
            dead_wood_surface: images.add(set.dead_wood_surface),
            firs: images.add(set.firs),
            firs_surface: images.add(set.firs_surface),
            white_firs: images.add(set.white_firs),
            white_firs_surface: images.add(set.white_firs_surface),
            plane: images.add(set.plane),
            plane_surface: images.add(set.plane_surface),
            signs: images.add(set.signs),
            signs_surface: images.add(set.signs_surface),
            veils: images.add(textures::veils()),
            foam: images.add(textures::foam()),
            bark_surface: images.add(set.bark_surface),
            mossy: images.add(set.mossy),
            birch: images.add(set.birch),
            birch_surface: images.add(set.birch_surface),
            adverts: images.add(textures::adverts()),
            logo: images.add(textures::logo()),
            heaps: images.add(textures::heaps()),
            fall: images.add(textures::fall()),
        }
    }
}

/// The weather as the materials see it
#[derive(Resource, Default)]
pub struct WorldClimate(pub Climate);
/// Rain and snow between the eye and the distance: colour (cd/m2) and density (1/m)
#[derive(Resource, Default)]
pub struct Haze(pub Vec3, pub f32, /** glow around the sun, as a part of its light */ pub Vec3);

pub struct GraphicsPlugin;
impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "shaders/common.wesl");
        // Takes the place of the anti-aliasing of the engine, before the engine reads it
        app.world().resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>().insert_asset(
            "smoothing.wesl".into(),
            std::path::Path::new("bevy_anti_alias/taa/taa.wesl"),
            include_bytes!("shaders/smoothing.wesl").as_slice(),
        );
        // In the same way, its lighting and its sky: they learn that the second light is that of the sky
        for (path, bytes) in [
            ("bevy_pbr/render/pbr_functions.wesl", include_bytes!("shaders/lighting.wesl").as_slice()),
            ("bevy_pbr/atmosphere/functions.wesl", include_bytes!("shaders/atmosphere.wesl").as_slice()),
        ] {
            app.world().resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>().insert_asset(path.into(), std::path::Path::new(path), bytes);
        }
        bevy::asset::embedded_asset!(app, "shaders/ground.wesl");
        bevy::asset::embedded_asset!(app, "shaders/air.wesl");
        bevy::asset::embedded_asset!(app, "shaders/aura.wesl");
        bevy::asset::embedded_asset!(app, "shaders/building.wesl");
        bevy::asset::embedded_asset!(app, "shaders/car.wesl");
        bevy::asset::embedded_asset!(app, "shaders/road.wesl");
        bevy::asset::embedded_asset!(app, "shaders/clouds.wesl");
        bevy::asset::embedded_asset!(app, "shaders/grass.wesl");
        bevy::asset::embedded_asset!(app, "shaders/particles.wesl");
        bevy::asset::embedded_asset!(app, "shaders/rain.wesl");
        bevy::asset::embedded_asset!(app, "shaders/shaft.wesl");
        bevy::asset::embedded_asset!(app, "shaders/fall.wesl");
        bevy::asset::embedded_asset!(app, "shaders/water.wesl");
        bevy::asset::embedded_asset!(app, "shaders/foliage.wesl");
        bevy::asset::embedded_asset!(app, "shaders/lens.wesl");
        bevy::asset::embedded_asset!(app, "shaders/print.wesl");
        // While pictures are being judged, the shaders are read from this folder instead: no build is needed to try one
        if app.world().resource::<crate::capture::Script>().folder.is_some()
            && let Ok(folder) = std::env::var("AIKART_SHADERS")
        {
            let registry = app.world().resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>();
            for file in std::fs::read_dir(folder).expect("folder of shaders").flatten() {
                let (path, name) = (file.path(), file.file_name());
                let Ok(text) = std::fs::read(&path) else { continue };
                let place = if name == "smoothing.wesl" { "bevy_anti_alias/taa/taa.wesl".into() } else { std::path::Path::new("aikart/gfx/shaders").join(name) };
                registry.insert_asset(path, &place, text);
            }
        }
        app.add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<lens::Lens>::default());
        app.add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<lens::Print>::default());
        let shaders = Shaders::default();
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            // A block of meshes that grows exists twice for a moment: small blocks keep that affordable
            let blocks = bevy::render::mesh::allocator::MeshAllocatorSettings {
                slab_allocator_settings: bevy::render::slab_allocator::SlabAllocatorSettings { min_slab_size: 24 << 20, max_slab_size: 96 << 20, large_threshold: 48 << 20, growth_factor: 4.0 },
                ..default()
            };
            render.insert_resource(blocks);
            render.insert_resource(shaders.clone()).add_systems(bevy::render::Render, count_shaders.in_set(bevy::render::RenderSystems::Cleanup));
        }
        app.insert_resource(shaders).init_resource::<Scenery>();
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
                MaterialPlugin::<CarMaterial>::default(),
                MaterialPlugin::<powers::AuraMaterial>::default(),
                MaterialPlugin::<RoadMaterial>::default(),
                MaterialPlugin::<GrassMaterial>::default(),
                MaterialPlugin::<WaterMaterial>::default(),
                MaterialPlugin::<fx::ParticleMaterial>::default(),
                MaterialPlugin::<fx::RainMaterial>::default(),
                (MaterialPlugin::<shafts::ShaftMaterial>::default(), MaterialPlugin::<gorge::FallMaterial>::default(), MaterialPlugin::<air::AirMaterial>::default()),
                MaterialPlugin::<FoliageMaterial>::default(),
                MaterialPlugin::<sky::CloudMaterial>::default(),
            ))
            .add_systems(Update, sky::clear_sky.run_if(|s: Res<crate::capture::Script>| s.off.iter().any(|o| o == "clouds")))
            .add_systems(Update, (spare_reflections, lens::update.after(camera::chase), lens::develop.after(camera::chase), glints::update.after(camera::chase), (shafts::update, air::update, sky::light_shade).after(sky::follow_weather), air::halos, (season::fly, season::flutter).after(camera::chase), sky::sort_shadows, camera::keep_sky_light.after(sky::follow_weather), land::veil_summits.after(sky::follow_weather)))
            .add_systems(Startup, (prepare, camera::spawn, fx::setup).chain())
            .add_systems(
                Update,
                (
                    build_level.run_if(resource_exists::<Race>).run_if(|mut pictures: Local<u32>| { *pictures += 1; *pictures > 4 }),
                    trickle,
                    redress.run_if(resource_exists_and_changed::<Redress>),
                    ((kart::pose, kart::dull).chain(), (kart::cast, kart::bounce).chain(), camera::chase, plants::mow, nursery::tend, sky::follow_weather, (props::animate, loose::animate), powers::animate, life::animate, village::animate, village::furnish, country::vehicles, country::creatures, coast::rock, fx::update).chain(),
                    (weather_materials::<GroundMaterial>, weather_materials::<RoadMaterial>, weather_materials::<GrassMaterial>, weather_materials::<WaterMaterial>, weather_materials::<FoliageMaterial>, weather_materials::<BuildingMaterial>, weather_materials::<CarMaterial>),
                )
                    .chain()
                    .after(crate::game::advance),
            );
    }
}

/// How far the scenery has come: the race it was built for, and the meshes the card has yet to receive
#[derive(Resource, Default)]
pub struct Scenery {
    pub built: u32,
    pub waiting: usize,
}

/// Set when a circuit has just been built
#[derive(Resource)]
struct Fresh;

/// What is sent to the card passes through its memory twice: a little in each picture, never a whole circuit at once.
/// The meshes of a new circuit wait here, and their objects receive them in small lots
fn trickle(
    mut commands: Commands,
    fresh: Option<Res<Fresh>>,
    mut waiting: Local<std::collections::HashMap<AssetId<Mesh>, (Mesh, Vec<(Entity, Mesh3d)>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    holders: Query<(Entity, &Mesh3d), With<Level>>,
    race: Option<Res<Race>>,
    mut scenery: ResMut<Scenery>,
    solid: Query<(&Mesh3d, &Transform, Option<&ChildOf>, Option<&MeshMaterial3d<GroundMaterial>>, Has<MeshMaterial3d<BuildingMaterial>>), (Or<(With<MeshMaterial3d<BuildingMaterial>>, With<MeshMaterial3d<GroundMaterial>>, With<MeshMaterial3d<FoliageMaterial>>)>, Without<bevy::light::NotShadowCaster>, Without<loose::Loose>)>,
    places: Query<&Transform>,
    (library, mut images, grounds): (Res<Library>, ResMut<Assets<Image>>, Res<Assets<GroundMaterial>>),
    (daylight, look, script): (Res<sky::Daylight>, Res<camera::Look>, Res<crate::capture::Script>),
) {
    if fresh.is_some() {
        if let Some(race) = &race {
            let start = std::time::Instant::now();
            let placed = |at: &Transform, parent: Option<&ChildOf>| parent.and_then(|p| places.get(p.parent()).ok()).map_or(*at, |p| *p * *at).compute_affine();
            let pieces: Vec<_> = solid.iter().map(|(mesh, at, parent, ..)| (placed(at, parent), mesh.0.id())).collect();
            let map = contact::bake(&race.world.track, &race.world.terrain, &pieces, &meshes);
            let _ = images.insert(library.contact.id(), map);
            info!("shadows of closeness: {} pieces in {:.2} s", pieces.len(), start.elapsed().as_secs_f32());
            let start = std::time::Instant::now();
            let map = if script.off.iter().any(|o| o == "bounce") { bounce::blank() } else {
                let tones = |m: &GroundMaterial| {
                    let s = &m.extension.settings;
                    let mut all = s.layers.to_array().map(bounce::tone);
                    all[3] *= s.rock.truncate();
                    all
                };
                // Leaves let the light through: only what is built and what is laid sends it back
                let hard: Vec<_> = solid
                    .iter()
                    .filter_map(|(mesh, at, parent, ground, built)| {
                        let matter = match ground {
                            Some(m) => bounce::Matter::Laid(tones(grounds.get(&m.0)?)),
                            None if built => bounce::Matter::Built,
                            None => return None,
                        };
                        Some((placed(at, parent), mesh.0.id(), matter))
                    })
                    .collect();
                let snow = race.world.weather.snow_cover;
                let land = tones(&land::country_material(race, &library)).map(|c| c.lerp(Vec3::new(0.80, 0.83, 0.88), snow));
                let sun = bounce::Sunshine { to: daylight.to_sun(), light: daylight.sunlight(look.air) };
                bounce::bake(&race.world.track, &race.world.terrain, &hard, land, sun, &meshes)
            };
            let _ = images.insert(library.bounce.id(), map);
            info!("light sent back: {:.2} s", start.elapsed().as_secs_f32());
        }
        commands.remove_resource::<Fresh>();
        waiting.clear();
        scenery.built = race.map_or(0, |r| r.id);
        for (entity, mesh) in &holders {
            let id = mesh.0.id();
            if !waiting.contains_key(&id) {
                let Some(taken) = meshes.remove(id) else { continue };
                waiting.insert(id, (taken, vec![]));
            }
            waiting.get_mut(&id).unwrap().1.push((entity, mesh.clone()));
            commands.entity(entity).remove::<Mesh3d>();
        }
    }
    let mut sent = 0;
    while sent < 48 << 20 {
        let Some(id) = waiting.keys().next().copied() else { break };
        let (mesh, to) = waiting.remove(&id).unwrap();
        sent += mesh.get_vertex_buffer_size() + mesh.indices().map_or(0, |i| i.len() * 4);
        let _ = meshes.insert(id, mesh);
        for (entity, handle) in to {
            if let Ok(mut e) = commands.get_entity(entity) {
                e.try_insert(handle);
            }
        }
    }
    if scenery.waiting != waiting.len() {
        scenery.waiting = waiting.len();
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
    (finishes, shine): (Res<kart::Finishes>, Res<Shine>),
    old: Query<Entity, With<kart::KartRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
) {
    if std::mem::take(&mut wanted.0) {
        old.iter().for_each(|e| commands.entity(e).despawn());
        kart::spawn(&mut commands, &race, &library, &finishes, &shine, &mut meshes, &mut standard);
    }
}

fn prepare(world: &mut World) {
    world.init_resource::<Library>();
    world.init_resource::<kart::Finishes>();
    world.init_resource::<Shine>();
    world.init_resource::<props::Arsenal>();
    world.init_resource::<powers::Powers>();
}

/// Builds the scenery when a new race replaces the previous one
#[allow(clippy::too_many_arguments)]
fn build_level(
    mut commands: Commands,
    mut race: ResMut<Race>,
    library: Res<Library>,
    (finishes, shine): (Res<kart::Finishes>, Res<Shine>),
    old: Query<Entity, With<Level>>,
    (mut built, mut rest): (Local<u32>, Local<u32>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut roads: ResMut<Assets<RoadMaterial>>,
    mut clouds: ResMut<Assets<sky::CloudMaterial>>,
    (mut grass, mut foliage, mut water): (ResMut<Assets<GrassMaterial>>, ResMut<Assets<FoliageMaterial>>, ResMut<Assets<WaterMaterial>>),
    (script, mut buildings, mut beams, mut falls, mut airs): (Res<crate::capture::Script>, ResMut<Assets<BuildingMaterial>>, ResMut<Assets<shafts::ShaftMaterial>>, ResMut<Assets<gorge::FallMaterial>>, ResMut<Assets<air::AirMaterial>>),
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
    let sight = sight::Sight::new(&race.world.track, &race.world.terrain);
    let mut site = site::Site::plan(race, &sight);
    let folk = folk::plan(race, &sight, &mut site);
    let masonry = buildings.add(village::building_material(&library));
    let grove = plants::plan(race, &site, &sight);
    let woods = grove.passages.clone();
    commands.insert_resource(plants::Passages { list: woods.clone(), depth: 0.0 });
    land::spawn(&mut commands, &race, &grove.floor, &library, &mut meshes, &mut grounds);
    land::summits(&mut commands, &race, &mut meshes, &mut images, &mut standard);
    if on("road") {
        road::spawn(&mut commands, &race, &library, &mut meshes, &mut images, &mut roads, &mut grounds, &mut standard, &masonry);
    }
    commands.remove_resource::<nursery::Nursery>();
    if on("plants") {
        season::floors(&mut commands, &race, &grove.fields, &library, &mut meshes, &mut grounds);
        season::spawn(&mut commands, &race, &sight, &grove.fields, &library, &mut meshes, &mut images, &mut foliage);
        greens::spawn(&mut commands, &race, &site, &sight, &library, &mut meshes, &mut images, &mut foliage);
        willow::spawn(&mut commands, &race, &sight, &library, &mut meshes, &mut images, &mut foliage);
        plants::spawn(&mut commands, &race, &site, grove, &library, &mut meshes, &mut images, &mut foliage, &mut grass, &mut water, &mut grounds);
    }
    if on("props") {
        props::spawn(&mut commands, &race, &shine, &mut meshes, &mut standard);
    }
    if on("loose") {
        loose::spawn(&mut commands, &race, &mut meshes, &masonry);
    }
    if on("karts") {
        kart::spawn(&mut commands, &race, &library, &finishes, &shine, &mut meshes, &mut standard);
    }
    if on("village") {
        village::spawn(&mut commands, &race, &site, &mut meshes, &masonry);
        market::spawn(&mut commands, &race, &site, &library, &mut meshes, &mut foliage);
    }
    if on("folk") {
        folk::spawn(&mut commands, &race, folk, &site, &library, &mut meshes, &mut images, &mut foliage, &mut standard);
    }
    if on("coast") {
        coast::spawn(&mut commands, &race, &site.clear, &mut meshes, &masonry);
        lake::spawn(&mut commands, &race, &site.clear, &mut meshes, &masonry);
    }
    if on("gorge") && let Some((_, built)) = &site.gorge {
        gorge::spawn(&mut commands, &race, built, &library, &mut meshes, &mut grounds, &mut falls, &masonry);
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
    sky::spawn(&mut commands, &race, &library, &mut meshes, &mut clouds, &woods);
    if on("shafts") {
        let gaps = site.gorge.as_ref().map_or(vec![], |(g, _)| g.beams());
        shafts::spawn(&mut commands, &race, &library, &woods, &gaps, sky::hour(race, &woods).to_sun(), &mut meshes, &mut beams);
    }
    if on("dapple") {
        dapple::spawn(&mut commands, &race, sky::hour(race, &woods).to_sun(), &mut meshes, &mut standard);
    }
    if on("mist") {
        air::mist(&mut commands, &race, &library, sky::hour(race, &woods).to_sun(), &mut meshes, &mut airs);
    }
    commands.insert_resource(Fresh);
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
