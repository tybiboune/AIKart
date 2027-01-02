//! What a snowfall leaves on things: thick slabs on the roofs, cushions on every ledge, icicles under
//! the eaves, banks thrown aside along the road, and the stakes that show where the road is.

use super::masonry::*;
use super::shape::Shape;
use crate::game::{Level, Race};
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::Terrain;
use aikart_sim::track::{wrap, Track, SHOULDER_DROP, SHOULDER_WIDTH, TUNNEL_CENTRE, TUNNEL_RADIUS};
use bevy::camera::visibility::VisibilityRange;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// Materials added to those of the buildings
pub const SNOW: f32 = 15.0;
pub const ICE: f32 = 16.0;

fn lump(p: Vec3, size: f32, seed: i32) -> f32 {
    fbm((p.x + p.y * 0.6) / size, (p.z - p.y * 0.4) / size, seed, 3)
}

/// Lines across a layer of snow: (place, share of the thickness). Its rims are rounded and hang over a little.
fn ticks(length: f32, over: f32, step: f32) -> Vec<(f32, f32)> {
    if length < 0.14 {
        return vec![(0.0, 0.0), (-over, 0.5), (length * 0.5, 1.0), (length + over, 0.5), (length, 0.0)];
    }
    let soft = (length * 0.22).min(0.14);
    let mut out = vec![(0.0, 0.0), (-over, 0.42), (soft * 0.35, 0.82)];
    let middle = ((length - 2.0 * soft) / step).ceil().max(1.0) as usize;
    out.extend((0..=middle).map(|k| (soft + (length - 2.0 * soft) * k as f32 / middle as f32, 1.0)));
    out.extend([(length - soft * 0.35, 0.82), (length + over, 0.42), (length, 0.0)]);
    out
}

/// A smooth skin over rows of points; seen from the side where (along a row) x (from row to row) points
fn skin(out: &mut Shape, rows: &[Vec<Vec3>], color: Vec4) {
    let (h, w) = (rows.len(), rows[0].len());
    let base = out.vertices.len() as u32;
    for j in 0..h {
        for i in 0..w {
            let u = rows[j][(i + 1).min(w - 1)] - rows[j][i.saturating_sub(1)];
            let v = rows[(j + 1).min(h - 1)][i] - rows[j.saturating_sub(1)][i];
            let p = rows[j][i];
            out.vertex(p, u.cross(v).normalize_or(Vec3::Y), Vec2::new(p.x + p.y * 0.5, p.z + p.y * 0.5), color);
        }
    }
    for j in 0..h as u32 - 1 {
        for i in 0..w as u32 - 1 {
            let a = base + j * w as u32 + i;
            out.quad(a, a + 1, a + w as u32 + 1, a + w as u32);
        }
    }
}

const WHITE: Vec4 = Vec4::new(1.0, 1.0, 1.0, SNOW);

/// Snow on a flat top, given by its corners
fn cushion(out: &mut Shape, p: [Vec3; 4], thick: f32, step: f32, seed: i32) {
    let (a, b) = (p[1] - p[0], p[3] - p[0]);
    let (la, lb) = (a.length(), b.length());
    let (u, v) = (a / la, b / lb);
    // Seen from above
    let (p0, u, v, la, lb) = if u.cross(v).y > 0.0 { (p[0], u, v, la, lb) } else { (p[0], v, u, lb, la) };
    let over = (thick * 0.35).min(0.035);
    let rows: Vec<Vec<Vec3>> = ticks(lb, over, step)
        .iter()
        .map(|(z, fz)| {
            ticks(la, over, step)
                .iter()
                .map(|(x, fx)| {
                    let q = p0 + u * *x + v * *z;
                    q + Vec3::Y * (thick * fx * fz * (0.92 + 0.55 * lump(q, 0.55, seed)) - 0.004)
                })
                .collect()
        })
        .collect();
    skin(out, &rows, WHITE);
}

