//! Loading screen, menu, race display, pause and results.

use crate::game::{circuit, daylight, Happened, Paused, Race, View};
use crate::gfx::{Redress, Shaders};
use aikart_sim::noise::lerp;
use aikart_sim::profile::{clock, daily, Championship, Profile, Report, ROUNDS};
use aikart_sim::rng::Rng;
use aikart_sim::track::{LevelKind, LevelSpec, Track, CROSSING};
use aikart_sim::vehicle::{VehicleKind, KART_COLORS};
use aikart_sim::weather::{scenario_named, SCENARIOS};
use aikart_sim::world::{Event, Mode, Phase, RaceConfig};
use bevy::asset::RenderAssetUsages;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::{FontSize, FontSource, FontWeight, LetterSpacing};
use bevy::window::{CursorOptions, PrimaryWindow};
use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Loading,
    Menu,
    Race,
    Pause,
    Results,
    /// Captures without interface
    Hidden,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Mode(Mode),
    Championship,
}
/// Circuit drawn at random
const RANDOM: u32 = 8;
const CIRCUITS: [&str; 9] = ["Prairie", "Ovale vallonné", "Les hauteurs", "Coucher de soleil", "Grand Prix", "Col alpin", "Montagnes russes", "Aléatoire", "La grande traversée"];

#[derive(Resource)]
pub struct Ui {
    pub screen: Screen,
    drawn: Option<Screen>,
    choice: Choice,
    circuit: u32,
    seed: u32,
    weather: Option<usize>,
    night: bool,
    /// Round of the championship being raced
    round: Option<usize>,
    report: Option<Report>,
    since_end: f32,
    calm: u32,
    banner: (String, f32),
    path: PathBuf,
    next_id: u32,
}
#[derive(Resource)]
pub struct Save(pub Profile);
#[derive(Resource, Clone)]
struct Fonts(FontSource);

#[derive(Component)]
struct Root;
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Action {
    Choose(Choice),
    Circuit(u32),
    Vehicle(VehicleKind),
    Colour(usize),
    Weather(i32),
    Night,
    NewChampionship,
    Go,
    Resume,
    Restart,
    EndTrial,
    Menu,
    Quit,
}
/// Colours of a button at rest and under the pointer
#[derive(Component)]
struct Look(Color, Color);
/// What a node of the race display follows
#[derive(Component, Clone, Copy, PartialEq)]
enum Show {
    Rank,
    Suffix,
    Field,
    Lap,
    Time,
    Best,
    Speed,
    SpeedBar,
    Item,
    ItemBox,
    Coins,
    Weather,
    Banner,
    Count,
    WrongWay,
    Dot(usize),
    Loading,
    LoadingBar,
}

const INK: Color = Color::srgb(0.96, 0.95, 1.0);
const SOFT: Color = Color::srgba(0.86, 0.84, 0.96, 0.72);
const PINK: Color = Color::srgb(1.0, 0.24, 0.47);
const ORANGE: Color = Color::srgb(1.0, 0.56, 0.2);
const GOLD: Color = Color::srgb(1.0, 0.82, 0.25);
const PANEL: Color = Color::srgba(0.055, 0.035, 0.11, 0.84);
const TILE: Color = Color::srgba(1.0, 1.0, 1.0, 0.065);
const TILE_OVER: Color = Color::srgba(1.0, 1.0, 1.0, 0.18);
const MAP: f32 = 230.0;

pub struct UiPlugin;
impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup.before(crate::first_race))
            .add_systems(Update, rehearse.run_if(|s: Res<crate::capture::Script>| s.ui.as_deref() == Some("parcours")).before(follow_race))
            .add_systems(Update, |window: Single<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>| {
                // Drawn for 1080 lines, and for the width when the window is narrow
                let wanted = (window.height() / 1080.0).min(window.width() / 1600.0).max(0.3);
                if scale.0 != wanted {
                    scale.0 = wanted;
                }
            })
            .add_systems(PreUpdate, (keyboard, pointer).after(crate::game::read_keys))
            .add_systems(Update, (follow_race, draw, refresh, orbit).chain().after(crate::game::advance).before(crate::gfx::camera::chase));
    }
}

fn setup(mut commands: Commands, mut fonts: ResMut<Assets<Font>>, script: Res<crate::capture::Script>) {
    // The typeface comes with Windows; without it, the one of the engine does the job
    let font = std::fs::read("C:/Windows/Fonts/bahnschrift.ttf").map(|data| FontSource::Handle(fonts.add(Font::from_bytes(data)))).unwrap_or_default();
    commands.insert_resource(Fonts(font));
    let folder = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("AI Kart");
    let path = folder.join("profil.ron");
    let capturing = script.folder.is_some();
    commands.insert_resource(Save(if capturing { Profile::default() } else { Profile::load(&path) }));
    let screen = match (capturing, script.ui.as_deref()) {
        (false, _) | (_, Some("chargement")) => Screen::Loading,
        (_, Some("menu" | "parcours")) => Screen::Menu,
        (_, Some("pause")) => Screen::Pause,
        (_, Some("course" | "resultats")) => Screen::Race,
        _ => Screen::Hidden,
    };
    commands.insert_resource(Ui {
        screen,
        drawn: None,
        choice: Choice::Mode(Mode::Race),
        circuit: script.level.clamp(1, CROSSING),
        seed: script.seed,
        weather: Some(0),
        night: script.night,
        round: None,
        report: None,
        since_end: 0.0,
        calm: 0,
        banner: (String::new(), 0.0),
        path,
        next_id: 2,
    });
}

