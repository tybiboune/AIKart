//! Where people live around the circuit: chosen once per level, before anything grows.

use super::life;
use crate::game::Race;
use aikart_sim::noise::smoothstep;
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{Style, Track, BANK_REACH, SHOULDER_WIDTH};
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Building {
    House,
    /// On the pavement of a street
    Townhouse,
    Chalet,
    Church,
    Barn,
    Mill,
}
#[derive(Clone, Copy, Debug)]
pub struct Plot {
    pub kind: Building,
    /// Stands on the ground, its front door towards +z
    pub at: Transform,
    pub seed: u32,
    /// Width, floors and depth of a townhouse
    pub size: Vec3,
}

#[derive(Default)]
pub struct Site {
    pub plots: Vec<Plot>,
    /// Foot of the street lamps, +z towards the road
    pub lamps: Vec<Transform>,
    /// Garden walls: lines on the ground
    pub walls: Vec<Vec<Vec3>>,
    /// Beds and railings along the pavement of the streets
    pub edges: Vec<super::street::Edge>,
    /// Places kept clear of trees, and where the grass is cut
    pub clear: Vec<(Vec2, f32)>,
    pub bare: Vec<(Vec2, f32)>,
    /// Mown grass
    pub lawn: Vec<(Vec2, f32)>,
    /// Shrubs planted by the inhabitants: foot, height
    pub shrubs: Vec<(Vec3, f32)>,
    /// Trees between the houses of a street: foot, scale
    pub trees: Vec<(Vec3, f32)>,
    /// Railway, country lane, and the meadows of the herds
    pub rail: Option<super::country::Path>,
    pub rail_bed: Vec<super::country::Bed>,
    pub lane_bed: Vec<super::country::Bed>,
    pub lane: Option<super::country::Path>,
    pub herds: Vec<Vec3>,
    /// Foot of the billboards, +z towards those who read them
    pub billboards: Vec<Transform>,
    pub gorge: Option<(super::gorge::Gorge, super::gorge::Built)>,
}

