//! Inhabitants in the streets, spectators behind their barriers, marshals in the bends, boats out at sea,
//! and the villages and castles that stand between the hills and the horizon. All of them are flat pictures:
//! they are laid out where the drivers look, and never come close enough to betray themselves.

use super::feet::stand;
use super::materials::{Foliage, FoliageMaterial, FoliageSettings};
use super::shape::Shape;
use super::sight::Sight;
use super::site::{Building as Kind, Site};
use super::textures::{plate_cell, plate_color, plain_surface};
use super::Library;
use crate::game::{Level, Race};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{wrap, Layout, Style, Track, PAVEMENT, SHOULDER_WIDTH};
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// Real width of the far places, in metres, in the order of their plate
const PLACES: [f32; 16] = [105.0, 145.0, 52.0, 95.0, 70.0, 125.0, 35.0, 26.0, 65.0, 68.0, 32.0, 23.0, 19.0, 34.0, 47.0, 240.0];
/// Side of the whole cell, in metres, for the inhabitants: a little more than their height
const PERSON: f32 = 1.98;
const GROUP: f32 = 2.36;
/// Things beside a race track: cell, side of the cell in metres, distance from the verge
const POSTS: [(usize, f32, f32); 10] = [(0, 1.35, 0.9), (1, 2.3, 1.0), (2, 2.95, 1.0), (3, 2.95, 1.0), (4, 1.28, 1.0), (5, 4.7, 3.2), (9, 3.9, 1.6), (10, 4.3, 3.0), (11, 1.95, 1.1), (12, 5.0, 3.4)];

/// A picture, its foot, and the side of its cell
pub struct Card {
    at: Transform,
    cell: usize,
    side: f32,
}
#[derive(Default)]
pub struct Folk {
    places: Vec<Card>,
    groups: Vec<Card>,
    posts: Vec<Card>,
}

/// A standing picture; what is above `still` (share of its height) moves a little by itself
fn card(s: &mut Shape, t: Transform, side: f32, cell: usize, still: f32, sway: f32, flip: bool) {
    let mut uv = plate_cell(cell);
    if flip {
        std::mem::swap(&mut uv.min.x, &mut uv.max.x);
    }
    let n = t.rotation * Vec3::new(0.0, 0.25, 1.0).normalize();
    let row = |s: &mut Shape, f: f32, free: f32, shade: f32| {
        [(-0.5, uv.min.x), (0.5, uv.max.x)].map(|(x, u)| s.vertex(t.transform_point(Vec3::new(x * side, (f - 0.051) * side, 0.0)), n, Vec2::new(u, uv.max.y + (uv.min.y - uv.max.y) * f), Vec4::new(free, shade, 0.1, 1.0)))
    };
    let (a, b, c) = (row(s, 0.0, 0.0, 0.88), row(s, still, 0.0, 1.0), row(s, 1.0, sway, 1.0));
    s.quad(a[0], a[1], b[1], b[0]);
    s.quad(b[0], b[1], c[1], c[0]);
}

/// The upper part of a picture of spectators, cut above their barrier
fn bust(s: &mut Shape, t: Transform, side: f32, cell: usize, flip: bool) {
    const CUT: f32 = 0.345;
    let mut uv = plate_cell(cell);
    if flip {
        std::mem::swap(&mut uv.min.x, &mut uv.max.x);
    }
    let n = t.rotation * Vec3::new(0.0, 0.25, 1.0).normalize();
    let mut row = |f: f32, free: f32, shade: f32| {
        [(-0.5, uv.min.x), (0.5, uv.max.x)].map(|(x, u)| s.vertex(t.transform_point(Vec3::new(x * side, (f - CUT) * side, 0.0)), n, Vec2::new(u, uv.max.y + (uv.min.y - uv.max.y) * f), Vec4::new(free, shade, 0.1, 1.0)))
    };
    let (a, b) = (row(CUT, 0.0, 0.62), row(1.0, 0.08, 1.0));
    s.quad(a[0], a[1], b[1], b[0]);
}

