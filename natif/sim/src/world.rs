//! One race: karts, items, rules of each mode. Advanced by fixed steps; what happened comes out as events.
use super::ai::{Driver, PERSONALITIES, Rival, Situation};
use super::features::{BOX_RESPAWN, COIN_RUSH_TIME, COIN_SPEED, Features, MAX_COINS, ROW};
use super::items::{self, Item, Items, Magnet, Missile, RainCloud, Slick};
use super::physics::{ACCELERATION, Body, Ground, HALF_LENGTH, Input, MAX_SPEED};
use super::rng::Rng;
use super::terrain::Terrain;
use super::track::{LevelSpec, Track, wrap};
use super::vehicle::{KART_COLORS, VehicleKind};
use super::weather::{self, Weather};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

pub const STEP: f32 = 1.0 / 120.0;
pub const FIELD: usize = 8;
const BOOST_TIME: f32 = 2.5;
const BOOST_SPEED: f32 = 40.0;
const BOOST_ACCEL: f32 = 22.0;
const MAGNET_REACH: f32 = 45.0;
const NAMES: [&str; 16] = [
    "Léa", "Hugo", "Inès", "Malo", "Chloé", "Nino", "Jade", "Sacha", "Lou", "Gabin", "Zoé", "Timéo", "Rose", "Basile",
    "Mila", "Oscar",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Mode {
    #[default]
    Race,
    TimeTrial,
    Elimination,
    Drift,
    Battle,
    Daily,
}
impl Mode {
    pub const ALL: [Mode; 6] =
        [Self::Race, Self::TimeTrial, Self::Elimination, Self::Drift, Self::Battle, Self::Daily];
    pub fn opponents(self) -> bool {
        !matches!(self, Self::TimeTrial | Self::Drift)
    }
    pub fn coins(self) -> bool {
        !matches!(self, Self::Battle | Self::Drift)
    }
    pub fn time_limit(self) -> Option<f32> {
        match self {
            Self::Drift => Some(90.0),
            Self::Battle => Some(150.0),
            _ => None,
        }
    }
    /// No finish line: laps go on until the mode's own end
    pub fn endless(self) -> bool {
        matches!(self, Self::TimeTrial | Self::Elimination | Self::Drift | Self::Battle)
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    /// A thing beside the road was run into
    Knock { point: Vec3, vel: Vec3, sort: crate::loose::Sort, strength: f32, player: bool },
    Scrape { point: Vec3, away: Vec3, vel: Vec3, strength: f32 },
    Bump { point: Vec3, strength: f32, player: bool },
    BoxTaken { pos: Vec3, player: bool },
    Coin { pos: Vec3, count: u32, player: bool },
    CoinLoss { pos: Vec3, player: bool },
    CoinRush { kart: usize },
    Pad { kart: usize },
    Boost { kart: usize },
    MiniTurbo { kart: usize },
    /// Shot out of the wake of another kart
    Slipstream { kart: usize },
    /// A figure begins in the air
    Trick { kart: usize },
    /// Throttle at the right moment on the grid (true: perfect)
    Launch { kart: usize, perfect: bool },
    Oil { pos: Vec3 },
    ShieldUp { kart: usize },
    ShieldBreak { kart: usize },
    Spin { kart: usize },
    MissileLaunch { pos: Vec3, target: Option<usize> },
    Explosion { pos: Vec3 },
    Magnet { kart: usize },
    Spring { kart: usize },
    Cloud { kart: usize },
    Fall { kart: usize },
    Respawn { kart: usize },
    Land { kart: usize, strength: f32 },
    Eliminated { kart: usize },
    Count(u32),
    Go,
    Lap { time: f32, best: bool, left: u32 },
    Thunder,
    Message(String),
    Finished,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
}

pub struct Kart {
    pub body: Body,
    pub prev: Pose,
    pub name: String,
    pub color: u32,
    pub rival: bool,
    pub out: bool,
    pub item: Option<Item>,
    pub hold: f32,
    pub lap: i32,
    pub boost: f32,
    /// Blinking after a fall
    pub respawn: f32,
    slowdown: f32,
    pub lives: i32,
    pub finish_time: Option<f32>,
    pub driver: Option<Driver>,
    last_t: f32,
    series: (usize, usize, f32),
}
impl Kart {
    pub fn progress(&self) -> f32 {
        self.lap as f32 + self.body.t
    }
    pub fn boosting(&self) -> bool {
        self.boost > 0.0 || self.body.boosted()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// The camera flies over the circuit
    Intro,
    /// Seconds before the start
    Countdown(f32),
    Racing,
    Finished,
}

/// The player's commands for a step
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub drift: bool,
    pub use_item: bool,
}

#[derive(Clone, Debug)]
pub struct RaceConfig {
    pub level: LevelSpec,
    pub mode: Mode,
    pub laps: u32,
    pub weather: Option<usize>,
    pub night: bool,
    pub vehicle: VehicleKind,
    pub color: u32,
    pub skill: f32,
    pub rival: Option<(String, f32)>,
    /// Best lap of the circuit so far, with its ghost
    pub ghost: Option<Ghost>,
}
#[derive(Clone, Debug, Default)]
pub struct Ghost {
    pub time: f32,
    /// time, position, yaw
    pub samples: Vec<(f32, Vec3, f32)>,
}
impl Ghost {
    pub fn at(&self, time: f32) -> Option<Pose> {
        let i = self.samples.partition_point(|s| s.0 <= time);
        let (a, b) = (self.samples.get(i.checked_sub(1)?)?, self.samples.get(i)?);
        let f = ((time - a.0) / (b.0 - a.0).max(1e-3)).clamp(0.0, 1.0);
        let mut turn = b.2 - a.2;
        turn -= (turn / TAU).round() * TAU;
        Some(Pose { pos: a.1.lerp(b.1, f), rot: Quat::from_rotation_y(a.2 + turn * f) })
    }
}
#[derive(Default, Debug, Clone)]
pub struct DriftScore {
    pub score: f32,
    pub combo: u32,
    timer: f32,
    drifting: bool,
    last_turbo: f32,
}

pub struct World {
    pub config: RaceConfig,
    pub track: Track,
    pub terrain: Terrain,
    pub features: Features,
    pub items: Items,
    /// Cones, bales, crates and tyres, without any effect on the race
    pub loose: crate::loose::Loose,
    pub karts: Vec<Kart>,
    pub weather: Weather,
    pub phase: Phase,
    /// Seconds since the start signal
    pub time: f32,
    /// Seconds since the world exists
    pub clock: f32,
    pub lap_start: f32,
    pub best_lap: Option<f32>,
    pub events: Vec<Event>,
    pub drift_score: DriftScore,
    pub ghost: Option<Ghost>,
    recording: Vec<(f32, Vec3, f32)>,
    record_timer: f32,
    next_elimination: i32,
    next_lap: usize,
    pub last_out: Option<usize>,
    pub final_rank: Option<usize>,
    /// Countdown left when the player put the throttle down for good
    revs: Option<f32>,
    pub wrong_way: f32,
    rng: Rng,
}

impl World {
    pub fn new(config: RaceConfig) -> World {
        let track = Track::build(config.level.clone());
        let terrain = Terrain::build(&track);
        let seed = config.level.seed;
        let features =
            Features::build(&track, &mut Rng::phase(seed, "items"), config.mode.opponents(), config.mode.coins());
        let mut rng = Rng::phase(seed, "sky");
        let scenario = config.weather.unwrap_or_else(|| weather::pick(&mut rng, track.style));
        let laps = config.laps.max(1) as f32;
        let weather = Weather::new(scenario, config.mode.time_limit().unwrap_or(track.length * laps / 19.0));
        let mut world = World {
            karts: vec![],
            items: Items::default(),
            loose: crate::loose::Loose::plan(&track, &terrain, seed),
            phase: Phase::Intro,
            time: 0.0,
            clock: 0.0,
            lap_start: 0.0,
            best_lap: config.ghost.as_ref().map(|g| g.time),
            ghost: config.ghost.clone().filter(|_| config.mode == Mode::TimeTrial),
            events: vec![],
            drift_score: DriftScore { combo: 1, ..Default::default() },
            recording: vec![],
            record_timer: 0.0,
            next_elimination: 1,
            next_lap: 0,
            last_out: None,
            final_rank: None,
            revs: None,
            wrong_way: 0.0,
            rng: Rng::phase(seed, "karts"),
            config,
            track,
            terrain,
            features,
            weather,
        };
        world.line_up();
        // A new sequence for the race itself: replaying a seed gives the same circuit, not the same race
        world.rng = Rng::from_time();
        world
    }

    /// From here on the race draws the same lots as any other one given this seed
    pub fn replay(&mut self, seed: u32) {
        self.rng = Rng::new(seed);
    }

    fn line_up(&mut self) {
        let rng = &mut self.rng;
        let count = if self.config.mode.opponents() { FIELD } else { 1 };
        let mut names: Vec<&str> =
            NAMES.into_iter().filter(|n| self.config.rival.as_ref().is_none_or(|r| r.0 != *n)).collect();
        rng.shuffle(&mut names);
        let mut order: Vec<usize> = (0..7).collect();
        rng.shuffle(&mut order);
        let colors: Vec<u32> = KART_COLORS.into_iter().filter(|c| *c != self.config.color).collect();
        let mut kinds = VehicleKind::ALL.to_vec();
        while kinds.len() < FIELD - 1 {
            kinds.push(if rng.chance(0.4) { VehicleKind::Kart } else { *rng.pick(&VehicleKind::ALL) });
        }
        rng.shuffle(&mut kinds);
        let rival_index = 1 + rng.below(FIELD - 1);
        let column = self.track.width() / 3.0 / 2.0;
        for i in 0..count {
            let player = i == 0;
            let kind = if player { self.config.vehicle } else { kinds[i - 1] };
            let mut body = Body::new(kind);
            let t = if self.track.arena {
                i as f32 / count as f32
            } else {
                wrap(1.0 - (2.0 + (i / 2) as f32 * 4.0) / self.track.length)
            };
            body.place(&self.track, t, if i % 2 == 0 { -column } else { column });
            let rival = !player && i == rival_index && self.config.rival.is_some();
            let mut personality = PERSONALITIES[order[i % 7]];
            let (mut name, mut extra) = (names[i].to_string(), 0.0);
            if let (true, Some(r)) = (rival, &self.config.rival) {
                personality.aggression = 0.9;
                (name, extra) = r.clone();
            }
            self.karts.push(Kart {
                prev: Pose { pos: body.pos, rot: body.rot },
                last_t: body.t,
                body,
                name: if player { "Toi".into() } else { name },
                color: if player { self.config.color } else { colors[(i - 1) % colors.len()] },
                rival,
                out: false,
                item: None,
                hold: 0.0,
                lap: -1,
                boost: 0.0,
                respawn: 0.0,
                slowdown: 0.0,
                lives: 3,
                finish_time: None,
                driver: (!player).then(|| Driver::new(rng, personality, extra)),
                series: (usize::MAX, 0, 0.0),
            });
        }
    }

    /// Another vehicle or colour chosen before the start
    pub fn set_player(&mut self, kind: VehicleKind, color: u32) {
        self.config.vehicle = kind;
        self.config.color = color;
        let k = &mut self.karts[0];
        let mut body = Body::new(kind);
        body.place(&self.track, k.body.t, k.body.lateral);
        k.prev = Pose { pos: body.pos, rot: body.rot };
        k.body = body;
        k.color = color;
    }
    pub fn player(&self) -> &Kart {
        &self.karts[0]
    }
    pub fn start_countdown(&mut self) {
        if self.phase == Phase::Intro {
            self.phase = Phase::Countdown(3.0);
            self.events.push(Event::Count(3));
        }
    }
    /// 1 = leading
    pub fn rank(&self, k: usize) -> usize {
        // In the arena only the lives count, the place on the road means nothing
        if self.config.mode == Mode::Battle {
            let mine = if self.karts[k].out { 0 } else { self.karts[k].lives };
            return 1 + self.karts.iter().filter(|o| !o.out && o.lives > mine).count();
        }
        let me = self.karts[k].progress();
        let ahead = |(i, o): (usize, &Kart)| {
            i != k
                && !o.out
                && match (o.finish_time, self.karts[k].finish_time) {
                    (Some(a), Some(b)) => a < b,
                    (Some(_), None) => true,
                    (None, Some(_)) => false,
                    _ => o.progress() > me,
                }
        };
        1 + self.karts.iter().enumerate().filter(|x| ahead(*x)).count()
    }
    pub fn in_race(&self) -> usize {
        self.karts.iter().filter(|k| !k.out).count()
    }
    /// 0 = leading, 1 = last
    fn position_share(&self, k: usize) -> f32 {
        let n = self.in_race();
        if n < 2 { 0.5 } else { (self.rank(k) - 1) as f32 / (n - 1) as f32 }
    }

    pub fn step(&mut self, controls: &Controls) {
        let dt = STEP;
        self.clock += dt;
        for k in &mut self.karts {
            k.prev = Pose { pos: k.body.pos, rot: k.body.rot };
        }
        for m in &mut self.items.missiles {
            m.prev = m.pos;
        }
        match self.phase {
            Phase::Intro => {
                self.weather.update(dt, 0.0, &mut self.rng);
                return;
            }
            Phase::Countdown(left) => {
                let next = left - dt;
                self.revs = (controls.throttle > 0.3).then(|| self.revs.unwrap_or(next));
                if next <= 0.0 {
                    self.phase = Phase::Racing;
                    self.events.push(Event::Go);
                    self.launch();
                } else {
                    if next.ceil() < left.ceil() {
                        self.events.push(Event::Count(next.ceil() as u32));
                    }
                    self.phase = Phase::Countdown(next);
                }
                return;
            }
            _ => self.time += dt,
        }
        let strikes = self.weather.strikes;
        if let Some(m) = self.weather.update(dt, self.time, &mut self.rng) {
            self.events.push(Event::Message(m.into()));
        }
        if self.weather.strikes != strikes {
            self.events.push(Event::Thunder);
        }
        self.features.update(dt);
        self.move_karts(controls, dt);
        self.draft(dt);
        self.collide();
        self.pick_up();
        self.update_items(dt);
        self.loose.step(&self.track, &self.terrain, &self.karts, &mut self.events, dt);
        if self.phase == Phase::Racing {
            self.referee(dt);
        }
    }

    /// Throttle put down in the last second of the countdown: a flying start
    fn launch(&mut self) {
        for i in 0..self.karts.len() {
            let revs = match &self.karts[i].driver {
                Some(_) => self.rng.chance(0.3 * self.config.skill).then(|| self.rng.range(0.2, 1.6)),
                None => self.revs,
            };
            let Some(at) = revs.filter(|r| *r < 1.7) else { continue };
            let perfect = (0.15..0.95).contains(&at);
            self.karts[i].body.push(if perfect { 1.0 } else { 0.45 }, 1);
            self.events.push(Event::Launch { kart: i, perfect });
        }
    }

    /// Air is thinner behind another kart: a second in its wake throws the follower forward
    fn draft(&mut self, dt: f32) {
        if self.phase == Phase::Finished {
            return;
        }
        let bodies: Vec<(Vec3, bool)> = self.karts.iter().map(|k| (k.body.pos, !k.out && !k.body.falling && k.body.forward > 10.0)).collect();
        for i in 0..self.karts.len() {
            let player = self.karts[i].driver.is_none();
            let b = &self.karts[i].body;
            let nose = b.heading();
            let side = b.rot * Vec3::X;
            let behind = !self.karts[i].out
                && b.forward > 13.0
                && b.mini_turbo <= 0.0
                && bodies.iter().enumerate().any(|(j, (p, moving))| {
                    let to = *p - b.pos;
                    j != i && *moving && (2.2..15.0).contains(&to.dot(nose)) && to.dot(side).abs() < 1.7 && to.y.abs() < 2.5
                });
            let b = &mut self.karts[i].body;
            b.draft = (b.draft + if behind { dt * if player { 1.0 } else { 0.55 } } else { -1.6 * dt }).max(0.0);
            if b.draft >= 1.0 {
                b.draft = 0.0;
                b.push(1.15, 1);
                self.events.push(Event::Slipstream { kart: i });
            }
        }
    }

    fn move_karts(&mut self, controls: &Controls, dt: f32) {
        let rivals: Vec<Rival> =
            self.karts.iter().map(|k| Rival { pos: k.body.pos, progress: k.progress(), out: k.out }).collect();
        let battle = self.config.mode == Mode::Battle;
        let skill = self.config.skill;
        let mut uses: Vec<(usize, Item)> = vec![];
        let finished = self.phase == Phase::Finished;
        for i in 0..self.karts.len() {
            if self.karts[i].out {
                continue;
            }
            let straight_use;
            {
                let ground = Ground {
                    track: &self.track,
                    terrain: &self.terrain,
                    ramps: &self.features,
                    slip: self.weather.slip(),
                    puddles: self.weather.puddles(),
                };
                let k = &mut self.karts[i];
                k.boost = (k.boost - dt).max(0.0);
                k.respawn = (k.respawn - dt).max(0.0);
                let input = if let Some(driver) = &mut k.driver {
                    let s = Situation {
                        track: &self.track,
                        features: &self.features,
                        karts: &rivals,
                        me: i,
                        skill,
                        slip: ground.slip,
                        wants_item: k.item.is_none() && !finished,
                        boosting: k.boost > 0.0,
                        recovering: k.respawn > 0.0,
                    };
                    let d = driver.drive(&k.body, &s, dt, &mut self.rng);
                    if d.boost {
                        k.boost = 2.0;
                        self.events.push(Event::Boost { kart: i });
                    }
                    straight_use = Some(d.straight);
                    d.input
                } else {
                    straight_use = None;
                    if k.respawn > 0.0 {
                        k.slowdown = 0.7;
                        continue;
                    }
                    if controls.use_item
                        && !k.body.falling
                        && let Some(item) = k.item
                        && !(item == Item::Boost && k.boost > 0.0)
                    {
                        k.item = None;
                        uses.push((i, item));
                    }
                    let spec = k.body.spec();
                    let mut input = Input {
                        throttle: controls.throttle,
                        brake: controls.brake,
                        steer: controls.steer,
                        drift: controls.drift,
                        max_speed: MAX_SPEED
                            * spec.top
                            * (1.0 + COIN_SPEED * k.body.coins as f32)
                            * if k.body.magnet > 0.0 { 1.2 } else { 1.0 },
                        acceleration: ACCELERATION * spec.accel,
                        boost: 0.0,
                        grip: spec.grip,
                    };
                    if k.slowdown > 0.0 {
                        k.slowdown -= dt;
                        input.max_speed *= 0.5;
                        input.acceleration *= 0.5;
                    }
                    if k.boost > 0.0 {
                        input.max_speed = BOOST_SPEED;
                        input.boost = BOOST_ACCEL;
                    }
                    input
                };
                let (was_falling, turbo, tricked) = (k.body.falling, k.body.mini_turbo, k.body.tricked);
                if k.driver.is_some() && k.body.air_time > 0.15 && self.rng.chance(1.5 * skill * dt) {
                    k.body.start_trick(&mut self.rng);
                }
                let fell = k.body.step(&ground, &input, dt, &mut self.rng);
                if fell {
                    let t = k.body.t;
                    k.body.place(&self.track, t, 0.0);
                    k.prev = Pose { pos: k.body.pos, rot: k.body.rot };
                    k.respawn = 1.0;
                    if let Some(d) = &mut k.driver {
                        d.reset();
                    }
                    self.events.push(Event::Respawn { kart: i });
                } else if k.body.falling && !was_falling {
                    self.events.push(Event::Fall { kart: i });
                }
                if k.body.tricked && !tricked {
                    self.events.push(Event::Trick { kart: i });
                }
                if k.body.mini_turbo > turbo + 0.1 {
                    self.events.push(Event::MiniTurbo { kart: i });
                }
                if k.body.landing > 2.0 {
                    self.events.push(Event::Land { kart: i, strength: k.body.landing });
                }
                if let Some(s) = k.body.scrape {
                    self.events.push(Event::Scrape {
                        point: s.point,
                        away: s.away,
                        vel: k.body.vel,
                        strength: s.strength,
                    });
                }
                // Forwards over the line counts a lap, backwards takes it back
                let t = k.body.t;
                if k.last_t > 0.8 && t < 0.2 {
                    k.lap += 1;
                } else if k.last_t < 0.2 && t > 0.8 {
                    k.lap -= 1;
                }
                k.last_t = t;
            }
            if let Some(straight) = straight_use
                && !finished
                && self.considers_item(i, straight, battle, dt)
                && let Some(item) = self.karts[i].item.take()
            {
                self.karts[i].hold = 0.0;
                uses.push((i, item));
            }
        }
        for (i, item) in uses {
            self.use_item(i, item);
        }
        // Wrong way round (the arena has no direction)
        let b = &self.karts[0].body;
        let along = b.vel.dot(self.track.frame(b.t).heading);
        let speed = b.vel.x.hypot(b.vel.z);
        let wrong = !b.falling && !battle && speed > 3.0 && along < -0.5 * speed;
        self.wrong_way = if wrong { self.wrong_way + dt } else { (self.wrong_way - 3.0 * dt).max(0.0) }.min(2.0);
    }

    // --- Who is where ---
    fn others(&self, k: usize) -> impl Iterator<Item = (usize, &Kart)> {
        self.karts.iter().enumerate().filter(move |(i, o)| *i != k && !o.out)
    }
    fn ahead_of(&self, k: usize) -> Option<usize> {
        let me = self.karts[k].progress();
        self.others(k)
            .filter(|(_, o)| o.progress() > me)
            .min_by(|a, b| a.1.progress().total_cmp(&b.1.progress()))
            .map(|x| x.0)
    }
    fn behind_of(&self, k: usize) -> Option<usize> {
        let me = self.karts[k].progress();
        self.others(k)
            .filter(|(_, o)| o.progress() < me)
            .max_by(|a, b| a.1.progress().total_cmp(&b.1.progress()))
            .map(|x| x.0)
    }
    fn nearest(&self, k: usize) -> Option<usize> {
        let p = self.karts[k].body.pos;
        self.others(k)
            .min_by(|a, b| a.1.body.pos.distance_squared(p).total_cmp(&b.1.body.pos.distance_squared(p)))
            .map(|x| x.0)
    }
    /// The nearest kart physically in front, within the magnet's reach
    fn in_front(&self, k: usize) -> Option<usize> {
        let me = &self.karts[k].body;
        self.others(k)
            .filter_map(|(i, o)| {
                let mut to = o.body.pos - me.pos;
                to.y = 0.0;
                let d = to.length();
                if d > MAGNET_REACH {
                    return None;
                }
                if self.track.arena {
                    (to.dot(me.heading()) > 0.5 * d).then_some((i, d))
                } else {
                    let along = (wrap(o.body.t - me.t + 0.5) - 0.5) * self.track.length;
                    (along >= 1.0).then_some((i, along))
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|x| x.0)
    }

    fn considers_item(&mut self, i: usize, straight: bool, battle: bool, dt: f32) -> bool {
        let Some(item) = self.karts[i].item else { return false };
        self.karts[i].hold += dt;
        let k = &self.karts[i];
        let (hold, p) = (k.hold, k.driver.as_ref().map_or(PERSONALITIES[2], |d| d.personality));
        if hold < 0.6 || k.body.falling {
            return false;
        }
        let gap = |o: Option<usize>| o.map_or(f32::INFINITY, |o| self.karts[o].body.pos.distance(k.body.pos));
        let ahead = if battle { self.nearest(i) } else { self.ahead_of(i) };
        let (gap_ahead, gap_behind) = (gap(ahead), gap(self.behind_of(i)));
        match item {
            Item::Boost => straight || hold > 6.0,
            Item::Oil => gap_behind < 10.0 + 10.0 * p.aggression || hold > 14.0 - 6.0 * p.aggression,
            Item::Shield => {
                let incoming =
                    self.items.missiles.iter().any(|m| m.target == Some(i) && m.pos.distance(k.body.pos) < 35.0);
                incoming || (gap_behind < 4.0 && p.caution > 0.5) || hold > 16.0 - 8.0 * p.aggression
            }
            Item::Missile => (gap_ahead < 70.0 && hold > 1.5 - p.aggression) || hold > 9.0,
            Item::Magnet => (gap_ahead > 6.0 && gap_ahead < 40.0 && straight) || hold > 10.0,
            Item::Spring => straight && (self.rng.chance(dt * 0.5) || hold > 9.0),
            Item::Cloud => (ahead.is_some() && hold > 2.0 - p.aggression) || hold > 8.0,
        }
    }

    fn use_item(&mut self, i: usize, item: Item) {
        let battle = self.config.mode == Mode::Battle;
        let player = i == 0;
        let (pos, nose) = (self.karts[i].body.pos, self.karts[i].body.heading());
        match item {
            Item::Boost => {
                self.karts[i].boost = if player { BOOST_TIME } else { 2.0 };
                self.events.push(Event::Boost { kart: i });
            }
            Item::Oil => {
                let b = &self.karts[i].body;
                let mut at = pos - nose * 2.6;
                at.y = b.ground_y + (b.normal.x * nose.x + b.normal.z * nose.z) * 2.6 / b.normal.y.max(0.3) + 0.03;
                self.items.slicks.push(Slick {
                    pos: at,
                    normal: b.normal,
                    owner: i,
                    age: 0.0,
                    yaw: self.rng.f() * TAU,
                    hits: 0,
                    caught: 0,
                });
                self.events.push(Event::Oil { pos: at });
            }
            Item::Shield => {
                self.karts[i].body.shield = 6.0;
                self.events.push(Event::ShieldUp { kart: i });
            }
            Item::Missile => {
                let target = if battle { self.nearest(i) } else { self.ahead_of(i) };
                let at = pos + nose * 1.6 + Vec3::Y;
                let speed = (self.karts[i].body.forward + 22.0).max(30.0);
                self.items.missiles.push(Missile {
                    pos: at,
                    prev: at,
                    vel: nose * speed,
                    target,
                    owner: i,
                    age: 0.0,
                });
                self.events.push(Event::MissileLaunch { pos: at, target });
            }
            Item::Magnet => {
                self.items.magnets.push(Magnet { owner: i, target: None, timer: 3.5 });
                self.events.push(Event::Magnet { kart: i });
            }
            Item::Spring => {
                let b = &mut self.karts[i].body;
                b.vy = 10.0;
                b.airborne = true;
                b.vel += nose * 4.0;
                self.events.push(Event::Spring { kart: i });
            }
            Item::Cloud => {
                let target = if battle { self.nearest(i) } else { self.ahead_of(i).or_else(|| self.behind_of(i)) };
                if let Some(target) = target {
                    let at = self.karts[target].body.pos + Vec3::Y * 7.0;
                    self.items.clouds.push(RainCloud { pos: at, target, timer: 7.0 });
                    self.events.push(Event::Cloud { kart: target });
                }
            }
        }
    }

    fn lose_coins(&mut self, i: usize, count: u32) {
        let b = &mut self.karts[i].body;
        if b.coins > 0 {
            b.coins = b.coins.saturating_sub(count);
            self.events.push(Event::CoinLoss { pos: b.pos, player: i == 0 });
        }
    }
    /// Hit by an item. True if it had an effect
    fn hit(&mut self, i: usize, strength: f32) -> bool {
        let b = &mut self.karts[i].body;
        if b.shield > 0.0 {
            // (the short protection after a hit is not a bubble: it simply holds)
            b.shield = 0.0;
            self.events.push(Event::ShieldBreak { kart: i });
            return false;
        }
        if !b.spin_out(strength, &mut self.rng) {
            return false;
        }
        b.shield = 2.0;
        self.events.push(Event::Spin { kart: i });
        self.lose_coins(i, 2);
        if self.config.mode == Mode::Battle {
            self.karts[i].lives -= 1;
            if self.karts[i].lives <= 0 {
                self.take_out(i);
            }
        }
        true
    }
    fn take_out(&mut self, i: usize) {
        self.karts[i].out = true;
        self.last_out = Some(i);
        self.events.push(Event::Eliminated { kart: i });
    }

    /// Kart against kart: the closing speed is shared by weight, with a little bounce
    fn collide(&mut self) {
        for i in 0..self.karts.len() {
            for j in i + 1..self.karts.len() {
                let (left, right) = self.karts.split_at_mut(j);
                let (ka, kb) = (&mut left[i], &mut right[0]);
                if ka.out || kb.out || ka.body.falling || kb.body.falling || ka.respawn > 0.0 || kb.respawn > 0.0 {
                    continue;
                }
                let (a, b) = (&mut ka.body, &mut kb.body);
                if a.pos.distance_squared(b.pos) > 36.0 {
                    continue;
                }
                // Each vehicle is two circles, one behind the other, as wide as its wheels: nothing runs through anything
                let ends = |body: &Body| [1.0, -1.0].map(|s| body.pos + body.heading() * s * (HALF_LENGTH - body.spec().half_width).max(0.2));
                // (the fat rear wheels stand out a little from the width that is used against the walls)
                let (ra, rb) = (a.spec().half_width.max(1.17), b.spec().half_width.max(1.17));
                let mut nearest = (f32::MAX, a.pos, b.pos);
                for pa in ends(a) {
                    for pb in ends(b) {
                        let d = pa.distance(pb);
                        if d < nearest.0 {
                            nearest = (d, pa, pb);
                        }
                    }
                }
                let (distance, pa, pb) = nearest;
                if !(1e-4..ra + rb).contains(&distance) {
                    continue;
                }
                let mut n = pb - pa;
                n.y = 0.0;
                let n = n.normalize_or(Vec3::X);
                let overlap = ra + rb - distance;
                let point = pa.lerp(pb, ra / (ra + rb));
                a.pos -= n * overlap * 0.5;
                b.pos += n * overlap * 0.5;
                let closing = (a.vel - b.vel).dot(n);
                if closing <= 0.0 {
                    continue;
                }
                let total = closing * 1.3;
                let (ma, mb) = (a.spec().mass, b.spec().mass);
                let (mut to_b, mut to_a) = (total * ma / (ma + mb), total * mb / (ma + mb));
                if a.shield > 0.0 {
                    to_b += to_a;
                    to_a = 0.0;
                }
                if b.shield > 0.0 {
                    to_a += to_b;
                    to_b = 0.0;
                }
                let share = to_a.max(to_b);
                let spin = |body: &mut Body, hit: Vec3| {
                    let r = point - body.pos;
                    body.spin = (body.spin + (r.z * hit.x - r.x * hit.z) * 0.22).clamp(-3.5, 3.5);
                    body.vel += hit;
                    body.impact = body.impact.max(share);
                };
                spin(b, n * to_b * if i == 0 { 1.15 } else { 1.0 });
                spin(a, -n * to_a);
                if share > 1.5 {
                    self.events.push(Event::Bump { point: point + Vec3::Y * 0.4, strength: share, player: i == 0 });
                }
                if to_a > 5.0 {
                    self.lose_coins(i, 1);
                }
                if to_b > 5.0 {
                    self.lose_coins(j, 1);
                }
            }
        }
    }

    fn pick_up(&mut self) {
        let battle = self.config.mode == Mode::Battle;
        for i in 0..self.karts.len() {
            if self.karts[i].out || self.karts[i].body.falling {
                continue;
            }
            let player = i == 0;
            let pos = self.karts[i].body.pos;
            for b in 0..self.features.boxes.len() {
                let bx = self.features.boxes[b];
                if bx.timer > 0.0 || bx.pos.distance_squared(pos) > 2.3 * 2.3 {
                    continue;
                }
                self.features.boxes[b].timer = BOX_RESPAWN;
                self.events.push(Event::BoxTaken { pos: bx.pos, player });
                if self.karts[i].item.is_none() && self.phase == Phase::Racing {
                    let share = self.position_share(i);
                    self.karts[i].item = Some(items::roll(&mut self.rng, share, battle));
                    self.karts[i].hold = 0.0;
                }
            }
            let k = &mut self.karts[i];
            if !k.body.airborne && k.body.mini_turbo < 0.9 && self.features.on_pad(k.body.t, k.body.lateral) {
                k.body.mini_turbo = 1.0;
                k.body.mini_turbo_level = 3;
                self.events.push(Event::Pad { kart: i });
            }
            for c in &mut self.features.coins {
                if c.timer > 0.0 || c.pos.distance_squared(pos) > 1.6 * 1.6 {
                    continue;
                }
                c.timer = 10.0;
                k.body.coins = (k.body.coins + 1).min(MAX_COINS);
                self.events.push(Event::Coin { pos: c.pos, count: k.body.coins, player });
                // The whole row in one go: a coin rush
                let (row, count, time) = k.series;
                let count = if row == c.row && self.clock - time < 2.0 { count + 1 } else { 1 };
                k.series = (c.row, count, self.clock);
                if count == ROW {
                    k.series = (usize::MAX, 0, 0.0);
                    k.body.coin_rush = COIN_RUSH_TIME;
                    self.events.push(Event::CoinRush { kart: i });
                }
            }
        }
    }

    fn update_items(&mut self, dt: f32) {
        let mut stuff = std::mem::take(&mut self.items);
        stuff.slicks.retain_mut(|s| {
            s.age += dt;
            for i in 0..self.karts.len() {
                let k = &self.karts[i];
                if k.out || s.caught & (1 << i) != 0 || (i == s.owner && s.age < 1.5) || k.body.airborne {
                    continue;
                }
                let d = k.body.pos - s.pos;
                if d.x * d.x + d.z * d.z < 1.55 * 1.55 && d.y.abs() < 1.2 {
                    s.caught |= 1 << i;
                    s.hits += self.hit(i, 1.0) as u32;
                }
            }
            s.age <= 30.0 && s.hits < 3
        });
        stuff.missiles.retain_mut(|m| {
            m.age += dt;
            if let Some(target) = m.target.filter(|t| !self.karts[*t].out && !self.karts[*t].body.falling) {
                let to = self.karts[target].body.pos + Vec3::Y * 0.8 - m.pos;
                if to.length() < 1.7 {
                    self.hit(target, 1.5);
                    let b = &mut self.karts[target].body;
                    b.vy = b.vy.max(2.5);
                    b.airborne = true;
                    self.events.push(Event::Explosion { pos: m.pos });
                    return false;
                }
                // Limited turn rate, gathering speed. Far away it follows the road rather than cutting the corner
                let speed = (m.vel.length() + 20.0 * dt).min(48.0);
                let mut goal = to;
                if !self.track.arena && to.length() > 25.0 {
                    let t = self.track.progress(m.pos, self.track.closest(m.pos.x, m.pos.z).0);
                    goal = self.track.road_point(t + 12.0 / self.track.length, 0.0) + Vec3::Y - m.pos;
                }
                let turn = if to.length() < 12.0 { 6.0 } else { 3.2 };
                let heading = m.vel.normalize().lerp(goal.normalize_or(Vec3::Z), (turn * dt).min(1.0));
                m.vel = heading.normalize_or(Vec3::Z) * speed;
            }
            m.pos += m.vel * dt;
            m.pos.y = m.pos.y.max(self.terrain.ground(&self.track, m.pos.x, m.pos.z) + 0.4);
            if m.age > 7.0 {
                self.events.push(Event::Explosion { pos: m.pos });
            }
            m.age <= 7.0
        });
        stuff.magnets.retain_mut(|m| {
            m.timer -= dt;
            m.target = if self.karts[m.owner].out { None } else { self.in_front(m.owner) };
            if let Some(target) = m.target {
                let mut to = self.karts[target].body.pos - self.karts[m.owner].body.pos;
                if to.length() > 1.5 {
                    to.y = 0.0;
                    let b = &mut self.karts[m.owner].body;
                    b.vel += to.normalize_or(Vec3::Z) * 15.0 * dt;
                    b.magnet = 0.2;
                }
            }
            m.timer > 0.0
        });
        for k in &mut self.karts {
            k.body.extra_slip = 0.0;
            k.body.magnet = (k.body.magnet - dt).max(0.0);
        }
        stuff.clouds.retain_mut(|c| {
            c.timer -= dt;
            let k = &mut self.karts[c.target];
            if k.out || c.timer <= 0.0 {
                return false;
            }
            k.body.extra_slip = 0.85;
            c.pos = c.pos.lerp(k.body.pos + Vec3::Y * 4.6, (8.0 * dt).min(1.0));
            true
        });
        self.items = stuff;
    }

    /// Laps, eliminations, scores, end of the race
    fn referee(&mut self, dt: f32) {
        let mode = self.config.mode;
        let laps = self.config.laps as i32;
        if !mode.endless() {
            for i in 1..self.karts.len() {
                let k = &mut self.karts[i];
                if k.lap >= laps && k.finish_time.is_none() {
                    k.finish_time = Some(self.time);
                }
            }
        }
        // The player's laps
        let lap = self.karts[0].lap;
        if lap > self.next_lap as i32 {
            let time = self.time - self.lap_start;
            let best = self.best_lap.is_none_or(|b| time < b);
            if best {
                self.best_lap = Some(time);
                if mode == Mode::TimeTrial {
                    self.ghost = Some(Ghost { time, samples: std::mem::take(&mut self.recording) });
                }
            }
            self.recording.clear();
            self.record_timer = 0.0;
            self.lap_start = self.time;
            self.next_lap = lap as usize;
            let left = if mode.endless() { u32::MAX } else { (laps - lap).max(0) as u32 };
            self.events.push(Event::Lap { time, best, left });
        }
        if mode == Mode::TimeTrial {
            self.record_timer -= dt;
            if self.record_timer <= 0.0 {
                self.record_timer += 0.05;
                let b = &self.karts[0].body;
                let h = b.heading();
                self.recording.push((self.time - self.lap_start, b.pos, h.x.atan2(h.z)));
            }
        }
        if mode == Mode::Elimination {
            let leader = self.karts.iter().filter(|k| !k.out).map(|k| k.lap).max().unwrap_or(0);
            if leader >= self.next_elimination && self.in_race() > 1 {
                self.next_elimination += 1;
                let last = (0..self.karts.len())
                    .filter(|i| !self.karts[*i].out)
                    .min_by(|a, b| self.karts[*a].progress().total_cmp(&self.karts[*b].progress()));
                if let Some(last) = last {
                    let rank = self.in_race();
                    self.take_out(last);
                    if last == 0 {
                        return self.finish(rank);
                    }
                }
            }
        }
        if mode == Mode::Drift {
            self.score_drift(dt);
        }
        if matches!(mode, Mode::Elimination | Mode::Battle) {
            if self.karts[0].out {
                return self.finish(self.in_race() + 1);
            }
            if self.in_race() == 1 {
                return self.finish(1);
            }
        }
        if mode.time_limit().is_some_and(|l| self.time >= l) {
            let mine = self.karts[0].lives;
            let better = self.others(0).filter(|(_, k)| k.lives > mine).count();
            return self.finish(if mode == Mode::Battle { better + 1 } else { 1 });
        }
        if !mode.endless() && lap >= laps {
            self.karts[0].finish_time = Some(self.time);
            self.finish(self.rank(0));
        }
    }
    /// The race is over for the player: their kart drives on by itself behind the results
    pub fn finish(&mut self, rank: usize) {
        self.phase = Phase::Finished;
        self.final_rank = Some(rank);
        self.karts[0].item = None;
        if !self.karts[0].out {
            self.karts[0].driver = Some(Driver::new(&mut self.rng, PERSONALITIES[6], 0.0));
        }
        self.events.push(Event::Finished);
    }
    fn score_drift(&mut self, dt: f32) {
        let b = &self.karts[0].body;
        let d = &mut self.drift_score;
        if b.falling || b.impact > 3.0 {
            d.combo = 1;
            d.timer = 0.0;
        }
        let drifting = b.drift != 0.0;
        if drifting && !b.airborne {
            if !d.drifting && d.timer > 0.0 {
                d.combo = (d.combo + 1).min(5);
            }
            d.score += b.forward.abs() * dt * (1 + b.drift_level) as f32 * d.combo as f32;
            d.timer = 2.0;
        } else if d.timer > 0.0 {
            d.timer -= dt;
            if d.timer <= 0.0 {
                d.combo = 1;
            }
        }
        if b.mini_turbo > d.last_turbo + 0.2 {
            d.score += (60 * b.mini_turbo_level as u32 * d.combo) as f32;
        }
        d.last_turbo = b.mini_turbo;
        d.drifting = drifting;
    }
    /// The player's distance against the best opponent's, over the same time (adaptive difficulty)
    pub fn pace_ratio(&self) -> f32 {
        let best = self.others(0).map(|(_, k)| k.progress()).fold(0.0, f32::max);
        if best > 0.2 { self.karts[0].progress() / best } else { 1.0 }
    }
}
