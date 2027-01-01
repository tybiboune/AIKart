//! AI Kart, native edition for PC.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod capture;
mod game;
mod gfx;
mod ui;

use bevy::prelude::*;
use bevy::render::settings::{MemoryHints, PowerPreference, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::{ExitCondition, PresentMode, WindowMode, WindowResolution};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, option, path] = &args[..] {
        if option == "--son" {
            audio::demo(path).expect("sound file");
            return;
        }
    }
    let (script, tour) = capture::Tour::from_args().unwrap_or_else(|| (capture::Script::from_args(), default()));
    let capturing = script.folder.is_some();
    if let Some(folder) = &script.folder {
        std::fs::create_dir_all(folder).expect("capture folder");
        // Old pictures of the same name would be taken for new ones
        for s in std::iter::once(&script).chain(tour.all()) {
            for k in 0..s.times.len() {
                let _ = std::fs::remove_file(format!("{folder}/{}-{k}.png", s.name));
            }
        }
    }
    let window = Window {
        title: "AI Kart".into(),
        resolution: WindowResolution::new(1920, 1080).with_scale_factor_override(1.0),
        present_mode: PresentMode::AutoVsync,
        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
        ..default()
    };
    let render = RenderPlugin {
        render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { power_preference: PowerPreference::HighPerformance, memory_hints: MemoryHints::MemoryUsage, ..default() })),
        ..default()
    };
    let mut app = App::new();
    let engine = DefaultPlugins.set(render);
    if capturing {
        // No window at all: the pictures are drawn off screen, whoever uses the computer sees nothing of it
        app.add_plugins(engine.set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>());
    } else {
        app.add_plugins(engine.set(WindowPlugin { primary_window: Some(window), ..default() }));
    }
    app.init_resource::<game::View>()
        .init_resource::<game::PlayerInput>()
        .init_resource::<game::Happened>()
        .init_resource::<game::Paused>()
        .insert_resource(script)
        .insert_resource(tour)
        .add_plugins((gfx::GraphicsPlugin, ui::UiPlugin))
        .add_systems(Startup, first_race)
        .add_systems(PreUpdate, game::read_keys.after(bevy::input::InputSystems))
        .add_systems(Update, (game::advance, game::rumble.after(game::advance)));
    if capturing {
        app.add_plugins(capture::CapturePlugin);
    } else {
        app.add_plugins(audio::SoundPlugin);
    }
    app.run();
}

fn first_race(mut commands: Commands, script: Res<capture::Script>) {
    commands.insert_resource(script.race(1));
}
