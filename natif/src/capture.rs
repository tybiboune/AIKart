//! Automatic screenshots and timings, to judge the picture without playing:
//! `aikart --capture folder --level 1 --weather Pluie --at 12,25,40`
//! or, for a whole series in one go, `aikart --capture folder --tour list.txt`: one picture per line, its name then the
//! same options. Textures and shaders are then prepared only once.

use crate::game::{config, daylight, circuit, Race, View};
use aikart_sim::ai::{Driver, PERSONALITIES};
use aikart_sim::rng::Rng;
use aikart_sim::weather::scenario_named;
use aikart_sim::world::{Controls, STEP};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};

#[derive(Resource, Clone, Debug)]
pub struct Script {
    pub folder: Option<String>,
    pub level: u32,
    pub seed: u32,
    pub weather: Option<String>,
    pub night: bool,
    pub elevation: Option<f32>,
    pub times: Vec<f32>,
    pub kart: usize,
    pub distance: f32,
    /// Free camera: position then target
    /// Fixed views, one picture each (`x,y,z,tx,ty,tz/x,y,...`)
    pub eyes: Vec<[f32; 6]>,
    pub name: String,
    /// Waits for a moment of the race: derapage, figure, turbo, aspiration
    pub when: Option<String>,
    /// Screen of the interface to show: menu, course, pause, resultats, chargement
    pub ui: Option<String>,
    /// Shield, magnet and rain cloud put on the karts
    pub power: bool,
    /// Battle in the arena instead of a race
    pub battle: bool,
    /// Time trial instead of a race
    pub trial: bool,
    /// Settings of the picture to compare, one shot each (`curve,darker,saturation,contrast,warmth,air,filter,fill/...`)
    pub looks: Vec<[f32; 8]>,
    /// Seconds of racing drawn as fast as the computer can, to time the pictures with a real clock (0: no timing)
    pub pace: f32,
    /// Effects to switch off, to find a fault or to measure what each one costs
    pub off: Vec<String>,
}
impl Script {
    pub fn from_args() -> Self {
        Self::parse(&std::env::args().collect::<Vec<String>>())
    }
    fn parse(args: &[String]) -> Self {
        let get = |key: &str| args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).cloned();
        let numbers = |s: String| s.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<f32>>();
        Self {
            folder: get("--capture"),
            level: get("--level").and_then(|s| s.parse().ok()).unwrap_or(1),
            seed: get("--seed").and_then(|s| s.parse().ok()).unwrap_or(1),
            weather: get("--weather"),
            night: args.iter().any(|a| a == "--night"),
            elevation: get("--sun").and_then(|s| s.parse().ok()),
            times: get("--at").map(numbers).unwrap_or(vec![8.0]),
            kart: get("--kart").and_then(|s| s.parse().ok()).unwrap_or(0),
            distance: get("--distance").and_then(|s| s.parse().ok()).unwrap_or(5.0),
            eyes: get("--eye").map(|s| s.split('/').filter_map(|v| numbers(v.into()).try_into().ok()).collect()).unwrap_or_default(),
            looks: get("--look").map(|s| s.split('/').filter_map(|v| numbers(v.into()).try_into().ok()).collect()).unwrap_or_default(),
            ui: get("--ui"),
            when: get("--when"),
            power: args.iter().any(|a| a == "--power"),
            battle: args.iter().any(|a| a == "--battle"),
            trial: args.iter().any(|a| a == "--trial"),
            pace: get("--pace").and_then(|s| s.parse().ok()).unwrap_or(0.0),
            name: get("--name").unwrap_or("vue".into()),
            off: get("--off").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default(),
        }
    }
    /// The same scenery can serve for both
    fn same_place(&self, other: &Script) -> bool {
        let place = |s: &Script| (s.level, s.seed, s.weather.clone(), s.night, s.elevation.map(f32::to_bits), s.battle, s.trial, s.off.clone());
        place(self) == place(other)
    }
    pub fn race(&self, id: u32) -> Race {
        let mut c = config(self.level, self.seed);
        if let Some(name) = &self.weather.as_ref().map(|w| w.replace("_", " ")) {
            c.weather = scenario_named(name).or(c.weather);
        }
        c.night = self.night;
        if self.when.is_some() {
            // A skilled driver drifts, tucks in behind the others and does figures
            c.skill = 1.7;
        }
        if self.battle {
            c.mode = aikart_sim::world::Mode::Battle;
            c.level = aikart_sim::track::LevelSpec { number: 1, kind: aikart_sim::track::LevelKind::Arena, seed: self.seed, style: None };
        }
        if self.trial {
            c.mode = aikart_sim::world::Mode::TimeTrial;
        }
        let (_, elevation, azimuth) = circuit(self.level);
        let mut race = Race::new(id, c, daylight(self.elevation.unwrap_or(elevation), azimuth, self.night));
        // Two versions of the game are compared on the same instant of the same race
        race.world.replay(self.seed ^ 0x51ce);
        race
    }
}