impl Ui {
    fn mode(&self) -> Mode {
        match self.choice {
            Choice::Mode(m) => m,
            Choice::Championship => Mode::Race,
        }
    }
    /// The race that the choices of the menu describe
    fn race(&mut self, profile: &mut Profile) -> Race {
        let mode = self.mode();
        let mut bonus = 0.0;
        self.round = None;
        let random = |seed| LevelSpec { number: RANDOM, kind: LevelKind::Circuit, seed, style: None };
        let (level, laps, weather, night) = if self.choice == Choice::Championship {
            let c = profile.championship.get_or_insert_with(|| Championship::new(&mut Rng::from_time()));
            if c.won() {
                *c = Championship::new(&mut Rng::from_time());
            }
            let index = c.round.min(ROUNDS - 1);
            let r = &c.plan[index];
            self.round = Some(index);
            bonus = c.bonus();
            (r.level(), r.laps, scenario_named(&r.weather), r.night)
        } else if mode == Mode::Daily {
            (random(daily().1), 3, None, false)
        } else if mode == Mode::Battle {
            (LevelSpec { number: 1, kind: LevelKind::Arena, seed: self.seed, style: None }, 1, self.weather, self.night)
        } else if self.circuit == RANDOM {
            (random(self.seed), 3, self.weather, self.night)
        } else {
            (LevelSpec { number: self.circuit, kind: LevelKind::Circuit, seed: 1, style: None }, circuit(self.circuit).0, self.weather, self.night)
        };
        let ghost = if mode == Mode::TimeTrial { profile.ghost(&level) } else { None };
        // Circuits drawn at random have their own hour too
        let (_, elevation, azimuth) = if level.number != RANDOM {
            circuit(level.number)
        } else {
            let mut rng = Rng::phase(level.seed, "hour");
            (0, rng.range(9.0, 44.0), rng.range(0.0, 360.0))
        };
        let config = RaceConfig {
            level,
            mode,
            laps,
            weather,
            night,
            vehicle: profile.vehicle(),
            color: profile.color(),
            skill: profile.difficulty.race_skill(bonus),
            rival: profile.rival(),
            ghost,
        };
        self.next_id += 1;
        self.since_end = 0.0;
        self.report = None;
        self.banner.1 = 0.0;
        Race::new(self.next_id, config, daylight(elevation, azimuth, night))
    }
    fn go_to(&mut self, screen: Screen) {
        self.screen = screen;
        self.drawn = None;
    }
    fn say(&mut self, text: impl Into<String>, seconds: f32) {
        self.banner = (text.into(), seconds);
    }
}

fn keyboard(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, ui: Res<Ui>, mut commands: Commands) {
    let pad = |b: GamepadButton| pads.iter().any(|p| p.just_pressed(b));
    let back = keys.any_just_pressed([KeyCode::Escape, KeyCode::KeyP]) || pad(GamepadButton::Start);
    let enter = keys.just_pressed(KeyCode::Enter) || pad(GamepadButton::South);
    let action = match ui.screen {
        Screen::Menu if enter => Action::Go,
        Screen::Race if back => {
            commands.queue(|w: &mut World| w.resource_mut::<Ui>().go_to(Screen::Pause));
            return;
        }
        Screen::Pause if back || enter => Action::Resume,
        Screen::Results if enter => Action::Restart,
        Screen::Results if back => Action::Menu,
        _ => return,
    };
    commands.queue(move |w: &mut World| perform(w, action));
}

fn pointer(
    mouse: Res<ButtonInput<MouseButton>>,
    mut buttons: Query<(&Action, &Hovered, &Look, &mut BackgroundColor)>,
    mut commands: Commands,
) {
    for (action, hovered, look, mut back) in &mut buttons {
        back.set_if_neq(BackgroundColor(if hovered.get() { look.1 } else { look.0 }));
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            let action = *action;
            commands.queue(move |w: &mut World| perform(w, action));
        }
    }
}

fn perform(world: &mut World, action: Action) {
    world.resource_scope(|world, mut ui: Mut<Ui>| {
        world.resource_scope(|world, mut save: Mut<Save>| {
            let profile = &mut save.0;
            let mut reload = false;
            match action {
                Action::Choose(c) => {
                    reload = c != ui.choice;
                    ui.choice = c;
                }
                Action::Circuit(n) => {
                    reload = n != ui.circuit || n == RANDOM;
                    ui.circuit = n;
                    if n == RANDOM {
                        ui.seed = Rng::from_time().next_u32() & 0x7fff_ffff;
                    }
                }
                Action::Weather(step) => {
                    // One more position than there are weathers: drawn at random
                    let count = SCENARIOS.len() as i32 + 1;
                    let now = ui.weather.map_or(count - 1, |w| w as i32);
                    let next = (now + step).rem_euclid(count);
                    ui.weather = (next < count - 1).then_some(next as usize);
                    reload = true;
                }
                Action::Night => {
                    ui.night = !ui.night;
                    reload = true;
                }
                Action::Vehicle(_) | Action::Colour(_) => {
                    match action {
                        Action::Vehicle(v) => profile.set_vehicle(v),
                        Action::Colour(c) => profile.set_color(c),
                        _ => {}
                    }
                    let (kind, color) = (profile.vehicle(), profile.color());
                    if let Some(mut race) = world.get_resource_mut::<Race>() {
                        race.bypass_change_detection().world.set_player(kind, color);
                    }
                    world.insert_resource(Redress(true));
                }
                Action::NewChampionship => {
                    profile.championship = None;
                    reload = true;
                }
                Action::Go => {
                    ui.go_to(Screen::Race);
                    if let Some(mut race) = world.get_resource_mut::<Race>() {
                        race.bypass_change_detection().world.start_countdown();
                    }
                    let mut view = world.resource_mut::<View>();
                    view.fixed = None;
                    view.snap = true;
                }
                Action::Resume => ui.go_to(Screen::Race),
                Action::Restart => {
                    let mut race = ui.race(profile);
                    race.world.start_countdown();
                    world.insert_resource(race);
                    world.resource_mut::<View>().snap = true;
                    ui.go_to(Screen::Race);
                }
                Action::EndTrial => {
                    if let Some(race) = world.get_resource::<Race>() {
                        ui.report = Some(profile.finish(&race.world, None));
                    }
                    ui.go_to(Screen::Results);
                }
                Action::Menu => {
                    ui.go_to(Screen::Menu);
                    reload = true;
                }
                Action::Quit => {
                    world.write_message(AppExit::Success);
                }
            }
            if reload {
                let race = ui.race(profile);
                world.insert_resource(race);
            }
            if world.resource::<crate::capture::Script>().folder.is_none() {
                if let Err(e) = profile.save(&ui.path) {
                    warn!("profile not saved: {e}");
                }
            }
            // The menu shows its own choices
            ui.drawn = None;
        });
    });
}

