//! Every sound is computed as the game runs, nothing is recorded: engines, tyres, wind, rain, items.

use crate::game::{Happened, Paused, PlayerInput, Race};
use crate::ui::{Save, Screen, Ui};
use aikart_sim::physics::{Body, Surface};
use aikart_sim::world::Event;
use bevy::audio::{AddAudioSource, AudioPlayer, Decodable, Source};
use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::num::NonZero;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RATE: f32 = 48_000.0;
/// Samples computed with the same settings
const BLOCK: usize = 32;

/// Continuous voices: what the game asks for
#[derive(Clone, Copy, Default, Debug)]
struct Wanted {
    engine: Engine,
    rival: Engine,
    rival_pan: f32,
    squeal: f32,
    squeal_pitch: f32,
    hiss: f32,
    gravel: f32,
    rumble: f32,
    rumble_pitch: f32,
    scrape: f32,
    wind: f32,
    rain: f32,
    /// 0 outside, 1 in a tunnel
    echo: f32,
    volume: f32,
}
#[derive(Clone, Copy, Default, Debug)]
struct Engine {
    /// Firings per second
    pitch: f32,
    /// 0..1: how open the throttle is
    load: f32,
    gain: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Wave {
    Sine,
    Triangle,
    Saw,
    Low,
    Band,
    High,
}
/// A sound with a beginning and an end: a tone, or filtered noise, that glides from one pitch to another
#[derive(Clone, Copy, Debug)]
struct Note {
    wave: Wave,
    from: f32,
    to: f32,
    start: f32,
    attack: f32,
    length: f32,
    level: f32,
    q: f32,
    vibrato: (f32, f32),
}
fn tone(wave: Wave, from: f32, to: f32, start: f32, length: f32, level: f32) -> Note {
    Note { wave, from, to, start, attack: (length / 4.0).min(0.012), length, level, q: 1.0, vibrato: (0.0, 0.0) }
}
fn noise(wave: Wave, from: f32, to: f32, q: f32, start: f32, attack: f32, length: f32, level: f32) -> Note {
    Note { wave, from, to, start, attack, length, level, q, vibrato: (0.0, 0.0) }
}
impl Note {
    fn trembling(self, depth: f32, rate: f32) -> Self {
        Self { vibrato: (depth, rate), ..self }
    }
}

struct Playing {
    note: Note,
    age: f32,
    phase: f32,
    filter: Filter,
    left: f32,
    right: f32,
}

/// Two-pole filter that stays stable when its pitch moves
#[derive(Clone, Copy, Default)]
struct Filter {
    a: f32,
    b: f32,
    g: f32,
    k: f32,
}
impl Filter {
    fn tune(&mut self, pitch: f32, q: f32) {
        self.g = (std::f32::consts::PI * pitch.clamp(15.0, RATE * 0.45) / RATE).tan();
        self.k = 1.0 / q;
    }
    /// (low, band, high)
    fn run(&mut self, x: f32) -> (f32, f32, f32) {
        let d = 1.0 / (1.0 + self.g * (self.g + self.k));
        let band = d * (self.a + self.g * (x - self.b));
        let low = self.b + self.g * band;
        self.a = 2.0 * band - self.a;
        self.b = 2.0 * low - self.b;
        (low, band, x - self.k * band - low)
    }
}

#[derive(Default)]
struct Board {
    wanted: Wanted,
    notes: Vec<Playing>,
}
#[derive(Resource, Clone, Default)]
struct Desk(Arc<Mutex<Board>>);

#[derive(Default)]
struct Motor {
    now: Engine,
    phase: f32,
    half: f32,
    /// Each explosion is a little different from the last
    uneven: f32,
    filter: Filter,
    body: Filter,
}
impl Motor {
    fn settle(&mut self, wanted: &Engine) {
        self.now.pitch += (wanted.pitch - self.now.pitch) * 0.03;
        self.now.load += (wanted.load - self.now.load) * 0.012;
        self.now.gain += (wanted.gain - self.now.gain) * 0.01;
        self.filter.tune(420.0 + 2600.0 * self.now.load + self.now.pitch * 5.0, 1.1);
        self.body.tune(110.0 + self.now.pitch * 0.9, 1.6);
    }
    fn next(&mut self, hiss: f32) -> f32 {
        self.phase += self.now.pitch / RATE;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.half = 1.0 - self.half;
            self.uneven = 1.0 + hiss * 0.16;
        }
        // The burst of an exhaust: sharp front, then the pipe rings
        let p = self.phase;
        let burst = (-p * 5.5).exp() * (1.0 - (-p * 60.0).exp()) * 2.0 - 0.33;
        let ring = (p * TAU * 3.0).sin() * (-p * 3.2).exp() * 0.5;
        let beat = if self.half > 0.5 { 1.0 } else { 0.78 };
        let raw = (burst + ring) * beat * self.uneven + hiss * (0.05 + 0.13 * self.now.load) * (1.0 - p);
        let (low, band, _) = self.filter.run(raw);
        let (_, chest, _) = self.body.run(raw);
        ((low + band * 0.35 + chest * 0.7) * (1.2 + self.now.load * 1.2)).tanh() * self.now.gain
    }
}

