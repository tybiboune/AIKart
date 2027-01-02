//! What the road goes through, one stretch after the other: a dense wood, groves, rocks, or wide open land.
//! The relief and the plants follow it, so that no lap looks the same from one end to the other.
use super::noise::smoothstep;
use super::rng::Rng;
use super::terrain::parallel_rows;
use super::track::{Style, Track, wrap};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    /// Old trees on both sides, their boughs over the road
    Wood,
    /// Islands of trees with grass between them
    Grove,
    /// Meadows or fields of snow, a tree here and there
    Open,
    /// Crags and boulders, few trees
    Rocks,
}
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    pub start: f32,
    pub len: f32,
    pub scene: Scene,
}

/// The land around a place, shared between the stretches of road that pass near it
#[derive(Clone, Copy, Debug, Default)]
pub struct Scape {
    /// Height of the road
    pub level: f32,
    /// How open and how rocky it is, 0..1
    pub open: f32,
    pub rock: f32,
}

const CELL: f32 = 16.0;
#[derive(Default)]
pub struct Scenery {
    pub list: Vec<Stretch>,
    cells: Vec<Scape>,
    columns: usize,
    size: f32,
}

impl Scenery {
    pub fn lay(track: &Track) -> Scenery {
        if track.arena {
            return Scenery::default();
        }
        let list = stretches(track);
        let size = track.size();
        let columns = (size / CELL).ceil() as usize + 1;
        let n = track.samples.len();
        let scene_at = |i: usize| {
            let t = i as f32 / n as f32;
            list.iter().find(|s| wrap(t - s.start) < s.len).map_or(Scene::Grove, |s| s.scene)
        };
        let step = if n > 2000 { 6 } else { 2 };
        let points: Vec<_> = (0..n)
            .step_by(step)
            .map(|i| {
                let (open, rock) = match scene_at(i) {
                    Scene::Wood => (0.0, 0.0),
                    Scene::Grove => (0.30, 0.0),
                    Scene::Open => (1.0, 0.0),
                    Scene::Rocks => (0.35, 1.0),
                };
                let p = track.samples[i];
                (p.x, p.z, if track.bridge[i] { track.lower_y[i] } else { p.y }, open, rock)
            })
            .collect();
        let cells = parallel_rows(columns, |j| {
            (0..columns)
                .map(|i| {
                    let (x, z) = (i as f32 * CELL - size / 2.0, j as f32 * CELL - size / 2.0);
                    let (mut total, mut s) = (1e-12, Scape::default());
                    for (px, pz, y, open, rock) in &points {
                        let w = ((px - x).powi(2) + (pz - z).powi(2) + 26.0 * 26.0).powi(-2);
                        total += w;
                        s.level += w * y;
                        s.open += w * open;
                        s.rock += w * rock;
                    }
                    Scape { level: s.level / total, open: s.open / total, rock: s.rock / total }
                })
                .collect()
        });
        Scenery { list, cells, columns, size }
    }
    pub fn at(&self, x: f32, z: f32) -> Scape {
        if self.cells.is_empty() {
            return Scape::default();
        }
        let grid = |v: f32| ((v + self.size / 2.0) / CELL).clamp(0.0, self.columns as f32 - 1.001);
        let (fx, fz) = (grid(x), grid(z));
        let (i, j, u, v) = (fx as usize, fz as usize, fx.fract(), fz.fract());
        let c = |i: usize, j: usize| self.cells[j * self.columns + i];
        let mix = |f: fn(&Scape) -> f32| {
            let (a, b, p, q) = (f(&c(i, j)), f(&c(i + 1, j)), f(&c(i, j + 1)), f(&c(i + 1, j + 1)));
            (a + (b - a) * u) * (1.0 - v) + (p + (q - p) * u) * v
        };
        Scape { level: mix(|s| s.level), open: smoothstep(0.25, 0.72, mix(|s| s.open)), rock: smoothstep(0.25, 0.70, mix(|s| s.rock)) }
    }
}