/// Turns what happens in the race into messages, and its end into results
fn follow_race(
    mut ui: ResMut<Ui>,
    mut save: ResMut<Save>,
    race: Option<Res<Race>>,
    happened: Res<Happened>,
    shaders: Res<Shaders>,
    time: Res<Time>,
    mut paused: ResMut<Paused>,
    script: Res<crate::capture::Script>,
    mut cursor: Option<Single<&mut CursorOptions, With<PrimaryWindow>>>,
) {
    let Some(race) = race else { return };
    let ui = ui.bypass_change_detection();
    let w = &race.world;
    paused.0 = matches!(ui.screen, Screen::Pause);
    let pointing = !matches!(ui.screen, Screen::Race | Screen::Hidden | Screen::Loading);
    if let Some(cursor) = &mut cursor {
        if cursor.visible != pointing {
            cursor.visible = pointing;
        }
    }
    if ui.screen == Screen::Loading {
        ui.calm = if shaders.waiting() == 0 && shaders.total() > 40 { ui.calm + 1 } else { 0 };
        if ui.calm > 40 && script.ui.is_none() {
            ui.go_to(Screen::Menu);
        }
    }
    ui.banner.1 = (ui.banner.1 - time.delta_secs()).max(0.0);
    for e in &happened.0 {
        match e {
            Event::Message(text) => ui.say(text.clone(), 2.6),
            Event::Launch { kart: 0, perfect } => ui.say(if *perfect { "DÉPART CANON !" } else { "Bon départ !" }, 1.4),
            Event::Slipstream { kart: 0 } => ui.say("ASPIRATION !", 1.0),
            Event::Trick { kart: 0 } => ui.say("FIGURE ! Turbo à la réception", 1.0),
            Event::CoinRush { kart: 0 } => ui.say("SÉRIE COMPLÈTE ! Turbo pièces", 1.8),
            Event::Eliminated { kart } if *kart > 0 => ui.say(format!("{} est éliminé !", w.karts[*kart].name), 2.4),
            Event::Lap { time, best, left } => ui.say(
                match (left, best) {
                    (1, _) => format!("Dernier tour ! · {}", clock(*time)),
                    (_, true) => format!("Meilleur tour ! · {}", clock(*time)),
                    _ => format!("Tour en {}", clock(*time)),
                },
                2.4,
            ),
            _ => {}
        }
    }
    if ui.screen == Screen::Race && w.phase == Phase::Finished {
        ui.since_end += time.delta_secs();
        if ui.since_end > if script.ui.is_some() { 0.1 } else { 2.4 } && ui.report.is_none() {
            ui.report = Some(save.0.finish(w, ui.round));
            if script.folder.is_none() {
                if let Err(e) = save.0.save(&ui.path) {
                    warn!("profile not saved: {e}");
                }
            }
            ui.go_to(Screen::Results);
        }
    }
}

/// In the menu, the camera turns slowly around the player's kart
fn orbit(ui: Res<Ui>, race: Option<Res<Race>>, mut view: ResMut<View>, time: Res<Time>, script: Res<crate::capture::Script>) {
    let Some(race) = race else { return };
    view.alone = matches!(ui.screen, Screen::Menu | Screen::Loading);
    if !matches!(ui.screen, Screen::Menu | Screen::Loading) {
        if script.eyes.is_empty() && view.fixed.is_some() {
            view.fixed = None;
            view.snap = true;
        }
        return;
    }
    let pose = race.pose(0);
    let (yaw, _, _) = pose.rot.to_euler(EulerRot::YXZ);
    // Comes and goes in front of the kart, never through its neighbours
    let a = yaw + 0.62 + (time.elapsed_secs() * 0.16).sin() * 0.5;
    let away = Vec3::new(a.sin(), 0.0, a.cos());
    let mut eye = pose.pos + away * 4.6 + Vec3::Y * 1.45;
    eye.y = eye.y.max(race.world.terrain.ground(&race.world.track, eye.x, eye.z) + 0.6);
    // The kart stands to the right of the panel
    let right = Vec3::Y.cross(away);
    let target = pose.pos + Vec3::Y * 0.42 - right * 1.25;
    view.fixed = Some(Transform::from_translation(eye).looking_at(target, Vec3::Y));
}

// ---------------------------------------------------------------- drawing

