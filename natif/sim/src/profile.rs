//! What is kept between two sessions: the player, the difficulty, the championship and the records.

use super::rng::Rng;
use super::track::{LevelKind, LevelSpec, Style};
use super::vehicle::{KART_COLORS, VehicleKind};
use super::weather::SCENARIOS;
use super::world::{Ghost, Mode, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const SKILL_MIN: f32 = 0.65;
pub const SKILL_MAX: f32 = 1.9;
pub const ROUNDS: usize = 8;
const HISTORY: usize = 7;

/// The opponents' level follows the player's. After each race the player's pace, measured against the best
/// opponent, becomes a rating; the target is the median of the last ones, so that one poor race hardly matters.
/// A win always raises the bar, a defeat never does, and it only comes down after three races without a win.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Difficulty {
    pub skill: f32,
    losses: u32,
    ratings: Vec<f32>,
}
impl Default for Difficulty {
    fn default() -> Self {
        Self { skill: 1.0, losses: 0, ratings: vec![] }
    }
}
fn pace_at(skill: f32) -> f32 {
    1.0 + (skill - 1.0) * 0.6
}
impl Difficulty {
    pub fn race_skill(&self, bonus: f32) -> f32 {
        (self.skill + bonus).clamp(SKILL_MIN, SKILL_MAX + 0.3)
    }
    fn typical(&self) -> f32 {
        let mut v = self.ratings.clone();
        while v.len() < 3 {
            v.push(pace_at(self.skill));
        }
        v.sort_by(f32::total_cmp);
        let m = v.len() / 2;
        if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 }
    }
    /// `pace`: distance covered by the player divided by the best opponent's in the same time
    pub fn record(&mut self, rank: usize, pace: f32, bonus: f32) {
        self.ratings.push(pace_at(self.race_skill(bonus)) * pace.clamp(0.6, 1.5));
        if self.ratings.len() > HISTORY {
            self.ratings.remove(0);
        }
        let wanted = 1.0 + (self.typical() * 1.015 - 1.0) / 0.6 - bonus;
        let step = (wanted.clamp(SKILL_MIN, SKILL_MAX) - self.skill) * 0.65;
        let step = if rank == 1 {
            self.losses = 0;
            step.max(0.04)
        } else {
            self.losses += 1;
            if self.losses >= 3 { step.min(-0.012) } else { 0.0 }
        };
        self.skill = (self.skill + step.clamp(-0.06, 0.12)).clamp(SKILL_MIN, SKILL_MAX);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rivalry {
    pub name: String,
    /// Times the rival finished ahead of the player, and behind
    pub wins: u32,
    pub losses: u32,
    streak: u32,
}
impl Rivalry {
    pub fn boost(&self) -> f32 {
        (0.03 + 0.03 * self.losses as f32).min(0.15)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Round {
    pub seed: u32,
    /// 0 plain, 1 hills, 2 mountain
    pub style: u8,
    pub laps: u32,
    pub weather: String,
    pub night: bool,
}
impl Round {
    pub fn style(&self) -> Style {
        [Style::Plain, Style::Hills, Style::Mountain][self.style.min(2) as usize]
    }
    pub fn level(&self) -> LevelSpec {
        LevelSpec { number: 8, kind: LevelKind::Circuit, seed: self.seed, style: Some(self.style()) }
    }
    pub fn describe(&self) -> String {
        let place = ["Plaine", "Collines", "Montagne"][self.style.min(2) as usize];
        format!("{place} · {} tours · {}{}", self.laps, self.weather, if self.night { " · nuit" } else { "" })
    }
}

/// Eight rounds, planned to cover every landscape and most weathers. Only a win opens the next one.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Championship {
    pub plan: Vec<Round>,
    /// Round to win next
    pub round: usize,
    /// (rank, time) for each round
    pub results: Vec<Option<(usize, f32)>>,
}
impl Championship {
    pub fn new(rng: &mut Rng) -> Self {
        let mut weathers: Vec<&str> = SCENARIOS.iter().map(|s| s.name).collect();
        rng.shuffle(&mut weathers);
        let mut styles = vec![0u8, 0, 0, 1, 1, 1, 2, 2];
        rng.shuffle(&mut styles);
        let mut nights = vec![1, 2, 3, 4, 5, 6, 7];
        rng.shuffle(&mut nights);
        let mut plan: Vec<Round> = (0..ROUNDS)
            .map(|i| Round {
                seed: rng.next_u32() & 0x7fff_ffff,
                style: styles[i],
                laps: 2 + i as u32 / 3,
                weather: weathers[i % weathers.len()].into(),
                night: nights[..2].contains(&i),
            })
            .collect();
        // The snow storm belongs to the mountains
        let storm = plan.iter().position(|r| r.weather == "Tempête de neige");
        let mountain = plan.iter().position(|r| r.style == 2);
        if let (Some(s), Some(m)) = (storm, mountain) {
            if plan[s].style != 2 {
                let other = std::mem::take(&mut plan[m].weather);
                plan[m].weather = std::mem::replace(&mut plan[s].weather, other);
            }
        }
        Self { plan, round: 0, results: vec![None; ROUNDS] }
    }
    pub fn won(&self) -> bool {
        self.round >= ROUNDS
    }
    /// Later rounds are harder
    pub fn bonus(&self) -> f32 {
        self.round.min(ROUNDS - 1) as f32 * 0.02
    }
    pub fn record(&mut self, index: usize, rank: usize, time: f32) -> bool {
        let better = match self.results[index] {
            Some((1, t)) => rank == 1 && time < t,
            Some(_) => rank == 1,
            None => true,
        };
        if better {
            self.results[index] = Some((rank, time));
        }
        if rank == 1 && self.round == index {
            self.round += 1;
        }
        rank == 1
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Record {
    pub best: f32,
    /// Time, position, heading
    ghost: Vec<(f32, [f32; 3], f32)>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Profile {
    vehicle: usize,
    color: usize,
    pub best_round: usize,
    pub champion: bool,
    pub rival: Option<Rivalry>,
    pub difficulty: Difficulty,
    pub championship: Option<Championship>,
    pub records: BTreeMap<String, Record>,
    pub volume: f32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            vehicle: 0,
            color: 0,
            best_round: 0,
            champion: false,
            rival: None,
            difficulty: Difficulty::default(),
            championship: None,
            records: BTreeMap::new(),
            volume: 0.8,
        }
    }
}

/// Number of the day (days since 1970) and the seed of its circuit, the same for everybody
pub fn daily() -> (u32, u32) {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86_400) as u32);
    let mut h = days ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (days, h ^ (h >> 15))
}

impl Profile {
    /// An unreadable file is set aside, never overwritten in silence
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        ron::from_str(&text).unwrap_or_else(|_| {
            let _ = std::fs::rename(path, path.with_extension("illisible"));
            Self::default()
        })
    }
    /// Written next to the old file, then swapped: a power cut never loses both
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let text = ron::to_string(self).map_err(std::io::Error::other)?;
        let draft = path.with_extension("nouveau");
        std::fs::write(&draft, text)?;
        std::fs::rename(draft, path)
    }

    pub fn vehicle(&self) -> VehicleKind {
        VehicleKind::ALL[self.vehicle.min(VehicleKind::ALL.len() - 1)]
    }
    pub fn set_vehicle(&mut self, kind: VehicleKind) {
        self.vehicle = VehicleKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
    }
    /// Four colours to start with, one more for each round ever won, gold for a championship
    pub fn unlocked(&self) -> usize {
        (4 + self.best_round + self.champion as usize).min(KART_COLORS.len())
    }
    pub fn color_index(&self) -> usize {
        if self.color < self.unlocked() { self.color } else { 0 }
    }
    pub fn color(&self) -> u32 {
        KART_COLORS[self.color_index()]
    }
    pub fn set_color(&mut self, index: usize) {
        if index < self.unlocked() {
            self.color = index;
        }
    }
    pub fn rival(&self) -> Option<(String, f32)> {
        self.rival.as_ref().map(|r| (r.name.clone(), r.boost()))
    }

    /// The opponent who beats the player becomes the rival; beaten four times in a row, the rival gives up.
    /// Returns a line for the results.
    fn record_rivalry(&mut self, ahead: bool, best_opponent: Option<&str>) -> Option<String> {
        let Some(r) = &mut self.rival else {
            let name = best_opponent.filter(|_| !ahead)?;
            self.rival = Some(Rivalry { name: name.into(), wins: 0, losses: 0, streak: 0 });
            return Some(format!("{name} t'a battu : c'est ton rival désormais !"));
        };
        if !ahead {
            r.wins += 1;
            r.streak = 0;
            return Some(format!("Ton rival {} t'a devancé ({} – {})", r.name, r.losses, r.wins));
        }
        r.losses += 1;
        r.streak += 1;
        let line = if r.streak >= 4 {
            let line = format!("{} abandonne la rivalité (4 défaites de suite)", r.name);
            self.rival = None;
            line
        } else {
            format!("Tu as battu ton rival {} ({} – {}) · il sera plus coriace", r.name, r.losses, r.wins)
        };
        Some(line)
    }

    /// Name under which the records of a circuit are kept; none for a circuit drawn at random
    pub fn track_key(level: &LevelSpec) -> Option<String> {
        ((level.number <= super::track::LAST_PREDEFINED || level.number == super::track::CROSSING) && level.kind == LevelKind::Circuit).then(|| level.number.to_string())
    }
    pub fn ghost(&self, level: &LevelSpec) -> Option<Ghost> {
        let r = self.records.get(&Self::track_key(level)?)?;
        (r.ghost.len() > 1).then(|| Ghost { time: r.best, samples: r.ghost.iter().map(|(t, p, a)| (*t, Vec3::from(*p), *a)).collect() })
    }

    /// Everything that a finished race changes. `round`: index of the championship round, if it was one.
    pub fn finish(&mut self, world: &World, round: Option<usize>) -> Report {
        // The world runs on a little after the line
        let elapsed = world.karts[0].finish_time.unwrap_or(world.time);
        let mode = world.config.mode;
        let rank = world.final_rank.unwrap_or_else(|| world.rank(0));
        let mut lines = vec![];
        let mut title = if rank == 1 { "Victoire !".into() } else { format!("{rank}e place") };
        let key = Self::track_key(&world.config.level);
        match mode {
            Mode::Race | Mode::Daily => {
                lines.push(("Temps".into(), clock(elapsed)));
                lines.push(("Meilleur tour".into(), world.best_lap.map_or("-".into(), clock)));
                let bonus = if round.is_some() { self.championship.as_ref().map_or(0.0, |c| c.bonus()) } else { 0.0 };
                self.difficulty.record(rank, world.pace_ratio(), bonus);
            }
            Mode::Elimination => title = if rank == 1 { "Dernier en lice : victoire !".into() } else { format!("Éliminé · {rank}e") },
            Mode::Battle => {
                title = if rank == 1 { "Bataille gagnée !" } else if world.karts[0].out { "Éliminé de la bataille" } else { "Fin du temps" }.into();
                lines.push(("Vies restantes".into(), world.karts[0].lives.max(0).to_string()));
            }
            Mode::Drift => {
                let score = world.drift_score.score.round();
                let old = key.as_ref().and_then(|k| self.records.get(&format!("drift:{k}"))).map_or(0.0, |r| r.best);
                title = if score > old && key.is_some() { "Nouveau record de dérapage !" } else { "Dérapage terminé" }.into();
                lines.push(("Score".into(), format!("{score:.0} pts")));
                lines.push(("Record".into(), format!("{:.0} pts", score.max(old))));
                if let Some(k) = &key {
                    self.records.insert(format!("drift:{k}"), Record { best: score.max(old), ghost: vec![] });
                }
            }
            Mode::TimeTrial => {
                title = "Contre-la-montre terminé".into();
                lines.push(("Meilleur tour".into(), world.ghost.as_ref().map_or("-".into(), |g| clock(g.time))));
                self.keep_ghost(world);
            }
        }
        if mode == Mode::Daily {
            let k = format!("daily:{}", daily().0);
            let old = self.records.get(&k).map_or(f32::INFINITY, |r| r.best);
            let best = old.min(elapsed);
            self.records.insert(k, Record { best, ghost: vec![] });
            lines.push(("Meilleur temps du jour".into(), clock(best)));
        }
        let mut note = None;
        if matches!(mode, Mode::Race | Mode::Daily) {
            let ahead = match world.karts.iter().position(|k| k.rival) {
                Some(r) => world.rank(0) < world.rank(r),
                None => rank == 1,
            };
            let best = (1..world.karts.len()).min_by_key(|&k| world.rank(k)).map(|k| world.karts[k].name.clone());
            note = self.record_rivalry(ahead, best.as_deref());
        }
        let mut next = false;
        if let (Some(i), Some(c)) = (round, &mut self.championship) {
            next = c.record(i, rank, elapsed);
            self.best_round = self.best_round.max(c.round);
            self.champion |= c.won();
            title = match (next, c.won()) {
                (_, true) => "Champion !".into(),
                (true, _) => format!("Manche {} gagnée !", i + 1),
                _ => format!("Manche {} : {rank}e", i + 1),
            };
        }
        Report { title, rank, lines, note, next_round: next }
    }
    pub fn keep_ghost(&mut self, world: &World) {
        if let (Some(k), Some(g)) = (Self::track_key(&world.config.level), &world.ghost) {
            let ghost = g.samples.iter().map(|(t, p, a)| (*t, p.to_array(), *a)).collect();
            self.records.insert(k, Record { best: g.time, ghost });
        }
    }
}