fn icicle(out: &mut Shape, top: Vec3, length: f32, seed: f32) {
    let r = 0.008 + length * 0.045;
    let sides = 5;
    let base = out.vertices.len() as u32;
    let lean = Vec3::new((seed * 37.0).sin(), 0.0, (seed * 53.0).cos()) * length * 0.05;
    for (f, w) in [(0.0f32, 1.0f32), (0.3, 0.62), (0.68, 0.34)] {
        for k in 0..sides {
            let a = k as f32 / sides as f32 * TAU;
            let n = Vec3::new(a.cos(), 0.0, a.sin());
            out.vertex(top + n * r * w + lean * f - Vec3::Y * length * f, (n - Vec3::Y * 0.1).normalize(), Vec2::new(f, seed), Vec4::new(1.0, 1.0, 1.0, ICE));
        }
    }
    let tip = out.vertex(top + lean - Vec3::Y * length, Vec3::NEG_Y, Vec2::new(1.0, seed), Vec4::new(1.0, 1.0, 1.0, ICE));
    for k in 0..sides as u32 {
        let next = (k + 1) % sides as u32;
        for ring in 0..2 {
            let a = base + ring * sides as u32;
            out.quad(a + k, a + next, a + sides as u32 + next, a + sides as u32 + k);
        }
        let a = base + 2 * sides as u32;
        out.triangle(a + k, a + next, tip);
    }
}

/// The slab of snow on one slope of a roof: lower edge p0-p1, upper edge p3-p2
fn slab(out: &mut Shape, p: [Vec3; 4], near: bool, rng: &mut Rng, seed: i32) {
    let along = p[1] - p[0];
    let climb = (p[3] - p[0] + p[2] - p[1]) / 2.0;
    let (w, l) = (along.length(), climb.length());
    let (u, v) = (along / w, climb / l);
    let n = u.cross(v);
    if n.y < 0.0 {
        return slab(out, [p[1], p[0], p[3], p[2]], near, rng, seed);
    }
    let thick = (l * 0.125).clamp(0.08, 0.52);
    let lip = (thick * 0.62).min(0.27);
    let columns = ticks(w, lip * 0.35, if near { 0.3 } else { 1.6 });
    // From the eaves to the ridge: the lip curls over the gutter
    let mut lines = vec![(0.02, 0.0, 0.0), (-lip, 0.02, 0.35), (-lip * 1.12, 0.42, 0.3), (-lip * 0.7, 0.84, 0.15), (0.05, 1.0, 0.0)];
    let more = if near { (l / 0.32).ceil() as usize } else { 3 };
    lines.extend((1..=more).map(|k| (0.05 + (l - 0.05) * k as f32 / more as f32, 1.0, 0.0)));
    let place = |x: f32, fx: f32, y: f32, fy: f32, hang: f32| {
        let q = p[0] + u * x + v * y;
        let bump = lump(q, 1.7, seed);
        let full = thick * fx * (0.9 + 0.5 * bump) * fy;
        // Near the ridge the two slabs melt into one round back
        let ridge = smoothstep(0.7, 1.0, y / l);
        let out_ = if y < 0.0 { v * y * 0.55 * bump } else { Vec3::ZERO };
        q + out_ + n.lerp(Vec3::Y, ridge).normalize() * full * (1.0 - 0.12 * ridge) - Vec3::Y * hang * thick * (0.7 + bump)
    };
    let rows: Vec<Vec<Vec3>> = lines.iter().map(|(y, fy, hang)| columns.iter().map(|(x, fx)| place(*x, *fx, *y, *fy, *hang)).collect()).collect();
    skin(out, &rows, WHITE);
    if near && w > 1.5 {
        let mut x = 0.1;
        while x < w - 0.1 {
            let q = p[0] + u * x;
            // They come in groups, the longest in the middle
            let group = smoothstep(-0.25, 0.3, lump(q, 1.1, seed + 5));
            let long = 0.07 + group * (0.12 + 0.55 * rng.f() * rng.f());
            icicle(out, place(x, 1.0, -lip * rng.range(0.35, 0.95), 0.05, 0.3), long, rng.f());
            x += rng.range(0.045, 0.12) + (1.0 - group) * rng.range(0.05, 0.3);
        }
    }
}