/// The pictures still to take, the next one last
#[derive(Resource, Default)]
pub struct Tour(Vec<Script>);
impl Tour {
    /// The first picture of the list given by `--tour`, and the others
    pub fn from_args() -> Option<(Script, Tour)> {
        let args: Vec<String> = std::env::args().collect();
        let after = |key: &str| args.iter().position(|a| a == key).and_then(|i| args.get(i + 1));
        let (folder, list) = (after("--capture")?, std::fs::read_to_string(after("--tour")?).ok()?);
        let mut stops: Vec<Script> = list
            .lines()
            .filter_map(|line| {
                let mut words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
                words.first()?;
                words.insert(0, "--name".into());
                words.extend(["--capture".into(), folder.clone()]);
                Some(Script::parse(&words))
            })
            .collect();
        stops.reverse();
        Some((stops.pop()?, Tour(stops)))
    }
    pub fn all(&self) -> impl Iterator<Item = &Script> {
        self.0.iter()
    }
}

#[derive(Resource)]
struct Progress {
    shot: usize,
    frames: u32,
    raced: f32,
    slow: f32,
    done: u32,
}

/// What the camera draws on when there is no window
#[derive(Resource)]
pub struct Canvas(pub Handle<Image>);
impl FromWorld for Canvas {
    fn from_world(world: &mut World) -> Self {
        let mut image = Image::new_target_texture(1920, 1080, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        Self(world.resource_mut::<Assets<Image>>().add(image))
    }
}

pub struct CapturePlugin;
impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        // A steady clock: the pictures do not depend on what else the computer is doing
        let step = std::time::Duration::from_secs_f64(1.0 / 30.0);
        // The pause between two pictures spares the computer, but must not be there when the pace is measured
        let pause = if app.world().resource::<Script>().pace > 0.0 { 0 } else { 12 };
        app.add_plugins((FrameTimeDiagnosticsPlugin::default(), bevy::render::diagnostic::RenderDiagnosticsPlugin))
            .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::from_millis(pause)))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(step))
            .init_resource::<Canvas>()
            .insert_resource(Progress { shot: 0, frames: 0, raced: 0.0, slow: 0.0, done: 0 })
            .add_systems(Update, run.before(crate::game::advance));
        if pause == 0 {
            app.add_systems(First, mark("main: wait"))
                .add_systems(PreUpdate, mark("main: first"))
                .add_systems(Update, mark("main: before update").before(run))
                .add_systems(PostUpdate, mark("main: update").before(bevy::transform::TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CalculateBounds))
                .add_systems(PostUpdate, {
                    use bevy::camera::visibility::VisibilitySystems as V;
                    use bevy::light::SimulationLightSystems as L;
                    use bevy::transform::TransformSystems as T;
                    (
                        mark("main: moves").after(T::Propagate).before(V::CalculateBounds),
                        mark("main: bounds").after(V::CalculateBounds).before(V::CheckVisibility),
                        mark("main: propagate").after(V::VisibilityPropagate).after(V::CalculateBounds).before(V::CheckVisibility),
                        mark("main: seen by the eye").after(V::CheckVisibility).before(L::CheckLightVisibility),
                        mark("main: seen by the lights").after(L::CheckLightVisibility).before(V::MarkNewlyHiddenEntitiesInvisible),
                    )
                })
                .add_systems(Last, (watch, mark("main: rest")).chain());
        }
        // Without a window nothing holds the game back: on a busy graphics card the pictures waiting to be drawn would
        // pile up until the memory is full. The next one only starts when this one is finished.
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            if pause == 0 {
                render.add_systems(bevy::render::Render, one_ahead.in_set(bevy::render::RenderSystems::Cleanup));
            } else {
                render.add_systems(bevy::render::Render, one_at_a_time.in_set(bevy::render::RenderSystems::Cleanup));
            }
            if pause == 0 {
                use bevy::render::RenderSystems as R;
                render.add_systems(bevy::render::Render, (
                    mark("render: wait and extract").before(R::ExtractCommands),
                    mark("render: assets").after(R::PrepareAssets).before(R::CreateViews),
                    mark("render: views").after(R::PrepareViews).before(R::Queue),
                    mark("render: queue").after(R::Queue).before(R::PhaseSort),
                    mark("render: sort").after(R::PhaseSort).before(R::Prepare),
                    mark("render: prepare").after(R::Prepare).before(R::Render),
                    mark("render: draw").after(R::Render).before(R::Cleanup),
                    mark("render: card").after(R::Cleanup).before(R::PostCleanup),
                ));
            }
        }
    }
}