impl Site {
    /// Everything is placed on the land as it was made, then the railway and the lane grade it
    pub fn plan(race: &mut Race, sight: &super::sight::Sight) -> Site {
        let gorge = super::gorge::Gorge::plan(&race.world.track, &race.world.terrain);
        if let Some(g) = &gorge {
            let world = &mut race.world;
            g.carve(&world.track, &mut world.terrain);
        }
        let mut site = Self::settle(race, sight, gorge.as_ref());
        if !race.world.track.arena {
            let world = &mut race.world;
            super::country::plan(&world.track, &mut world.terrain, &mut site);
        }
        if let Some(g) = gorge {
            site.lamps.retain(|l| !g.holds(l.translation.x, l.translation.z));
            site.billboards.retain(|l| !g.holds(l.translation.x, l.translation.z));
            let built = g.build(&race.world.terrain, race.world.weather.winter());
            site.gorge = Some((g, built));
        }
        site
    }
    fn settle(race: &Race, sight: &super::sight::Sight, gorge: Option<&super::gorge::Gorge>) -> Site {
        let (track, terrain) = (&race.world.track, &race.world.terrain);
        let mut site = Site::default();
        for s in life::stands(race) {
            site.clear.extend([-8.0, 0.0, 8.0].map(|x| (s.transform_point(Vec3::new(x, 0.0, -3.0)).xz(), 5.5)));
        }
        site.clear.extend(gorge.iter().flat_map(|g| g.clear()));
        if track.arena {
            return site;
        }
        super::street::plan(track, terrain, &mut site);
        let street_plots = site.plots.clone();
        let mut rng = Rng::phase(track.spec.look(), "site");
        let stands = life::stands(race);
        let mountain = track.style == Style::Mountain;
        let edge = track.width() / 2.0 + SHOULDER_WIDTH + BANK_REACH;
        let limit = terrain.size / 2.0 - 60.0;
        // How far the ground moves under a building
        let uneven = |p: Vec3, r: f32| {
            let h: Vec<f32> = [(-r, -r), (r, -r), (r, r), (-r, r), (0.0, 0.0)].iter().map(|(x, z)| terrain.height(p.x + x, p.z + z)).collect();
            let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
            (lo, hi - lo)
        };
        let fits = |site: &Site, p: Vec3, r: f32, slope: f32, from_road: f32| {
            let (lo, spread) = uneven(p, r * 0.75);
            p.x.abs().max(p.z.abs()) < limit
                && spread < slope
                && lo > WATER_LEVEL + 0.8
                && track.closest(p.x, p.z).1 > from_road + r
                && stands.iter().all(|s| s.translation.distance(p) > 26.0)
                && site.plots.iter().all(|o| {
                    let other = if o.kind == Building::Church { 13.0 } else { 6.5f32.max(o.size.x * 0.55) };
                    o.at.translation.xz().distance(p.xz()) > r + other
                })
        };
        let ground = |p: Vec3| Vec3::new(p.x, terrain.height(p.x, p.z), p.z);
        let turned = |p: Vec3, front: Vec3| Transform::from_translation(ground(p)).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)));

        // Houses on both sides of a stretch of road, wherever they find flat ground, and how well they fill it
        let slope = if mountain { 5.5 } else { 3.4 };
        let settle = |from: f32, metres: f32, gap: f32, seed: u32| {
            let mut trial = Site { plots: street_plots.clone(), ..default() };
            let mut score = 0.0;
            let mut pick = Rng::new(seed);
            let mut slot = 0.0;
            while slot < metres {
                let t = (from + slot / track.length).rem_euclid(1.0);
                if track.in_tunnel(t) || track.on_bridge(t) {
                    slot += 9.0;
                    continue;
                }
                let f = track.frame(t);
                let street = track.street_level(t) > 0.0;
                for side in [1.0f32, -1.0] {
                    for row in 0..3 {
                        // Behind a street, the second row starts closer
                        let away = edge + 6.5 + row as f32 * 19.0 + pick.f() * 3.0 - if street { 5.0 } else { 0.0 };
                        let p = f.pos + f.left * side * away + f.heading * (pick.centered() * 4.0 + row as f32 * 7.0);
                        let church = !trial.plots.iter().any(|o| o.kind == Building::Church) && row == 1 && slot > 35.0;
                        let r = if church { 12.0 } else { 6.5 };
                        if (row > 0 && !church && pick.chance(0.3)) || !fits(&trial, p, r, slope, edge) {
                            continue;
                        }
                        let kind = if church { Building::Church } else if mountain && pick.chance(0.75) { Building::Chalet } else if row == 2 && pick.chance(0.35) { Building::Barn } else { Building::House };
                        let facing = -f.left * side + f.heading * pick.centered() * 0.5;
                        trial.plots.push(Plot { kind, at: turned(p, facing), seed: pick.next_u32(), size: Vec3::ZERO });
                        score += [1.6, 1.0, 0.7][row] + church as u32 as f32 * 1.5;
                    }
                }
                slot += gap;
            }
            trial.plots.drain(..street_plots.len());
            (score, trial)
        };
        // The towns and villages of an island are known; elsewhere, the hamlet goes where most houses fit
        if let Some(land) = &track.land {
            for (k, place) in land.places().enumerate() {
                let n = track.samples.len();
                let inside = |i: usize| track.samples[i % n].xz().distance(place.at) < place.radius * 0.95;
                let Some(first) = (0..n).find(|i| inside(*i) && !inside(i + n - 1)) else { continue };
                let count = (first..first + n).take_while(|i| inside(*i)).count();
                let metres = count as f32 / n as f32 * track.length;
                let gap = if place.town { 15.5 } else { 18.0 };
                let mut found = settle(first as f32 / n as f32, metres, gap, track.spec.look().wrapping_mul(977).wrapping_add(k as u32)).1.plots;
                site.plots.append(&mut found);
            }
        }
        let mut best: (f32, Site) = (0.0, Site::default());
        if let Some(street) = track.streets.first().filter(|_| track.land.is_none()) {
            best.1 = settle(street.start, street.len * track.length, 16.0, track.spec.look().wrapping_mul(977)).1;
        }
        for first in 0..if track.land.is_some() || !track.streets.is_empty() { 0 } else { 48 } {
            let from = first as f32 / 48.0;
            let (mut score, trial) = settle(from, 150.0, 19.0, track.spec.look().wrapping_mul(977).wrapping_add(first));
            // Seen from the start as little as from anywhere else, but never on the line itself
            score *= smoothstep(0.0, 0.06, (from + 75.0 / track.length - 1.0).abs().min(from + 0.03));
            if score > best.0 {
                best = (score, trial);
            }
        }
        best.1.plots.truncate(22);
        site.plots.append(&mut best.1.plots);
        let lone = if track.land.is_some() { 26 } else { 6 };
        let settled = site.plots.len();

        // Farms on their own, and a windmill on a height
        for k in 0..if track.land.is_some() { 4000 } else { 400 } {
            if site.plots.len() >= (settled + lone).max(if track.land.is_some() { 0 } else { 28 }) {
                break;
            }
            let room = terrain.size - 280.0;
            let p = Vec3::new(rng.centered() * room, 0.0, rng.centered() * room);
            let (t, d) = track.closest(p.x, p.z);
            if !(edge + 14.0..120.0).contains(&d) || !fits(&site, p, 9.0, slope, edge + 2.0) {
                continue;
            }
            // Where the road leads the eye; less and less demanding as places run out
            let tried = k as f32 / if track.land.is_some() { 4000.0 } else { 400.0 };
            if sight.score(p.x, p.z) < 0.34 * (1.0 - tried * 1.4) {
                continue;
            }
            let front = track.frame(t).pos - p;
            let mill = !site.plots.iter().any(|o| o.kind == Building::Mill) && (terrain.height(p.x, p.z) > 4.0 || k > 200);
            let kind = if mill { Building::Mill } else if rng.chance(0.4) { Building::Barn } else if mountain { Building::Chalet } else { Building::House };
            site.plots.push(Plot { kind, at: turned(p, front.with_y(0.0).normalize_or(Vec3::Z)), seed: rng.next_u32(), size: Vec3::ZERO });
        }

        close_views(track, terrain, &mut rng, edge, &mut site, &fits, &turned);

        // Lamps along the road of the hamlet, on alternate sides, and a low wall in front of the gardens
        let street = |site: &Site, p: Vec3| site.plots.iter().filter(|o| o.at.translation.distance(p) < 32.0 && o.kind != Building::Mill).count() >= 3;
        let steps = (track.length / 22.0) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let f = track.frame(t);
            if track.walled(t) || track.street_level(t) > 0.0 || !street(&site, f.pos) || t < 14.0 / track.length {
                continue;
            }
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let foot = f.pos + f.left * side * (track.width() / 2.0 + SHOULDER_WIDTH + 0.15) - Vec3::Y * 0.4;
            let to_road = -f.left * side;
            site.lamps.push(Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(to_road.x.atan2(to_road.z))));
        }
        // Others far from any house, along the roads cut in the rock: on the side of the drop, where they draw the bends
        for c in &track.cliffs {
            let count = (c.len * track.length / 38.0) as usize;
            for k in 0..count {
                let t = aikart_sim::track::wrap(c.start + c.len * (k as f32 + 0.5) / count as f32);
                let out = track.width() / 2.0 + SHOULDER_WIDTH + if track.coastal(t) { 0.95 } else { 0.62 };
                let foot = track.road_point(t, -c.side * out) - Vec3::Y * 0.15;
                if track.walled(t) || track.street_level(t) > 0.0 || site.lamps.iter().any(|l| l.translation.distance(foot) < 26.0) {
                    continue;
                }
                let to_road = track.frame(t).left * c.side;
                site.lamps.push(Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(to_road.x.atan2(to_road.z))));
            }
        }
        // A race by night is lit from end to end: pools of gold from one bend to the next, even in the woods
        if race.daylight.night > 0.5 && !track.arena {
            let count = (track.length / 25.0) as usize;
            for k in 0..count {
                let t = k as f32 / count as f32;
                let side = if k % 2 == 0 { 1.0f32 } else { -1.0 };
                let side = if track.cliff(t).0 > 0.0 { -track.cliff(t).1 } else { side };
                let foot = track.road_point(t, side * (track.width() / 2.0 + SHOULDER_WIDTH + 0.55)) - Vec3::Y * 0.15;
                let closed = [-9.0f32, 0.0, 9.0].iter().any(|d| {
                    let u = aikart_sim::track::wrap(t + d / track.length);
                    track.walled(u) || track.in_tunnel(u) || track.on_bridge(u) || track.street_level(u) > 0.0
                });
                if closed || t * track.length < 14.0 || site.lamps.iter().any(|l| l.translation.distance(foot) < 18.0) {
                    continue;
                }
                let to_road = track.frame(t).left * -side;
                site.lamps.push(Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(to_road.x.atan2(to_road.z))));
            }
        }
        // No bough hides the head of a lamp, or its light would end in the leaves
        for l in &site.lamps {
            site.clear.push((l.transform_point(Vec3::new(0.0, 0.0, 0.9)).xz(), 3.2));
        }
        for side in [1.0f32, -1.0] {
            let count = (track.length / 1.6) as usize;
            let mut line: Vec<Vec3> = vec![];
            for k in 0..=count {
                let t = k as f32 / count as f32;
                let f = track.frame(t);
                let p = f.pos + f.left * side * (edge + 0.9);
                // A gate in front of each door
                let near = site.plots.iter().filter(|o| o.kind != Building::Mill && o.kind != Building::Church).map(|o| o.at.translation.xz().distance(p.xz()));
                let closest = near.fold(f32::MAX, f32::min);
                let gate = site.plots.iter().any(|o| {
                    let q = o.at.rotation.inverse() * (p - o.at.translation);
                    q.x.abs() < 1.3 && q.z > 0.0 && q.z < 22.0
                });
                let here = closest < 17.0 && !gate && !track.walled(t) && track.street_level(t) <= 0.0 && track.closest(p.x, p.z).1 > edge - 0.5 && terrain.height(p.x, p.z) > WATER_LEVEL + 0.6;
                if here {
                    line.push(ground(p));
                } else if line.len() > 2 {
                    site.walls.push(std::mem::take(&mut line));
                } else {
                    line.clear();
                }
            }
        }
        for o in &site.plots {
            let reach: &[(f32, f32, f32)] = match o.kind {
                Building::Church => &[(0.0, 8.0, 7.0), (0.0, 0.0, 7.0), (0.0, -9.0, 7.0), (0.0, -16.0, 6.0)],
                Building::Townhouse => &[(-3.5, 0.0, 5.0), (3.5, 0.0, 5.0), (0.0, -4.0, 4.0)],
                _ => &[(-3.0, 0.0, 6.0), (3.0, 0.0, 6.0), (0.0, 6.0, 3.0)],
            };
            for (x, z, r) in reach {
                site.clear.push((o.at.transform_point(Vec3::new(*x, 0.0, *z)).xz(), *r));
            }
            if matches!(o.kind, Building::House | Building::Chalet) {
                site.lawn.push((o.at.transform_point(Vec3::new(0.0, 0.0, 2.5)).xz(), 12.0));
                let mut pick = Rng::new(o.seed ^ 77);
                let mut plant = |x: f32, z: f32, h: f32| {
                    let p = o.at.transform_point(Vec3::new(x, 0.0, z));
                    if track.closest(p.x, p.z).1 > edge + 1.6 {
                        site.shrubs.push((ground(p), h));
                    }
                };
                for side in [1.0f32, -1.0] {
                    for k in 0..3 {
                        if pick.chance(0.75) {
                            plant(side * (2.2 + k as f32 * 1.25 + pick.centered() * 0.4), 4.9 + pick.f() * 0.5, pick.range(0.4, 0.75));
                        }
                    }
                    if pick.chance(0.7) {
                        plant(side * pick.range(4.0, 6.5), pick.range(7.0, 9.0), pick.range(0.7, 1.15));
                    }
                }
            }
            // The path to the door
            if !matches!(o.kind, Building::Mill | Building::Townhouse) {
                for k in 0..9 {
                    site.bare.push((o.at.transform_point(Vec3::new(0.0, 0.0, 4.0 + k as f32)).xz(), 0.7));
                }
            }
        }
        for w in &site.walls {
            site.clear.extend(w.iter().map(|p| (p.xz(), 0.5)));
        }
        super::boards::plan(track, terrain, &mut site);
        site
    }
}