/// Soft dark ellipse on the ground
fn patch(wide: f32, deep: f32) -> Shape {
    let mut s = Shape::default();
    let centre = s.vertex(Vec3::ZERO, Vec3::Y, Vec2::ZERO, Vec4::new(0.0, 0.0, 0.0, 0.62));
    let rings = [(0.5f32, 0.42f32), (1.0, 0.0)].map(|(f, a)| {
        (0..16).map(|k| { let d = Vec2::from_angle(k as f32 / 16.0 * std::f32::consts::TAU) * f; s.vertex(Vec3::new(d.x * wide, 0.0, d.y * deep), Vec3::Y, Vec2::ZERO, Vec4::new(0.0, 0.0, 0.0, a)) }).collect::<Vec<_>>()
    });
    for k in 0..16 {
        let n = (k + 1) % 16;
        s.triangle(centre, rings[0][n], rings[0][k]);
        s.quad(rings[0][k], rings[0][n], rings[1][n], rings[1][k]);
    }
    s
}

fn facing(at: Vec3, front: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(front.x.atan2(front.z)))
}

/// Chooses the places before the trees are planted, and keeps them clear
pub fn plan(race: &Race, sight: &Sight, site: &mut Site) -> Folk {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    let mut folk = Folk::default();
    if track.arena {
        return folk;
    }
    let mut rng = Rng::phase(track.spec.look(), "folk");
    folk.places = places(track, terrain, sight, site, &mut rng);
    folk.groups = groups(track, terrain, site, &mut rng);
    folk.posts = posts(track, terrain, site, &mut rng);
    info!("folk: {} far places, {} groups of spectators, {} posts", folk.places.len(), folk.groups.len(), folk.posts.len());
    folk
}

/// Villages, castles and mills, well in view but always far from the road
fn places(track: &Track, terrain: &Terrain, sight: &Sight, site: &mut Site, rng: &mut Rng) -> Vec<Card> {
    const STEP: f32 = 22.0;
    let half = terrain.size / 2.0 - 60.0;
    let mut spots = vec![];
    let n = (2.0 * half / STEP) as i32;
    for j in 0..n {
        for i in 0..n {
            let (x, z) = (-half + (i as f32 + rng.f()) * STEP, -half + (j as f32 + rng.f()) * STEP);
            let near = sight.near(x, z);
            let y = terrain.height(x, z);
            if !(115.0..400.0).contains(&near) || y < WATER_LEVEL + 1.5 {
                continue;
            }
            let around = (0..8).map(|k| { let d = Vec2::from_angle(k as f32 * 0.785) * 45.0; terrain.height(x + d.x, z + d.y) }).sum::<f32>() / 8.0;
            spots.push((Vec3::new(x, y, z), sight.score(x, z) * rng.range(0.7, 1.0), y - around, near));
        }
    }
    spots.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mountain = track.style == Style::Mountain || track.layout == Layout::Summit;
    // On a height, on level ground
    let (mut high, mut low) = if mountain { (vec![3, 10, 11, 12, 1], vec![9, 10, 2, 0]) } else { (vec![1, 7, 3, 11, 12], vec![0, 4, 8, 2, 14, 13]) };
    let mut out: Vec<Card> = vec![];
    for (p, _, rise, near) in spots {
        if out.len() >= 9 || high.is_empty() && low.is_empty() {
            break;
        }
        if out.iter().any(|c| c.at.translation.distance(p) < 135.0) {
            continue;
        }
        let list = if rise > 2.5 && !high.is_empty() || low.is_empty() { &mut high } else { &mut low };
        let cell = list[0];
        // Seen from nearer, a place is smaller, so that its picture stays sharp
        let wide = PLACES[cell] * (near / 260.0).clamp(0.5, 0.95);
        let front = sight.towards(p.x, p.z);
        let along = Vec3::new(front.z, 0.0, -front.x);
        let feet = [-0.38f32, -0.19, 0.0, 0.19, 0.38].map(|k| { let q = p + along * k * wide; terrain.height(q.x, q.z) });
        let (least, most) = feet.iter().fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(*y), b.max(*y)));
        let free = site.clear.iter().all(|q| q.0.distance(p.xz()) > q.1 + wide * 0.45) && track.closest(p.x, p.z).1 > 100.0 && site.plots.iter().all(|o| o.at.translation.distance(p) > 60.0 + wide * 0.3);
        if !free || least < WATER_LEVEL + 0.8 || most - least > wide * 0.16 {
            continue;
        }
        list.remove(0);
        for k in [-0.3f32, 0.0, 0.3] {
            site.clear.push(((p + along * k * wide + front * 6.0).xz(), wide * 0.2));
        }
        out.push(Card { at: facing(p.with_y(least - wide * 0.012), front), cell, side: wide / 0.90 });
    }
    out
}