/// What the results screen shows
#[derive(Clone, Debug)]
pub struct Report {
    pub title: String,
    pub rank: usize,
    pub lines: Vec<(String, String)>,
    pub note: Option<String>,
    pub next_round: bool,
}

pub fn clock(seconds: f32) -> String {
    if !seconds.is_finite() {
        return "-".into();
    }
    let cs = (seconds.max(0.0) * 100.0) as u32;
    format!("{}:{:02}.{:02}", cs / 6000, cs / 100 % 60, cs % 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::scenario_named;

    #[test]
    fn difficulty_follows_the_player() {
        let mut d = Difficulty::default();
        for _ in 0..12 {
            let before = d.skill;
            d.record(1, 1.12, 0.0);
            assert!(d.skill > before || before == SKILL_MAX, "a win raises the bar");
        }
        assert!(d.skill > 1.3);
        let mut d = Difficulty::default();
        for _ in 0..2 {
            d.record(5, 0.8, 0.0);
        }
        assert_eq!(d.skill, 1.0, "two defeats change nothing");
        d.record(5, 0.8, 0.0);
        assert!(d.skill < 1.0, "the third one eases the field");
    }

    #[test]
    fn championship_is_varied_and_opens_round_after_round() {
        for seed in 0..40 {
            let mut c = Championship::new(&mut Rng::new(seed));
            assert_eq!(c.plan.len(), ROUNDS);
            assert!((0..3).all(|s| c.plan.iter().filter(|r| r.style == s).count() >= 2));
            assert_eq!(c.plan.iter().filter(|r| r.night).count(), 2);
            for r in &c.plan {
                assert!(scenario_named(&r.weather).is_some(), "{}", r.weather);
                assert!(r.weather != "Tempête de neige" || r.style == 2);
            }
            assert!(!c.record(0, 2, 90.0) && c.round == 0);
            for i in 0..ROUNDS {
                assert!(c.record(i, 1, 80.0));
            }
            assert!(c.won());
        }
    }

    #[test]
    fn rival_appears_hardens_then_gives_up() {
        let mut p = Profile::default();
        assert!(p.record_rivalry(true, Some("Léa")).is_none());
        assert!(p.record_rivalry(false, Some("Léa")).is_some());
        let first = p.rival().unwrap().1;
        for _ in 0..3 {
            p.record_rivalry(true, None);
        }
        assert!(p.rival().unwrap().1 > first);
        p.record_rivalry(true, None);
        assert!(p.rival.is_none());
    }

    #[test]
    fn profile_survives_the_disk() {
        let folder = std::env::temp_dir().join(format!("aikart-test-{}", std::process::id()));
        let path = folder.join("profil.ron");
        let mut p = Profile::default();
        p.set_vehicle(VehicleKind::ALL[2]);
        p.set_color(12);
        assert_eq!(p.color_index(), 0, "gold is locked");
        p.set_color(3);
        p.championship = Some(Championship::new(&mut Rng::new(3)));
        p.records.insert("1".into(), Record { best: 41.5, ghost: vec![(0.0, [1.0, 2.0, 3.0], 0.5); 4] });
        p.save(&path).unwrap();
        let q = Profile::load(&path);
        assert_eq!((q.vehicle(), q.color_index()), (VehicleKind::ALL[2], 3));
        assert_eq!(q.championship.unwrap().plan.len(), ROUNDS);
        assert_eq!(q.records["1"].ghost.len(), 4);
        std::fs::write(&path, "abîmé").unwrap();
        assert_eq!(Profile::load(&path).color_index(), 0);
        assert!(path.with_extension("illisible").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