/// Cuts the lap into scenes: each lasts a few seconds, and never follows one of its own kind
fn stretches(track: &Track) -> Vec<Stretch> {
    let n = (track.length / 4.0) as usize;
    let metre = 1.0 / track.length;
    let t_of = |i: usize| i as f32 / n as f32;
    let mut rng = Rng::phase(track.spec.look(), "scenery");
    // What is already built decides for itself
    let free: Vec<bool> = (0..n).map(|i| {
        let t = t_of(i);
        !track.on_street(t) && !track.walled(t) && track.cliff(t).0 <= 0.0 && t.min(1.0 - t) * track.length > 18.0
    }).collect();
    let mut out: Vec<Stretch> = track.cliffs.iter().map(|c| Stretch { start: c.start, len: c.len, scene: Scene::Rocks }).collect();
    // On the great crossing the map says where the forests are
    let country = |t: f32| track.land.as_ref().is_none_or(|l| {
        [-20.0f32, 20.0].iter().all(|side| {
            let p = track.road_point(t, *side);
            l.woods(p.x, p.z, 0.8) > 0.45
        })
    });
    use Scene::{Grove, Open, Rocks, Wood};
    let round: &[Scene] = match track.style {
        Style::Plain => &[Wood, Open, Grove, Open],
        Style::Hills => &[Wood, Open, Rocks, Grove, Open],
        Style::Mountain => &[Wood, Open, Rocks, Open, Grove, Rocks],
    };
    let mut next = rng.below(2);
    // A short lap changes its scenery more often
    let pace = (track.length / 950.0).clamp(0.55, 1.0);
    let mut i = 0;
    while i < n {
        if !free[i] {
            i += 1;
            continue;
        }
        let run = (i..n).take_while(|&k| free[k]).count();
        let (mut from, end) = (i as f32 * 4.0, (i + run) as f32 * 4.0);
        i += run;
        while end - from > 20.0 {
            let left = end - from;
            let mut scene = round[next % round.len()];
            // Too short a place for a wood: it keeps its turn for the next one
            if scene == Wood && (left < 45.0 || !country(wrap((from + left.min(120.0) / 2.0) * metre))) {
                scene = if left < 45.0 { Grove } else { Open };
                if left >= 45.0 {
                    next += 1;
                }
            } else {
                next += 1;
            }
            let wanted = match scene {
                Wood => rng.range(120.0, 185.0),
                Open => rng.range(120.0, 200.0),
                Grove => rng.range(60.0, 105.0),
                Rocks => rng.range(65.0, 110.0),
            } * pace;
            let len = if left - wanted < 55.0 * pace { left } else { wanted };
            out.push(Stretch { start: wrap(from * metre), len: len * metre, scene });
            from += len;
        }
    }
    // Every lap has its wood, for the light, and its open land, for the view
    if track.land.is_none() {
        for (missing, other) in [(Wood, Open), (Open, Wood)] {
            let has = |list: &[Stretch], scene: Scene| list.iter().filter(|s| s.scene == scene && s.len * track.length > 42.0).count();
            if has(&out, missing) > 0 {
                continue;
            }
            // The longest stretch that can be spared
            let spare = has(&out, other) > 1;
            let pick = (0..out.len()).filter(|&k| out[k].scene == Grove || out[k].scene == other || out[k].scene == Rocks && track.cliff(wrap(out[k].start + out[k].len / 2.0)).0 <= 0.0).max_by(|&a, &b| {
                // A grove of a decent length goes first: no wood is cut in two for nothing
                let worth = |k: usize| out[k].len * if out[k].scene == other && !spare { 0.5 } else { 1.0 };
                worth(a).total_cmp(&worth(b))
            });
            let Some(k) = pick else { continue };
            if out[k].scene == other && !spare {
                // It is the only one of its kind: they share it
                let half = out[k].len / 2.0;
                out[k].len = half;
                out.push(Stretch { start: wrap(out[k].start + half), len: half, scene: missing });
            } else {
                out[k].scene = missing;
            }
        }
    }
    out
}