/// Free and level ground beside the road, `lateral` metres from its middle
fn beside(track: &Track, terrain: &Terrain, site: &Site, t: f32, side: f32, lateral: f32, room: f32) -> Option<Vec3> {
    let f = track.frame(t);
    if track.walled(t) || track.street_level(t) > 0.0 || track.in_tunnel(t) || track.on_bridge(t) {
        return None;
    }
    let (wall, rock) = track.cliff(t);
    if wall > 0.0 && rock * side > 0.0 {
        return None;
    }
    let p = f.pos + f.left * side * lateral;
    let y = terrain.ground(track, p.x, p.z);
    let free = (y - f.pos.y).abs() < 1.5 && y > WATER_LEVEL + 0.4 && track.closest(p.x, p.z).1 > lateral - 0.5 && site.clear.iter().all(|q| q.0.distance(p.xz()) > q.1 + room) && site.lamps.iter().all(|l| l.translation.distance(p) > 2.5);
    free.then(|| p.with_y(y))
}

fn groups(track: &Track, terrain: &Terrain, site: &mut Site, rng: &mut Rng) -> Vec<Card> {
    let edge = track.width() / 2.0 + SHOULDER_WIDTH;
    let pitch = 2.04;
    let mut out = vec![];
    let mut last = -1000.0f32;
    let mut s = 18.0;
    while s < track.length - 30.0 {
        s += 9.0;
        if s - last < 150.0 {
            continue;
        }
        let t = wrap(s / track.length);
        let f = track.frame(t);
        let turn = track.frame(wrap(t + 30.0 / track.length)).heading.dot(f.left);
        let side = if turn.abs() > 0.06 { -turn.signum() } else { rng.sign() };
        let count = 5 + rng.below(5);
        for side in [side, -side] {
            let feet: Vec<Option<Vec3>> = (0..count).map(|k| beside(track, terrain, site, wrap(t + k as f32 * pitch / track.length), side, edge + 3.9, 0.6)).collect();
            if feet.iter().any(|p| p.is_none()) {
                continue;
            }
            for (k, p) in feet.into_iter().flatten().enumerate() {
                let g = track.frame(wrap(t + k as f32 * pitch / track.length));
                let front = (-g.left * side - g.heading * 0.62).with_y(0.0).normalize();
                out.push(Card { at: facing(p, front), cell: rng.below(64), side: GROUP * rng.range(0.97, 1.03) });
                site.clear.push((p.xz(), 2.6));
            }
            last = s;
            s += count as f32 * pitch;
            break;
        }
    }
    out
}

