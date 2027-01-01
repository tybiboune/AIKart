//! The game's own materials, all extensions of the engine's physically based one.

use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct Climate {
    /// x: wetness, y: snow cover, z: puddle level, w: rain falling now
    pub ground: Vec4,
    /// xy: wind, z: gust phase, w: night 0..1
    pub wind: Vec4,
    /// xyz: towards the sun, w: how much of it comes through the clouds
    pub sun: Vec4,
    /// x: autumn, y: dry country of the south, z: one over the size of the land, in metres
    pub season: Vec4,
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct GroundSettings {
    pub climate: Climate,
    pub layers: UVec4,
    pub scale: Vec4,
    pub options: Vec4,
    /// Tint of the bare rock
    pub rock: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Ground {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    pub albedo: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    pub surface: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    pub noise: Handle<Image>,
    #[uniform(105)]
    pub settings: GroundSettings,
    /// What the things around take away from the sky, see contact.rs
    #[texture(106)]
    #[sampler(107)]
    pub contact: Handle<Image>,
    /// Light sent back by what stands around, see bounce.rs
    #[texture(108, dimension = "3d")]
    pub bounce: Handle<Image>,
}
impl MaterialExtension for Ground {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/ground.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/ground.wesl".into()
    }
}
pub type GroundMaterial = ExtendedMaterial<StandardMaterial, Ground>;

/// Lamps that the wet ground can mirror at the same time
pub const GLINTS: usize = 64;

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct RoadSettings {
    pub climate: Climate,
    /// x: width, y: length, z: arena, w: share of the width taken by a kerb
    pub shape: Vec4,
    /// rgb: light bouncing between the walls of a tunnel (cd/m2)
    pub bounce: Vec4,
    /// Two for each lamp: place and radius, then intensity (cd)
    pub glints: [Vec4; GLINTS * 2],
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Road {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    pub albedo: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    pub surface: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    pub noise: Handle<Image>,
    #[uniform(105)]
    pub settings: RoadSettings,
    /// What the things around take away from the sky, see contact.rs
    #[texture(108)]
    #[sampler(109)]
    pub contact: Handle<Image>,
    /// Light sent back by what stands around, see bounce.rs
    #[texture(110, dimension = "3d")]
    pub bounce: Handle<Image>,
    #[texture(106)]
    #[sampler(107)]
    pub puddles: Handle<Image>,
}
impl MaterialExtension for Road {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/road.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/road.wesl".into()
    }
}
pub type RoadMaterial = ExtendedMaterial<StandardMaterial, Road>;

/// Materials that react to the weather
pub trait Weathered {
    fn climate(&mut self) -> &mut Climate;
}
impl Weathered for GroundMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}
impl Weathered for RoadMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}