/// The snow on the ledges of the cliffs: long rounded caps that follow the lip of the rock, hang over it in lobes
/// and drip icicles
pub fn caps(track: &Track, terrain: &aikart_sim::terrain::Terrain) -> Vec<Shape> {
    const STEP: f32 = 0.9;
    let mut out = vec![];
    let mut rng = Rng::new(0x51f0);
    for c in &track.cliffs {
        let metres = c.len * track.length;
        let count = (metres / STEP) as usize;
        // The lips of the rock at each place along the road: steep below, almost flat above
        let lips: Vec<Vec<Vec3>> = aikart_sim::terrain::parallel_rows(count, |k| {
            let f = track.frame(wrap(c.start + k as f32 * STEP / track.length));
            let out = f.left * c.side;
            let near = track.width() / 2.0 + SHOULDER_WIDTH + 0.5;
            // Climbed hand over hand: on a steep wall a step to the side may be worth two metres of height
            const HAND: f32 = 0.16;
            let mut line: Vec<Vec3> = vec![];
            for i in 0..330 {
                let p = f.pos + out * (near + i as f32 * 0.05);
                let p = super::rock::face(track, terrain, p.x, p.z);
                match line.last().copied() {
                    None => line.push(p),
                    Some(last) => {
                        let long = last.distance(p);
                        let parts = (long / HAND) as usize;
                        line.extend((1..=parts).map(|k| last.lerp(p, k as f32 * HAND / long)));
                    }
                }
            }
            let mut found: Vec<Vec3> = vec![];
            for i in 5..line.len().saturating_sub(6) {
                let (under, over) = (line[i] - line[i - 5], line[i + 6] - line[i]);
                // Steep below, and above it the rock steps back
                let lip = under.y > 0.40 && over.dot(out) > 0.30 && over.y < over.dot(out) * 0.85;
                if lip && line[i].y - f.pos.y > 0.9 && found.iter().all(|l| (line[i].y - l.y).abs() > 1.0) {
                    found.push(line[i]);
                }
            }
            vec![found]
        });
        // The wind has banked the snow against the foot of the wall
        let drift: Vec<Vec<Vec3>> = (0..=count)
            .map(|k| {
                let t = wrap(c.start + k as f32 * STEP / track.length);
                let f = track.frame(t);
                let (rock, _) = track.cliff(t);
                let foot = f.pos + f.left * c.side * (track.width() / 2.0 + SHOULDER_WIDTH);
                let high = rock * (1.9 + 1.7 * lump(foot, 5.5, 41) + 0.5 * lump(foot, 1.7, 42)).max(0.35);
                (0..9)
                    .map(|i| {
                        let u = i as f32 / 8.0;
                        let p = foot + f.left * c.side * (u * 3.2 - 0.25);
                        // Hollow at its foot, steep near the rock
                        p + Vec3::Y * (high * u.powf(1.6) + 0.14 * lump(p, 0.8, 43) * (u * 4.0).min(1.0) - 0.16 * (1.0 - u * 6.0).max(0.0) - 0.06)
                    })
                    .collect()
            })
            .collect();
        for first in (0..count).step_by(60) {
            let mut rows = drift[first..(first + 61).min(drift.len())].to_vec();
            if (rows[0][4] - rows[0][3]).cross(rows[1][3] - rows[0][3]).y < 0.0 {
                rows.iter_mut().for_each(|r| r.reverse());
            }
            let mut s = Shape::default();
            skin(&mut s, &rows, WHITE);
            out.push(s);
        }
        let mut free: Vec<Vec<bool>> = lips.iter().map(|l| vec![true; l.len()]).collect();
        let mut s = Shape::default();
        for k in 0..count {
            for i in 0..lips[k].len() {
                if !std::mem::take(&mut free[k][i]) {
                    continue;
                }
                // The same ledge goes on at the next place, if it is near enough
                let mut path = vec![lips[k][i]];
                for m in k + 1..count.min(k + 11) {
                    let last = path[path.len() - 1];
                    let next = (0..lips[m].len()).filter(|&n| free[m][n]).min_by(|&a, &b| lips[m][a].distance(last).total_cmp(&lips[m][b].distance(last)));
                    match next {
                        // A cap follows its ledge, it does not climb from one to the next
                        Some(n) if lips[m][n].distance(last) < STEP * 2.0 && (lips[m][n].y - last.y).abs() < 0.60 => {
                            free[m][n] = false;
                            path.push(lips[m][n]);
                        }
                        _ => break,
                    }
                }
                // A single point of rock holds no snow: alone it would look glued to the wall
                if path.len() < 3 {
                    continue;
                }
                let f = track.frame(wrap(c.start + k as f32 * STEP / track.length));
                let along = f.heading * rng.range(0.25, 0.5);
                path.insert(0, path[0] - along - Vec3::Y * 0.12);
                path.push(path[path.len() - 1] + along - Vec3::Y * 0.12);
                cap(&mut s, &path, -f.left * c.side, &mut rng);
                if s.vertices.len() > 9000 {
                    out.push(std::mem::take(&mut s));
                }
            }
        }
        if !s.is_empty() {
            out.push(s);
        }
    }
    out
}