/// The mixer: runs on the sound card's own thread
pub struct Mixer {
    desk: Desk,
    now: Wanted,
    playing: Vec<Playing>,
    seed: u32,
    engine: Motor,
    rival: Motor,
    filters: [Filter; 7],
    gains: [f32; 8],
    rumble: f32,
    echo: Vec<f32>,
    dull: f32,
    steady: [f32; 3],
    at: usize,
    block: [f32; BLOCK * 2],
    read: usize,
}
impl Mixer {
    fn new(desk: Desk) -> Self {
        Self {
            desk,
            now: Wanted::default(),
            playing: vec![],
            seed: 0x1234_5677,
            engine: Motor::default(),
            rival: Motor::default(),
            filters: [Filter::default(); 7],
            gains: [0.0; 8],
            rumble: 0.0,
            echo: vec![0.0; 16_384],
            dull: 0.0,
            steady: [0.0; 3],
            at: 0,
            block: [0.0; BLOCK * 2],
            read: BLOCK * 2,
        }
    }
    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / i32::MAX as f32
    }
    fn fill(&mut self) {
        // Never waits for the game: at worst the settings are those of the previous block
        if let Ok(mut board) = self.desk.0.try_lock() {
            self.now = board.wanted;
            self.playing.append(&mut board.notes);
        }
        let w = self.now;
        self.engine.settle(&w.engine);
        self.rival.settle(&w.rival);
        for (gain, wanted) in self.gains.iter_mut().zip([w.squeal, w.hiss, w.gravel, w.rumble, w.scrape, w.wind, w.rain, w.echo]) {
            *gain += (wanted - *gain) * 0.02;
        }
        let gust = self.white();
        for (f, (pitch, q)) in self.filters.iter_mut().zip([
            (w.squeal_pitch, 9.0),
            (1500.0, 0.7),
            (560.0, 1.2),
            (240.0, 0.8),
            (2300.0 + gust * 500.0, 3.0),
            (260.0 + w.wind * 900.0, 0.6),
            (3800.0, 0.5),
        ]) {
            f.tune(pitch, q);
        }
        for p in &mut self.playing {
            let f = (p.age / p.note.length).clamp(0.0, 1.0);
            p.filter.tune(p.note.from * (p.note.to / p.note.from).powf(f), p.note.q);
        }
        for i in 0..BLOCK {
            let n = self.white();
            let m = self.white();
            let g = self.gains;
            let own = self.engine.next(n);
            let other = self.rival.next(m);
            // Rubber: two close notes that beat, more than plain noise
            let squeal = self.filters[0].run(n).1 * 2.2;
            let hiss = self.filters[1].run(m).0;
            let gravel = self.filters[2].run(if n > 0.55 { m * 2.6 } else { m * 0.35 }).0;
            self.rumble = (self.rumble + w.rumble_pitch / RATE).fract();
            let rumble = self.filters[3].run(if self.rumble < 0.5 { 1.0 } else { -1.0 }).0;
            let scrape = self.filters[4].run(m).1;
            let wind = self.filters[5].run(n).0;
            let rain = self.filters[6].run(m).0;
            let mono = own + squeal * g[0] + hiss * g[1] + gravel * g[2] + rumble * g[3] + scrape * g[4];
            let wide = wind * g[5];
            let (mut left, mut right) = (mono + wide + rain * g[6], mono + wide * 0.8 + n * 0.25 * g[6]);
            left += other * (1.0 - w.rival_pan.max(0.0));
            right += other * (1.0 + w.rival_pan.min(0.0));

            for p in &mut self.playing {
                p.age += 1.0 / RATE;
                if p.age < 0.0 {
                    continue;
                }
                let (note, t) = (&p.note, p.age);
                let env = if t < note.attack { t / note.attack.max(0.0005) } else { (-(t - note.attack) / (note.length - note.attack).max(0.001) * 5.5).exp() };
                let f = (t / note.length).min(1.0);
                let pitch = note.from * (note.to / note.from).powf(f) + note.vibrato.0 * (t * note.vibrato.1 * TAU).sin();
                p.phase = (p.phase + pitch / RATE).fract();
                let x = match note.wave {
                    Wave::Sine => (p.phase * TAU).sin(),
                    Wave::Triangle => 1.0 - 4.0 * (p.phase - 0.5).abs(),
                    Wave::Saw => p.phase * 2.0 - 1.0,
                    Wave::Low => p.filter.run(n).0,
                    Wave::Band => p.filter.run(n).1 * 1.4,
                    Wave::High => p.filter.run(n).2 * 0.7,
                } * env * note.level;
                left += x * p.left;
                right += x * p.right;
            }

            // The walls of a tunnel send the sound back
            let size = self.echo.len();
            let tap = |d: usize| self.echo[(self.at + size - d) % size];
            let back = tap(1487) * 0.42 - tap(2843) * 0.34 + tap(4637) * 0.3 - tap(7919) * 0.22;
            // Rock keeps the high notes, and a constant push must not build up
            self.dull += (back - self.dull) * 0.22;
            let sent = (left + right) * 0.5 * g[7] + self.dull * 0.66;
            self.steady[2] += (sent - self.steady[2]) * 0.006;
            self.echo[self.at] = (sent - self.steady[2]).clamp(-2.0, 2.0);
            self.at = (self.at + 1) % size;
            left += back * 0.55;
            right += back * 0.5;
            self.steady[0] += (left - self.steady[0]) * 0.003;
            self.steady[1] += (right - self.steady[1]) * 0.003;
            left -= self.steady[0];
            right -= self.steady[1];
            self.block[i * 2] = (left * w.volume * 0.8).tanh();
            self.block[i * 2 + 1] = (right * w.volume * 0.8).tanh();
        }
        self.playing.retain(|p| p.age < p.note.length * 1.1);
        self.read = 0;
    }
}
impl Iterator for Mixer {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.read >= BLOCK * 2 {
            self.fill();
        }
        self.read += 1;
        Some(self.block[self.read - 1])
    }
}
impl Source for Mixer {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> NonZero<u16> {
        NonZero::new(2).unwrap()
    }
    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(RATE as u32).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
#[derive(Asset, TypePath)]
struct Synth(Desk);
impl Decodable for Synth {
    type Decoder = Mixer;
    fn decoder(&self) -> Mixer {
        Mixer::new(self.0.clone())
    }
}

pub struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Synth>()
            .init_resource::<Desk>()
            .init_resource::<Muted>()
            .add_systems(Startup, |mut commands: Commands, desk: Res<Desk>, mut synths: ResMut<Assets<Synth>>| {
                commands.spawn(AudioPlayer(synths.add(Synth(desk.clone()))));
            })
            .add_systems(Update, follow.after(crate::game::advance));
    }
}
#[derive(Resource, Default)]
struct Muted(bool);

