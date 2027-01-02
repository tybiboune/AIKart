//! Tunnels of masonry: upright walls and a round vault of rough stone, carried by arches of dressed blocks,
//! wrought-iron lanterns on the piers, and the daylight at the end.

use super::feet::Perch;
use super::masonry::*;
use super::shape::{Shape, Vertex};
use aikart_sim::noise::{fbm, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::track::{wrap, Frame, Track};
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};

/// Half of the width between the walls, which is also the radius of the vault
pub const RADIUS: f32 = 5.7;
/// Height at which the walls stop and the vault springs
pub const SPRING: f32 = 3.2;
/// Between two arches, in metres
const BAY: f32 = 10.5;

/// How much a place at the foot of the wall is lit by the nearest lantern, `d` metres into the tunnel
pub fn lantern_light(d: f32) -> f32 {
    let away = ((d + BAY / 2.0).rem_euclid(BAY) - BAY / 2.0).abs();
    (-away / 2.6).exp()
}

/// Half of the width of the floor
pub fn foot() -> f32 {
    RADIUS
}

/// Length of the lining from one foot to the other
fn girth() -> f32 {
    2.0 * SPRING + PI * RADIUS
}

/// Point of the lining `u` metres from its left foot, and the direction out of the tunnel there
fn section(u: f32) -> (Vec2, Vec2) {
    if u < SPRING {
        return (Vec2::new(RADIUS, u), Vec2::X);
    }
    let arc = PI * RADIUS;
    if u < SPRING + arc {
        let out = Vec2::from_angle((u - SPRING) / RADIUS);
        return (out * RADIUS + Vec2::Y * SPRING, out);
    }
    (Vec2::new(-RADIUS, (girth() - u).max(0.0)), -Vec2::X)
}

pub struct Tunnel {
    pub stone: Shape,
    /// Places of the lights
    pub lanterns: Vec<Vec3>,
}

/// Top of the wall around a mouth: level over the vault, then stepping down into the slope
fn crest(x: f32) -> f32 {
    SPRING + RADIUS + 1.55 - (x.abs() - 7.8).max(0.0) * 0.62
}

/// Where plants take hold in the joints of a tunnel: place, direction out of the wall, size, sort
pub fn garden(track: &Track, start: f32, long: f32, seed: u32) -> Vec<(Vec3, Vec3, f32, Perch)> {
    let mut rng = Rng::new(seed ^ 0x51f1);
    let mut out = vec![];
    // On the front walls, thicker under the coping and around the ring
    for (d, dir) in [(0.0, -1.0f32), (long, 1.0)] {
        let f = track.frame(wrap(start + d / track.length));
        let ahead = f.heading * dir;
        for _ in 0..330 {
            let x = rng.centered() * 32.0;
            let top = crest(x);
            let hangs = rng.chance(0.38);
            let y = if hangs { top - 0.05 } else { rng.f() * (top - 0.6) };
            let clear = if y < SPRING { x.abs() } else { Vec2::new(x, y - SPRING).length() } - RADIUS;
            if clear < 1.2 || y < 0.2 || fbm(x * 0.23, y * 0.23, seed as i32 + 5, 2) < -0.16 {
                continue;
            }
            // In families, not one by one
            if !hangs && fbm(x * 0.55, y * 0.55, seed as i32 + 21, 2) < 0.02 {
                continue;
            }
            let sort = if hangs { Perch::Moss } else if rng.chance(0.55) { Perch::Fern } else { Perch::Sun };
            let size = if hangs { rng.range(0.7, 1.3) } else { rng.range(0.38, 0.72) };
            out.push((f.pos + f.left * x + Vec3::Y * y + ahead * if hangs { 1.78 } else { 1.6 }, ahead, size, sort));
        }
    }
    // Inside: thick near the daylight, here and there further in where the lamps burn
    let count = (long * 4.2) as usize;
    for k in 0..count {
        let d = long * (k as f32 + rng.f()) / count as f32;
        let light = (-(d.min(long - d)) / 11.0).exp().max(lantern_light(d) * 0.8);
        let family = smoothstep(-0.12, 0.26, fbm(d * 0.33, 4.0, seed as i32 + 33, 2));
        if !rng.chance(family * (0.16 + 0.80 * light)) {
            continue;
        }
        let f = track.frame(wrap(start + d / track.length));
        let up = if rng.chance(0.70) { rng.range(0.30, 1.1) } else { rng.range(1.3, SPRING + 2.6) };
        let (p, n) = section(if rng.chance(0.5) { up } else { girth() - up });
        let sort = if up > 2.4 || rng.chance(0.3) { Perch::Moss } else { Perch::Fern };
        out.push((f.pos + f.left * (p.x - n.x * 0.03) + Vec3::Y * (p.y - n.y * 0.03), -(f.left * n.x + Vec3::Y * n.y), if sort == Perch::Fern { rng.range(0.46, 0.94) } else { rng.range(0.40, 0.80) }, sort));
    }
    out
}