/// One cap along `path`; `front`: away from the rock
fn cap(out: &mut Shape, path: &[Vec3], front: Vec3, rng: &mut Rng) {
    // The lip of the rock is broken, the snow that lies on it is not: its line runs smooth from block to block
    let mut even = path.to_vec();
    for _ in 0..6 {
        even = (0..even.len()).map(|i| if i == 0 || i + 1 == even.len() { even[i] } else { even[i] * 0.5 + (even[i - 1] + even[i + 1]) * 0.25 }).collect();
    }
    let line = super::grove::flowing(&even, 5);
    let (n, seed) = (line.len() - 1, rng.below(900) as i32);
    let (thick, back) = (rng.range(0.20, 0.38), rng.range(0.7, 1.3));
    let mut foot = vec![];
    let mut rows: Vec<Vec<Vec3>> = (0..=n)
        .map(|j| {
            let p = line[j];
            let body = (PI * (0.03 + 0.94 * j as f32 / n as f32)).sin().powf(0.66);
            let bump = lump(p, 0.9, seed) + 0.5 * lump(p, 0.38, seed + 9);
            let high = thick * body * (1.0 + 1.1 * bump);
            // Some lobes have slid and hang lower than others
            let hang = body * (0.05 + 0.24 * smoothstep(-0.12, 0.34, lump(p, 1.15, seed + 3)) + 0.10 * smoothstep(-0.1, 0.3, lump(p, 0.42, seed + 4)));
            let over = body * (0.16 + 0.22 * hang + 0.12 * bump);
            let q = |away: f32, up: f32| p + front * away + Vec3::Y * up;
            foot.push((q(over * 0.72, -hang - 0.05), body));
            // A dome that thins out against the wall, a round lip, and the hollow under it
            let deep = back * (1.0 + 0.35 * lump(p, 1.7, seed + 6));
            let mut row: Vec<Vec3> = (0..8)
                .map(|i| {
                    let u = i as f32 / 8.0;
                    q(-deep + (deep + over * 0.35) * u, high * (u * PI * 0.56).sin().powf(0.8) - 0.10 * (1.0 - u))
                })
                .collect();
            row.extend((0..=7).map(|i| {
                let a = i as f32 / 7.0 * PI * 0.94;
                let (top, low) = (high * 0.98, -hang - 0.06);
                q(over * (0.35 + 0.65 * a.sin()), (top + low) * 0.5 + (top - low) * 0.5 * a.cos())
            }));
            row.push(q(-0.12, -hang * 0.7));
            row
        })
        .collect();
    // The skin is seen from above
    let (u, v) = (rows[n / 2][5] - rows[n / 2][4], rows[n / 2 + 1][4] - rows[n / 2][4]);
    if u.cross(v).y < 0.0 {
        rows.iter_mut().for_each(|r| r.reverse());
    }
    skin(out, &rows, WHITE);
    for w in foot.windows(2) {
        // Five short steps where there were three
        if rng.chance(0.4) {
            continue;
        }
        let f = rng.f();
        let p = w[0].0.lerp(w[1].0, f);
        let group = smoothstep(-0.05, 0.3, lump(p, 1.3, seed + 5)) * w[0].1;
        if rng.chance(0.45 + 0.55 * group) {
            icicle(out, p, 0.20 + group * (0.25 + 1.1 * rng.f() * rng.f()), rng.f());
        }
    }
}