fn posts(track: &Track, terrain: &Terrain, site: &mut Site, rng: &mut Rng) -> Vec<Card> {
    let edge = track.width() / 2.0 + SHOULDER_WIDTH;
    let mut out = vec![];
    let mut deck: Vec<usize> = vec![];
    let mut s = 40.0;
    while s < track.length - 20.0 {
        if deck.is_empty() {
            deck = (0..POSTS.len()).collect();
            rng.shuffle(&mut deck);
        }
        let t = wrap(s / track.length);
        let f = track.frame(t);
        let turn = track.frame(wrap(t + 22.0 / track.length)).heading.dot(f.left);
        let side = if turn.abs() > 0.05 { -turn.signum() } else { rng.sign() };
        // The first of the deck that finds room here; a tower that does not fit never holds back the others
        let found = (0..deck.len()).rev().find_map(|k| {
            let (_, size, away) = POSTS[deck[k]];
            beside(track, terrain, site, t, side, edge + away, size * 0.25).map(|p| (k, p))
        });
        if let Some((k, p)) = found {
            let (cell, size, _) = POSTS[deck.remove(k)];
            let front = (-f.heading - f.left * side * 0.55).with_y(0.0).normalize();
            out.push(Card { at: facing(p, front), cell, side: size });
            site.clear.push((p.xz(), size * 0.5 + 0.6));
            s += rng.range(34.0, 70.0);
        } else {
            s += 8.0;
        }
    }
    out
}

