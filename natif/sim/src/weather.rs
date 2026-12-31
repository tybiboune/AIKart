//! Weather: continuous conditions driven by a scenario of keyframes over the race.
use super::rng::Rng;
use super::track::Style;

#[derive(Clone, Copy, Debug, Default)]
pub struct Sky {
    pub cloud: f32,
    pub rain: f32,
    pub fog: f32,
    pub snow: f32,
    pub storm: f32,
}
const CLEAR: Sky = Sky { cloud: 0.12, rain: 0.0, fog: 0.0, snow: 0.0, storm: 0.0 };
const CLOUDY: Sky = Sky { cloud: 0.6, rain: 0.0, fog: 0.1, snow: 0.0, storm: 0.0 };
const OVERCAST: Sky = Sky { cloud: 0.9, rain: 0.0, fog: 0.2, snow: 0.0, storm: 0.0 };
const DRIZZLE: Sky = Sky { cloud: 0.85, rain: 0.35, fog: 0.25, snow: 0.0, storm: 0.0 };
const RAIN: Sky = Sky { cloud: 0.95, rain: 0.75, fog: 0.3, snow: 0.0, storm: 0.0 };
const STORM: Sky = Sky { cloud: 1.0, rain: 1.0, fog: 0.4, snow: 0.0, storm: 1.0 };
const FOG: Sky = Sky { cloud: 0.5, rain: 0.0, fog: 1.0, snow: 0.0, storm: 0.0 };
const SNOW: Sky = Sky { cloud: 0.8, rain: 0.0, fog: 0.4, snow: 1.0, storm: 0.0 };
/// Below the threshold of the lightning, the storm is only wind
const BLIZZARD: Sky = Sky { cloud: 0.95, rain: 0.0, fog: 0.9, snow: 1.0, storm: 0.36 };
/// A few flakes in the sun, after the fall
const FROST: Sky = Sky { cloud: 0.3, rain: 0.0, fog: 0.0, snow: 0.14, storm: 0.0 };

pub struct Scenario {
    pub name: &'static str,
    weight: f32,
    mountain: f32,
    /// Snow already on the ground when the race starts, that does not melt: 0 except in winter
    ground: f32,
    keys: &'static [(f32, Sky)],
    messages: &'static [(f32, &'static str)],
}
const fn still(name: &'static str, weight: f32, mountain: f32, keys: &'static [(f32, Sky)]) -> Scenario {
    Scenario { name, weight, mountain, ground: 0.0, keys, messages: &[] }
}
const fn winter(name: &'static str, weight: f32, mountain: f32, ground: f32, keys: &'static [(f32, Sky)]) -> Scenario {
    Scenario { name, weight, mountain, ground, keys, messages: &[] }
}
pub static SCENARIOS: [Scenario; 12] = [
    still("Ensoleillé", 3.0, 3.0, &[(0.0, CLEAR)]),
    still("Nuageux", 1.4, 1.4, &[(0.0, CLOUDY)]),
    still("Pluie", 1.2, 1.2, &[(0.0, RAIN)]),
    still("Orage", 0.8, 0.8, &[(0.0, STORM)]),
    still("Brouillard", 0.9, 0.9, &[(0.0, FOG)]),
    winter("Neige", 0.4, 1.4, 0.95, &[(0.0, SNOW)]),
    winter("Soleil d'hiver", 0.3, 1.2, 1.0, &[(0.0, FROST)]),
    Scenario {
        name: "Dégradation orageuse",
        weight: 1.6,
        mountain: 1.6,
        ground: 0.0,
        keys: &[(0.0, CLEAR), (0.2, CLEAR), (0.45, OVERCAST), (0.65, RAIN), (0.85, STORM)],
        messages: &[(0.3, "Le ciel se couvre…"), (0.55, "Les premières gouttes !"), (0.78, "Orage !")],
    },
    Scenario {
        name: "Éclaircie",
        weight: 1.0,
        mountain: 1.0,
        ground: 0.0,
        keys: &[(0.0, RAIN), (0.3, RAIN), (0.6, CLOUDY), (0.85, CLEAR)],
        messages: &[(0.5, "La pluie se calme…"), (0.8, "Éclaircie !")],
    },
    Scenario {
        name: "Brume matinale",
        weight: 0.8,
        mountain: 0.8,
        ground: 0.0,
        keys: &[(0.0, FOG), (0.3, FOG), (0.7, CLEAR)],
        messages: &[(0.55, "La brume se lève")],
    },
    Scenario {
        name: "Giboulées",
        weight: 0.8,
        mountain: 0.8,
        ground: 0.0,
        keys: &[(0.0, CLOUDY), (0.25, DRIZZLE), (0.45, CLOUDY), (0.7, RAIN), (0.9, CLOUDY)],
        messages: &[(0.2, "Averse !"), (0.65, "Nouvelle averse !")],
    },
    Scenario {
        name: "Tempête de neige",
        weight: 0.15,
        mountain: 1.2,
        ground: 0.8,
        keys: &[(0.0, SNOW), (0.15, SNOW), (0.4, BLIZZARD), (0.85, BLIZZARD), (1.0, SNOW)],
        messages: &[(0.2, "Le vent se lève…"), (0.38, "Tempête de neige !")],
    },
];