/// A stone laid straight at `d` metres is bent along the road, its curve and its slope: the next one meets it on both walls
fn bend(stone: &mut [Vertex], f: &Frame, d: f32, long: f32, frame: &impl Fn(f32) -> Frame) {
    for v in stone {
        let from = v.pos - f.pos;
        let here = frame((d + from.dot(f.heading)).clamp(0.0, long));
        v.pos = here.pos + here.left * from.dot(f.left) + Vec3::Y * from.y;
    }
}

/// A face drawn on the side of `toward`
fn facing(s: &mut Shape, p: [Vec3; 4], uv: [Vec2; 4], c: Vec4, toward: Vec3) {
    if (p[1] - p[0]).cross(p[2] - p[0]).dot(toward) >= 0.0 {
        s.face(p, uv, c);
    } else {
        s.face([p[3], p[2], p[1], p[0]], [uv[3], uv[2], uv[1], uv[0]], c);
    }
}

/// A six-sided lantern hung from a scrolled bracket. The wall is at z = 0, the tunnel towards +z.
/// Returns where it burns.
fn lamp(s: &mut Shape, t: Transform) -> Vec3 {
    let iron = hex(0x1d1a18, MATT) * Vec4::new(0.34, 0.34, 0.34, 1.0);
    let mut rod = |points: Vec<Vec3>, thick: f32| {
        let path: Vec<Vec3> = points.into_iter().map(|p| t.transform_point(p)).collect();
        s.add(&Shape::tube(&path, |_| thick * t.scale.x, 7).tinted(iron), Transform::IDENTITY);
    };
    let scroll = |c: Vec2, from: f32, to: f32, wide: f32, end: f32| -> Vec<Vec3> {
        (0..=26)
            .map(|k| {
                let f = k as f32 / 26.0;
                let p = c + Vec2::from_angle(from + (to - from) * f) * (wide + (end - wide) * f);
                Vec3::new(0.0, p.y, p.x)
            })
            .collect()
    };
    let hang = 0.60;
    rod(vec![Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.0, 0.36, hang * 0.5), Vec3::new(0.0, 0.36, hang + 0.05)], 0.021);
    // The two scrolls that carry the arm, and the curl at its tip
    rod(scroll(Vec2::new(0.17, 0.17), -PI * 0.95, PI * 1.35, 0.17, 0.035), 0.015);
    rod(scroll(Vec2::new(0.11, -0.16), PI * 0.95, -PI * 1.2, 0.11, 0.025), 0.013);
    rod(scroll(Vec2::new(hang + 0.05, 0.41), -PI * 0.5, PI * 1.2, 0.05, 0.015), 0.012);
    rod(vec![Vec3::new(0.0, 0.36, hang), Vec3::new(0.0, 0.17, hang)], 0.012);
    s.beam(Vec3::new(0.075, 0.86, 0.03), t * at(0.0, 0.08, 0.012), iron);
    let head = t * at(0.0, -0.10, hang);
    let roof = [(0.27, 0.0), (0.27, 0.020), (0.235, 0.030), (0.215, 0.055), (0.17, 0.085), (0.125, 0.165), (0.115, 0.195), (0.10, 0.195), (0.10, 0.0)];
    s.add(&Shape::lathe_y(&roof, 6).tinted(iron), head);
    s.add(&Shape::sphere(0.028, 10).tinted(iron), head * at(0.0, 0.285, 0.0));
    let (hi, lo, top, low) = (0.155, 0.100, 0.10, -0.24);
    let corner = |k: usize, r: f32, y: f32| {
        let a = (k as f32 + 0.5) / 6.0 * TAU;
        Vec3::new(a.cos() * r, y, a.sin() * r)
    };
    for k in 0..6 {
        let p = [corner(k, lo, low), corner(k + 1, lo, low), corner(k + 1, hi, top), corner(k, hi, top)];
        let away = (p[0] + p[1] + p[2] + p[3]) * Vec3::new(1.0, 0.0, 1.0);
        let uv = [Vec2::new(-lo, low) / 2.0, Vec2::new(lo, low) / 2.0, Vec2::new(hi, top) / 2.0, Vec2::new(-hi, top) / 2.0].map(|q| q * 2.0 + Vec2::Y * 0.07);
        facing(s, p.map(|q| head.transform_point(q)), uv, hex(0xffffff, FLAME), head.rotation * away);
        let bar = [corner(k, lo + 0.004, low), corner(k, hi + 0.004, top)].map(|q| head.transform_point(q));
        s.add(&Shape::tube(&bar, |_| 0.0165 * t.scale.x, 5).tinted(iron), Transform::IDENTITY);
    }
    let base = [(-0.35, 0.0), (-0.35, 0.012), (-0.31, 0.022), (-0.285, 0.055), (-0.265, 0.115), (-0.24, 0.115), (-0.24, 0.0)];
    s.add(&Shape::lathe_y(&base, 6).tinted(iron), head);
    s.add(&Shape::sphere(0.022, 8).tinted(iron), head * at(0.0, -0.365, 0.0));
    head.transform_point(Vec3::new(0.0, -0.07, 0.0))
}

