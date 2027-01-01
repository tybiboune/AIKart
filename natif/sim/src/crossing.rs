//! The great crossing: one long lap over a large island. Town streets, a fast road out to the sea, cliffs and a bridge
//! over a gorge, a forest with its village, a viaduct over a ravine, hairpins up a massif, the long way down around it
//! through a tunnel, a second village, and back into town.
//!
//! Everything is laid out in its own frame (x: sea to the west, z: forest to the north, town to the south), then turned
//! and mirrored for the world.
use super::noise::{fbm, lerp, smoothstep};
use super::rng::Rng;
use super::terrain::{OUTER_Y, WATER_LEVEL};
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::{PI, TAU};

pub const SIZE: f32 = 1800.0;
/// Rise of the massif per metre towards its summit, and the distance and height where the steep part begins
const SLOPE: f32 = 0.62;
const FOOT: (f32, f32) = (340.0, 25.0);
const PLAIN: f32 = 470.0;

#[derive(Clone, Debug)]
struct River {
    line: Vec<Vec2>,
    bed: f32,
    bank: f32,
    width: f32,
    /// Steeper banks where it cuts through the cliffs
    gorge: bool,
}
/// Where people live
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub at: Vec2,
    pub radius: f32,
    pub town: bool,
    level: f32,
}

#[derive(Clone, Debug)]
pub struct Crossing {
    seed: i32,
    turns: u32,
    mirror: bool,
    places: Vec<Place>,
    rivers: Vec<River>,
    massif: Vec2,
    spur: f32,
    coast: f32,
    /// Where the road runs at the edge of the sea: its own x, every `STEP` metres from `CORNICHE.0` northwards to southwards
    corniche: Vec<f32>,
}
/// From north to south, in the frame of the land: the harbour village, then the road cut into the rock above the water
const CORNICHE: (f32, f32) = (-34.0, 352.0);
const STEP: f32 = 4.0;
/// From the middle of the road to the water
const QUAY: f32 = 15.5;