struct Pen<'a> {
    font: &'a FontSource,
    logo: Handle<Image>,
}
impl Pen<'_> {
    fn text(&self, s: impl Into<String>, size: f32, weight: u16, color: Color) -> impl Bundle {
        (
            Text::new(s),
            TextFont { font: self.font.clone(), font_size: FontSize::Px(size), weight: FontWeight(weight), ..default() },
            TextColor(color),
            LetterSpacing::Px(if size < 16.0 { 0.6 } else { 0.0 }),
        )
    }
}
fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }
}
fn row(gap: f32) -> Node {
    Node { column_gap: Val::Px(gap), align_items: AlignItems::Center, ..default() }
}
fn round(node: Node, radius: f32) -> Node {
    Node { border_radius: BorderRadius::all(Val::Px(radius)), ..node }
}
fn sunset(angle: f32) -> BackgroundGradient {
    BackgroundGradient(vec![Gradient::Linear(LinearGradient::new(angle, vec![ColorStop::auto(PINK), ColorStop::auto(ORANGE)]))])
}
fn css(c: u32) -> Color {
    Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn shadow() -> BoxShadow {
    BoxShadow::new(Color::srgba(0.0, 0.0, 0.0, 0.45), Val::ZERO, Val::Px(10.0), Val::ZERO, Val::Px(34.0))
}

/// A button: tile, text, and the accent when it is the current choice
fn button(p: &mut ChildSpawnerCommands, pen: &Pen, action: Action, label: &str, size: f32, chosen: bool, node: Node) {
    let node = Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(10.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..round(node, 10.0) };
    let mut b = p.spawn((action, Hovered(false), Look(TILE, TILE_OVER), BackgroundColor(TILE), node));
    if chosen {
        b.insert(sunset(PI / 2.0));
    }
    b.with_children(|p| {
        p.spawn((pen.text(label, size, if chosen { 700 } else { 500 }, INK), Pickable::IGNORE));
    });
}

fn draw(
    mut commands: Commands,
    mut ui: ResMut<Ui>,
    save: Res<Save>,
    race: Option<Res<Race>>,
    fonts: Res<Fonts>,
    library: Res<crate::gfx::Library>,
    old: Query<Entity, With<Root>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(race) = race else { return };
    if ui.drawn == Some(ui.screen) {
        return;
    }
    let ui = ui.bypass_change_detection();
    ui.drawn = Some(ui.screen);
    old.iter().for_each(|e| commands.entity(e).despawn());
    let pen = Pen { font: &fonts.0, logo: library.logo.clone() };
    let full = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), position_type: PositionType::Absolute, ..default() };
    match ui.screen {
        Screen::Hidden => {}
        Screen::Loading => {
            commands.spawn((Root, Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..full }, BackgroundColor(Color::srgb(0.03, 0.018, 0.065)))).with_children(|p| {
                p.spawn(Node { align_items: AlignItems::Center, ..column(26.0) }).with_children(|p| {
                    title(p, &pen, 120.0);
                    p.spawn((round(Node { width: Val::Px(520.0), height: Val::Px(8.0), overflow: Overflow::clip(), ..default() }, 4.0), BackgroundColor(TILE)))
                        .with_children(|p| {
                            p.spawn((Show::LoadingBar, round(Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, 4.0), sunset(PI / 2.0)));
                        });
                    p.spawn((Show::Loading, pen.text("Préparation du circuit", 20.0, 400, SOFT)));
                });
            });
        }
        Screen::Menu => {
            commands.spawn((Root, full, Pickable::IGNORE)).with_children(|p| menu(p, &pen, ui, &save.0, &race));
        }
        Screen::Race => {
            let map = images.add(map_image(&race.world.track));
            commands.spawn((Root, full, Pickable::IGNORE)).with_children(|p| display(p, &pen, &race, map));
        }
        Screen::Pause => {
            overlay(&mut commands, full).with_children(|p| {
                p.spawn(pen.text("Pause", 58.0, 700, INK));
                let wide = Node { width: Val::Px(380.0), ..default() };
                button(p, &pen, Action::Resume, "Reprendre", 24.0, true, wide.clone());
                if race.world.config.mode == Mode::TimeTrial {
                    button(p, &pen, Action::EndTrial, "Terminer et garder mon temps", 22.0, false, wide.clone());
                }
                button(p, &pen, Action::Restart, "Recommencer", 22.0, false, wide.clone());
                button(p, &pen, Action::Menu, "Menu principal", 22.0, false, wide.clone());
                button(p, &pen, Action::Quit, "Quitter le jeu", 22.0, false, wide);
            });
        }
        Screen::Results => {
            let Some(report) = &ui.report else { return };
            overlay(&mut commands, full).with_children(|p| results(p, &pen, ui, report, &race));
        }
    }
}

fn overlay<'a>(commands: &'a mut Commands, full: Node) -> EntityCommands<'a> {
    let mut root = commands.spawn((Root, Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..full }, BackgroundColor(Color::srgba(0.02, 0.01, 0.05, 0.45))));
    let mut card = Entity::PLACEHOLDER;
    root.with_children(|p| {
        card = p.spawn((round(Node { padding: UiRect::all(Val::Px(44.0)), align_items: AlignItems::Center, ..column(14.0) }, 22.0), BackgroundColor(PANEL), shadow())).id();
    });
    commands.entity(card)
}

fn title(p: &mut ChildSpawnerCommands, pen: &Pen, size: f32) {
    p.spawn((Node { height: Val::Px(size * 1.35), width: Val::Px(size * 1.35 * 992.0 / 224.0), ..default() }, ImageNode::new(pen.logo.clone())));
}

