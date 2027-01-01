//! What the eye of the driver hangs from. It never copies the kart: it is pulled along behind it by two springs,
//! so that the kart leads. It darts ahead when it accelerates, comes back towards the eye when it brakes, goes to
//! the inside of a bend and shows its flank there before the view has turned. At a steady speed on a straight line
//! nothing lags.

use crate::noise::smoothstep;
use glam::{Vec2, Vec3};

/// Pull on the place, in radians per second: an acceleration `a` leaves the eye `a / PLACE²` metres behind
const PLACE: f32 = 5.2;
/// Pull on the heading: in a bend taken at `w` radians per second the view is `2 w / TURN` late
const TURN: f32 = 7.0;
const STEP: f32 = 1.0 / 120.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Follow {
    /// On the ground plane
    pub place: Vec2,
    pub speed: Vec2,
    /// Angle of the view, `atan2(x, z)`, and how fast it turns
    pub angle: f32,
    pub turn: f32,
    /// Place, speed and wanted angle of the previous picture: the way between the two is followed, not guessed
    last: (Vec2, Vec2, f32),
}

fn round(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

impl Follow {
    /// Right behind, as if it had always been there
    pub fn at(pos: Vec3, vel: Vec3, heading: Vec3) -> Self {
        let (place, speed, angle) = (Vec2::new(pos.x, pos.z), Vec2::new(vel.x, vel.z), heading.x.atan2(heading.z));
        Self { place, speed, angle, turn: 0.0, last: (place, speed, angle) }
    }
    pub fn heading(&self) -> Vec3 {
        Vec3::new(self.angle.sin(), 0.0, self.angle.cos())
    }
    /// How far the kart is from where the eye expects it: to the left, and ahead
    pub fn lead(&self, pos: Vec3) -> Vec2 {
        let (d, f) = (Vec2::new(pos.x, pos.z) - self.place, self.heading());
        Vec2::new(d.x * f.z - d.y * f.x, d.x * f.x + d.y * f.z)
    }
    /// `pos` and `vel` of the kart now, `heading` the eye would like to have, after `dt` seconds
    pub fn step(&mut self, pos: Vec3, vel: Vec3, heading: Vec3, dt: f32) {
        let (pos, vel) = (Vec2::new(pos.x, pos.z), Vec2::new(vel.x, vel.z));
        // Put back on the road elsewhere: nothing to follow
        if pos.distance(self.place) > 9.0 {
            (self.place, self.speed) = (pos, vel);
            (self.last.0, self.last.1) = (pos, vel);
        }
        let (from, before, was) = self.last;
        let asked = heading.x.atan2(heading.z);
        self.last = (pos, vel, asked);
        let count = (dt / STEP).ceil().max(1.0);
        let h = dt / count;
        for k in 1..=count as u32 {
            let f = k as f32 / count;
            let late = round(was + round(asked - was) * f - self.angle);
            // A half-turn is caught up faster, never in one jump
            let pull = TURN + 6.0 * smoothstep(0.35, 1.0, late.abs());
            self.turn += (pull * pull * late - 2.0 * pull * self.turn) * h;
            self.angle = round(self.angle + self.turn * h);
            let (here, going) = (from.lerp(pos, f - 1.0 / count), before.lerp(vel, f));
            let slow = self.speed;
            self.speed += (PLACE * PLACE * (here - self.place) + 2.0 * PLACE * (going - self.speed)) * h;
            self.place += (slow + self.speed) * 0.5 * h;
        }
    }
}