/// Five gears: the revs climb through each one and drop at the change
const GEARS: [f32; 6] = [8.0, 14.0, 20.0, 27.0, 34.0, 60.0];
fn revs(speed: f32, throttle: f32, slip: f32) -> f32 {
    let gear = GEARS.iter().position(|top| speed <= *top).unwrap_or(5);
    let low = if gear == 0 { 0.0 } else { GEARS[gear - 1] };
    let f = ((speed - low) / (GEARS[gear] - low)).clamp(0.0, 1.0);
    ((if gear == 0 { 0.18 + 0.7 * f } else { 0.45 + 0.5 * f }) + 0.12 * throttle + 0.25 * slip).min(1.15)
}
fn motor(body: &Body, throttle: f32) -> Engine {
    let slip = if body.airborne { 0.6 } else if body.drift != 0.0 { 0.3 } else { 0.0 };
    // Each vehicle its voice: the lorry growls, the drift car screams
    let voice = match body.vehicle as usize {
        1 => 0.85,
        2 => 0.55,
        3 => 1.25,
        _ => 1.0,
    };
    Engine { pitch: (30.0 + revs(body.forward.abs(), throttle, slip) * 128.0) * voice, load: throttle, gain: 0.0 }
}

struct Before {
    level: usize,
    turbo: f32,
    boost: bool,
    airborne: bool,
    thump: f32,
}
impl Default for Before {
    fn default() -> Self {
        Self { level: 0, turbo: 0.0, boost: false, airborne: false, thump: 0.0 }
    }
}