pub fn scenario_named(name: &str) -> Option<usize> {
    let name = name.to_lowercase();
    SCENARIOS.iter().position(|s| s.name.to_lowercase() == name)
}
pub fn pick(rng: &mut Rng, style: Style) -> usize {
    let weight = |s: &Scenario| if style == Style::Mountain { s.mountain } else { s.weight };
    let mut roll = rng.f() * SCENARIOS.iter().map(weight).sum::<f32>();
    for (i, s) in SCENARIOS.iter().enumerate() {
        roll -= weight(s);
        if roll <= 0.0 {
            return i;
        }
    }
    0
}

#[derive(Clone, Debug)]
pub struct Weather {
    pub scenario: usize,
    pub sky: Sky,
    /// Road wetness: follows the rain slowly
    pub wet: f32,
    pub snow_cover: f32,
    pub flash: f32,
    /// Lightning strike counter: each step is a new bolt
    pub strikes: u32,
    duration: f32,
    shown: usize,
    flash_timer: f32,
}

impl Weather {
    pub fn new(scenario: usize, duration: f32) -> Self {
        let sky = evaluate(&SCENARIOS[scenario], 0.0);
        Self {
            scenario,
            sky,
            // The road starts dry, even in the rain, and soaks up during the race
            wet: 0.0,
            snow_cover: SCENARIOS[scenario].ground,
            flash: 0.0,
            strikes: 0,
            duration: duration.max(40.0),
            shown: 0,
            flash_timer: 4.0,
        }
    }
    /// How slippery the weather makes the road (0..1)
    pub fn slip(&self) -> f32 {
        0.85 * self.wet + self.sky.snow.max(self.snow_cover * 0.75)
    }
    /// The land was already under the snow when the race started
    pub fn winter(&self) -> bool {
        SCENARIOS[self.scenario].ground > 0.0
    }
    pub fn puddles(&self) -> f32 {
        super::noise::smoothstep(0.35, 0.85, self.wet)
    }
    /// Returns a message to announce, if any
    pub fn update(&mut self, dt: f32, race_time: f32, rng: &mut Rng) -> Option<&'static str> {
        let s = &SCENARIOS[self.scenario];
        let fraction = race_time / self.duration;
        self.sky = evaluate(s, fraction);
        let target = (self.sky.rain * 1.25).min(1.0);
        let step = if target > self.wet { 0.012 + 0.035 * self.sky.rain } else { 0.012 } * dt;
        self.wet += (target - self.wet).clamp(-step, step);
        let snowing = if self.sky.snow > 0.3 { 0.02 } else { -0.01 };
        self.snow_cover = (self.snow_cover + snowing * dt).clamp(s.ground, 1.0);
        self.flash *= (-7.0 * dt).exp();
        if self.sky.storm > 0.4 {
            self.flash_timer -= dt;
            if self.flash_timer <= 0.0 {
                self.flash = 1.0;
                self.strikes += 1;
                self.flash_timer = if rng.chance(0.3) { 0.16 } else { rng.range(3.0, 9.0) };
            }
        }
        let next = s.messages.get(self.shown)?;
        (fraction >= next.0).then(|| {
            self.shown += 1;
            next.1
        })
    }
}

fn evaluate(s: &Scenario, fraction: f32) -> Sky {
    let k = s.keys;
    let i = k.iter().rposition(|key| fraction >= key.0).unwrap_or(0);
    let (a, b) = (k[i], k[(i + 1).min(k.len() - 1)]);
    let t = if b.0 > a.0 { super::noise::smoothstep(a.0, b.0, fraction) } else { 0.0 };
    let mix = |x: f32, y: f32| x + (y - x) * t;
    Sky {
        cloud: mix(a.1.cloud, b.1.cloud),
        rain: mix(a.1.rain, b.1.rain),
        fog: mix(a.1.fog, b.1.fog),
        snow: mix(a.1.snow, b.1.snow),
        storm: mix(a.1.storm, b.1.storm),
    }
}