/// Boats out on the water: place, cell, side of the cell
fn fleet(track: &Track, terrain: &Terrain, rng: &mut Rng) -> Vec<(Vec3, usize, f32, f32)> {
    let mut out: Vec<(Vec3, usize, f32, f32)> = vec![];
    let half = terrain.size / 2.0 - 20.0;
    let mut ferry = false;
    // Along the coast road first, where the sea fills the view, then on any water
    let shore: Vec<(f32, f32)> = (0..(track.length / 12.0) as usize)
        .filter_map(|k| {
            let t = wrap(k as f32 * 12.0 / track.length);
            super::coast::seaside(track, t).map(|side| (t, side))
        })
        .collect();
    for k in 0..9000 {
        if out.len() >= 26 {
            break;
        }
        let (x, z) = if !shore.is_empty() && k < 3000 {
            let (t, side) = *rng.pick(&shore);
            let f = track.frame(t);
            let p = f.pos + f.left * side * rng.range(50.0, 380.0) + f.heading * rng.range(0.0, 140.0);
            (p.x, p.z)
        } else {
            (rng.centered() * 2.0 * half, rng.centered() * 2.0 * half)
        };
        if terrain.height(x, z) > WATER_LEVEL - 1.1 {
            continue;
        }
        let (t, away) = track.closest(x, z);
        if !(42.0..430.0).contains(&away) {
            continue;
        }
        // Nothing but water between the boat and the nearest driver
        let eye = track.frame(t).pos + Vec3::Y * 2.0;
        let boat = Vec3::new(x, WATER_LEVEL, z);
        if (1..12).any(|k| { let q = eye.lerp(boat + Vec3::Y * 1.5, k as f32 / 12.0); terrain.height(q.x, q.z) > q.y }) {
            continue;
        }
        let (cell, side) = if away > 300.0 && !ferry {
            ferry = true;
            (15, 74.0)
        } else if away < 85.0 {
            (8 + rng.below(4), 5.8)
        } else {
            *rng.pick(&[(0, 14.4), (1, 15.5), (2, 16.6), (3, 15.5), (4, 10.4), (5, 11.4), (6, 14.5), (7, 11.6), (12, 18.0), (14, 12.5)])
        };
        // Room for the whole hull
        let front = (eye - boat).with_y(0.0).normalize();
        let along = Vec3::new(front.z, 0.0, -front.x);
        if [-0.6f32, 0.6].iter().any(|k| { let q = boat + along * *k * side; terrain.height(q.x, q.z) > WATER_LEVEL - 0.6 }) || out.iter().any(|b| b.0.distance(boat) < b.2 * 0.6 + side * 0.8 + 6.0) {
            continue;
        }
        out.push((boat, cell, side, front.x.atan2(front.z) + rng.centered() * 0.5));
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(commands: &mut Commands, race: &Race, folk: Folk, site: &Site, library: &Library, meshes: &mut Assets<Mesh>, images: &mut Assets<Image>, foliage: &mut Assets<FoliageMaterial>, standard: &mut Assets<StandardMaterial>) {
    let (track, terrain) = (&race.world.track, &race.world.terrain);
    if track.arena {
        return;
    }
    let weather = &race.world.weather;
    let winter = weather.winter();
    let wet = !winter && (weather.sky.rain > 0.15 || weather.sky.storm > 0.3 || weather.puddles() > 0.3);
    let mut rng = Rng::phase(track.spec.look(), "folk-dress");
    let fleet = if winter { vec![] } else { fleet(track, terrain, &mut rng) };
    info!("folk: {} boats", fleet.len());

    // Only the plates of this race and this season are decoded, side by side
    let bytes: [Option<&'static [u8]>; 6] = [
        Some(if winter || wet { include_bytes!("../../art/textures/planche-habitants-hiver.png") } else { include_bytes!("../../art/textures/planche-habitants.png") }),
        Some(if winter { include_bytes!("../../art/textures/planche-lointains-neige.png") } else { include_bytes!("../../art/textures/planche-lointains.png") }),
        Some(include_bytes!("../../art/textures/planche-spectateurs.png")),
        Some(include_bytes!("../../art/textures/planche-course.png")),
        (!fleet.is_empty()).then_some(include_bytes!("../../art/textures/planche-bateaux.png") as &[u8]),
        (!track.cliffs.is_empty() && !winter).then_some(include_bytes!("../../art/textures/planche-touffes-falaise.png") as &[u8]),
    ];
    let pictures: Vec<Option<Image>> = std::thread::scope(|scope| bytes.map(|b| b.map(|b| scope.spawn(move || plate_color(b)))).into_iter().map(|h| h.map(|h| h.join().expect("a plate"))).collect());
    let surface = images.add(plain_surface());
    // People were photographed in full light: under the sun of the game they would burn out
    let mut sheets = pictures.into_iter().zip([0.92, 1.16, 0.84, 1.0, 1.16, 1.16]).map(|(p, tint)| {
        foliage.add(FoliageMaterial {
            base: StandardMaterial { double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() },
            extension: Foliage {
                color: p.map(|p| images.add(p)).unwrap_or_default(),
                surface: surface.clone(),
                settings: FoliageSettings { climate: default(), tint: Vec4::new(tint, tint, tint, 0.4) },
                mossy: library.mossy.clone(),
            },
        })
    });
    let [Some(people), Some(places), Some(crowd), Some(course), Some(boats), Some(tufts)] = std::array::from_fn(|_| sheets.next()) else { return };
    drop(sheets);
    // Under the roof of a stand there is no sun to fear
    let seated = foliage.get(&crowd).cloned().map(|mut m| {
        m.extension.settings.tint = Vec4::new(1.62, 1.62, 1.62, 0.4);
        foliage.add(m)
    });
    let seated = seated.unwrap_or_else(|| crowd.clone());
    // What ties a picture to the ground: the soft dark patch under it
    let shade = standard.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 50.0, cull_mode: None, ..default() });
    let under = meshes.add(patch(0.62, 0.20).mesh());

    for c in &folk.places {
        let mut s = Shape::default();
        card(&mut s, Transform::from_rotation(c.at.rotation), c.side, c.cell, 0.5, 0.0, rng.chance(0.5));
        commands.spawn((Level, Transform::from_translation(c.at.translation), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(places.clone()), NotShadowCaster));
    }
    // Spectators: never twice the same side by side
    let (first, sorts) = if winter { (12, 4) } else if wet { (8, 4) } else { (0, 8) };
    let models: Vec<Mesh3d> = (0..sorts * 2)
        .map(|k| {
            let mut s = Shape::default();
            card(&mut s, Transform::IDENTITY, 1.0, first + k / 2, 0.34, 0.10, k % 2 == 1);
            Mesh3d(meshes.add(s.textured()))
        })
        .collect();
    let mut last = usize::MAX;
    for c in &folk.groups {
        let mut k = c.cell % sorts;
        if k == last {
            k = (k + 1 + c.cell / sorts % (sorts - 1)) % sorts;
        }
        last = k;
        commands.spawn((Level, c.at.with_scale(Vec3::splat(c.side)), models[k * 2 + c.cell / 32].clone(), MeshMaterial3d(crowd.clone()), VisibilityRange::abrupt(0.0, 260.0)));
        let lie = Quat::from_rotation_arc(Vec3::Y, terrain.normal(c.at.translation.x, c.at.translation.z));
        commands.spawn((Level, Transform::from_translation(c.at.translation + Vec3::Y * 0.05).with_rotation(lie * c.at.rotation).with_scale(Vec3::splat(c.side)), Mesh3d(under.clone()), MeshMaterial3d(shade.clone()), VisibilityRange::abrupt(0.0, 90.0), NotShadowCaster));
    }
    // The same people fill the stands, seen above the heads of those in front of them
    for at in super::life::stands(race) {
        for group in 0..3usize {
            let mut s = Shape::default();
            for r in 0..super::life::ROWS {
                for k in 0..11usize {
                    if (k + r) % 3 != group || rng.chance(0.07) {
                        continue;
                    }
                    let x = ((k as f32 - 5.0) * 2.08 + (r % 2) as f32 * 0.9 - 0.45 + rng.centered() * 0.2).clamp(-10.9, 10.9);
                    let here = Transform::from_xyz(x, 0.88 + r as f32 * 0.45, -(r as f32) * 0.95 - 0.52 + rng.centered() * 0.08).with_rotation(Quat::from_rotation_y(rng.centered() * 0.35));
                    bust(&mut s, here, GROUP * rng.range(0.90, 1.0), first + (k * 3 + r * 5 + rng.below(2)) % sorts, rng.chance(0.5));
                }
            }
            commands.spawn((Level, super::life::Crowd::new(at.translation, group as f32 * 1.9), at, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(seated.clone()), VisibilityRange::abrupt(0.0, 420.0)));
        }
    }
    for c in &folk.posts {
        let mut s = Shape::default();
        card(&mut s, Transform::from_rotation(c.at.rotation), c.side, c.cell, 0.6, if c.cell == 9 { 0.25 } else { 0.03 }, false);
        commands.spawn((Level, Transform::from_translation(c.at.translation), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(course.clone()), VisibilityRange::abrupt(0.0, 240.0)));
    }
    for (at, cell, side, heading) in fleet {
        let mut s = Shape::default();
        card(&mut s, Transform::IDENTITY, side, cell, 0.5, 0.0, rng.chance(0.5));
        commands.spawn((Level, super::coast::Moored::new(rng.f() * 6.28, heading), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(heading)), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(boats.clone()), NotShadowCaster));
    }

    // In the streets: one or two in front of a house, in front of the goods, turned towards those who arrive
    let mut deck: Vec<usize> = vec![];
    let mut draw = |rng: &mut Rng| {
        if deck.is_empty() {
            deck = if winter { (0..8).collect() } else if wet { (8..16).collect() } else { vec![0, 1, 2, 3, 7, 8, 9, 10, 11, 12, 13, 14, 15] };
            rng.shuffle(&mut deck);
        }
        deck.pop().unwrap_or(0)
    };
    for plot in site.plots.iter().filter(|p| p.kind == Kind::Townhouse) {
        let origin = plot.at.translation;
        let (t, _) = track.closest(origin.x, origin.z);
        let way = (plot.at.rotation.inverse() * track.frame(t).heading).x.signum();
        let (half, front) = (plot.size.x / 2.0 - 0.9, plot.size.z / 2.0);
        if half < 1.0 || rng.chance(0.16) {
            continue;
        }
        let (mut s, mut dark) = (Shape::default(), Shape::default());
        let mut put = |s: &mut Shape, x: f32, cell: usize, by: f32, flip: bool, rng: &mut Rng| {
            let mut at = Transform { translation: Vec3::ZERO, ..plot.at } * Transform::from_xyz(x, 0.0, front + rng.range(0.85, 1.25)).with_rotation(Quat::from_rotation_y(-way * by));
            // The house is level, the pavement follows the slope of the road: feet stand on the pavement
            let here = origin + at.translation;
            let (t, d) = track.closest(here.x, here.z);
            let edge = (d - track.width() / 2.0).clamp(0.0, PAVEMENT);
            at.translation.y = track.embankment(t, edge).unwrap_or_else(|| terrain.ground(track, here.x, here.z)) - origin.y + 0.02;
            dark.add(&patch(0.46, 0.34), Transform::from_translation(at.translation + Vec3::Y * 0.02));
            card(s, at, PERSON * rng.range(0.96, 1.04), cell, 0.45, 0.02, flip);
        };
        let x = rng.centered() * 2.0 * half;
        if !winter && !wet && rng.chance(0.24) {
            // Two who chat, turned towards each other
            put(&mut s, x - 0.5, 4, 0.5, false, &mut rng);
            put(&mut s, x + 0.5, 5, 0.5, false, &mut rng);
        } else {
            let cell = draw(&mut rng);
            put(&mut s, x, cell, 0.7, rng.chance(0.5), &mut rng);
            let other = if x > 0.0 { x - rng.range(0.8, 2.6) } else { x + rng.range(0.8, 2.6) };
            if rng.chance(0.55) && other.abs() < half {
                let cell = draw(&mut rng);
                put(&mut s, other, cell, 0.7, rng.chance(0.5), &mut rng);
            }
        }
        commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(people.clone()), VisibilityRange::abrupt(0.0, 170.0)));
        commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(dark.mesh())), MeshMaterial3d(shade.clone()), VisibilityRange::abrupt(0.0, 70.0), NotShadowCaster));
    }

    if !winter {
        cliffs(commands, track, terrain, &tufts, meshes, &mut rng);
    }
}