fn thump(strength: f32, pitch: f32) -> Vec<Note> {
    vec![
        tone(Wave::Sine, pitch * 1.6, pitch * 0.6, 0.0, 0.25, 0.9 * strength),
        noise(Wave::Low, 1400.0 + 2400.0 * strength, 700.0, 0.8, 0.0, 0.004, 0.12 + 0.14 * strength, 0.6 * strength),
        noise(Wave::Band, 420.0, 300.0, 4.0, 0.0, 0.004, 0.2, 0.35 * strength),
    ]
}
fn whoosh(strength: f32) -> Vec<Note> {
    vec![noise(Wave::Band, 400.0, 3000.0, 1.5, 0.0, 0.06, 0.6, 0.55 * strength), noise(Wave::Low, 160.0, 420.0, 1.0, 0.0, 0.05, 0.5, 0.5 * strength)]
}
fn explosion(big: f32) -> Vec<Note> {
    vec![
        tone(Wave::Sine, 110.0, 32.0, 0.0, 0.9 * big, 0.8),
        noise(Wave::Low, 3500.0, 120.0, 0.8, 0.0, 0.004, 1.3 * big, 0.9),
        noise(Wave::High, 2500.0, 2500.0, 0.8, 0.0, 0.002, 0.15, 0.4),
        noise(Wave::Low, 300.0, 80.0, 0.8, 0.1, 0.1, 1.5 * big, 0.6),
    ]
}
fn melody(wave: Wave, pitches: &[f32], start: f32, step: f32, length: f32, level: f32) -> Vec<Note> {
    pitches.iter().enumerate().map(|(i, p)| tone(wave, *p, *p, start + i as f32 * step, length, level)).collect()
}

