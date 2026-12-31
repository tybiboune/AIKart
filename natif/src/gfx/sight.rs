//! What the drivers see of the land. The scenery is laid out with it: nothing where no one looks,
//! the best where the road leads the eye, and flat pictures for what is never seen from close by.

use aikart_sim::terrain::Terrain;
use aikart_sim::track::{wrap, Track};
use bevy::prelude::*;

const CELL: f32 = 8.0;
/// Half of the field of view, and how far one looks
const SIDE: f32 = 0.78;
const FAR: f32 = 420.0;

#[derive(Clone, Copy)]
struct Seen {
    /// How long and how well a thing on the ground is seen: 1 is about one second, straight ahead and close
    score: f32,
    /// From how close, for a thing as high as a bush, and as high as a tree
    near: [f32; 2],
    /// Sum of the directions towards those who look
    from: Vec2,
}
#[derive(Clone)]
pub struct Sight {
    n: usize,
    size: f32,
    cells: Vec<Seen>,
}

impl Sight {
    pub fn new(track: &Track, terrain: &Terrain) -> Self {
        let n = (terrain.size / CELL).ceil() as usize + 1;
        let mut sight = Self { n, size: terrain.size, cells: vec![Seen { score: 0.0, near: [f32::MAX; 2], from: Vec2::ZERO }; n * n] };
        let step = 7.0;
        for k in 0..(track.length / step) as usize {
            let t = wrap(k as f32 * step / track.length);
            if track.in_tunnel(t) {
                continue;
            }
            let f = track.frame(t);
            let eye = f.pos - f.heading * 4.5 + Vec3::Y * 2.4;
            let ahead = f.heading.xz().normalize_or(Vec2::X);
            const RAYS: i32 = 34;
            for r in -RAYS..=RAYS {
                let yaw = SIDE * r as f32 / RAYS as f32;
                let dir = Vec2::from_angle(yaw).rotate(ahead);
                let mut horizon = -9.0f32;
                let mut d = 7.0;
                while d < FAR {
                    let p = eye.xz() + dir * d;
                    let h = terrain.height(p.x, p.y);
                    let slope = |up: f32| (h + up - eye.y) / d;
                    if let Some(c) = sight.cell(p) {
                        let c = &mut sight.cells[c];
                        if slope(9.0) >= horizon {
                            c.near[1] = c.near[1].min(d);
                        }
                        if slope(1.6) >= horizon {
                            c.near[0] = c.near[0].min(d);
                            // A cell takes several rays when it is close
                            let w = (1.0 - (yaw / SIDE).powi(2) * 0.8) / (1.0 + d / 70.0) * (d / 180.0).min(1.0) * 0.28;
                            c.score += w;
                            c.from -= dir * w;
                        }
                    }
                    horizon = horizon.max(slope(0.0));
                    d += 5.0 + d * 0.018;
                }
            }
        }
        let some = sight.cells.iter().filter(|c| c.near[0] < FAR).count();
        info!("sight: {} % of the land is seen from the road", some * 100 / sight.cells.len());
        sight
    }
    fn cell(&self, p: Vec2) -> Option<usize> {
        let at = (p + self.size / 2.0) / CELL;
        (at.x >= 0.0 && at.y >= 0.0 && (at.x as usize) < self.n && (at.y as usize) < self.n).then(|| at.y as usize * self.n + at.x as usize)
    }
    fn around(&self, p: Vec2) -> impl Iterator<Item = &Seen> + '_ {
        (0..9).filter_map(move |k| self.cell(p + Vec2::new((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0) * CELL)).map(|c| &self.cells[c])
    }
    /// How much a place is looked at
    pub fn score(&self, x: f32, z: f32) -> f32 {
        let (sum, count) = self.around(Vec2::new(x, z)).fold((0.0, 0), |(s, n), c| (s + c.score, n + 1));
        sum / count.max(1) as f32
    }
    /// The shortest distance from which something low is seen there
    pub fn near(&self, x: f32, z: f32) -> f32 {
        self.around(Vec2::new(x, z)).map(|c| c.near[0]).fold(f32::MAX, f32::min)
    }
    /// Would a tree be seen there, from anywhere?
    pub fn tree(&self, x: f32, z: f32) -> bool {
        self.around(Vec2::new(x, z)).any(|c| c.near[1] < FAR)
    }
    /// Towards those who look at this place
    pub fn towards(&self, x: f32, z: f32) -> Vec3 {
        let v = self.around(Vec2::new(x, z)).map(|c| c.from).sum::<Vec2>().normalize_or(Vec2::Y);
        Vec3::new(v.x, 0.0, v.y)
    }
}