fn mode_text(choice: Choice) -> (&'static str, &'static str, [&'static str; 3]) {
    match choice {
        Choice::Championship => (
            "Championnat",
            "Huit manches, huit paysages : seule la victoire ouvre la suivante.",
            ["Chaque manche a son circuit, sa météo, parfois sa nuit.", "Les adversaires durcissent au fil des manches.", "Chaque manche gagnée débloque une couleur, le titre la dorée."],
        ),
        Choice::Mode(Mode::Race) => (
            "Course",
            "La course classique : sois le premier à passer la ligne.",
            ["Espace : objet ramassé dans les cubes. Les 5 pièces d'une rangée : turbo.", "Maj en virage : dérapage, relâche pour un turbo. Maj en l'air : figure.", "Colle-toi derrière un rival : aspiration. Accélère au dernier bip : départ canon."],
        ),
        Choice::Mode(Mode::TimeTrial) => (
            "Contre-la-montre",
            "Toi, la piste et le chrono.",
            ["Ni adversaires ni objets : seulement ton pilotage.", "Enchaîne les tours sans fin et améliore ton meilleur.", "Ton meilleur tour devient un fantôme qui roule avec toi."],
        ),
        Choice::Mode(Mode::Elimination) => (
            "Élimination",
            "Ne sois jamais le dernier.",
            ["Quand le premier boucle un tour, le dernier est éliminé.", "Pas de ligne d'arrivée : on tourne jusqu'au dernier en lice.", "Les objets sont de la partie."],
        ),
        Choice::Mode(Mode::Drift) => (
            "Dérapage",
            "90 secondes pour glisser le plus possible.",
            ["Plus tu glisses vite et longtemps, plus tu marques.", "Un nouveau dérapage en moins de 2 s monte le multiplicateur.", "Une chute ou un gros choc le remet à 1."],
        ),
        Choice::Mode(Mode::Battle) => (
            "Bataille",
            "Pas de course : une arène, des objets et 3 vies.",
            ["Ramasse les cubes et touche les autres.", "Chaque coup reçu coûte une vie, le bouclier en absorbe un.", "Le dernier debout gagne, ou celui qui a le plus de vies à 150 s."],
        ),
        Choice::Mode(Mode::Daily) => (
            "Circuit du jour",
            "Un nouveau circuit chaque jour, le même pour tout le monde.",
            ["Circuit et météo tirés au hasard pour la journée.", "Une course normale en 3 tours.", "Ton meilleur temps du jour est gardé."],
        ),
    }
}

fn menu(p: &mut ChildSpawnerCommands, pen: &Pen, ui: &Ui, profile: &Profile, race: &Race) {
    let label = |p: &mut ChildSpawnerCommands, s: &str| {
        p.spawn(pen.text(s, 14.0, 600, SOFT));
    };
    // Left: modes, circuit, weather
    p.spawn((
        Node { position_type: PositionType::Absolute, left: Val::Px(48.0), top: Val::Px(40.0), bottom: Val::Px(40.0), width: Val::Px(640.0), padding: UiRect::all(Val::Px(34.0)), justify_content: JustifyContent::SpaceBetween, ..round(column(14.0), 24.0) },
        BackgroundColor(PANEL),
        shadow(),
    ))
    .with_children(|p| {
        title(p, pen, 66.0);
        p.spawn(column(10.0)).with_children(|p| {
            label(p, "MODE DE JEU");
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), ..row(8.0) }).with_children(|p| {
                let all = [Mode::Race, Mode::TimeTrial, Mode::Elimination, Mode::Drift, Mode::Battle, Mode::Daily].map(Choice::Mode);
                for c in all.into_iter().chain([Choice::Championship]) {
                    button(p, pen, Action::Choose(c), mode_text(c).0, 19.0, ui.choice == c, Node { flex_grow: 1.0, ..default() });
                }
            });
            let (_, tagline, rules) = mode_text(ui.choice);
            p.spawn((pen.text(tagline, 21.0, 600, INK), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
            for rule in rules {
                p.spawn(row(10.0)).with_children(|p| {
                    p.spawn((round(Node { width: Val::Px(6.0), height: Val::Px(6.0), flex_shrink: 0.0, ..default() }, 3.0), BackgroundColor(ORANGE)));
                    p.spawn(pen.text(rule, 17.0, 400, SOFT));
                });
            }
        });
        p.spawn(column(10.0)).with_children(|p| match ui.choice {
            Choice::Championship => {
                label(p, "MANCHES");
                let Some(c) = &profile.championship else { return };
                for (i, r) in c.plan.iter().enumerate() {
                    let color = if i < c.round { GOLD } else if i == c.round { INK } else { Color::srgba(0.86, 0.84, 0.96, 0.38) };
                    let result = c.results[i].map_or(String::new(), |(rank, t)| format!("   {rank}{} · {}", if rank == 1 { "er" } else { "e" }, clock(t)));
                    p.spawn(pen.text(format!("{}   {}{result}", i + 1, r.describe()), 17.0, if i == c.round { 700 } else { 400 }, color));
                }
                if c.round > 0 {
                    button(p, pen, Action::NewChampionship, "Nouveau championnat", 16.0, false, Node { align_self: AlignSelf::Start, ..default() });
                }
            }
            Choice::Mode(mode) => {
                if !matches!(mode, Mode::Battle | Mode::Daily) {
                    label(p, "CIRCUIT");
                    p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), ..row(8.0) }).with_children(|p| {
                        for (i, name) in CIRCUITS.iter().enumerate() {
                            let n = i as u32 + 1;
                            button(p, pen, Action::Circuit(n), name, 17.0, ui.circuit == n, Node { width: Val::Px(280.0), flex_grow: 1.0, ..default() });
                        }
                    });
                    let record = |k: String| profile.records.get(&k).map(|r| r.best);
                    let line = match mode {
                        Mode::Drift => record(format!("drift:{}", ui.circuit)).map(|s| format!("Record de dérapage : {s:.0} pts")),
                        _ => record(ui.circuit.to_string()).map(|t| format!("Meilleur tour : {}", clock(t))),
                    };
                    if let Some(line) = line {
                        p.spawn(pen.text(line, 16.0, 500, GOLD));
                    }
                }
                if mode != Mode::Daily {
                    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, margin: UiRect::top(Val::Px(6.0)), ..row(10.0) }).with_children(|p| {
                        p.spawn(row(8.0)).with_children(|p| {
                            button(p, pen, Action::Weather(-1), "‹", 20.0, false, default());
                            p.spawn(Node { width: Val::Px(210.0), justify_content: JustifyContent::Center, ..default() }).with_children(|p| {
                                p.spawn(pen.text(ui.weather.map_or("Météo au hasard", |w| SCENARIOS[w].name), 18.0, 500, INK));
                            });
                            button(p, pen, Action::Weather(1), "›", 20.0, false, default());
                        });
                        button(p, pen, Action::Night, if ui.night { "Nuit" } else { "Jour" }, 18.0, ui.night, Node { width: Val::Px(130.0), ..default() });
                    });
                }
            }
        });
        p.spawn((
            Action::Go,
            Hovered(false),
            Look(Color::NONE, Color::WHITE),
            BackgroundColor(Color::NONE),
            round(Node { height: Val::Px(74.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() }, 16.0),
            sunset(PI / 2.0),
            BoxShadow::new(Color::srgba(1.0, 0.3, 0.4, 0.4), Val::ZERO, Val::Px(6.0), Val::ZERO, Val::Px(28.0)),
        ))
        .with_children(|p| {
            p.spawn((pen.text("EN PISTE", 32.0, 700, Color::WHITE), Pickable::IGNORE));
        });
    });

    // Bottom right: vehicle and colour
    let spec = profile.vehicle().spec();
    p.spawn((
        Node { position_type: PositionType::Absolute, right: Val::Px(48.0), bottom: Val::Px(40.0), width: Val::Px(820.0), padding: UiRect::all(Val::Px(26.0)), ..round(column(14.0), 24.0) },
        BackgroundColor(PANEL),
        shadow(),
    ))
    .with_children(|p| {
        p.spawn(row(8.0)).with_children(|p| {
            for kind in VehicleKind::ALL {
                button(p, pen, Action::Vehicle(kind), kind.spec().label, 20.0, kind == profile.vehicle(), Node { flex_grow: 1.0, ..default() });
            }
        });
        p.spawn(pen.text(spec.blurb, 17.0, 400, SOFT));
        p.spawn(row(24.0)).with_children(|p| {
            let kinds = VehicleKind::ALL.map(|k| k.spec());
            let share = |v: f32, f: &dyn Fn(&aikart_sim::vehicle::VehicleSpec) -> f32| {
                let (lo, hi) = kinds.iter().fold((f32::MAX, f32::MIN), |(lo, hi), k| (lo.min(f(k)), hi.max(f(k))));
                lerp(0.35, 1.0, (v - lo) / (hi - lo).max(0.001))
            };
            for (name, v) in [
                ("Vitesse", share(spec.top, &|k| k.top)),
                ("Accélération", share(spec.accel, &|k| k.accel)),
                ("Adhérence", share(spec.grip, &|k| k.grip)),
                ("Poids", share(spec.mass, &|k| k.mass)),
            ] {
                p.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..column(6.0) }).with_children(|p| {
                    p.spawn(pen.text(name, 14.0, 500, SOFT));
                    p.spawn((round(Node { height: Val::Px(7.0), overflow: Overflow::clip(), ..default() }, 4.0), BackgroundColor(TILE))).with_children(|p| {
                        p.spawn((round(Node { width: Val::Percent(v * 100.0), height: Val::Percent(100.0), ..default() }, 4.0), sunset(PI / 2.0)));
                    });
                });
            }
        });
        p.spawn(row(10.0)).with_children(|p| {
            for (i, c) in KART_COLORS.iter().enumerate() {
                let open = i < profile.unlocked();
                let chosen = i == profile.color_index();
                let color = if open { css(*c) } else { css(*c).with_alpha(0.16) };
                p.spawn((
                    Action::Colour(i),
                    Hovered(false),
                    Look(color, if open { color.lighter(0.12) } else { color }),
                    BackgroundColor(color),
                    round(Node { width: Val::Px(46.0), height: Val::Px(46.0), border: UiRect::all(Val::Px(3.0)), ..default() }, 23.0),
                    BorderColor::from(if chosen { Color::WHITE } else { Color::NONE }),
                ));
            }
        });
    });

    // Top right: what awaits
    let w = &race.world;
    p.spawn((Node { position_type: PositionType::Absolute, right: Val::Px(56.0), top: Val::Px(44.0), align_items: AlignItems::End, ..column(4.0) }, Pickable::IGNORE)).with_children(|p| {
        let name = match ui.choice {
            Choice::Championship => format!("Manche {} / {ROUNDS}", ui.round.unwrap_or(0) + 1),
            Choice::Mode(Mode::Battle) => "Arène".into(),
            Choice::Mode(Mode::Daily) => "Circuit du jour".into(),
            _ => CIRCUITS[ui.circuit as usize - 1].into(),
        };
        p.spawn((pen.text(name, 46.0, 700, INK), TextShadow { offset: Vec2::splat(2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.5) }));
        let mut line = format!("{:.0} m", w.track.length);
        if !w.config.mode.endless() && !w.track.arena {
            line += &if w.config.laps == 1 { " · un seul tour".into() } else { format!(" · {} tours", w.config.laps) };
        }
        if let Some(r) = &profile.rival {
            line += &format!(" · rival : {}", r.name);
        }
        p.spawn((pen.text(line, 20.0, 500, INK), TextShadow { offset: Vec2::splat(1.5), color: Color::srgba(0.0, 0.0, 0.0, 0.5) }));
    });
}