/// Time spent between marks set along each schedule, summed over the pictures: (label, milliseconds, count)
static MARKS: std::sync::Mutex<Vec<(&'static str, f32, u32)>> = std::sync::Mutex::new(Vec::new());
#[derive(Resource)]
struct Mark(std::time::Instant);
/// Charges the time since the last mark to the stage that ends here
fn mark(label: &'static str) -> impl FnMut(&mut World) {
    move |world: &mut World| {
        let now = std::time::Instant::now();
        if let Some(before) = world.get_resource::<Mark>() {
            let ms = (now - before.0).as_secs_f32() * 1000.0;
            let mut marks = MARKS.lock().unwrap();
            match marks.iter_mut().find(|m| m.0 == label) {
                Some(m) => *m = (label, m.1 + ms, m.2 + 1),
                None => marks.push((label, ms, 1)),
            }
        }
        world.insert_resource(Mark(now));
    }
}

/// Which meshes the engine has to measure again for this picture
fn watch(by_asset: Query<(), AssetChanged<Mesh3d>>, by_part: Query<(), Changed<Mesh3d>>, mut events: MessageReader<AssetEvent<Mesh>>, changed: Query<&Mesh3d, (Or<(AssetChanged<Mesh3d>, Changed<Mesh3d>)>, Without<bevy::camera::visibility::NoFrustumCulling>)>, assets: Res<Assets<Mesh>>, mut turn: Local<u32>) {
    *turn += 1;
    let modified = events.read().filter(|e| matches!(e, AssetEvent::Modified { .. })).count();
    if *turn % 97 == 0 {
        let start = std::time::Instant::now();
        let list: Vec<usize> = changed.iter().map(|m| assets.get(m.id()).map_or(0, |m| m.count_vertices())).collect();
        info!("capture: {} by their asset, {} by their component, {modified} modified events", by_asset.iter().count(), by_part.iter().count());
        info!("capture: {} meshes to measure again, {} vertices, largest {:?}, listed in {:.1} ms", list.len(), list.iter().sum::<usize>(), list.iter().max(), start.elapsed().as_secs_f32() * 1000.0);
    }
}

/// What the scene is made of, counted once
fn census(
    meshes: Query<(&Mesh3d, &ViewVisibility, Has<bevy::camera::visibility::VisibilityRange>, Has<bevy::light::NotShadowCaster>)>,
    all: Query<Entity>,
    views: Query<(&Camera, Option<&Name>)>,
    boundless: Query<&Mesh3d, (Without<bevy::camera::primitives::Aabb>, Without<bevy::camera::visibility::NoFrustumCulling>)>,
    changed: Query<&Mesh3d, Or<(AssetChanged<Mesh3d>, Changed<Mesh3d>)>>,
    assets: Res<Assets<Mesh>>,
) {
    // Memory of all the meshes, the heaviest first
    let mut heavy: Vec<(usize, usize)> = assets.iter().filter(|(_, m)| m.asset_usage.contains(bevy::asset::RenderAssetUsages::MAIN_WORLD)).map(|(_, m)| (m.count_vertices(), m.get_vertex_buffer_size() + m.get_index_buffer_bytes().map_or(0, |b| b.len()))).collect();
    heavy.sort_by_key(|h| std::cmp::Reverse(h.1));
    info!("capture: {} meshes in memory, {} MB, {} vertices, largest (vertices, bytes) {:?}", heavy.len(), heavy.iter().map(|h| h.1).sum::<usize>() >> 20, heavy.iter().map(|h| h.0).sum::<usize>(), &heavy[..heavy.len().min(8)]);
    let sizes = |list: Vec<AssetId<Mesh>>| list.iter().map(|m| assets.get(*m).map_or(0, |m| m.count_vertices())).collect::<Vec<_>>();
    info!("capture: vertices of meshes without bounds {:?}", sizes(boundless.iter().map(|m| m.id()).take(40).collect()));
    info!("capture: vertices of changed meshes {:?}", sizes(changed.iter().map(|m| m.id()).take(40).collect()));
    let mut sorts: std::collections::HashMap<AssetId<Mesh>, (u32, u32, bool, bool)> = Default::default();
    for (m, seen, range, no_shadow) in &meshes {
        let s = sorts.entry(m.id()).or_insert((0, 0, range, no_shadow));
        s.0 += 1;
        s.1 += seen.get() as u32;
    }
    let (n, seen) = sorts.values().fold((0, 0), |a, s| (a.0 + s.0, a.1 + s.1));
    let ranged: u32 = sorts.values().filter(|s| s.2).map(|s| s.0).sum();
    let casting: u32 = sorts.values().filter(|s| !s.3).map(|s| s.0).sum();
    info!("capture: {} entities, {n} meshes of {} sorts, {seen} seen, {ranged} with a range, {casting} casting shadows, {} cameras", all.iter().count(), sorts.len(), views.iter().count());
    let mut list: Vec<_> = sorts.values().collect();
    list.sort_by_key(|s| std::cmp::Reverse(s.0));
    info!("capture: largest sorts (count, seen, range, no shadow) {:?}", &list[..list.len().min(14)]);
}

/// When the pace is measured: the next picture is prepared while the card draws this one, as in a window
fn one_ahead(device: Res<bevy::render::renderer::RenderDevice>, queue: Res<bevy::render::renderer::RenderQueue>, mut sent: Local<u32>, drawn: Local<std::sync::Arc<std::sync::atomic::AtomicU32>>) {
    use bevy::render::render_resource::PollType;
    use std::sync::atomic::Ordering::Relaxed;
    *sent += 1;
    let count = (*drawn).clone();
    queue.on_submitted_work_done(move || {
        count.fetch_add(1, Relaxed);
    });
    let start = std::time::Instant::now();
    while *sent - drawn.load(Relaxed) > 1 {
        if device.poll(PollType::Poll).is_err() || start.elapsed().as_secs() > 20 {
            error!("capture: the graphics card does not answer, giving up");
            std::process::exit(3);
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
}

fn one_at_a_time(device: Res<bevy::render::renderer::RenderDevice>) {
    use bevy::render::render_resource::PollType;
    // A card that does not answer any more will not come back: better to give up than to insist
    if device.poll(PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(20)) }).is_err() {
        error!("capture: the graphics card does not answer, giving up");
        std::process::exit(3);
    }
}

fn autopilot(world: &mut aikart_sim::world::World) {
    if world.karts[0].driver.is_none() {
        world.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[0], 0.05));
        world.start_countdown();
    }
}