/// Everything that snow covers on a building: found from its faces, so that nothing is forgotten
pub fn settle(s: &Shape, near: bool, seed: u32) -> Shape {
    let mut out = Shape::default();
    let mut rng = Rng::new(seed ^ 0x5109);
    let (mut tops, mut undersides) = (vec![], vec![]);
    let mut i = 0;
    let t = &s.indices;
    while i + 6 <= t.len() {
        if t[i] != t[i + 3] || t[i + 2] != t[i + 4] {
            i += 3;
            continue;
        }
        let v = [t[i], t[i + 1], t[i + 2], t[i + 5]].map(|k| s.vertices[k as usize]);
        i += 6;
        let kind = v[0].color.w;
        if kind == GLASS || kind == LAMP || kind == TAIL || kind >= PATCH_BLACK {
            continue;
        }
        let p = v.map(|v| v.pos);
        let n = v.iter().map(|v| v.normal.y).fold(f32::MAX, f32::min);
        let (a, b) = (p[0].distance(p[1]), p[0].distance(p[3]));
        if kind == TILES && (0.35..0.985).contains(&n) && a.min(b) > 0.35 {
            let mut q = p;
            for _ in 0..3 {
                if q[0].y + q[1].y > q[1].y + q[2].y + 1e-3 || q[0].y + q[1].y > q[2].y + q[3].y {
                    q.rotate_left(1);
                }
            }
            slab(&mut out, q, near, &mut rng, seed as i32 & 0xffff);
        } else if n > 0.985 && a.max(b) > 0.16 && a.min(b) > if near { 0.032 } else { 0.24 } && (a.min(b) > 0.1 || a.max(b) > 0.75) {
            tops.push(p);
        } else if v.iter().all(|v| v.normal.y < -0.97) {
            undersides.push(p);
        }
    }
    let bounds = |p: &[Vec3; 4]| {
        let lo = p.iter().copied().reduce(Vec3::min).unwrap();
        let hi = p.iter().copied().reduce(Vec3::max).unwrap();
        (lo, hi)
    };
    let undersides: Vec<(Vec3, Vec3)> = undersides.iter().map(bounds).collect();
    for p in tops {
        let (lo, hi) = bounds(&p);
        let middle = (lo + hi) / 2.0;
        // Something stands on it
        let hidden = undersides.iter().any(|(a, b)| a.y > middle.y - 0.02 && a.y < middle.y + 0.09 && middle.x > a.x && middle.x < b.x && middle.z > a.z && middle.z < b.z);
        if hidden {
            continue;
        }
        let short = p[0].distance(p[1]).min(p[0].distance(p[3]));
        let thick = (short * 0.5).clamp(0.035, 0.17);
        cushion(&mut out, p, thick, if near { (short * 0.5).clamp(0.14, 0.4) } else { 0.8 }, seed as i32 & 0xffff);
    }
    out
}