/// The notes of an event, and where it happens (nowhere: right at the ear)
fn notes(e: &Event, race: &Race) -> Option<(Vec<Note>, Option<Vec3>)> {
    let at = |k: usize| (k != 0).then(|| race.world.karts[k].body.pos);
    use Wave::*;
    Some(match e {
        Event::Bump { point, strength, .. } => (thump((strength / 10.0).clamp(0.15, 1.0), 75.0), Some(*point)),
        Event::Knock { point, sort, strength, .. } => {
            use aikart_sim::loose::Sort;
            let s = 0.25 + 0.75 * strength;
            let v = match sort {
                // Hollow plastic, straw, boards, rubber
                Sort::Cone => vec![tone(Triangle, 620.0, 410.0, 0.0, 0.07, 0.30 * s), noise(Band, 1500.0, 900.0, 3.0, 0.0, 0.002, 0.06, 0.34 * s)],
                Sort::Bale => vec![tone(Sine, 110.0, 60.0, 0.0, 0.16, 0.42 * s), noise(Band, 2600.0, 1100.0, 0.8, 0.0, 0.006, 0.26, 0.40 * s)],
                Sort::Crate => vec![tone(Triangle, 240.0, 170.0, 0.0, 0.09, 0.42 * s), noise(Band, 900.0, 600.0, 4.0, 0.0, 0.002, 0.09, 0.50 * s), noise(Band, 1250.0, 800.0, 5.0, 0.055, 0.002, 0.07, 0.28 * s)],
                Sort::Tyre => vec![tone(Sine, 170.0, 85.0, 0.0, 0.18, 0.55 * s), noise(Low, 700.0, 300.0, 1.0, 0.0, 0.003, 0.10, 0.30 * s)],
            };
            (v, Some(*point))
        }
        Event::BoxTaken { pos, player } => {
            let mut v = melody(Triangle, &[1047.0, 1319.0, 1568.0, 2093.0, 2637.0], 0.0, 0.04, 0.2, 0.16);
            v.push(noise(High, 6000.0, 6000.0, 1.0, 0.0, 0.005, 0.25, 0.06));
            (v, (!player).then_some(*pos))
        }
        Event::Coin { pos, count, player } => {
            let up = 2f32.powf((*count).min(10) as f32 / 24.0);
            (vec![tone(Triangle, 988.0 * up, 988.0 * up, 0.0, 0.09, 0.16), tone(Triangle, 1319.0 * up, 1319.0 * up, 0.07, 0.4, 0.18), tone(Sine, 2638.0 * up, 2638.0 * up, 0.07, 0.3, 0.05)], (!player).then_some(*pos))
        }
        Event::CoinLoss { pos, player } => (melody(Triangle, &[1319.0, 1047.0, 880.0, 659.0], 0.0, 0.05, 0.14, 0.16), (!player).then_some(*pos)),
        Event::CoinRush { kart } => {
            let mut v = melody(Triangle, &[784.0, 988.0, 1175.0, 1568.0], 0.0, 0.07, 0.16, 0.16);
            v.extend([1568.0, 1976.0, 2349.0].map(|f| tone(Triangle, f, f, 0.3, 0.7, 0.09).trembling(12.0, 7.0)));
            v.extend(whoosh(0.7));
            (v, at(*kart))
        }
        Event::Pad { kart } => (vec![tone(Saw, 220.0, 1800.0, 0.0, 0.25, 0.1), noise(Band, 800.0, 4000.0, 2.0, 0.0, 0.01, 0.35, 0.3)], at(*kart)),
        Event::Trick { kart } => (melody(Triangle, &[784.0, 1175.0, 1568.0, 2349.0], 0.0, 0.045, 0.16, 0.17), at(*kart)),
        Event::Slipstream { kart } => (whoosh(0.8), at(*kart)),
        Event::Launch { kart, perfect } => {
            let mut v = whoosh(if *perfect { 1.0 } else { 0.5 });
            if *perfect {
                v.push(tone(Saw, 160.0, 1400.0, 0.0, 0.35, 0.12));
            }
            (v, at(*kart))
        }
        Event::Boost { kart } if *kart != 0 => (whoosh(0.6), at(*kart)),
        Event::Oil { pos } => (vec![noise(Low, 1400.0, 200.0, 1.0, 0.0, 0.005, 0.3, 0.5), tone(Sine, 320.0, 70.0, 0.0, 0.25, 0.35), tone(Sine, 180.0, 60.0, 0.12, 0.2, 0.25)], Some(*pos)),
        Event::ShieldUp { kart } => (vec![tone(Sine, 400.0, 1400.0, 0.0, 0.6, 0.18).trembling(25.0, 18.0), tone(Triangle, 800.0, 2800.0, 0.0, 0.5, 0.07)], at(*kart)),
        Event::ShieldBreak { kart } => {
            let mut v = melody(Sine, &[2093.0, 2794.0, 3520.0, 4186.0], 0.0, 0.03, 0.35, 0.1);
            v.push(noise(High, 3000.0, 3000.0, 1.0, 0.0, 0.003, 0.35, 0.4));
            (v, at(*kart))
        }
        Event::Spin { kart } => (vec![tone(Triangle, 1300.0, 260.0, 0.0, 0.7, 0.2).trembling(50.0, 12.0), noise(Band, 2100.0, 1300.0, 7.0, 0.0, 0.03, 0.9, 0.5)], at(*kart)),
        Event::MissileLaunch { pos, .. } => (vec![noise(Band, 600.0, 2400.0, 0.8, 0.0, 0.03, 0.9, 0.55), tone(Saw, 90.0, 260.0, 0.0, 0.8, 0.12), noise(Low, 900.0, 900.0, 1.0, 0.0, 0.004, 0.12, 0.5)], Some(*pos)),
        Event::Explosion { pos } => (explosion(1.0), Some(*pos)),
        Event::Magnet { kart } => (vec![tone(Saw, 110.0, 220.0, 0.0, 1.0, 0.09).trembling(30.0, 9.0), tone(Sine, 660.0, 880.0, 0.0, 0.9, 0.08).trembling(60.0, 9.0)], at(*kart)),
        Event::Spring { kart } => (vec![tone(Sine, 160.0, 620.0, 0.0, 0.12, 0.35), tone(Sine, 620.0, 240.0, 0.1, 0.5, 0.3).trembling(40.0, 14.0)], at(*kart)),
        Event::Cloud { kart } => (vec![noise(Low, 500.0, 90.0, 1.0, 0.0, 0.15, 1.6, 0.7), noise(Band, 1500.0, 400.0, 0.7, 0.05, 0.02, 0.4, 0.2)], at(*kart)),
        Event::Fall { kart } => (vec![tone(Triangle, 900.0, 180.0, 0.0, 0.9, 0.16)], at(*kart)),
        Event::Respawn { kart: 0 } => (melody(Sine, &[523.0, 784.0], 0.0, 0.09, 0.25, 0.14), None),
        Event::Land { kart, strength } => (thump((strength / 14.0).clamp(0.1, 0.7), 55.0), at(*kart)),
        Event::Eliminated { kart } => {
            let mut v = explosion(1.2);
            v.extend(melody(Triangle, &[523.0, 494.0, 466.0, 440.0], 0.35, 0.22, 0.25, 0.12));
            (v, at(*kart))
        }
        Event::Count(_) => (vec![tone(Triangle, 440.0, 440.0, 0.0, 0.35, 0.34), tone(Sine, 880.0, 880.0, 0.0, 0.25, 0.12)], None),
        Event::Go => (vec![tone(Triangle, 880.0, 880.0, 0.0, 0.9, 0.36), tone(Sine, 1320.0, 1320.0, 0.0, 0.8, 0.14), tone(Sine, 1760.0, 1760.0, 0.0, 0.7, 0.1)], None),
        Event::Lap { best, .. } => (melody(Triangle, if *best { &[784.0, 988.0, 1175.0, 1568.0] } else { &[784.0, 1175.0] }, 0.0, 0.09, 0.32, 0.17), None),
        Event::Thunder => (
            vec![
                noise(High, 1800.0, 900.0, 0.8, 0.25, 0.01, 0.3, 0.35),
                noise(Low, 900.0, 70.0, 0.8, 0.3, 0.05, 3.4, 1.1),
                noise(Low, 140.0, 50.0, 0.8, 0.9, 0.5, 3.8, 1.2),
            ],
            None,
        ),
        Event::Finished => (melody(Triangle, &[523.0, 659.0, 784.0, 1047.0, 784.0, 1047.0, 1319.0], 0.0, 0.13, 0.4, 0.2), None),
        _ => return None,
    })
}