fn is_moment(script: &Script, world: &aikart_sim::world::World) -> bool {
    let b = &world.karts[script.kart].body;
    match script.when.as_deref() {
        Some("eclair") => world.weather.flash > 0.45 && (0..6).all(|k| !world.track.in_tunnel(aikart_sim::track::wrap(b.t + k as f32 * 25.0 / world.track.length))),
        Some("rue") => along_street(world, b.t).is_some_and(|f| (0.2..0.3).contains(&f)),
        Some("foret") => crate::gfx::plants::passages(&world.track, world.terrain.seed).iter().any(|(start, long)| {
            let into = aikart_sim::track::wrap(b.t - start) * world.track.length;
            into > 18.0f32.min(long * 0.25) && into < long * 0.55
        }),
        // At the mouth of the gorge, where the bridge, the waterfall and the arch are seen together
        Some("gorge") => crate::gfx::gorge::Gorge::plan(&world.track, &world.terrain).is_some_and(|g| (4.0..12.0).contains(&(aikart_sim::track::wrap(b.t - g.start) * world.track.length))),
        Some("cascade") => crate::gfx::gorge::Gorge::plan(&world.track, &world.terrain).is_some_and(|g| (18.0..26.0).contains(&(aikart_sim::track::wrap(b.t - g.start) * world.track.length))),
        Some("paroi") => world.track.cliff(b.t).0 >= 1.0 && world.track.cliff(aikart_sim::track::wrap(b.t + 45.0 / world.track.length)).0 >= 1.0,
        Some("rue3") => along_street(world, b.t).is_some_and(|f| (0.08..0.15).contains(&f)),
        Some("rue2") => along_street(world, b.t).is_some_and(|f| (0.5..0.6).contains(&f)),
        // On the coast road: above the harbour, then along the rock
        Some("corniche") => harbour(world, b.pos).is_some_and(|d| (112.0..140.0).contains(&d)),
        // A dozen metres inside
        Some("tunnel") => world.track.tunnels.iter().any(|s| (0.0..12.0).contains(&(aikart_sim::track::wrap(b.t - s.start + 26.0 / world.track.length) * world.track.length))),
        // In the heart of it, between the lanterns
        Some("voute") => world.track.tunnels.iter().any(|s| (0.0..12.0).contains(&(aikart_sim::track::wrap(b.t - s.start + 1.0 / world.track.length) * world.track.length))),
        // Where its road has dried
        Some("sec") => world.track.dry(b.t) > 0.97,
        // A heap of cones, crates, straw or tyres just ahead; then one of them in the air
        Some("objets") => world.loose.things.iter().filter(|o| (9.0..20.0).contains(&(o.pos - b.pos).dot(b.rot * Vec3::Z)) && o.pos.distance(b.pos) < 21.0).count() > 4,
        Some("choc") => world.loose.things.iter().filter(|o| o.pos.distance(o.prev.0) > 0.05 && (2.0..13.0).contains(&(o.pos - b.pos).dot(b.rot * Vec3::Z)) && (1.2..6.0).contains(&(o.pos - b.pos).dot(b.rot * Vec3::X).abs())).count() > 1,
        Some("port") => harbour(world, b.pos).is_some_and(|d| (30.0..60.0).contains(&d)),
        // Out in the open, at full speed, neither rock nor roof over the next hundred metres
        Some("ouvert") => b.vel.length() > 20.0 && !b.airborne && (0..11).all(|k| { let t = aikart_sim::track::wrap(b.t + k as f32 * 13.0 / world.track.length); !world.track.in_tunnel(t) && world.track.street_level(t) <= 0.0 }),
        // In the middle of a scene of the road: meadow or field of snow, grove, rocks
        Some(scene @ ("plaine" | "bosquet" | "roches")) => {
            use aikart_sim::scenery::Scene;
            let wanted = match scene {
                "plaine" => Scene::Open,
                "bosquet" => Scene::Grove,
                _ => Scene::Rocks,
            };
            world.track.scenery.list.iter().any(|s| {
                let into = aikart_sim::track::wrap(b.t - s.start) / s.len;
                s.scene == wanted && (0.12..0.45).contains(&into)
            })
        }
        Some("derapage") => b.drift != 0.0 && b.drift_level >= 1 && !b.airborne,
        Some("figure") => (0.15..0.4).contains(&b.trick),
        Some("turbo") => (0.2..0.5).contains(&b.mini_turbo) && b.drift == 0.0,
        Some("aspiration") => b.draft > 0.75,
        _ => true,
    }
}