/// A ridge of snow that follows the road. `profile`: (metres beyond the edge of the road, height of the
/// ground there, share of the thickness)
#[allow(clippy::too_many_arguments)]
fn follow(out: &mut Vec<Shape>, track: &Track, start: f32, len: f32, side: f32, step: f32, profile: &[(f32, f32, f32)], land: Option<&Terrain>, sunk: impl Fn(f32) -> f32, thick: impl Fn(Vec3, f32) -> f32) {
    let half = track.width() / 2.0;
    let metres = len * track.length;
    let steps = (metres / step).ceil().max(1.0) as usize;
    let per = 90;
    let mut k = 0;
    while k < steps {
        let last = (k + per).min(steps);
        let rows: Vec<Vec<Vec3>> = (k..=last)
            .map(|j| {
                let f = j as f32 / steps as f32;
                let t = wrap(start + len * f);
                profile
                    .iter()
                    .map(|(x, y, share)| {
                        // The edge is never a straight line
                        let q = track.road_point(t, half * side);
                        let x = if *x < 0.0 { x * (1.0 + 1.1 * lump(q, 1.3, 23)) } else { *x };
                        let q = track.road_point(t, (half + x) * side);
                        // Away from the road it lies on the land, wherever that goes, and ends under it
                        let y = match land {
                            Some(land) if x > 1.1 => {
                                let k = smoothstep(1.1, 2.0, x);
                                y * (1.0 - k) + (land.ground(track, q.x, q.z) - q.y - if *share == 0.0 { 0.35 } else { 0.03 }) * k
                            }
                            _ => *y,
                        };
                        q + Vec3::Y * (y - sunk(f * metres) + share * thick(q, f * metres))
                    })
                    .collect()
            })
            .collect();
        let rows: Vec<Vec<Vec3>> = if side > 0.0 { rows.into_iter().map(|mut r| { r.reverse(); r }).collect() } else { rows };
        let mut s = Shape::default();
        skin(&mut s, &rows, WHITE);
        // Whatever the direction of travel, it is seen from above
        if s.vertices[s.vertices.len() / 2].normal.y < 0.0 {
            s = s.flipped();
        }
        // Where it thins out it lies flat on the road: no dark line around it
        let n = profile.len();
        for (k, v) in s.vertices.iter_mut().enumerate() {
            let share = profile[if side > 0.0 { n - 1 - k % n } else { k % n }].2;
            v.normal = Vec3::Y.lerp(v.normal, smoothstep(0.0, 0.5, share)).normalize_or(Vec3::Y);
        }
        out.push(s);
        k = last;
    }
}