fn distance_to(line: &[Vec2], p: Vec2) -> f32 {
    line.windows(2)
        .map(|w| {
            let ab = w[1] - w[0];
            let t = ((p - w[0]).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            p.distance_squared(w[0] + ab * t)
        })
        .fold(f32::MAX, f32::min)
        .sqrt()
}

struct Stop {
    at: Vec2,
    y: f32,
    /// Takes its height from the land
    follows: bool,
}

impl Crossing {
    /// The land and the route. Later attempts have gentler bends.
    pub fn new(seed: u32, attempt: u32) -> (Crossing, Vec<Vec3>) {
        let mut rng = Rng::phase(seed, &format!("crossing{attempt}"));
        let v = Vec2::new;
        let calm = (1.0 - attempt as f32 / 25.0).max(0.2);
        let j = |rng: &mut Rng, amount: f32| rng.centered() * 2.0 * amount * calm;
        let mut land = Crossing {
            seed: rng.below(100_000) as i32,
            turns: rng.below(4) as u32,
            mirror: rng.chance(0.5),
            places: vec![
                Place { at: v(-40.0, 530.0), radius: 190.0, town: true, level: 3.0 },
                Place { at: v(-152.0, -585.0), radius: 85.0, town: false, level: 4.0 },
                Place { at: v(306.0, 400.0), radius: 80.0, town: false, level: 4.0 },
                // The harbour, in the bend of the coast road
                Place { at: v(-560.0, 108.0), radius: 50.0, town: false, level: 2.4 },
            ],
            rivers: vec![
                River { line: vec![v(67.0, -53.0), v(-100.0, -153.0 + j(&mut rng, 20.0)), v(-280.0, -107.0 + j(&mut rng, 20.0)), v(-453.0, -150.0), v(-603.0, -137.0), v(-1400.0, -137.0)], bed: 3.0, bank: 0.45, width: 11.0, gorge: true },
                River { line: vec![v(287.0, 153.0), v(147.0, 280.0 + j(&mut rng, 12.0)), v(-40.0, 338.0), v(-220.0, 380.0), v(-373.0, 428.0), v(-467.0, 437.0), v(-640.0, 400.0), v(-1400.0, 420.0)], bed: 2.5, bank: 0.3, width: 9.0, gorge: false },
                // A dry ravine
                River { line: vec![v(87.0, -790.0), v(83.0 + j(&mut rng, 6.0), -603.0), v(93.0, -440.0)], bed: WATER_LEVEL - 3.0, bank: 1.15, width: 9.0, gorge: false },
            ],
            massif: v(395.0, -100.0),
            spur: 0.2 + j(&mut rng, 0.12),
            coast: rng.f() * TAU,
            corniche: vec![],
        };
        for k in 1..3 {
            let p = land.places[k].at;
            land.places[k].level = land.far(p, true).clamp(4.0, 16.0);
        }

        let mut route: Vec<Stop> = vec![];
        let fixed = |x: f32, y: f32, z: f32| Stop { at: v(x, z), y, follows: false };
        // Streets of the town, and a steep lane over the hill of its old quarter
        for (x, y, z) in [(150.0, 3.6, 545.0), (110.0, 3.6, 548.0), (70.0, 3.6, 544.0), (30.0, 3.6, 523.0), (-8.0, 4.0, 508.0), (-46.0, 7.0, 521.0), (-90.0, 13.5, 543.0), (-130.0, 8.0, 533.0), (-166.0, 4.0, 512.0), (-206.0, 3.6, 528.0), (-250.0, 3.6, 548.0), (-305.0, 3.6, 533.0)] {
            route.push(fixed(x, y, z));
        }
        let mut follow = |route: &mut Vec<Stop>, x: f32, z: f32, amount: f32| {
            let at = v(x + j(&mut rng, amount), z + j(&mut rng, amount));
            route.push(Stop { at, y: 0.0, follows: true });
        };
        // The fast road to the sea, then north along it
        for (x, z, a) in [(-370.0, 503.0, 3.0), (-440.0, 455.0, 4.0), (-510.0, 375.0, 4.0), (-565.0, 285.0, 4.0), (-608.0, 180.0, 10.0), (-582.0, 95.0, 12.0), (-612.0, 15.0, 9.0)] {
            follow(&mut route, x, z, a);
            // Close above the water along the harbour
            if (50.0..300.0).contains(&z) {
                let last = route.len() - 1;
                route[last].follows = false;
                route[last].y = if z > 250.0 { 3.4 } else { 2.3 };
            }
        }
        // The gorge, the tops of the cliffs, the forest
        route.push(fixed(-603.0, 19.6, -80.0));
        route.push(fixed(-603.0, 19.6, -194.0));
        for (x, z, a) in [(-583.0, -313.0, 12.0), (-533.0, -433.0, 12.0), (-440.0, -524.0, 6.0)] {
            follow(&mut route, x, z, a);
        }
        // Up a little valley and back
        let (x, z, rho) = (-365.0, -566.0, 17.0);
        let leg = 60.0 + 25.0 * calm;
        follow(&mut route, x - 24.0, z + 24.0, 0.0);
        for i in 0..=3 {
            follow(&mut route, x, z - i as f32 / 3.0 * leg, 0.0);
        }
        for a in 1..6 {
            let phi = a as f32 / 6.0 * PI;
            follow(&mut route, x + rho - rho * phi.cos(), z - leg - rho * phi.sin(), 0.0);
        }
        for i in 0..=3 {
            follow(&mut route, x + 2.0 * rho, z - leg + i as f32 / 3.0 * leg, 0.0);
        }
        follow(&mut route, x + 2.0 * rho + 24.0, z + 24.0, 0.0);
        for (x, z) in [(-262.0, -568.0), (-200.0, -575.0), (-152.0, -597.0), (-103.0, -582.0)] {
            follow(&mut route, x, z, 3.0);
        }
        // The viaduct
        let start = land.places[1].level + 4.0;
        let deck = start + 15.0;
        route.extend([fixed(-35.0, start, -574.0), fixed(45.0, deck, -603.0), fixed(125.0, deck, -596.0), fixed(200.0, (deck + 24.0) / 2.0, -548.0), fixed(258.0, 24.0, -500.0)]);

        // Legs across the slope, joined by hairpins
        let up = (land.massif - v(220.0, -380.0)).normalize();
        let across = v(up.y, -up.x);
        let foot = land.massif - up * FOOT.0;
        let (legs, long) = (4, 92.0 + 14.0 * calm);
        let approach = foot + across * (long / 2.0 + 24.0) - up * 10.0;
        route.push(fixed(approach.x, 24.5, approach.y));
        let mut y = 26.0;
        for k in 0..legs {
            let from = if k % 2 == 0 { 1.0 } else { -1.0 };
            let base = foot + up * (k as f32 * 2.0 * rho);
            for i in 0..=3 {
                let f = i as f32 / 3.0;
                let p = base + across * from * (0.5 - f) * long;
                route.push(fixed(p.x, y + f * long * 0.13, p.y));
            }
            y += long * 0.13;
            if k == legs - 1 {
                break;
            }
            let centre = base + up * rho - across * from * long / 2.0;
            for a in 1..6 {
                let phi = a as f32 / 6.0 * PI;
                let p = centre - up * rho * phi.cos() - across * from * rho * phi.sin();
                route.push(fixed(p.x, y + phi * rho * 0.08, p.y));
            }
            y += PI * rho * 0.08;
        }
        // Down around the massif
        let top = route.last().expect("the climb").at - land.massif;
        let first = top.to_angle();
        let mut last = 100f32.to_radians();
        while last < first {
            last += TAU;
        }
        let steps = ((last - first) / 0.13).round() as usize;
        for i in 1..=steps {
            let f = i as f32 / steps as f32;
            let height = lerp(y, 12.0, f);
            let r = top.length().max(Self::contour(height) + 8.0);
            let p = land.massif + Vec2::from_angle(lerp(first, last, f)) * r;
            route.push(fixed(p.x, height, p.y));
        }
        for (x, z) in [(318.0, 352.0), (305.0, 402.0), (293.0, 450.0), (262.0, 500.0), (220.0, 532.0)] {
            follow(&mut route, x, z, 0.0);
        }
        let near_line = route.len() - 1;
        route[near_line].y = 3.6;
        route[near_line].follows = false;

        // Heights of the road: those of the land, smoothed, never too steep
        for s in &mut route {
            if s.follows {
                s.y = land.far(s.at, true).max(WATER_LEVEL + 3.4) + 0.6;
            }
        }
        let n = route.len();
        for _ in 0..3 {
            let old: Vec<f32> = route.iter().map(|s| s.y).collect();
            for i in 0..n {
                if route[i].follows {
                    route[i].y = (old[(i + n - 1) % n] + 2.0 * old[i] + old[(i + 1) % n]) / 4.0;
                }
            }
        }
        for pass in 0..4 {
            for k in 0..n * 2 {
                let i = if pass % 2 == 0 { k % n } else { (2 * n - k) % n };
                let o = if pass % 2 == 0 { (i + n - 1) % n } else { (i + 1) % n };
                if route[i].follows {
                    let limit = route[i].at.distance(route[o].at) * 0.12;
                    route[i].y = route[i].y.clamp(route[o].y - limit, route[o].y + limit);
                }
            }
        }
        let points = route.iter().map(|s| land.to_world(s.at).extend(s.y).xzy()).collect();
        (land, points)
    }

    fn to_world(&self, p: Vec2) -> Vec2 {
        let mut p = if self.mirror { Vec2::new(-p.x, p.y) } else { p };
        for _ in 0..self.turns {
            p = Vec2::new(-p.y, p.x);
        }
        p
    }
    fn to_local(&self, mut p: Vec2) -> Vec2 {
        for _ in 0..self.turns {
            p = Vec2::new(p.y, -p.x);
        }
        if self.mirror { Vec2::new(-p.x, p.y) } else { p }
    }
    /// Distance from the summit at which the massif reaches a height
    fn contour(y: f32) -> f32 {
        if y >= FOOT.1 { FOOT.0 - (y - FOOT.1) / SLOPE } else { PLAIN - y / FOOT.1 * (PLAIN - FOOT.0) }
    }
    /// Brings the sea to the edge of the coast road, once the road is known
    pub fn carve_corniche(&mut self, road: &[Vec3]) {
        let mut line: Vec<Vec2> = road.iter().map(|p| self.to_local(Vec2::new(p.x, p.z))).filter(|p| p.x < -480.0 && (CORNICHE.0 - 8.0..CORNICHE.1 + 8.0).contains(&p.y)).collect();
        line.sort_by(|a, b| a.y.total_cmp(&b.y));
        if line.len() < 8 {
            return;
        }
        let count = ((CORNICHE.1 - CORNICHE.0) / STEP) as usize + 1;
        self.corniche = (0..count)
            .map(|k| {
                let z = CORNICHE.0 + k as f32 * STEP;
                let i = line.partition_point(|p| p.y < z).clamp(1, line.len() - 1);
                let (a, b) = (line[i - 1], line[i]);
                lerp(a.x, b.x, ((z - a.y) / (b.y - a.y).max(0.01)).clamp(0.0, 1.0))
            })
            .collect();
    }
    /// How much the road is a corniche at this latitude, 0..1, and where it runs
    fn ledge(&self, z: f32) -> (f32, f32) {
        if self.corniche.is_empty() || z <= CORNICHE.0 || z >= CORNICHE.1 {
            return (0.0, 0.0);
        }
        let k = (z - CORNICHE.0) / STEP;
        let i = (k as usize).min(self.corniche.len() - 2);
        let much = smoothstep(CORNICHE.0, CORNICHE.0 + 38.0, z) * smoothstep(CORNICHE.1, CORNICHE.1 - 45.0, z);
        (much, lerp(self.corniche[i], self.corniche[i + 1], (k - i as f32).min(1.0)))
    }
    /// The same for a place of the world, only near the road: 1 where the bank drops straight into the water
    pub fn corniche_at(&self, x: f32, z: f32) -> f32 {
        let p = self.to_local(Vec2::new(x, z));
        let (much, road) = self.ledge(p.y);
        much * smoothstep(60.0, 40.0, (p.x - road).abs())
    }
    /// The warm coast behind it, further inland
    pub fn riviera(&self, x: f32, z: f32) -> f32 {
        if self.corniche.is_empty() {
            return 0.0;
        }
        let p = self.to_local(Vec2::new(x, z));
        let much = smoothstep(CORNICHE.0 - 70.0, CORNICHE.0, p.y) * smoothstep(CORNICHE.1 + 90.0, CORNICHE.1 + 20.0, p.y);
        let k = ((p.y - CORNICHE.0) / STEP).clamp(0.0, self.corniche.len() as f32 - 1.0);
        much * smoothstep(230.0, 140.0, (p.x - self.corniche[k as usize]).abs())
    }
    /// Height above the sea bed of the headlands seen far away across the water
    pub fn islands(&self, x: f32, z: f32) -> f32 {
        let p = self.to_local(Vec2::new(x, z));
        if p.x > -1500.0 {
            return 0.0;
        }
        let mut h: f32 = 0.0;
        for (at, size, top) in [(Vec2::new(-3300.0, -3500.0), Vec2::new(1900.0, 700.0), 420.0), (Vec2::new(-4700.0, -1500.0), Vec2::new(900.0, 1300.0), 300.0), (Vec2::new(-3000.0, 2900.0), Vec2::new(1300.0, 800.0), 340.0), (Vec2::new(-2350.0, -1950.0), Vec2::new(420.0, 300.0), 90.0)] {
            let d = ((p - at) / size).length() + fbm(x / 700.0, z / 700.0, self.seed + 81, 4) * 0.55;
            let crest = 1.0 - fbm(x / 520.0, z / 520.0, self.seed + 82, 5).abs() * 1.5;
            h = h.max(smoothstep(1.0, 0.1, d) * top * (0.45 + 0.55 * crest));
        }
        h
    }
    /// The harbour: where its jetty leaves the shore, which way the open sea lies, and which way the road comes from
    pub fn harbour(&self) -> Option<(Vec2, Vec2, Vec2)> {
        let z = 84.0;
        let (much, road) = self.ledge(z);
        (much > 0.0).then(|| {
            let world = |p: Vec2| self.to_world(p);
            (world(Vec2::new(road - QUAY + 1.0, z)), world(Vec2::NEG_X), world(Vec2::Y))
        })
    }
    /// How much the coast is a wall of rock at this latitude
    fn headland(&self, z: f32) -> f32 {
        smoothstep(75.0, 25.0, z) * smoothstep(-480.0, -410.0, z) * (1.0 - self.ledge(z).0)
    }
    /// 1 on the cliffs that drop into the sea, seen from the coast road
    pub fn sea_wall(&self, x: f32, z: f32) -> f32 {
        let p = self.to_local(Vec2::new(x, z));
        self.headland(p.y) * smoothstep(-45.0, -25.0, self.offshore(p)) * smoothstep(45.0, 30.0, self.offshore(p))
    }
    /// Positive in the sea, negative on land: distance to the shore, roughly
    fn offshore(&self, p: Vec2) -> f32 {
        let (much, road) = self.ledge(p.y);
        if much > 0.0 {
            // Little capes and coves
            let wave = 2.2 * (p.y / 13.0 + self.coast).sin() + 1.4 * (p.y / 5.3).sin();
            return lerp(self.natural_shore(p), road - QUAY - 1.5 + wave * 0.6, much) - p.x;
        }
        self.natural_shore(p) - p.x
    }
    fn natural_shore(&self, p: Vec2) -> f32 {
        let shore = -662.0 + (p.y - 300.0).max(0.0) * 1.12 + 12.0 * (p.y / 113.0 + self.coast).sin() + 6.0 * (p.y / 41.0 + self.coast * 2.0).sin();
        shore
    }

    /// Height of the land far from the road. `dry`: without rivers and lakes, as the road sees it.
    fn far(&self, p: Vec2, dry: bool) -> f32 {
        let (x, z, seed) = (p.x, p.y, self.seed);
        let n = fbm(x / 290.0, z / 290.0, seed, 4) * 0.5 + 0.5;
        let mut h = 3.0 + 40.0 * n.powf(1.6) + fbm(x / 90.0, z / 90.0, seed + 3, 3) * 6.0 + fbm(x / 32.0, z / 32.0, seed + 4, 2) * 1.5;
        h -= (1.0 - fbm(x / 420.0, z / 420.0, seed + 29, 2).abs()).powi(7) * 14.0;
        if !dry {
            let low = 1.0 - smoothstep(10.0, 26.0, h) + if z < -380.0 { 0.5 } else { 0.0 };
            let lake = smoothstep(0.22, 0.42, fbm(x / 140.0, z / 140.0, seed + 13, 3)) * low;
            h += (WATER_LEVEL - 4.0 - h) * lake.min(1.0);
        }
        // The massif: a foot, a steep flank with ridges and gullies, and a spur of rock on one side
        let mut heap = 0.0;
        let to = p - self.massif;
        let d = to.length();
        if d < 510.0 {
            let mut m = match d {
                d if d >= PLAIN => 0.0,
                d if d >= FOOT.0 => FOOT.1 * smoothstep(PLAIN, FOOT.0, d),
                d if d >= 110.0 => FOOT.1 + (FOOT.0 - d) * SLOPE,
                d => FOOT.1 + (FOOT.0 - 110.0) * SLOPE + 38.0 * smoothstep(110.0, 0.0, d),
            };
            let turn = to.to_angle() - self.spur;
            let turn = turn.sin().atan2(turn.cos());
            m += 44.0 * (-(turn * d / 40.0).powi(2)).exp() * smoothstep(175.0, 250.0, d) * smoothstep(505.0, 380.0, d);
            if m > 0.0 {
                m += fbm(x / 60.0, z / 60.0, seed + 5, 3) * 9.0 * smoothstep(0.0, 90.0, m);
                let ridge = 1.0 - fbm(x / 95.0, z / 95.0, seed + 17, 3).abs();
                m += (ridge * ridge * 34.0 - 10.0) * smoothstep(50.0, 150.0, m);
            }
            h = (h * smoothstep(380.0, 510.0, d)).max(0.0) + m;
            heap = m;
        }
        for place in &self.places {
            let d = p.distance(place.at);
            if d < place.radius * 1.3 {
                let level = place.level + fbm(x / 50.0, z / 50.0, seed + 9, 2) * 0.6;
                h = lerp(h, level, 1.0 - smoothstep(place.radius * 0.75, place.radius * 1.3, d));
            }
        }
        // Cliffs along the middle of the coast, beaches elsewhere
        let ledge = self.ledge(z).0;
        let cliff = self.headland(z);
        // Buttresses and gullies: no wall of rock runs straight above the sea
        let sea = self.offshore(p) + cliff * (fbm(x / 21.0, z / 21.0, seed + 74, 3) * 13.0 + fbm(x / 7.5, z / 7.5, seed + 75, 2) * 3.5);
        if sea > -175.0 {
            h = h.max(19.0 * cliff * smoothstep(-175.0, -80.0, sea));
            let beach = WATER_LEVEL + 0.4 + (-sea).max(0.0) * 0.075;
            // Behind the coast road the hills keep their height
            let near = lerp(smoothstep(-135.0, -40.0, sea), smoothstep(-52.0, -26.0, sea), ledge);
            h = lerp(h, h.min(beach), (1.0 - cliff) * near);
            // Before the harbour the road is cut into the side of a limestone hill
            let hill = ledge * smoothstep(160.0, 192.0, z);
            if hill > 0.0 && sea < -20.0 {
                let top = 11.0 + 7.0 * smoothstep(-34.0, -90.0, sea) + fbm(x / 34.0, z / 34.0, seed + 73, 3) * 5.0;
                h = lerp(h, h.max(top), hill * smoothstep(-22.0, -32.0, sea) * smoothstep(-200.0, -120.0, sea));
            }
        }
        if sea > 0.0 {
            h = lerp(h.min(if cliff > 0.5 { h } else { WATER_LEVEL + 0.4 }), -16.0, smoothstep(0.0, lerp(100.0, 17.0, cliff), sea));
            // Clear shallows, with rocks that come close to the surface
            if ledge > 0.0 && cliff < 0.9 {
                let rocks = smoothstep(0.12, 0.42, fbm(x / 15.0, z / 15.0, seed + 71, 3)) * smoothstep(75.0, 20.0, sea) * smoothstep(4.0, 17.0, sea) * 2.1;
                let shelf = WATER_LEVEL - 0.5 - 2.6 * smoothstep(0.0, 26.0, sea) - 11.0 * smoothstep(34.0, 130.0, sea) + rocks;
                h = lerp(h, shelf, ledge * (1.0 - cliff));
            }
        }
        if !dry {
            for r in &self.rivers {
                let away = distance_to(&r.line, p);
                if away < 200.0 {
                    let bank = r.bank + if r.gorge { cliff * 1.5 } else { 0.0 };
                    h = h.min(WATER_LEVEL - r.bed + (away - r.width).max(0.0) * bank + heap * 1.2);
                }
            }
        }
        h
    }
    /// Broken rock of the massif, between the hairpins: gullies that run down from the summit, spurs, and beds of
    /// harder rock that stand out as ledges. `h` is the smooth height there; gives what to add to it
    pub fn crags(&self, x: f32, z: f32, h: f32) -> f32 {
        let p = self.to_local(Vec2::new(x, z));
        let to = p - self.massif;
        let d = to.length();
        let there = smoothstep(PLAIN, FOOT.0 - 25.0, d) * smoothstep(20.0, 44.0, h);
        if there <= 0.0 || d < 1.0 {
            return 0.0;
        }
        // The same direction from the summit gives the same gully, that winds a little on its way down
        let warp = Vec2::new(fbm(p.x / 95.0, p.y / 95.0, self.seed + 81, 3), fbm(p.x / 95.0, p.y / 95.0, self.seed + 85, 3));
        let a = to / d * (2.6 + d * 0.004) + warp * 1.1;
        let gully = 1.0 - (fbm(a.x * 1.7, a.y * 1.7, self.seed + 82, 2).abs() * 3.0).min(1.0);
        // Shoulders and hollows, larger than a hairpin, then the broken surface of the rock
        let bulk = fbm(p.x / 105.0, p.y / 105.0, self.seed + 86, 2);
        let lumps = fbm(p.x / 24.0, p.y / 24.0, self.seed + 83, 3);
        let bed = (h + warp.x * 34.0 + bulk * 12.0) / 15.0;
        let f = bed - bed.floor();
        let ledge = (smoothstep(0.5, 0.95, f) - f) * 6.0 * smoothstep(-0.25, 0.25, warp.y);
        there * (3.0 - gully * gully * 11.0 + bulk * 17.0 + lumps * 4.5 + ledge)
    }
    /// Over the bed of a river, or close enough for its banks to fall away
    pub fn by_a_river(&self, x: f32, z: f32) -> bool {
        let p = self.to_local(Vec2::new(x, z));
        self.rivers.iter().any(|r| distance_to(&r.line, p) < 34.0)
    }
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.far(self.to_local(Vec2::new(x, z)), false)
    }
    /// Beyond the edge of the map: the plain, or the sea
    pub fn outer(&self, x: f32, z: f32) -> f32 {
        let sea = self.offshore(self.to_local(Vec2::new(x, z)));
        lerp(OUTER_Y, -16.0, smoothstep(-20.0, 90.0, sea))
    }
    /// On the side of the sea, seen from the coast road
    pub fn at_sea(&self, x: f32, z: f32) -> bool {
        let p = self.to_local(Vec2::new(x, z));
        let (much, road) = self.ledge(p.y);
        much > 0.0 && p.x < road
    }
    /// 0 at sea, 1 well inland
    pub fn inland(&self, x: f32, z: f32) -> f32 {
        smoothstep(0.0, 900.0, -self.offshore(self.to_local(Vec2::new(x, z))))
    }
    /// How much the trees grow there, from an even spread of woods: thick in the north, none between the houses
    pub fn woods(&self, x: f32, z: f32, even: f32) -> f32 {
        let p = self.to_local(Vec2::new(x, z));
        let built = self.places.iter().map(|o| 1.0 - smoothstep(o.radius * 0.55, o.radius * 1.05, p.distance(o.at))).fold(0.0, f32::max);
        let high = smoothstep(120.0, 80.0, self.far(p, true));
        lerp(even, 0.9, smoothstep(-370.0, -480.0, p.y) * 0.8) * (1.0 - built) * (0.2 + 0.8 * high)
    }
    pub fn places(&self) -> impl Iterator<Item = Place> + '_ {
        self.places.iter().map(|p| Place { at: self.to_world(p.at), ..*p })
    }
}