/// Copies the weather into every material of a kind, only when it has visibly changed
pub fn weather_materials<M: Asset + Weathered>(climate: Res<super::WorldClimate>, mut materials: ResMut<Assets<M>>, mut last: Local<Climate>) {
    // Each material written to makes the engine sort, measure and send again everything that wears it:
    // nothing that changes with every picture may go through here (shaders have their own clock)
    let now = climate.0;
    let moved = (now.sun - last.sun).abs().max_element() > 0.004 || now.season != last.season || (now.ground - last.ground).abs().max_element() > 0.002 || (now.wind - last.wind).abs().max_element() > 0.01;
    if !moved && !materials.is_added() {
        return;
    }
    *last = now;
    for (_, material) in materials.iter_mut() {
        *material.climate() = now;
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct GrassSettings {
    pub climate: Climate,
    pub land: Vec4,
    pub karts: [Vec4; 8],
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Grass {
    #[texture(100, filterable = false, visibility(vertex))]
    pub heights: Handle<Image>,
    #[texture(102, visibility(vertex))]
    #[sampler(101, visibility(vertex))]
    pub growth: Handle<Image>,
    #[texture(103, visibility(vertex))]
    #[sampler(104, visibility(vertex))]
    pub noise: Handle<Image>,
    #[uniform(105, visibility(vertex, fragment))]
    pub settings: GrassSettings,
    /// What the things around take away from the sky, see contact.rs
    #[texture(106)]
    #[sampler(107)]
    pub contact: Handle<Image>,
}
const GRASS: &str = "embedded://aikart/gfx/shaders/grass.wesl";
impl MaterialExtension for Grass {
    fn vertex_shader() -> ShaderRef {
        GRASS.into()
    }
    fn fragment_shader() -> ShaderRef {
        GRASS.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        GRASS.into()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        GRASS.into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        GRASS.into()
    }
}
pub type GrassMaterial = ExtendedMaterial<StandardMaterial, Grass>;
impl Weathered for GrassMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct FoliageSettings {
    pub climate: Climate,
    pub tint: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Foliage {
    #[texture(100)]
    #[sampler(101)]
    pub color: Handle<Image>,
    #[texture(102)]
    pub surface: Handle<Image>,
    #[uniform(103, visibility(vertex, fragment))]
    pub settings: FoliageSettings,
    /// Bark under moss. Leaves do not use it.
    #[texture(104)]
    pub mossy: Handle<Image>,
}
const FOLIAGE: &str = "embedded://aikart/gfx/shaders/foliage.wesl";
impl MaterialExtension for Foliage {
    fn vertex_shader() -> ShaderRef {
        FOLIAGE.into()
    }
    fn fragment_shader() -> ShaderRef {
        FOLIAGE.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        FOLIAGE.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        FOLIAGE.into()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        FOLIAGE.into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        FOLIAGE.into()
    }
}
pub type FoliageMaterial = ExtendedMaterial<StandardMaterial, Foliage>;
impl Weathered for FoliageMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct CarSettings {
    pub climate: Climate,
    /// x: 0 lacquer, 1 chrome, 2 gold, 3 glass, 4 rubber and matt parts; y: 1 under a vault; z: light the gold gives by itself (cd/m2)
    pub options: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Car {
    #[texture(103)]
    #[sampler(104)]
    pub noise: Handle<Image>,
    #[uniform(105)]
    pub settings: CarSettings,
}
impl MaterialExtension for Car {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/car.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/car.wesl".into()
    }
}
pub type CarMaterial = ExtendedMaterial<StandardMaterial, Car>;
impl Weathered for CarMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}
/// What shines on the vehicles, and the gold of the coins
#[derive(Resource)]
pub struct Shine {
    pub lacquer: Handle<CarMaterial>,
    pub chrome: Handle<CarMaterial>,
    pub gold: Handle<CarMaterial>,
    pub glass: Handle<CarMaterial>,
    pub rubber: Handle<CarMaterial>,
}
impl FromWorld for Shine {
    fn from_world(world: &mut World) -> Self {
        let noise = world.resource::<super::Library>().noise.clone();
        let mut materials = world.resource_mut::<Assets<CarMaterial>>();
        let mut kind = |x: f32| {
            let base = if x == 3.0 { StandardMaterial { alpha_mode: AlphaMode::Blend, ..default() } } else { StandardMaterial::default() };
            materials.add(CarMaterial { base, extension: Car { noise: noise.clone(), settings: CarSettings { climate: Climate::default(), options: Vec4::new(x, 0.0, 0.0, 0.0) } } })
        };
        Self { lacquer: kind(0.0), chrome: kind(1.0), gold: kind(2.0), glass: kind(3.0), rubber: kind(4.0) }
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct WaterSettings {
    pub climate: Climate,
    pub land: Vec4,
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Water {
    #[texture(100, filterable = false)]
    pub heights: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    pub noise: Handle<Image>,
    #[uniform(105)]
    pub settings: WaterSettings,
}
impl MaterialExtension for Water {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/water.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/water.wesl".into()
    }
}
pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;
impl Weathered for WaterMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct BuildingSettings {
    pub climate: Climate,
    pub options: Vec4,
    /// Same as those of the road
    pub glints: [Vec4; GLINTS * 2],
}
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct Building {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    pub albedo: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    pub surface: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    pub noise: Handle<Image>,
    #[uniform(105)]
    pub settings: BuildingSettings,
    /// What the things around take away from the sky, see contact.rs
    #[texture(106)]
    #[sampler(107)]
    pub contact: Handle<Image>,
    /// Light sent back by what stands around, see bounce.rs
    #[texture(108, dimension = "3d")]
    pub bounce: Handle<Image>,
}
impl MaterialExtension for Building {
    fn fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/building.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://aikart/gfx/shaders/building.wesl".into()
    }
}
pub type BuildingMaterial = ExtendedMaterial<StandardMaterial, Building>;
impl Weathered for BuildingMaterial {
    fn climate(&mut self) -> &mut Climate {
        &mut self.extension.settings.climate
    }
}