/// Position on the map (0..1) of a point of the world
fn on_map(track: &Track, p: Vec3) -> Vec2 {
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for k in 0..64 {
        let q = track.frame(k as f32 / 64.0).pos.xz();
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let size = (hi - lo).max_element() + track.width() * 2.0;
    let at = (p.xz() - (lo + hi) / 2.0) / size;
    Vec2::splat(0.5) + at * 0.94
}

fn map_image(track: &Track) -> Image {
    const N: usize = 460;
    let mut cover = vec![[0.0f32; 2]; N * N];
    let steps = 1600;
    for k in 0..steps {
        let c = on_map(track, track.frame(k as f32 / steps as f32).pos) * N as f32;
        let (x, y) = (c.x as i32, c.y as i32);
        for j in (y - 12).max(0)..(y + 13).min(N as i32) {
            for i in (x - 12).max(0)..(x + 13).min(N as i32) {
                let d = c.distance(Vec2::new(i as f32 + 0.5, j as f32 + 0.5));
                let cell = &mut cover[j as usize * N + i as usize];
                cell[0] = cell[0].max((9.5 - d).clamp(0.0, 1.0));
                cell[1] = cell[1].max((5.5 - d).clamp(0.0, 1.0));
            }
        }
    }
    let data = cover.iter().flat_map(|c| [(c[1] * 255.0) as u8, (c[1] * 255.0) as u8, (c[1] * 255.0) as u8, (c[0].max(c[1]) * lerp(150.0, 245.0, c[1])) as u8]).collect();
    Image::new(Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

fn display(p: &mut ChildSpawnerCommands, pen: &Pen, race: &Race, map: Handle<Image>) {
    let w = &race.world;
    let mode = w.config.mode;
    let glass = || (BackgroundColor(Color::srgba(0.04, 0.025, 0.08, 0.5)), Pickable::IGNORE);
    let deep = || TextShadow { offset: Vec2::splat(2.0), color: Color::srgba(0.0, 0.0, 0.0, 0.55) };
    // Top left: position, lap, times
    p.spawn(Node { position_type: PositionType::Absolute, left: Val::Px(38.0), top: Val::Px(26.0), ..column(8.0) }).with_children(|p| {
        if mode.opponents() {
            p.spawn(Node { align_items: AlignItems::End, ..row(4.0) }).with_children(|p| {
                p.spawn((Show::Rank, pen.text("", 118.0, 700, INK), deep()));
                p.spawn(Node { margin: UiRect::bottom(Val::Px(18.0)), ..row(8.0) }).with_children(|p| {
                    p.spawn((Show::Suffix, pen.text("", 38.0, 700, INK), deep()));
                    p.spawn((Show::Field, pen.text("", 30.0, 500, SOFT), deep()));
                });
            });
        }
        p.spawn((round(Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(12.0)), ..column(4.0) }, 12.0), glass())).with_children(|p| {
            p.spawn((Show::Lap, pen.text("", 24.0, 700, INK)));
            p.spawn((Show::Time, pen.text("", 24.0, 500, INK)));
            p.spawn((Show::Best, pen.text("", 17.0, 400, SOFT)));
        });
    });
    // Top right: map and weather
    p.spawn(Node { position_type: PositionType::Absolute, right: Val::Px(34.0), top: Val::Px(26.0), align_items: AlignItems::End, ..column(8.0) }).with_children(|p| {
        p.spawn((round(Node { width: Val::Px(MAP), height: Val::Px(MAP), ..default() }, 16.0), glass())).with_children(|p| {
            p.spawn((ImageNode::new(map), Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }));
            for k in (0..w.karts.len()).rev() {
                let size = if k == 0 { 17.0 } else { 12.0 };
                p.spawn((
                    Show::Dot(k),
                    round(Node { position_type: PositionType::Absolute, width: Val::Px(size), height: Val::Px(size), border: UiRect::all(Val::Px(if k == 0 { 3.0 } else { 1.5 })), ..default() }, size / 2.0),
                    BackgroundColor(css(w.karts[k].color)),
                    BorderColor::from(if k == 0 { Color::WHITE } else if w.karts[k].rival { PINK } else { Color::srgba(0.0, 0.0, 0.0, 0.7) }),
                ));
            }
        });
        p.spawn((Show::Weather, pen.text("", 17.0, 500, INK), deep()));
    });
    // Bottom left: item and coins
    p.spawn(Node { position_type: PositionType::Absolute, left: Val::Px(38.0), bottom: Val::Px(34.0), align_items: AlignItems::Start, ..column(10.0) }).with_children(|p| {
        if mode.coins() {
            p.spawn((round(Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)), ..row(10.0) }, 20.0), glass())).with_children(|p| {
                p.spawn((round(Node { width: Val::Px(20.0), height: Val::Px(20.0), border: UiRect::all(Val::Px(3.0)), ..default() }, 10.0), BackgroundColor(GOLD), BorderColor::from(Color::srgb(0.8, 0.55, 0.08))));
                p.spawn((Show::Coins, pen.text("", 22.0, 700, INK)));
            });
        }
        if mode.opponents() {
            p.spawn((
                Show::ItemBox,
                round(Node { padding: UiRect::axes(Val::Px(24.0), Val::Px(16.0)), border: UiRect::all(Val::Px(2.0)), align_items: AlignItems::Center, min_width: Val::Px(230.0), ..column(2.0) }, 14.0),
                BorderColor::from(Color::srgb(0.72, 0.5, 1.0)),
                glass(),
            ))
            .with_children(|p| {
                p.spawn((Show::Item, pen.text("", 28.0, 700, INK)));
                p.spawn(pen.text("ESPACE", 13.0, 500, SOFT));
            });
        }
    });
    // Bottom right: speed
    p.spawn(Node { position_type: PositionType::Absolute, right: Val::Px(40.0), bottom: Val::Px(30.0), align_items: AlignItems::End, ..column(4.0) }).with_children(|p| {
        p.spawn(Node { align_items: AlignItems::End, ..row(8.0) }).with_children(|p| {
            p.spawn((Show::Speed, pen.text("0", 96.0, 700, INK), deep()));
            p.spawn((pen.text("km/h", 24.0, 500, SOFT), Node { margin: UiRect::bottom(Val::Px(17.0)), ..default() }));
        });
        p.spawn((round(Node { width: Val::Px(290.0), height: Val::Px(10.0), overflow: Overflow::clip(), ..default() }, 5.0), glass())).with_children(|p| {
            p.spawn((Show::SpeedBar, round(Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, 5.0), sunset(PI / 2.0)));
        });
    });
    // Middle: countdown and messages
    p.spawn(Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), top: Val::Percent(17.0), align_items: AlignItems::Center, ..column(10.0) }).with_children(|p| {
        p.spawn((
            Show::WrongWay,
            round(Node { padding: UiRect::axes(Val::Px(30.0), Val::Px(12.0)), ..default() }, 14.0),
            BackgroundColor(Color::srgba(0.85, 0.08, 0.12, 0.85)),
        ))
        .with_children(|p| {
            p.spawn(pen.text("SENS INVERSE ! Fais demi-tour", 32.0, 700, Color::WHITE));
        });
        p.spawn((Show::Banner, pen.text("", 40.0, 700, Color::WHITE), deep()));
        p.spawn((Show::Count, pen.text("", 220.0, 700, Color::WHITE), deep()));
    });
}