fn follow(
    race: Option<Res<Race>>,
    happened: Res<Happened>,
    input: Res<PlayerInput>,
    paused: Res<Paused>,
    ui: Res<Ui>,
    save: Res<Save>,
    keys: Res<ButtonInput<KeyCode>>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    desk: Res<Desk>,
    time: Res<Time>,
    mut muted: ResMut<Muted>,
    mut before: Local<Before>,
    mut echo: Local<f32>,
) {
    let Some(race) = race else { return };
    // The letter M of a French keyboard sits where the English one has its semicolon
    if keys.just_pressed(KeyCode::KeyM) || keys.just_pressed(KeyCode::Semicolon) {
        muted.0 = !muted.0;
    }
    let w = &race.world;
    let me = &w.karts[0];
    let b = &me.body;
    let sky = &w.weather.sky;
    let covered = w.track.in_tunnel(b.t) as u32 as f32;
    *echo += (covered - *echo) * (time.delta_secs() * 5.0).min(1.0);
    let mut wanted = Wanted { volume: if muted.0 { 0.0 } else { save.0.volume }, echo: *echo * 0.8, ..default() };
    let mut fresh: Vec<Playing> = vec![];
    let right = camera.right();
    let mut play = |notes: Vec<Note>, at: Option<Vec3>, level: f32| {
        let (mut volume, mut pan) = (level, 0.0);
        if let Some(at) = at {
            let to = at - camera.translation();
            let far = to.length();
            volume /= 1.0 + far / 14.0;
            pan = (to.dot(*right) / far.max(1.0)).clamp(-0.85, 0.85);
        }
        if volume > 0.02 {
            fresh.extend(notes.into_iter().map(|note| Playing {
                age: -note.start,
                note,
                phase: 0.0,
                filter: Filter::default(),
                left: volume * (1.0 - pan.max(0.0)),
                right: volume * (1.0 + pan.min(0.0)),
            }));
        }
    };
    let racing = matches!(ui.screen, Screen::Race | Screen::Results) && !paused.0;
    if !paused.0 {
        wanted.rain = (sky.rain * 0.16 + sky.storm * 0.05) * (1.0 - covered * 0.8);
    }
    if racing {
        let throttle = if me.driver.is_some() { 0.8 } else { input.0.throttle };
        let speed = b.forward.abs();
        wanted.engine = Engine { gain: 0.2 + 0.13 * throttle, ..motor(b, throttle) };
        let near = (1..w.karts.len())
            .filter(|&k| !w.karts[k].out && !w.karts[k].body.falling)
            .min_by(|&x, &y| w.karts[x].body.pos.distance(b.pos).total_cmp(&w.karts[y].body.pos.distance(b.pos)));
        if let Some(k) = near {
            let to = w.karts[k].body.pos - camera.translation();
            let far = to.length();
            wanted.rival = Engine { gain: 0.26 / (1.0 + far / 7.0), ..motor(&w.karts[k].body, 0.85) };
            wanted.rival_pan = (to.dot(*right) / far.max(1.0)).clamp(-0.9, 0.9);
        }
        let wet = w.weather.wet.min(1.0) * (1.0 - covered);
        let on_road = b.surface == Surface::Road && !b.airborne;
        let slide = if on_road { b.slide } else { 0.0 };
        let share = |v: f32| (speed / v).min(1.0);
        wanted.squeal = slide * 0.2 * (1.0 - 0.8 * wet) * share(10.0);
        wanted.squeal_pitch = 900.0 + 260.0 * slide + if b.drift != 0.0 { 160.0 } else { 0.0 };
        wanted.hiss = if on_road { wet * share(25.0) * (0.12 + 0.25 * slide + 0.35 * b.puddle) } else { 0.0 };
        wanted.gravel = if b.surface != Surface::Road && !b.airborne && !b.falling { share(12.0) * 0.5 } else { 0.0 };
        wanted.rumble = if on_road && b.kerb { share(15.0) * 0.2 } else { 0.0 };
        wanted.rumble_pitch = 18.0 + speed * 1.6;
        wanted.scrape = b.scrape.is_some() as u32 as f32 * 0.3;
        wanted.wind = (speed / 42.0).powi(2).min(1.2) * 0.24;

        if b.airborne && !before.airborne && b.vy > 4.0 {
            play(whoosh(0.45), None, 1.0);
        }
        if b.drift_level > before.level {
            let f = [880.0, 880.0, 1175.0, 1568.0][b.drift_level.min(3)];
            play(vec![tone(Wave::Triangle, f, f, 0.0, 0.14, 0.24)], None, 1.0);
        }
        if b.mini_turbo > before.turbo + 0.2 {
            play(whoosh(0.5 + 0.2 * b.mini_turbo_level as f32), None, 1.0);
        }
        if me.boosting() && !before.boost {
            play(whoosh(0.9), None, 1.0);
        }
        *before = Before { level: b.drift_level, turbo: b.mini_turbo, boost: me.boosting(), airborne: b.airborne, thump: before.thump };
        // A long scrape must not become a buzz
        let mut heard: HashMap<std::mem::Discriminant<Event>, u32> = HashMap::new();
        before.thump -= time.delta_secs();
        for e in &happened.0 {
            if matches!(e, Event::Bump { .. } | Event::Land { .. }) {
                if before.thump > 0.0 {
                    continue;
                }
                before.thump = 0.12;
            }
            let count = heard.entry(std::mem::discriminant(e)).or_default();
            *count += 1;
            if *count > 3 {
                continue;
            }
            if let Some((notes, at)) = notes(e, &race) {
                play(notes, at, 1.0);
            }
        }
    }
    if let Ok(mut board) = desk.0.lock() {
        board.wanted = wanted;
        board.notes.append(&mut fresh);
        // Without a sound card nobody empties the list
        if board.notes.len() > 400 {
            board.notes.clear();
        }
    }
}