/// A bell tower and a few roofs where the road leads the eye: at the end of each street, then on the best heights
fn close_views(
    track: &Track,
    terrain: &Terrain,
    rng: &mut Rng,
    edge: f32,
    site: &mut Site,
    fits: &impl Fn(&Site, Vec3, f32, f32, f32) -> bool,
    turned: &impl Fn(Vec3, Vec3) -> Transform,
) {
    const MOST: usize = 4;
    let metre = 1.0 / track.length;
    let wrap = aikart_sim::track::wrap;
    // The best place seen from `t`: how well it shows, and where
    let best = |site: &Site, t: f32| -> Option<(f32, Vec3, Vec3)> {
        let eye = track.frame(t).pos + Vec3::Y * 1.9;
        let way = (track.frame(wrap(t + 55.0 * metre)).pos - track.frame(t).pos).with_y(0.0).normalize_or_zero();
        let mut found: Option<(f32, Vec3, Vec3)> = None;
        for far in 0..17 {
            let far = 105.0 + far as f32 * 13.0;
            for k in -6..=6 {
                let angle = k as f32 * 0.045;
                let p = eye + Quat::from_rotation_y(angle) * way * far;
                let p = p.with_y(terrain.height(p.x, p.z));
                if !fits(site, p, 12.0, 6.0, edge + 4.0) {
                    continue;
                }
                // The land must leave the tower in sight
                let head = p + Vec3::Y * 15.0;
                let hidden = (1..20).map(|i| eye.lerp(head, i as f32 / 20.0)).any(|q| terrain.height(q.x, q.z) > q.y - 1.0);
                if hidden {
                    continue;
                }
                let high = (p.y - eye.y) / far;
                let score = 1.0 + high.clamp(-0.1, 0.22) * 3.0 - angle.abs() * 1.6 - (far - 170.0).abs() / 260.0;
                if found.is_none_or(|f| score > f.0) {
                    found = Some((score, p, eye));
                }
            }
        }
        found
    };
    let mut place = |site: &mut Site, p: Vec3, eye: Vec3| {
        let front = (eye - p).with_y(0.0).normalize_or(Vec3::Z);
        // Turned a little: two sides of the tower tell its shape
        let front = Quat::from_rotation_y(if rng.chance(0.5) { 0.45 } else { -0.45 }) * front;
        site.plots.push(Plot { kind: Building::Church, at: turned(p, front), seed: rng.next_u32(), size: Vec3::ZERO });
        for k in 0..26 {
            let q = p + Quat::from_rotation_y(rng.f() * std::f32::consts::TAU) * Vec3::X * rng.range(19.0, 42.0);
            if site.plots.len() > 64 || k > 8 && rng.chance(0.5) || !fits(site, q, 6.5, 4.5, edge + 4.0) {
                continue;
            }
            let front = Quat::from_rotation_y(rng.centered() * 1.2) * (eye - q).with_y(0.0).normalize_or(Vec3::Z);
            site.plots.push(Plot { kind: Building::House, at: turned(q, front), seed: rng.next_u32(), size: Vec3::ZERO });
        }
        // No tree right before it
        let way = (eye - p).with_y(0.0).normalize_or(Vec3::Z);
        site.clear.extend((2..8).map(|k| ((p + way * k as f32 * 9.0).xz(), 8.0)));
    };
    let seen = |site: &Site, eye: Vec3, p: Vec3| site.plots.iter().any(|o| o.kind == Building::Church && (o.at.translation.distance(p) < 240.0 || o.at.translation.distance(eye) < 90.0));
    let mut count = 0;
    for street in &track.streets {
        for share in [0.15, 0.4, 0.65] {
            if let Some((_, p, eye)) = best(site, wrap(street.start + street.len * share)) {
                if alone(site, p) {
                    place(site, p, eye);
                    count += 1;
                    break;
                }
            }
        }
    }
    let steps = (track.length / 45.0) as usize;
    let mut views: Vec<(f32, Vec3, Vec3)> = (0..steps).map(|k| k as f32 / steps as f32).filter(|t| !track.in_tunnel(*t) && !track.walled(*t)).filter_map(|t| best(site, t)).collect();
    views.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, p, eye) in views {
        if count >= MOST {
            break;
        }
        if seen(site, eye, p) || !fits(site, p, 12.0, 6.0, edge + 4.0) {
            continue;
        }
        place(site, p, eye);
        count += 1;
    }
    info!("landmarks: {count}");
}

/// Two bell towers never stand side by side
fn alone(site: &Site, p: Vec3) -> bool {
    site.plots.iter().all(|o| o.kind != Building::Church || o.at.translation.distance(p) > 120.0)
}