/// Dry grass, cushions and twisted pines on the ledges, and broken stones at the foot of the rock
fn cliffs(commands: &mut Commands, track: &Track, terrain: &Terrain, tufts: &Handle<FoliageMaterial>, meshes: &mut Assets<Mesh>, rng: &mut Rng) {
    let mut spots: Vec<(Vec3, usize, f32)> = super::rock::ledges(track, terrain, track.spec.look() ^ 0x91)
        .into_iter()
        .map(|(p, size)| {
            let low = p.y - terrain.ground(track, p.x, p.z) < 0.3;
            match rng.below(20) {
                0 | 1 if size > 0.3 => (p, 6 + rng.below(2), rng.range(1.5, 2.5)),
                2..=5 if low => (p, 12 + rng.below(4), rng.range(0.9, 1.7)),
                k => (p, [0, 1, 2, 3, 0, 2, 4, 5][k % 8], size * rng.range(1.7, 2.6)),
            }
        })
        .collect();
    let edge = track.width() / 2.0 + SHOULDER_WIDTH;
    for c in &track.cliffs {
        let metres = c.len * track.length;
        let mut s = 4.0;
        while s < metres - 4.0 {
            let t = wrap(c.start + s / track.length);
            let f = track.frame(t);
            let p = f.pos + f.left * c.side * (edge + rng.range(0.25, 0.7));
            spots.push((Vec3::new(p.x, terrain.ground(track, p.x, p.z), p.z), 12 + rng.below(4), rng.range(0.55, 1.25)));
            s += rng.range(1.6, 6.5);
        }
    }
    for group in spots.chunks(28) {
        let origin = group[0].0;
        let mut s = Shape::default();
        for (p, cell, size) in group {
            stand(&mut s, *p - origin - Vec3::Y * 0.05 * *size, *size, plate_cell(*cell), if *cell < 4 { 0.25 } else { 0.0 }, rng);
        }
        commands.spawn((Level, Transform::from_translation(origin), Mesh3d(meshes.add(s.textured())), MeshMaterial3d(tufts.clone()), VisibilityRange::abrupt(0.0, 110.0)));
    }
}
