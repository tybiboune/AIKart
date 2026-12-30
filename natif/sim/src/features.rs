//! On the road: jump ramps, boost pads, coins and item boxes.
use super::physics::Ramps;
use super::rng::Rng;
use super::track::{Track, wrap};
use glam::Vec3;

pub const MAX_COINS: u32 = 10;
/// Top speed +1.2 % per coin
pub const COIN_SPEED: f32 = 0.012;
pub const ROW: usize = 5;
pub const COIN_RUSH_TIME: f32 = 3.0;
pub const BOX_RESPAWN: f32 = 6.0;
pub const RAMP: (f32, f32, f32) = (3.8, 6.0, 0.65);
pub const PAD: (f32, f32) = (3.2, 4.5);

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub t: f32,
    pub lateral: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Coin {
    pub pos: Vec3,
    pub timer: f32,
    pub row: usize,
}
#[derive(Clone, Copy, Debug)]
pub struct ItemBox {
    pub pos: Vec3,
    pub timer: f32,
    pub phase: f32,
}
#[derive(Default)]
pub struct Features {
    pub ramps: Vec<Spot>,
    pub pads: Vec<Spot>,
    pub coins: Vec<Coin>,
    pub boxes: Vec<ItemBox>,
    length: f32,
}

impl Ramps for Features {
    fn at(&self, t: f32, lateral: f32) -> Option<(f32, f32)> {
        self.ramps.iter().find_map(|r| {
            let d = wrap(t - r.t) * self.length;
            (d <= RAMP.1 && (lateral - r.lateral).abs() <= RAMP.0 / 2.0).then(|| (RAMP.2 * d / RAMP.1, RAMP.2 / RAMP.1))
        })
    }
}

impl Features {
    pub fn build(track: &Track, rng: &mut Rng, items: bool, coins: bool) -> Self {
        let length = track.length;
        let half = track.width() / 2.0;
        let mut f = Features { length, ..Default::default() };
        let mut box_ts = vec![];
        if items {
            let rows = ((length / 450.0).round() as usize).max(4);
            for k in 0..rows {
                let t = wrap((k as f32 + 0.5) / rows as f32 + rng.centered() * 0.04);
                box_ts.push(t);
                for lane in [-0.3, 0.0, 0.3] {
                    let pos = track.road_point(t, lane * track.width()) + Vec3::Y * 1.1;
                    f.boxes.push(ItemBox { pos, timer: 0.0, phase: rng.f() * 6.28 });
                }
            }
        }
        let mut taken = vec![];
        if !track.arena {
            let ramps = ((length / 450.0).round() as usize).clamp(1, if length > 2500.0 { 8 } else { 3 });
            for t in find_spots(track, rng, ramps, 70.0, &taken, &box_ts) {
                let lateral = rng.sign() * (half - RAMP.0 / 2.0 - 1.3).max(0.0);
                f.ramps.push(Spot { t, lateral });
                taken.push(t);
            }
            let pads = ((length / 300.0).round() as usize).clamp(2, if length > 2500.0 { 16 } else { 4 });
            for t in find_spots(track, rng, pads, 45.0, &taken, &box_ts) {
                f.pads.push(Spot { t, lateral: rng.sign() * (half - PAD.0 / 2.0 - 0.5) });
                taken.push(t);
            }
        }
        if coins {
            taken.extend(&box_ts);
            let rows = ((length / if track.arena { 40.0 } else { 110.0 }).round() as usize).max(3);
            for row in 0..rows {
                let mut t = wrap((row as f32 + 0.5) / rows as f32 + rng.centered() * 0.02);
                if taken.iter().any(|&o| gap(o, t) * length < 18.0) {
                    t = wrap(t + 25.0 / length);
                }
                let lateral = rng.centered() * track.width() * 0.5;
                for k in 0..ROW {
                    let pos = track.road_point(t + k as f32 * 2.2 / length, lateral) + Vec3::Y * 0.9;
                    f.coins.push(Coin { pos, timer: 0.0, row });
                }
            }
        }
        f
    }
    pub fn on_pad(&self, t: f32, lateral: f32) -> bool {
        self.pads
            .iter()
            .any(|p| wrap(t - p.t) * self.length <= PAD.1 && (lateral - p.lateral).abs() <= PAD.0 / 2.0 + 0.4)
    }
    pub fn update(&mut self, dt: f32) {
        self.coins.iter_mut().for_each(|c| c.timer = (c.timer - dt).max(0.0));
        self.boxes.iter_mut().for_each(|b| b.timer = (b.timer - dt).max(0.0));
    }
}

fn gap(a: f32, b: f32) -> f32 {
    (a - b).abs().min(1.0 - (a - b).abs())
}
/// Straight stretches, away from the start, tunnels, bridges, each other and the item boxes
fn find_spots(track: &Track, rng: &mut Rng, count: usize, min_gap: f32, taken: &[f32], boxes: &[f32]) -> Vec<f32> {
    let l = track.length;
    let mut spots: Vec<f32> = vec![];
    for _ in 0..600 {
        if spots.len() >= count {
            break;
        }
        let t = rng.range(0.05, 0.95);
        let after = t + 15.0 / l;
        if track.walled(t) || track.walled(after) {
            continue;
        }
        let bend = track.frame(t - 10.0 / l).heading.angle_between(track.frame(t + 18.0 / l).heading);
        if bend > 0.3
            || taken.iter().chain(&spots).any(|&o| gap(o, t) * l < min_gap)
            || boxes.iter().any(|&o| gap(o, t) * l < 22.0)
        {
            continue;
        }
        spots.push(t);
    }
    spots
}