/// `start` in turns, `long` in metres
pub fn build(track: &Track, start: f32, long: f32, seed: u32) -> Tunnel {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let half = track.width() / 2.0;
    let frame = |d: f32| track.frame(wrap(start + d / track.length));
    let rubble = hex(0xffffff, STONE) * Vec4::new(0.80, 0.77, 0.73, 1.0);

    // The lining. Its stones stand out of the wall in the shader; here it only loses its perfect evenness
    let mut stations: Vec<f32> = (0..=5).map(|k| SPRING * k as f32 / 5.0).collect();
    stations.extend((1..=34).map(|k| SPRING + PI * RADIUS * k as f32 / 34.0));
    stations.extend((1..=5).map(|k| SPRING + PI * RADIUS + SPRING * k as f32 / 5.0));
    let bays = (long / BAY).round().max(1.0) as usize;
    let along = (long / 0.4).ceil() as usize;
    let mut vault = Shape::default();
    for j in 0..=along {
        let d = long * j as f32 / along as f32;
        let f = frame(d);
        for &u in &stations {
            let (p, out) = section(u);
            let bump = 0.02 + fbm(d * 0.8, u * 0.8, seed as i32, 3).abs() * 0.12;
            let p = p - out * bump;
            // (along the tunnel the shader counts in bays of exactly BAY metres: that is how it knows where the lanterns hang)
            // Damp and green at the foot, black with soot at the crown
            let high = u.min(girth() - u);
            let green = smoothstep(1.5, 0.1, high + fbm(d * 0.45, u * 0.3, seed as i32 + 9, 2) * 1.6);
            let soot = smoothstep(0.55, 1.0, out.y);
            // The light is lost in the corners: along the arches and at the foot of the wall
            let arch = long * (d / long * bays as f32).round() / bays as f32;
            let corner = smoothstep(0.45, 1.5, (d - arch).abs()) * (0.45 + 0.55 * smoothstep(0.0, 0.9, high));
            // Soot everywhere but around the lanterns, where the stone is kept clean: night between two pools of light
            let lantern = Vec2::new((d - arch + 0.75) / 2.7, (high - SPRING - 0.1) / 2.6).length_squared();
            let pool = 0.06 + 1.30 * (-lantern * 1.15).exp();
            // The smoke of every lantern has blackened the vault above it
            let plume = (-((d - arch + 0.85) / (0.35 + 0.16 * (high - SPRING).max(0.0))).powi(2)).exp() * smoothstep(SPRING + 1.3, SPRING + 2.4, high) * smoothstep(SPRING + 6.5, SPRING + 3.5, high);
            let near_day = (-d.min(long - d) / 5.0).exp();
            let corner = corner * pool.max(near_day);
            let tint = Vec3::new(0.80, 0.80, 0.82).lerp(Vec3::new(0.46, 0.56, 0.30), green * 0.75) * (1.0 - 0.30 * soot) * (1.0 - 0.62 * plume) * (0.24 + 0.76 * corner);
            vault.vertex(f.pos + f.left * p.x + Vec3::Y * p.y, -(f.left * out.x + Vec3::Y * out.y), Vec2::new(d / long * bays as f32 * BAY, u), tint.extend(VAULT));
        }
    }
    let row = stations.len() as u32;
    for j in 0..along as u32 {
        for i in 0..row - 1 {
            let k = j * row + i;
            vault.quad(k, k + 1, k + row + 1, k + row);
        }
    }
    let inward = {
        let (v, t) = (&vault.vertices, &vault.indices);
        let (a, b, c) = (v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]);
        (b.pos - a.pos).cross(c.pos - a.pos).dot(a.normal) > 0.0
    };
    let normals: Vec<Vec3> = vault.vertices.iter().map(|v| v.normal).collect();
    let mut vault = if inward { vault } else { vault.flipped() };
    vault.vertices.iter_mut().zip(normals).for_each(|(v, n)| v.normal = n);
    s.add(&vault, Transform::IDENTITY);

    // Ground between the kerb and the wall
    // It comes out under the portals, down to the grass
    let (from, over) = (-2.6, long + 5.2);
    let steps = (over / 1.5).ceil() as usize;
    let earth = hex(0xa39a90, PAVING);
    for side in [1.0f32, -1.0] {
        for k in 0..steps {
            let (a, b) = (from + over * k as f32 / steps as f32, from + over * (k + 1) as f32 / steps as f32);
            let p = |d: f32, x: f32, y: f32| {
                let f = frame(d);
                f.pos + f.left * x * side + Vec3::Y * y
            };
            let far = foot() + 0.1;
            // No snow falls in here, a little is blown in: the material reads how deep it lies, counted below -1000
            let under = |d: f32| -1000.0 - d.min(long - d);
            facing(
                &mut s,
                [p(a, half - 0.03, 0.0), p(b, half - 0.03, 0.0), p(b, far, 0.16), p(a, far, 0.16)],
                [Vec2::new(0.0, under(a)), Vec2::new(0.0, under(b)), Vec2::new(far - half, under(b)), Vec2::new(far - half, under(a))],
                earth,
                Vec3::Y,
            );
        }
        // Where it ends, a step of cut stone closes it down to the grass
        for (d, out) in [(from, -1.0f32), (from + over, 1.0)] {
            let f = frame(d);
            let (near, far) = (half - 0.03, foot() + 0.1);
            let wide = far - near;
            let turn = Quat::from_mat3(&Mat3::from_cols(f.left, f.heading.cross(f.left), f.heading));
            s.block(Vec3::new(wide, 1.3, 0.34), Transform::from_translation(f.pos + f.left * side * (near + wide / 2.0) + Vec3::Y * -0.53 + f.heading * out * 0.12).with_rotation(turn), hex(0xb9aea0, DRESSED));
        }
    }

    // Arches: plinth, upright pier, then the wedges of the arch, of one pale stone hardly varied
    let mut lanterns = vec![];
    // Inside, a grey stone: under the lanterns a yellow one would turn to mustard
    let grey = |rng: &mut Rng| hex(*rng.pick(&[0x918b8c_u32, 0x878284, 0x9a9391]), DRESSED) * Vec4::splat(rng.range(0.84, 1.06)).with_w(1.0);
    let dressed = |rng: &mut Rng| hex(*rng.pick(&[0xcdc0ad_u32, 0xc6b9a6, 0xd3c7b5]), DRESSED) * Vec4::splat(rng.range(0.93, 1.07)).with_w(1.0);
    // One block: `out` points out of the tunnel, `inner` is the distance of its visible face from the axis
    let set = |s: &mut Shape, f: &aikart_sim::track::Frame, centre: Vec2, out: Vec2, size: Vec3, push: f32, c: Vec4| {
        let normal = f.left * out.x + Vec3::Y * out.y;
        let rotation = Quat::from_mat3(&Mat3::from_cols(normal, f.heading.cross(normal), f.heading));
        let first = s.vertices.len();
        s.block(size, Transform::from_translation(f.pos + f.left * centre.x + Vec3::Y * centre.y + f.heading * push).with_rotation(rotation), c);
        // Only the stones of the portals (pushed out) lie under the sky: no snow settles on the others
        if push == 0.0 {
            s.vertices[first..].iter_mut().for_each(|v| v.uv.y -= 1020.0);
        }
    };
    const JOINT: f32 = 0.022;
    for k in 0..=bays {
        let edge = k == 0 || k == bays;
        let d = (long * k as f32 / bays as f32).clamp(0.55, long - 0.55);
        let f = frame(d);
        let (thick, wide) = (0.62, 1.05);
        let proud = 0.34;
        for side in [1.0f32, -1.0] {
            let out = Vec2::new(side, 0.0);
            let at = |y: f32, thick: f32, proud: f32| Vec2::new(side * (RADIUS - proud + thick / 2.0), y);
            set(&mut s, &f, at(0.25, 0.8, proud + 0.12), out, Vec3::new(0.8, 0.90, wide + 0.26), 0.0, grey(&mut rng));
            let courses = 3;
            let tall = (SPRING - 0.70) / courses as f32;
            for i in 0..courses {
                set(&mut s, &f, at(0.70 + tall * (i as f32 + 0.5), thick, proud), out, Vec3::new(thick, tall - JOINT, wide), 0.0, grey(&mut rng));
            }
        }
        let wedges = 17;
        for i in 0..wedges {
            let out = Vec2::from_angle(PI * (i as f32 + 0.5) / wedges as f32);
            // Cut on the inner face: the outer one is hidden in the vault
            let tall = 2.0 * (RADIUS - proud) * (PI / wedges as f32 / 2.0).tan();
            let centre = out * (RADIUS - proud + thick / 2.0) + Vec2::Y * SPRING;
            set(&mut s, &f, centre, out, Vec3::new(thick, tall - JOINT * 0.4, wide), 0.0, grey(&mut rng));
        }
        if edge && long > 30.0 {
            continue;
        }
        for side in [1.0f32, -1.0] {
            let place = f.pos + Vec3::Y * (SPRING + 0.25) + f.left * side * (RADIUS - proud - 0.01);
            let look = Transform::from_translation(place).looking_to(f.left * side, Vec3::Y).with_scale(Vec3::splat(1.45));
            // The light is set a little before the pier, on the side of those who arrive: its face shows
            lanterns.push(lamp(&mut s, look) - f.left * side * 0.50 - f.heading * 0.85);
        }
    }

    // A course of large worn blocks along the foot of the walls, stained by the spray, and the cable that feeds the lanterns
    for side in [1.0f32, -1.0] {
        let mut d = 0.9;
        while d < long - 1.2 {
            let len = rng.range(0.75, 1.55).min(long - 0.6 - d);
            let f = frame(d + len / 2.0);
            let tall = rng.range(0.60, 0.64);
            let first = s.vertices.len();
            let dirt = rng.range(0.52, 0.80);
            let out = Vec2::new(side, 0.0);
            set(&mut s, &f, Vec2::new(side * (RADIUS + 0.10 - rng.range(0.0, 0.05)), 0.12 + tall / 2.0), out, Vec3::new(0.62, tall, len - JOINT), 0.0, grey(&mut rng) * Vec4::new(dirt, dirt * 1.01, dirt * 0.94, 1.0));
            // The course follows the slope of the road: each block is cut askew, its top in line with its neighbours
            bend(&mut s.vertices[first..], &f, d + len / 2.0, long, &frame);
            d += len;
        }
        // The string course on which the vault of cut stones rests
        let (p, out) = section(SPRING + 1.05);
        let count = (long / 1.25).round().max(1.0) as usize;
        for k in 0..count {
            let len = long / count as f32;
            let d = len * (k as f32 + 0.5);
            let f = frame(d);
            let first = s.vertices.len();
            set(&mut s, &f, Vec2::new(side * (p.x - out.x * 0.02), p.y - out.y * 0.02), Vec2::new(side * out.x, out.y), Vec3::new(0.34, 0.21, len - 0.012), 0.0, grey(&mut rng));
            // It runs in one line: each stone follows the bend and the slope of the road
            bend(&mut s.vertices[first..], &f, d, long, &frame);
        }
        let count = (long / 1.1) as usize;
        let cable: Vec<Vec3> = (0..=count)
            .map(|k| {
                let d = 0.6 + (long - 1.2) * k as f32 / count as f32;
                let f = frame(d);
                let sag = 0.10 * (d / BAY * 2.0 * PI).cos();
                f.pos + f.left * side * (RADIUS - 0.17) + Vec3::Y * (SPRING - 0.16 + sag)
            })
            .collect();
        s.add(&Shape::tube(&cable, |_| 0.024, 6).tinted(hex(0x1a1816, LACQUER)), Transform::IDENTITY);
    }

    // Portals: quoins and a ring of long stones round the mouth, in a wall of rubble under a coping
    for (d, dir) in [(0.0, -1.0f32), (long, 1.0)] {
        let f = frame(d);
        let ahead = f.heading * dir;
        let to = |x: f32, y: f32, out: f32| f.pos + f.left * x + Vec3::Y * y + ahead * out;
        let push = 0.85 * dir;
        let lip = 0.30;
        for side in [1.0f32, -1.0] {
            let courses = 5;
            let tall = (SPRING + 0.3) / courses as f32;
            // Where the road goes down the masonry must still reach the ground
            set(&mut s, &f, Vec2::new(side * (RADIUS - lip + 0.78), -1.5), Vec2::new(side, 0.0), Vec3::new(1.56, 2.4, 2.16), push, dressed(&mut rng) * Vec4::new(0.72, 0.74, 0.66, 1.0));
            for i in 0..courses {
                let deep = if i == 0 { 1.5 } else if i % 2 == 0 { 1.22 } else { 0.92 };
                let centre = Vec2::new(side * (RADIUS - lip + deep / 2.0), -0.3 + tall * (i as f32 + 0.5));
                set(&mut s, &f, centre, Vec2::new(side, 0.0), Vec3::new(deep, tall - JOINT, if i == 0 { 2.1 } else { 1.9 }), push, dressed(&mut rng));
            }
        }
        let ring = 21;
        for i in 0..ring {
            let out = Vec2::from_angle(PI * (i as f32 + 0.5) / ring as f32);
            let key = i == ring / 2;
            let deep = if key { 1.35 } else { 0.98 };
            let tall = 2.0 * (RADIUS - lip + 0.45) * (PI / ring as f32 / 2.0).tan();
            let centre = out * (RADIUS - lip + deep / 2.0) + Vec2::Y * SPRING;
            set(&mut s, &f, centre, out, Vec3::new(deep, tall - JOINT * 0.4, if key { 2.15 } else { 1.9 }), push, dressed(&mut rng));
        }
        // The wall: from the mouth out to its top, which steps down on both sides into the slope
        let mouth = |x: f32| SPRING + (RADIUS * RADIUS - x * x).max(0.0).sqrt();
        let wide = 25.0f32;
        let mut xs: Vec<f32> = (0..=44).map(|k| -RADIUS + 2.0 * RADIUS * k as f32 / 44.0).collect();
        xs.extend((1..=38).flat_map(|k| { let x = RADIUS + (wide - RADIUS) * k as f32 / 38.0; [x, -x] }));
        xs.sort_by(f32::total_cmp);
        for pair in xs.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let over = (a + b).abs() * 0.5 < RADIUS;
            let (la, lb) = if over { (mouth(a), mouth(b)) } else { (-15.0, -15.0) };
            // In rows, so that the wall can age: black runs under the coping, green at the foot, paler repairs
            let rows = if over { 5 } else { 16 };
            let tone = |x: f32, y: f32| {
                let under = crest(x) - y;
                let runs = smoothstep(3.6, 0.0, under) * smoothstep(-0.10, 0.22, fbm(x * 0.75, y * 0.07, seed as i32 + 31, 3));
                let green = smoothstep(2.4, 0.0, y + fbm(x * 0.4, y * 0.3, seed as i32 + 37, 2) * 2.2);
                let worn = fbm(x * 0.16, y * 0.20, seed as i32 + 41, 3);
                let c = rubble.truncate() * (1.0 + worn * 0.55) * Vec3::new(1.0, 1.0 - worn.max(0.0) * 0.10, 1.0 - worn.max(0.0) * 0.28);
                (c * (1.0 - 0.52 * runs)).lerp(Vec3::new(0.30, 0.35, 0.18), green * 0.62).extend(STONE)
            };
            for r in 0..rows {
                let (f, g) = (r as f32 / rows as f32, (r + 1) as f32 / rows as f32);
                // The deep foot is one long panel: nobody sees it
                let level = |low: f32, x: f32, f: f32| if over { low + (crest(x) - low) * f } else if f == 0.0 { low } else { -3.0 + (crest(x) + 3.0) * (f - 1.0 / rows as f32) / (1.0 - 1.0 / rows as f32) };
                let p = [Vec2::new(a, level(la, a, f)), Vec2::new(b, level(lb, b, f)), Vec2::new(b, level(lb, b, g)), Vec2::new(a, level(la, a, g))];
                let first = s.vertices.len();
                facing(&mut s, p.map(|q| to(q.x, q.y, 1.6)), p.map(|q| q + Vec2::Y * 17.0), rubble, ahead);
                for v in &mut s.vertices[first..] {
                    v.color = tone(v.uv.x, v.uv.y - 17.0);
                }
            }
            // Behind the coping the wall is as thick as the mound needs
            facing(&mut s, [to(a, crest(a), 1.6), to(b, crest(b), 1.6), to(b, crest(b), -1.8), to(a, crest(a), -1.8)], [Vec2::new(a, 20.0), Vec2::new(b, 20.0), Vec2::new(b, 23.4), Vec2::new(a, 23.4)], rubble, Vec3::Y);
        }
        // Buttresses with a sloping cap, and ivy that has taken one side of the wall
        for (x, strong) in [(-8.7f32, 1.0f32), (8.7, 1.0), (-15.5, 0.8), (15.5, 0.8)] {
            let top = crest(x) - 0.9;
            let mut y = -4.0;
            let mut k = 0;
            while y < top - 0.2 {
                let tall = rng.range(0.52, 0.70);
                let deep = (0.95 - 0.045 * (y + 4.0)).max(0.42) * strong;
                let long_ = if k % 2 == 0 { 1.45 } else { 1.18 };
                let turn = Quat::from_mat3(&Mat3::from_cols(Vec3::Y.cross(ahead), Vec3::Y, ahead));
                let grime = 0.72 + 0.28 * smoothstep(0.0, 4.0, y);
                s.block(Vec3::new(long_, tall - JOINT, deep + 0.4), Transform::from_translation(to(x, y + tall / 2.0, 1.6 + deep / 2.0 - 0.2)).with_rotation(turn), dressed(&mut rng) * Vec4::new(grime, grime, grime * 0.94, 1.0));
                y += tall;
                k += 1;
            }
            let turn = Quat::from_mat3(&Mat3::from_cols(Vec3::Y.cross(ahead), Vec3::Y, ahead)) * Quat::from_rotation_x(0.55);
            s.block(Vec3::new(1.62, 0.22, 1.15 * strong), Transform::from_translation(to(x, y + 0.10, 1.75)).with_rotation(turn), dressed(&mut rng));
        }
        let grown = if rng.chance(0.5) { 1.0f32 } else { -1.0 };
        for (x, spread) in [(grown * 11.6, 3.4f32), (-grown * 7.9, 0.9), (grown * 17.0, 2.2)] {
            let turn = Quat::from_mat3(&Mat3::from_cols(Vec3::Y.cross(ahead), Vec3::Y, ahead));
            let low = -1.2;
            // It is cut back from the mouth
            let axis = -x * f.left.dot(Vec3::Y.cross(ahead));
            let kept: Vec<Opening> = (0..10)
                .map(|k| {
                    let y = (SPRING + RADIUS + 0.9) * k as f32 / 10.0;
                    let r = RADIUS + 0.9;
                    let half = if y < SPRING { r } else { (r * r - (y - SPRING).powi(2)).max(0.0).sqrt() };
                    Opening { x: axis - half, y: y - low, w: 2.0 * half, h: (SPRING + RADIUS + 0.9) / 10.0 }
                })
                .collect();
            super::street::ivy(&mut s, &mut rng, Transform::from_translation(to(x, low, 1.62)).with_rotation(turn), 0.0, spread, crest(x) - low + 0.1, &kept, true);
        }
        let mut x = -wide;
        while x < wide - 0.1 {
            let len = rng.range(0.9, 1.5).min(wide - x);
            let (a, b) = (to(x, crest(x) + 0.14, 0.95), to(x + len, crest(x + len) + 0.14, 0.95));
            let run = b - a;
            let rotation = Quat::from_mat3(&Mat3::from_cols(run.normalize(), ahead.cross(run.normalize()), ahead));
            s.block(Vec3::new(run.length() - 0.02, 0.32, 1.75), Transform::from_translation((a + b) / 2.0).with_rotation(rotation), dressed(&mut rng));
            x += len;
        }
    }
    Tunnel { stone: s, lanterns }
}