/// Metres before the road reaches the jetty of the harbour
fn harbour(world: &aikart_sim::world::World, p: Vec3) -> Option<f32> {
    let (foot, _, from) = world.track.land.as_ref()?.harbour()?;
    let d = Vec2::new(p.x, p.z) - foot;
    (d.length() < 200.0).then(|| d.dot(from))
}

/// How far along a street this place of the circuit is, 0..1
fn along_street(world: &aikart_sim::world::World, t: f32) -> Option<f32> {
    world.track.streets.iter().map(|s| aikart_sim::track::wrap(t - s.start) / s.len).find(|f| *f < 1.0)
}

/// Runs the same race without drawing it, to know when the awaited moment comes
fn rehearse(script: &Script, from: f32) -> f32 {
    let mut race = script.race(u32::MAX);
    autopilot(&mut race.world);
    while race.world.clock < 400.0 {
        race.world.step(&Controls::default());
        race.world.events.clear();
        if race.world.time > from && is_moment(script, &race.world) {
            info!("capture: {} at {:.1} s", script.when.as_deref().unwrap_or(""), race.world.time);
            return race.world.time;
        }
    }
    warn!("capture: the moment never comes");
    from
}

/// The player's kart is driven by the computer; the race is wound forward to each date, then
/// a second is played at normal pace so that the temporal effects settle before the picture.
fn run(
    mut commands: Commands,
    (mut current, mut tour, scenery): (ResMut<Script>, ResMut<Tour>, Res<crate::gfx::Scenery>),
    race: Option<ResMut<Race>>,
    mut progress: ResMut<Progress>,
    mut view: ResMut<View>,
    diagnostics: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
    shaders: Res<crate::gfx::Shaders>,
    mut ready: Local<u32>,
    clock: Res<Time<Real>>,
    canvas: Res<Canvas>,
    mut look: ResMut<crate::gfx::camera::Look>,
    mut timed: Local<(Option<std::time::Instant>, Vec<f32>)>,
) {
    let script = current.clone();
    let Some(folder) = &script.folder else { return };
    if script.ui.as_deref() == Some("parcours") {
        return;
    }
    let Some(mut race) = race else { return };
    let race = race.bypass_change_detection();
    view.kart = script.kart;
    view.distance = script.distance;
    let shots = script.times.len().max(script.eyes.len()).max(script.looks.len());
    if let Some(values) = script.looks.get(progress.shot.min(script.looks.len().max(1) - 1)) {
        *look = crate::gfx::camera::Look::from_values(*values);
    }
    view.fixed = script.eyes.get(progress.shot.min(script.eyes.len().max(1) - 1)).map(|e| Transform::from_xyz(e[0], e[1], e[2]).looking_at(Vec3::new(e[3], e[4], e[5]), Vec3::Y));
    if progress.shot >= shots {
        progress.done += 1;
        // The picture is drawn: on to the next one, in the same scenery if it can serve
        if !tour.0.is_empty() {
            if progress.done >= 3 {
                let next = tour.0.pop().unwrap();
                commands.insert_resource(next.race(race.id + !next.same_place(&script) as u32));
                *current = next;
                *ready = 0;
                *progress = Progress { shot: 0, frames: 0, raced: 0.0, slow: 0.0, done: 0 };
                *timed = (None, vec![]);
            }
            return;
        }
        let last = format!("{folder}/{}-{}.png", script.name, shots - 1);
        if std::path::Path::new(&last).exists() && progress.done > 30 || progress.done > 900 {
            exit.write(AppExit::Success);
        }
        return;
    }
    // Everything must be drawn at least once, and its shaders compiled
    let drawn = shaders.waiting() == 0 && shaders.total() > 0 && scenery.built == race.id && scenery.waiting == 0;
    *ready = if drawn { *ready + 1 } else { 0 };
    if progress.shot == 0 && progress.frames == 0 && *ready < if race.id == 1 { 60 } else { 32 } {
        return;
    }
    if progress.shot == 0 && progress.frames == 0 {
        if race.world.karts[0].driver.is_none() {
        race.world.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[0], 0.05));
        if script.ui.as_deref() != Some("menu") { race.world.start_countdown() };
        }
        info!("capture: {} shaders ready after {:.1} s", shaders.total(), clock.elapsed_secs());
    }
    progress.frames += 1;
    view.snap = false;
    // Shaders are compiled during the first frames
    let warm = 0;
    if progress.frames == warm + 1 {
        let mut target = script.times[progress.shot.min(script.times.len() - 1)];
        if script.when.is_some() {
            target = rehearse(&script, target) + 0.1;
        }
        while race.world.time < target - 1.2 && race.world.clock < 600.0 && race.world.phase != aikart_sim::world::Phase::Finished {
            race.world.step(&Controls::default());
            race.world.events.clear();
        }
        if script.power {
            let w = &mut race.world;
            let near = |w: &aikart_sim::world::World, k: usize| w.karts[k].body.pos;
            w.karts[0].body.shield = 6.0;
            let mut order: Vec<usize> = (1..w.karts.len()).collect();
            order.sort_by(|a, b| near(w, *a).distance(near(w, 0)).total_cmp(&near(w, *b).distance(near(w, 0))));
            w.items.magnets.push(aikart_sim::items::Magnet { owner: 0, target: Some(order[1]), timer: 3.5 });
            w.items.clouds.push(aikart_sim::items::RainCloud { pos: near(w, order[0]) + Vec3::Y * 2.4, target: order[0], timer: 7.0 });
        }
        view.snap = true;
        progress.raced = race.world.clock;
    }
    if progress.frames > warm + 20 {
        if let Some(ms) = diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.value()) {
            progress.slow = progress.slow.max(ms as f32);
        }
    }
    // The game's own clock advances by equal steps here: only the computer's clock tells the real pace
    let now = std::time::Instant::now();
    if let Some(before) = timed.0.replace(now)
        && progress.frames > 40
    {
        if timed.1.is_empty() {
            MARKS.lock().unwrap().clear();
        }
        timed.1.push((now - before).as_secs_f32() * 1000.0);
    }
    if script.pace > 0.0 && (timed.1.len() as f32) < script.pace * 30.0 {
        return;
    }
    let moment = script.pace > 0.0 || is_moment(&script, &race.world) || progress.frames > if script.when.as_deref() == Some("eclair") { 600 } else { 42 };
    if moment && progress.frames > warm + 40 && *ready > 30 && race.world.clock >= progress.raced + 1.2 - STEP {
        let path = format!("{folder}/{}-{}.png", script.name, progress.shot);
        let mean = diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.average()).unwrap_or(0.0);
        info!("capture {path}: mean {mean:.2} ms, worst {:.2} ms, kart at {:?}, drift {} level {}, {} frames", progress.slow, race.world.karts[script.kart].body.pos, race.world.karts[script.kart].body.drift, race.world.karts[script.kart].body.drift_level, progress.frames);
        if script.pace > 0.0 {
            timed.1.sort_by(f32::total_cmp);
            let (all, n) = (&timed.1, timed.1.len());
            let late = all.iter().filter(|ms| **ms > 33.3).count();
            info!("capture: real pace over {n} pictures: mean {:.1} ms, 95 % under {:.1} ms, worst {:.1} ms, {late} over 33.3 ms", all.iter().sum::<f32>() / n as f32, all[n * 95 / 100], all[n - 1]);
        }
        if script.pace > 0.0 {
            commands.run_system_cached(census);
        }
        for (label, ms, n) in MARKS.lock().unwrap().iter() {
            info!("capture: {label} {:.1} ms", ms / *n as f32);
        }
        // Time spent by the graphics card on each pass, the heaviest first
        let mut passes: Vec<(f64, String)> = diagnostics
            .iter()
            .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
            .filter_map(|d| Some((d.average()?, d.path().as_str().trim_start_matches("render/").trim_end_matches("/elapsed_gpu").to_string())))
            .collect();
        passes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let list: Vec<String> = passes.iter().filter(|p| p.0 > 0.15).map(|p| format!("{} {:.2}", p.1, p.0)).collect();
        info!("capture: graphics card {:.1} ms = {}", passes.iter().map(|p| p.0).sum::<f64>(), list.join(", "));
        commands.spawn(Screenshot::image(canvas.0.clone())).observe(save_to_disk(path));
        progress.shot += 1;
        progress.frames = 0;
        progress.slow = 0.0;
    }
}