/// Snow heaped on the frame of the tunnel entrances, with icicles hanging from the vault
fn portals(track: &Track) -> Vec<Shape> {
    let mut out = vec![];
    for tunnel in &track.tunnels {
        for (t, dir) in [(tunnel.start, -1.0f32), (tunnel.start + tunnel.len, 1.0)] {
            let f = track.frame(wrap(t));
            // The same outline as the frame: see `tunnel_meshes`
            let arch: Vec<(f32, f32, f32)> = (0..=36)
                .map(|k| {
                    let a = 0.35 + (PI - 0.7) * k as f32 / 36.0;
                    let r = TUNNEL_RADIUS + 0.9;
                    ((r * a.cos()) * 1.22 + a.cos().signum() * 0.2 * smoothstep(0.0, 0.2, a.cos().abs()), (TUNNEL_CENTRE + r * a.sin()) * 1.03 + 0.6, a.sin())
                })
                .collect();
            // (Out of the hill, share of the thickness)
            let section = [(1.62f32, -0.12f32), (1.74, 0.25), (1.66, 0.7), (1.3, 0.95), (0.4, 1.0), (-0.8, 0.9), (-1.9, 0.3), (-2.1, -0.5)];
            let mut rows: Vec<Vec<Vec3>> = arch
                .iter()
                .map(|(x, y, up)| {
                    section
                        .iter()
                        .map(|(along, share)| {
                            let q = f.pos + f.left * *x + Vec3::Y * *y + f.heading * dir * *along;
                            let thick = 1.05 * smoothstep(0.36, 0.85, *up) * (0.75 + 0.5 * lump(q, 1.7, 41));
                            q + Vec3::Y * (share * thick - 0.06 * (1.0 - smoothstep(0.42, 0.9, *up)))
                        })
                        .collect()
                })
                .collect();
            if dir < 0.0 {
                rows.reverse();
            }
            let mut s = Shape::default();
            skin(&mut s, &rows, WHITE);
            if s.vertices[s.vertices.len() / 2].normal.y < 0.0 {
                s = s.flipped();
            }
            for k in 0..46 {
                let a = 0.5 + (PI - 1.0) * (k as f32 + 0.5) / 46.0;
                let p = f.pos + f.left * (TUNNEL_RADIUS * a.cos()) + Vec3::Y * (TUNNEL_CENTRE + TUNNEL_RADIUS * a.sin() + 0.04) + f.heading * dir * 1.5;
                let long = lump(p, 0.37, 77);
                if long > 0.0 {
                    icicle(&mut s, p, 0.15 + 1.2 * long, k as f32);
                }
            }
            out.push(s);
        }
    }
    out
}

/// Stretches of the circuit where `test` holds: (start, length), in t
fn stretches(track: &Track, test: impl Fn(f32) -> bool) -> Vec<(f32, f32)> {
    let n = (track.length / 2.0) as usize;
    let hold: Vec<bool> = (0..n).map(|k| test(k as f32 / n as f32)).collect();
    let mut out = vec![];
    let mut k = 0;
    while k < n {
        if !hold[k] {
            k += 1;
            continue;
        }
        let from = k;
        while k < n && hold[k] {
            k += 1;
        }
        if k - from > 2 {
            out.push((from as f32 / n as f32, (k - from) as f32 / n as f32));
        }
    }
    out
}

/// Snow pushed aside on both edges of the road, and on the crash barriers
fn banks(track: &Track, terrain: &Terrain) -> Vec<Shape> {
    let mut out = vec![];
    let closed = |t: f32| track.in_tunnel(t) || track.on_bridge(t);
    let ground = |x: f32| -SHOULDER_DROP * (x / SHOULDER_WIDTH).clamp(0.0, 1.0);
    let open: Vec<(f32, f32, f32)> = [(-0.10, 0.0), (-0.02, 0.14), (0.06, 0.3), (0.2, 0.62), (0.45, 1.0), (0.8, 0.92), (1.2, 0.74), (1.6, 0.70), (2.0, 0.62), (2.4, 0.50), (2.9, 0.30), (3.5, 0.0)]
        .iter()
        .map(|(x, share)| (*x, if *share == 0.0 && *x > 1.0 { -SHOULDER_DROP - 0.35 } else if *x < 0.0 { 0.022 } else { ground(*x) }, *share))
        .collect();
    let paved = [(-0.09, 0.012, 0.0), (-0.02, 0.02, 0.25), (0.04, 0.02, 0.5), (0.13, 0.03, 1.0), (0.32, 0.035, 0.85), (0.55, 0.035, 0.45), (0.85, 0.038, 0.22), (1.3, 0.0, 0.0)];
    for side in [1.0f32, -1.0] {
        let seed = if side > 0.0 { 611 } else { 612 };
        for (start, len) in stretches(track, |t| !closed(t) && !track.on_street(t)) {
            let metres = len * track.length;
            follow(&mut out, track, start, len, side, 0.34, &open, Some(terrain), |_| 0.0, |q, s| {
                let ends = smoothstep(0.0, 5.0, s) * smoothstep(0.0, 5.0, metres - s);
                (0.22 + 0.16 * lump(q, 7.0, seed) + 0.16 * lump(q, 1.9, seed + 3) + 0.12 * lump(q, 0.7, seed + 7) + 0.05 * lump(q, 0.3, seed + 8)).max(0.04) * ends
            });
        }
        for (start, len) in stretches(track, |t| !closed(t) && track.on_street(t)) {
            follow(&mut out, track, start, len, side, 0.3, &paved, None, |_| 0.0, |q, _| (0.075 + 0.05 * lump(q, 3.0, seed) + 0.075 * lump(q, 0.55, seed + 7)).max(0.012));
        }
    }
    let x0 = SHOULDER_WIDTH + 0.12;
    let rail = [(x0 - 0.012, 0.535, 0.0), (x0 - 0.03, 0.54, 0.5), (x0 + 0.045, 0.545, 1.0), (x0 + 0.12, 0.54, 0.5), (x0 + 0.10, 0.535, 0.0)];
    for c in &track.cliffs {
        let metres = c.len * track.length;
        let up = move |s: f32| 0.62 * (1.0 - smoothstep(0.0, 4.0, s.min(metres - s)));
        follow(&mut out, track, c.start, c.len, -c.side, 0.45, &rail, None, up, |q, _| 0.13 + 0.07 * lump(q, 0.7, 631));
    }
    out
}