fn results(p: &mut ChildSpawnerCommands, pen: &Pen, ui: &Ui, report: &Report, race: &Race) {
    let w = &race.world;
    p.spawn(pen.text(report.title.clone(), 62.0, 700, if report.rank == 1 { GOLD } else { INK }));
    if let Some(note) = &report.note {
        p.spawn(pen.text(note.clone(), 19.0, 500, ORANGE));
    }
    p.spawn(Node { column_gap: Val::Px(56.0), margin: UiRect::axes(Val::ZERO, Val::Px(16.0)), ..default() }).with_children(|p| {
        if w.config.mode.opponents() {
            p.spawn(Node { width: Val::Px(400.0), ..column(6.0) }).with_children(|p| {
                let mut order: Vec<usize> = (0..w.karts.len()).collect();
                order.sort_by_key(|&k| if k == 0 { report.rank * 2 } else { w.rank(k) * 2 + 1 });
                for (i, &k) in order.iter().enumerate() {
                    let me = k == 0;
                    let kart = &w.karts[k];
                    p.spawn((
                        round(Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)), ..row(12.0) }, 8.0),
                        BackgroundColor(if me { Color::srgba(1.0, 0.35, 0.42, 0.35) } else { TILE }),
                    ))
                    .with_children(|p| {
                        p.spawn((pen.text(format!("{}", i + 1), 19.0, 700, if i == 0 { GOLD } else { INK }), Node { width: Val::Px(24.0), ..default() }));
                        p.spawn((round(Node { width: Val::Px(14.0), height: Val::Px(14.0), ..default() }, 7.0), BackgroundColor(css(kart.color))));
                        p.spawn((pen.text(kart.name.clone(), 19.0, if me { 700 } else { 400 }, INK), Node { flex_grow: 1.0, ..default() }));
                        let end = match kart.finish_time {
                            Some(t) => clock(t),
                            None if kart.out => "éliminé".into(),
                            None => String::new(),
                        };
                        p.spawn(pen.text(end, 17.0, 400, SOFT));
                    });
                }
            });
        }
        p.spawn(Node { min_width: Val::Px(260.0), ..column(16.0) }).with_children(|p| {
            for (name, value) in &report.lines {
                p.spawn(column(2.0)).with_children(|p| {
                    p.spawn(pen.text(name.clone(), 15.0, 500, SOFT));
                    p.spawn(pen.text(value.clone(), 34.0, 700, INK));
                });
            }
        });
    });
    p.spawn(row(12.0)).with_children(|p| {
        let next = if report.next_round && ui.round.is_some_and(|r| r + 1 < ROUNDS) { "Manche suivante" } else { "Rejouer" };
        button(p, pen, Action::Restart, next, 23.0, true, Node { min_width: Val::Px(230.0), ..default() });
        button(p, pen, Action::Menu, "Menu principal", 21.0, false, Node { min_width: Val::Px(230.0), ..default() });
    });
}

