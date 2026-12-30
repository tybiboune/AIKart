//! Runs the simulation at its own fixed pace and hands its state to the display.

use crate::gfx::sky::Daylight;
use aikart_sim::track::{LevelKind, LevelSpec};
use aikart_sim::vehicle::VehicleKind;
use aikart_sim::world::{Controls, Event, Mode, Pose, RaceConfig, World as Sim, STEP};
use bevy::prelude::*;

/// Belongs to the current circuit: removed when it changes
#[derive(Component)]
pub struct Level;

#[derive(Resource)]
pub struct Race {
    pub id: u32,
    pub world: Sim,
    /// Position of the display between the last two steps, 0..1
    pub blend: f32,
    pub daylight: Daylight,
    left: f32,
}
impl Race {
    pub fn new(id: u32, config: RaceConfig, daylight: Daylight) -> Self {
        Self { id, world: Sim::new(config), blend: 1.0, daylight, left: 0.0 }
    }
    pub fn pose(&self, k: usize) -> Pose {
        let kart = &self.world.karts[k];
        let (a, b) = (kart.prev, &kart.body);
        // A respawn is a jump, not a movement
        if a.pos.distance_squared(b.pos) > 9.0 {
            return Pose { pos: b.pos, rot: b.rot };
        }
        Pose { pos: a.pos.lerp(b.pos, self.blend), rot: a.rot.slerp(b.rot, self.blend) }
    }
}

/// What the camera looks at
#[derive(Resource)]
pub struct View {
    pub kart: usize,
    pub distance: f32,
    pub snap: bool,
    pub fixed: Option<Transform>,
    /// Only the player's kart is shown, as in the menu
    pub alone: bool,
}
impl Default for View {
    fn default() -> Self {
        Self { kart: 0, distance: 7.5, snap: false, fixed: None, alone: false }
    }
}

#[derive(Resource, Default)]
pub struct PlayerInput(pub Controls);

/// The race stands still
#[derive(Resource, Default)]
pub struct Paused(pub bool);

/// What happened during the frame, for the effects, the sounds and the interface
#[derive(Resource, Default)]
pub struct Happened(pub Vec<Event>);

/// Hour of the day of each circuit: (laps, height of the sun, direction of the sun)
pub fn circuit(number: u32) -> (u32, f32, f32) {
    match number {
        1 => (3, 28.0, 160.0),
        2 => (3, 14.0, 120.0),
        3 => (4, 40.0, 70.0),
        4 => (4, 6.0, 220.0),
        5 => (5, 18.0, 30.0),
        6 => (3, 32.0, 200.0),
        7 => (3, 12.0, 100.0),
        _ => (2, 26.0, 140.0),
    }
}

pub fn daylight(elevation: f32, azimuth: f32, night: bool) -> Daylight {
    let height = elevation.to_radians().sin();
    Daylight {
        elevation: elevation.to_radians(),
        azimuth: azimuth.to_radians(),
        night: night as u32 as f32,
        ev100: if night { 0.8 } else { 11.0 + 3.2 * height.powf(0.6) },
    }
}

pub fn config(number: u32, seed: u32) -> RaceConfig {
    RaceConfig {
        level: LevelSpec { number, kind: LevelKind::Circuit, seed, style: None },
        mode: Mode::Race,
        laps: circuit(number).0,
        weather: Some(0),
        night: false,
        vehicle: VehicleKind::Kart,
        color: 0xe53935,
        skill: 1.0,
        rival: None,
        ghost: None,
    }
}

pub fn read_keys(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut input: ResMut<PlayerInput>, mut view: ResMut<View>, mut wheel: MessageReader<bevy::input::mouse::MouseWheel>) {
    let any = |list: &[KeyCode]| keys.any_pressed(list.iter().copied()) as u32 as f32;
    // Physical keys: ZQSD on a French keyboard, WASD on an English one
    input.0 = Controls {
        throttle: any(&[KeyCode::KeyW, KeyCode::ArrowUp]),
        brake: any(&[KeyCode::KeyS, KeyCode::ArrowDown]),
        steer: any(&[KeyCode::KeyA, KeyCode::ArrowLeft]) - any(&[KeyCode::KeyD, KeyCode::ArrowRight]),
        drift: any(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]) > 0.0,
        use_item: keys.just_pressed(KeyCode::Space) || (input.0.use_item && !keys.just_released(KeyCode::Space)),
    };
    if let Some(pad) = pads.iter().next() {
        let c = &mut input.0;
        c.throttle = c.throttle.max(pad.get(GamepadButton::RightTrigger2).unwrap_or(0.0)).max(pad.pressed(GamepadButton::South) as u32 as f32);
        c.brake = c.brake.max(pad.get(GamepadButton::LeftTrigger2).unwrap_or(0.0));
        let stick = pad.left_stick().x;
        if stick.abs() > 0.08 {
            // Gentle around the middle, full at the end
            c.steer = (c.steer - stick * stick.abs().powf(0.5)).clamp(-1.0, 1.0);
        }
        c.drift |= pad.any_pressed([GamepadButton::RightTrigger, GamepadButton::LeftTrigger]);
        c.use_item |= pad.pressed(GamepadButton::West);
    }
    for w in wheel.read() {
        view.distance = (view.distance - w.y * 0.7).clamp(4.5, 26.0);
    }
}

pub fn advance(time: Res<Time>, race: Option<ResMut<Race>>, input: Res<PlayerInput>, paused: Res<Paused>, mut happened: ResMut<Happened>) {
    happened.0.clear();
    if paused.0 {
        return;
    }
    let Some(mut race) = race else { return };
    // The race changes at every frame: only a new one must rebuild the scenery
    let race = race.bypass_change_detection();
    race.left = (race.left + time.delta_secs()).min(0.1);
    while race.left >= STEP {
        race.left -= STEP;
        race.world.step(&input.0);
        happened.0.append(&mut race.world.events);
    }
    race.blend = race.left / STEP;
}