/// Orange stakes along the open road: in the storm they draw the bend before the road does
fn stakes(track: &Track) -> Vec<Shape> {
    let mut out = vec![];
    let mut s = Shape::default();
    let count = (track.length / 24.0) as usize;
    let (paint, band) = (hex(0xe35f14, LACQUER) * Vec4::new(1.25, 1.1, 1.0, 1.0), hex(0xe8ecf0, LACQUER));
    for k in 0..count {
        let t = k as f32 / count as f32;
        if track.on_street(t) || track.in_tunnel(t) || track.on_bridge(t) {
            continue;
        }
        let f = track.frame(t);
        for side in [1.0f32, -1.0] {
            let foot = track.road_point(t, (track.width() / 2.0 + 1.35) * side) - Vec3::Y * 0.3;
            let lean = f.heading * 0.03 * ((k * 7 % 5) as f32 - 2.0) + f.left * 0.02 * ((k * 3 % 5) as f32 - 2.0);
            let at = |h: f32| foot + Vec3::Y * h + lean * h;
            s.add(&Shape::tube(&[at(0.0), at(1.85)], |_| 0.05, 9).tinted(paint), Transform::IDENTITY);
            s.add(&Shape::tube(&[at(1.42), at(1.62)], |_| 0.054, 9).tinted(band), Transform::IDENTITY);
            s.add(&Shape::sphere(0.068, 8).tinted(WHITE), Transform::from_translation(at(1.87)).with_scale(Vec3::new(1.0, 0.75, 1.0)));
        }
        if s.vertices.len() > 3000 {
            out.push(std::mem::take(&mut s));
        }
    }
    if !s.is_empty() {
        out.push(s);
    }
    out
}

pub fn spawn(commands: &mut Commands, race: &Race, meshes: &mut Assets<Mesh>, material: &Handle<super::materials::BuildingMaterial>) {
    let track = &race.world.track;
    if track.arena {
        return;
    }
    let banks = banks(track, &race.world.terrain);
    info!("winter: {} pieces of bank, {} points", banks.len(), banks.iter().map(|s| s.vertices.len()).sum::<usize>());
    for s in banks {
        let range = VisibilityRange { start_margin: 0.0..0.0, end_margin: 130.0..150.0, use_aabb: true };
        commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone()), range, bevy::light::NotShadowCaster));
    }
    for s in stakes(track).into_iter().chain(portals(track)) {
        commands.spawn((Level, Mesh3d(meshes.add(s.textured())), MeshMaterial3d(material.clone())));
    }
}