/// Writes a few seconds of sound to a file, to check the mix without playing: `aikart --son demo.wav`
pub fn demo(path: &str) -> std::io::Result<()> {
    let desk = Desk::default();
    let mut mixer = Mixer::new(desk.clone());
    let mut samples: Vec<i16> = vec![];
    let seconds = 16;
    for k in 0..seconds * 100 {
        let t = k as f32 / 100.0;
        let speed = (t * 5.0).min(36.0);
        {
            let mut b = desk.0.lock().unwrap();
            let slide = if (6.0..8.0).contains(&t) { 1.0 } else { 0.0 };
            b.wanted = Wanted {
                engine: Engine { pitch: 30.0 + revs(speed, 1.0, 0.0) * 128.0, load: 1.0, gain: 0.33 },
                rival: Engine { pitch: 34.0 + revs(speed * 0.9, 1.0, 0.0) * 128.0, load: 0.8, gain: 0.1 },
                rival_pan: (t * 0.7).sin(),
                squeal: slide * 0.2,
                squeal_pitch: 1250.0,
                wind: (speed / 42.0).powi(2) * 0.24,
                rain: if t > 12.0 { 0.16 } else { 0.0 },
                echo: if (9.0..12.0).contains(&t) { 0.8 } else { 0.0 },
                volume: 0.8,
                ..Default::default()
            };
            let mut push = |v: Vec<Note>| b.notes.extend(v.into_iter().map(|note| Playing { age: -note.start, note, phase: 0.0, filter: Filter::default(), left: 1.0, right: 1.0 }));
            match k {
                200 => push(thump(0.8, 75.0)),
                400 => push(whoosh(0.9)),
                1000 => push(explosion(1.0)),
                _ => {}
            }
        }
        samples.extend((&mut mixer).take(960).map(|x| (x * 32_000.0) as i16));
    }
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(192_000u32.to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    std::fs::write(path, wav)
}