/// Keeps the display up to date; a text is only laid out again when it changes
fn refresh(
    ui: Res<Ui>,
    race: Option<Res<Race>>,
    shaders: Res<Shaders>,
    time: Res<Time>,
    mut nodes: Query<(&Show, &mut Node, &mut Visibility, Option<&mut Text>, Option<&mut TextColor>, Option<&mut UiTransform>)>,
) {
    let Some(race) = race else { return };
    let w = &race.world;
    let me = &w.karts[0];
    let mode = w.config.mode;
    let rank = w.final_rank.unwrap_or_else(|| w.rank(0));
    let kmh = me.body.vel.length() * 4.0;
    for (show, mut node, mut visible, text, color, turn) in &mut nodes {
        let mut shown = true;
        let mut words: Option<String> = None;
        match show {
            Show::Rank => words = Some(rank.to_string()),
            Show::Suffix => words = Some(if rank == 1 { "er" } else { "e" }.into()),
            Show::Field => words = Some(format!("/ {}", w.in_race())),
            Show::Lap => {
                words = Some(match mode {
                    Mode::Drift => format!("{:.0} pts  ×{}", w.drift_score.score, w.drift_score.combo),
                    Mode::Battle => format!("{} vie{}", me.lives.max(0), if me.lives > 1 { "s" } else { "" }),
                    _ if mode.endless() => format!("Tour {}", me.lap.max(0) + 1),
                    _ => format!("Tour {} / {}", (me.lap.max(0) as u32 + 1).min(w.config.laps), w.config.laps),
                })
            }
            Show::Time => {
                words = Some(match mode.time_limit() {
                    Some(limit) => clock((limit - w.time).max(0.0)),
                    None => clock(w.time),
                })
            }
            Show::Best => {
                shown = w.best_lap.is_some();
                words = w.best_lap.map(|t| format!("Meilleur tour {}", clock(t)));
            }
            Show::Speed => words = Some(format!("{kmh:.0}")),
            Show::SpeedBar => {
                let width = Val::Percent((kmh / 1.6).min(100.0).round());
                if node.width != width {
                    node.width = width;
                }
            }
            Show::Item => words = me.item.map(|i| i.label().to_string()),
            Show::ItemBox => shown = me.item.is_some(),
            Show::Coins => words = Some(me.body.coins.to_string()),
            Show::Weather => words = Some(format!("{}{}", SCENARIOS[w.weather.scenario].name, if w.config.night { " · nuit" } else { "" })),
            Show::WrongWay => shown = w.wrong_way > 1.0 && (time.elapsed_secs() * 2.5).fract() < 0.7,
            Show::Banner => {
                shown = ui.banner.1 > 0.0;
                words = Some(ui.banner.0.clone());
                if let Some(mut c) = color {
                    c.set_if_neq(TextColor(Color::WHITE.with_alpha((ui.banner.1 * 2.5).min(1.0))));
                }
            }
            Show::Count => {
                let (label, age) = match w.phase {
                    Phase::Countdown(left) => ((left.ceil().max(1.0) as u32).to_string(), 1.0 - left.fract()),
                    Phase::Racing if w.time < 0.9 => ("GO !".into(), w.time),
                    _ => (String::new(), 1.0),
                };
                shown = !label.is_empty();
                words = Some(label);
                if let Some(mut c) = color {
                    c.set_if_neq(TextColor(Color::WHITE.with_alpha((1.6 - age * 1.5).clamp(0.0, 1.0))));
                }
                if let Some(mut t) = turn {
                    t.scale = Vec2::splat(1.0 + 0.7 * (-age * 9.0).exp());
                }
            }
            Show::Dot(k) => {
                if let Some(kart) = w.karts.get(*k) {
                    shown = !kart.out;
                    let half = if *k == 0 { 8.5 } else { 6.0 };
                    let at = on_map(&w.track, race.pose(*k).pos) * MAP - half;
                    node.left = Val::Px((at.x * 2.0).round() / 2.0);
                    node.top = Val::Px((at.y * 2.0).round() / 2.0);
                }
            }
            Show::Loading => {
                let done = shaders.total() - shaders.waiting().min(shaders.total());
                words = Some(if shaders.total() == 0 { "Préparation du circuit".into() } else { format!("Préparation des images · {done} / {}", shaders.total()) });
            }
            Show::LoadingBar => {
                let total = shaders.total().max(100) as f32;
                node.width = Val::Percent((shaders.total() - shaders.waiting().min(shaders.total())) as f32 / total * 100.0);
            }
        }
        if let (Some(mut text), Some(words)) = (text, words) {
            if text.0 != words {
                text.0 = words;
            }
        }
        visible.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// `--ui parcours`: uses every button in turn, to find what breaks
fn rehearse(mut commands: Commands, ui: Res<Ui>, race: Option<Res<Race>>, shaders: Res<Shaders>, mut step: Local<usize>, mut wait: Local<u32>) {
    if race.is_none() || shaders.total() < 40 {
        return;
    }
    *wait += 1;
    if *wait < 14 {
        return;
    }
    *wait = 0;
    let mut list: Vec<Action> = vec![];
    for mode in [Mode::TimeTrial, Mode::Elimination, Mode::Drift, Mode::Battle, Mode::Daily, Mode::Race] {
        list.extend([Action::Choose(Choice::Mode(mode)), Action::Go, Action::Restart]);
        if mode == Mode::TimeTrial {
            list.push(Action::EndTrial);
        }
        list.push(Action::Menu);
    }
    list.extend((1..=CROSSING).map(Action::Circuit));
    list.extend(VehicleKind::ALL.map(Action::Vehicle));
    list.extend([Action::Colour(1), Action::Colour(12), Action::Night]);
    list.extend([Action::Weather(1); 3]);
    list.extend([Action::Weather(-1); 5]);
    list.extend([Action::Choose(Choice::Championship), Action::Go, Action::Menu, Action::NewChampionship, Action::Quit]);
    if let Some(action) = list.get(*step).copied() {
        info!("capture: {} / {} {:?} from {:?}", *step + 1, list.len(), action, ui.screen);
        commands.queue(move |w: &mut World| perform(w, action));
    }
    *step += 1;
}
