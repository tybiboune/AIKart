//! Automatic screenshots and timings, to judge the picture without playing:
//! `aikart --capture folder --level 1 --weather Pluie --at 12,25,40`

use crate::game::{config, daylight, circuit, Race, View};
use aikart_sim::ai::{Driver, PERSONALITIES};
use aikart_sim::rng::Rng;
use aikart_sim::weather::scenario_named;
use aikart_sim::world::{Controls, STEP};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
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
    /// Effects to switch off, to find a fault or to measure what each one costs
    pub off: Vec<String>,
}
impl Script {
    pub fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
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
            distance: get("--distance").and_then(|s| s.parse().ok()).unwrap_or(7.5),
            eyes: get("--eye").map(|s| s.split('/').filter_map(|v| numbers(v.into()).try_into().ok()).collect()).unwrap_or_default(),
            ui: get("--ui"),
            when: get("--when"),
            power: args.iter().any(|a| a == "--power"),
            battle: args.iter().any(|a| a == "--battle"),
            trial: args.iter().any(|a| a == "--trial"),
            name: get("--name").unwrap_or("vue".into()),
            off: get("--off").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default(),
        }
    }
    pub fn race(&self, id: u32) -> Race {
        let mut c = config(self.level, self.seed);
        if let Some(name) = &self.weather {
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
        Race::new(id, c, daylight(self.elevation.unwrap_or(elevation), azimuth, self.night))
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

pub struct CapturePlugin;
impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((FrameTimeDiagnosticsPlugin::default(), bevy::render::diagnostic::RenderDiagnosticsPlugin))
            .insert_resource(Progress { shot: 0, frames: 0, raced: 0.0, slow: 0.0, done: 0 })
            .add_systems(Update, run.before(crate::game::advance));
    }
}

fn autopilot(world: &mut aikart_sim::world::World) {
    if world.karts[0].driver.is_none() {
        world.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[0], 0.05));
        world.start_countdown();
    }
}

fn is_moment(script: &Script, b: &aikart_sim::physics::Body) -> bool {
    match script.when.as_deref() {
        Some("derapage") => b.drift != 0.0 && b.drift_level >= 1 && !b.airborne,
        Some("figure") => (0.15..0.4).contains(&b.trick),
        Some("turbo") => (0.2..0.5).contains(&b.mini_turbo) && b.drift == 0.0,
        Some("aspiration") => b.draft > 0.75,
        _ => true,
    }
}

/// Runs the same race without drawing it, to know when the awaited moment comes
fn rehearse(script: &Script, from: f32) -> f32 {
    let mut race = script.race(u32::MAX);
    autopilot(&mut race.world);
    while race.world.clock < 400.0 {
        race.world.step(&Controls::default());
        race.world.events.clear();
        if race.world.time > from && is_moment(script, &race.world.karts[script.kart].body) {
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
    script: Res<Script>,
    race: Option<ResMut<Race>>,
    mut progress: ResMut<Progress>,
    mut view: ResMut<View>,
    diagnostics: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
    shaders: Res<crate::gfx::Shaders>,
    mut ready: Local<u32>,
    clock: Res<Time<Real>>,
) {
    let Some(folder) = &script.folder else { return };
    if script.ui.as_deref() == Some("parcours") {
        return;
    }
    let Some(mut race) = race else { return };
    let race = race.bypass_change_detection();
    view.kart = script.kart;
    view.distance = script.distance;
    let shots = script.times.len().max(script.eyes.len());
    view.fixed = script.eyes.get(progress.shot.min(script.eyes.len().max(1) - 1)).map(|e| Transform::from_xyz(e[0], e[1], e[2]).looking_at(Vec3::new(e[3], e[4], e[5]), Vec3::Y));
    if progress.shot >= shots {
        progress.done += 1;
        let last = format!("{folder}/{}-{}.png", script.name, shots - 1);
        if std::path::Path::new(&last).exists() && progress.done > 30 || progress.done > 900 {
            exit.write(AppExit::Success);
        }
        return;
    }
    // Everything must be drawn at least once, and its shaders compiled
    *ready = if shaders.waiting() == 0 && shaders.total() > 0 { *ready + 1 } else { 0 };
    if progress.shot == 0 && progress.frames == 0 && *ready < 60 {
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
    let moment = is_moment(&script, &race.world.karts[script.kart].body) || progress.frames > 600;
    if moment && progress.frames > warm + 40 && *ready > 30 && race.world.clock >= progress.raced + 1.2 - STEP {
        let path = format!("{folder}/{}-{}.png", script.name, progress.shot);
        let mean = diagnostics.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME).and_then(|d| d.average()).unwrap_or(0.0);
        info!("capture {path}: mean {mean:.2} ms, worst {:.2} ms, kart at {:?}, drift {} level {}, {} frames", progress.slow, race.world.karts[script.kart].body.pos, race.world.karts[script.kart].body.drift, race.world.karts[script.kart].body.drift_level, progress.frames);
        // Time spent by the graphics card on each pass, the heaviest first
        let mut passes: Vec<(f64, String)> = diagnostics
            .iter()
            .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
            .filter_map(|d| Some((d.average()?, d.path().as_str().trim_start_matches("render/").trim_end_matches("/elapsed_gpu").to_string())))
            .collect();
        passes.sort_by(|a, b| b.0.total_cmp(&a.0));
        let list: Vec<String> = passes.iter().filter(|p| p.0 > 0.15).map(|p| format!("{} {:.2}", p.1, p.0)).collect();
        info!("capture: graphics card {:.1} ms = {}", passes.iter().map(|p| p.0).sum::<f64>(), list.join(", "));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        progress.shot += 1;
        progress.frames = 0;
        progress.slow = 0.0;
    }
}
