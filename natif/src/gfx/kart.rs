//! The four vehicles and their drivers, modelled in code, one mesh per finish and per moving part.

use super::shape::Shape;
use super::Library;
use crate::game::{Level, Race, View};
use aikart_sim::noise::{lerp, smoothstep};
use aikart_sim::vehicle::VehicleKind;
use aikart_sim::world::STEP;
use bevy::material::OpaqueRendererMethod;
use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Finish {
    /// Lacquered bodywork, coloured by the vertices
    Paint,
    /// Matt plastic, fabric, helmets' trims: coloured by the vertices
    Matt,
    Metal,
    Rubber,
    Glass,
    Headlamp,
    Brake,
    /// The heart of a rear lamp
    Ember,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Bone {
    Body,
    Head,
    Steering,
    Tyre(usize),
}

struct Wheel {
    at: Vec3,
    radius: f32,
    width: f32,
    camber: f32,
    front: bool,
}
struct Model {
    parts: HashMap<(Finish, Bone), Shape>,
    wheels: Vec<Wheel>,
    head: Vec3,
    steering: (Vec3, f32),
    lamps: Vec<Vec3>,
    tails: Vec<Vec3>,
    exhausts: Vec<Vec3>,
    /// Places of the stickers, flat on the bodywork, and their size
    decals: Vec<(Transform, Vec2)>,
}

fn rgb(c: u32) -> Vec4 {
    let l = Color::srgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8).to_linear();
    Vec4::new(l.red, l.green, l.blue, 1.0)
}
fn grey(v: f32) -> Vec4 {
    Vec4::new(v, v, v, 1.0)
}
const BLACK: Vec4 = Vec4::new(0.032, 0.031, 0.032, 1.0);
/// Cloth of the racing suits: a deep grey, that keeps its folds in the shade
const SUIT: Vec4 = Vec4::new(0.125, 0.128, 0.142, 1.0);
const CARBON: Vec4 = Vec4::new(0.03, 0.031, 0.034, 1.0);
const WHITE: Vec4 = Vec4::new(0.82, 0.82, 0.80, 1.0);

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}
fn block(size: (f32, f32, f32), radius: f32) -> Shape {
    Shape::rounded_box(v(size.0, size.1, size.2), radius)
}
/// A smooth curve through a few points
fn curve(points: &[Vec3], per: usize) -> Vec<Vec3> {
    let n = points.len();
    let p = |i: isize| points[i.clamp(0, n as isize - 1) as usize];
    let mut out = vec![];
    for i in 0..n as isize - 1 {
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (a, b, c, d) = (p(i - 1), p(i), p(i + 1), p(i + 2));
            out.push(
                0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t),
            );
        }
    }
    out.push(points[n - 1]);
    out
}
fn pipe(points: &[Vec3], radius: f32) -> Shape {
    Shape::tube(&curve(points, 6), |_| radius, 12)
}

impl Model {
    fn new(head: Vec3, steering: (Vec3, f32)) -> Self {
        Self { parts: HashMap::new(), wheels: vec![], head, steering, lamps: vec![], tails: vec![], exhausts: vec![], decals: vec![] }
    }
    fn put(&mut self, finish: Finish, bone: Bone, shape: Shape, color: Vec4) {
        self.lay(finish, bone, shape.tinted(color));
    }
    /// A part whose colours are already on its vertices
    fn lay(&mut self, finish: Finish, bone: Bone, mut shape: Shape) {
        if finish == Finish::Paint && bone == Bone::Body {
            // Dust and rubber cling to the lower bodywork, in splashes; what looks at the ground stays in its shade
            for p in &mut shape.vertices {
                let splash = 0.55 + 0.9 * aikart_sim::noise::fbm(p.pos.x * 9.0 + p.pos.y * 5.0, p.pos.z * 7.0, 77, 3);
                let dirt = (smoothstep(0.56, 0.20, p.pos.y) * splash * 0.62).clamp(0.0, 0.7);
                let shade = lerp(0.62, 1.0, smoothstep(-0.7, 0.15, p.normal.normalize_or(Vec3::Y).y));
                let c = p.color.truncate().lerp(Vec3::new(0.105, 0.085, 0.065), dirt) * shade;
                // The shader reads there how clean the lacquer is
                p.color = c.extend(1.0 - dirt * 1.3);
            }
        }
        self.parts.entry((finish, bone)).or_default().add(&shape, Transform::IDENTITY);
    }
    fn body(&mut self, finish: Finish, shape: Shape, color: Vec4) {
        self.put(finish, Bone::Body, shape, color);
    }
    /// The same part on both sides
    fn pair(&mut self, finish: Finish, shape: Shape, color: Vec4) {
        self.put(finish, Bone::Body, shape.mirrored(), color);
    }

    /// Stripes follow the bodywork: they are painted where the vertices are, cut along the panel lines
    fn stripes(&mut self, half: f32, gap: f32, color: Vec4) {
        if let Some(paint) = self.parts.get_mut(&(Finish::Paint, Bone::Body)) {
            for x in [half, -half, gap, -gap] {
                paint.cut(x);
            }
            for t in 0..paint.indices.len() / 3 {
                let corners = [0, 1, 2].map(|k| paint.vertices[paint.indices[t * 3 + k] as usize]);
                let x = ((corners[0].pos.x + corners[1].pos.x + corners[2].pos.x) / 3.0).abs();
                if x < half && x > gap && corners.iter().map(|c| c.normal.y).sum::<f32>() > 1.05 && (corners[0].pos.z > -1.3 || corners[0].pos.y < 1.0) {
                    // Corners of its own: the edge of the stripe stays as clean as tape
                    for (k, c) in corners.into_iter().enumerate() {
                        paint.indices[t * 3 + k] = paint.vertex(c.pos, c.normal, c.uv, color);
                    }
                }
            }
        }
    }

    fn wheel(&mut self, x: f32, z: f32, radius: f32, width: f32, camber: f32, knobbly: bool) {
        for side in [1.0f32, -1.0] {
            let i = self.wheels.len();
            let bone = Bone::Tyre(i);
            self.wheels.push(Wheel { at: v(side * x, radius, z), radius, width, camber: camber * side, front: z > 0.0 });
            let (tyre, rim, metal, dark) = wheel_shapes(radius, width, knobbly);
            let face = Transform::from_scale(v(side, 1.0, 1.0));
            // The grooves and the cuts are already drawn in darker tones: the rubber is laid under them, not over
            let mut tyre = tyre.moved(face);
            tyre.vertices.iter_mut().for_each(|p| p.color *= Vec4::new(0.070, 0.068, 0.066, 1.0));
            self.lay(Finish::Rubber, bone, tyre);
            // The painted band on the sidewall, broken like a worn stencil
            if !knobbly {
                let rim = radius * 0.64;
                let at = |f: f32| rim + (radius - rim) * f;
                let h = width / 2.0;
                let mut band = Shape::default();
                for k in 0..3 {
                    let arc: Vec<Vec<Vec3>> = [(0.985, 0.24), (0.999, 0.33), (1.003, 0.42)]
                        .iter()
                        .map(|&(x, f)| {
                            (0..=14)
                                .map(|i| {
                                    let a = (k as f32 + i as f32 / 14.0 * 0.80) / 3.0 * TAU;
                                    v(h * x, at(f) * a.cos(), at(f) * a.sin())
                                })
                                .collect()
                        })
                        .collect();
                    let one = Shape::grid(&arc, false).smooth(1.0);
                    band.add(&one.clone().flipped(), Transform::IDENTITY);
                    band.add(&one, Transform::IDENTITY);
                }
                band.vertices.iter_mut().for_each(|p| p.normal = Vec3::X);
                self.put(Finish::Matt, bone, band.moved(face), Vec4::new(0.80, 0.56, 0.08, 1.0));
            }
            self.put(Finish::Metal, bone, rim.moved(face), grey(0.72));
            self.put(Finish::Metal, bone, metal.moved(face), Vec4::new(0.55, 0.40, 0.12, 1.0));
            self.put(Finish::Matt, bone, dark.moved(face), CARBON);
        }
    }

    /// Seat, column, wheel and driver. `at`: hip point; `size`: scale of the driver
    fn driver(&mut self, at: Vec3, size: f32, suit: Vec4, accent: Vec4) {
        let place = Transform::from_translation(at).with_scale(Vec3::splat(size));
        let put = |m: &mut Self, f: Finish, s: Shape, c: Vec4| m.put(f, Bone::Body, s.moved(place), c);
        // Bucket seat: a shell that wraps the back, and stops under the shoulder blades: from behind, one sees someone drive
        const TALL: f32 = 0.52;
        let shell: Vec<Vec<Vec3>> = (0..=10)
            .map(|j| {
                let f = j as f32 / 10.0;
                let (y, z) = (f * TALL - 0.08, -0.16 - f * 0.17 - (f * PI).sin() * 0.03);
                (0..=12)
                    .map(|i| {
                        let a = (i as f32 / 12.0 - 0.5) * 2.5;
                        v(a.sin() * (0.33 - f * 0.05), y, z + (1.0 - a.cos()) * 0.34 * (1.0 - f * 0.45))
                    })
                    .collect()
            })
            .collect();
        // Piping sewn along its edge
        let mut hem: Vec<Vec3> = shell.iter().map(|row| row[0]).collect();
        hem.extend(shell[10].iter().skip(1).copied());
        hem.extend(shell.iter().rev().skip(1).map(|row| row[12]));
        put(self, Finish::Matt, Shape::tube(&hem, |_| 0.013, 8), grey(0.09));
        let shell = Shape::grid(&shell, false).smooth(1.2);
        let mut back = shell.clone().flipped();
        back.vertices.iter_mut().for_each(|p| p.normal = -p.normal);
        put(self, Finish::Matt, shell, grey(0.045));
        put(self, Finish::Matt, back, CARBON);
        put(self, Finish::Matt, block((0.56, 0.14, 0.52), 0.06).at(0.0, -0.08, 0.05), grey(0.04));
        // Quilted padding on its back, where the eye of the follower falls
        for (f, wide, high) in [(0.30f32, 0.50, 0.17), (0.63, 0.48, 0.17), (0.92, 0.43, 0.13)] {
            for s in [-1.0f32, 1.0] {
                let pad = block((wide * 0.5 - 0.006, high - 0.008, 0.07), 0.032);
                let at = Transform::from_xyz(s * wide * 0.25, f * TALL - 0.08, -0.20 - f * 0.17 - (f * PI).sin() * 0.03).with_rotation(Quat::from_rotation_x(-0.30));
                put(self, Finish::Matt, pad.moved(at), grey(0.115));
            }
        }
        // The suit of the one the camera follows is black: in the colour of the body he melted into the wing
        let yoked = if suit == SUIT { grey(0.040) } else { accent };
        // Torso: from the hips to the shoulders, chest slightly forward
        let torso = Shape::loft(
            &[(-0.02, 0.17, -0.12, 0.13, 2.4), (0.12, 0.19, -0.13, 0.14, 2.5), (0.3, 0.215, -0.13, 0.16, 2.6), (0.44, 0.235, -0.12, 0.14, 2.5), (0.52, 0.17, -0.09, 0.1, 2.2), (0.57, 0.08, -0.07, 0.07, 2.0)],
            24,
        )
        .moved(Transform::from_xyz(0.0, 0.0, -0.14).with_rotation(Quat::from_rotation_x(-FRAC_PI_2 - 0.26)));
        let mut torso = torso;
        for p in &mut torso.vertices {
            // Panels of another cloth on the flanks
            let flank = smoothstep(0.62, 0.80, p.normal.normalize_or(Vec3::Z).x.abs());
            p.color = suit.lerp(accent, flank * 0.9);
            // The yoke between the shoulders has the colour of the vehicle, over a white line
            if p.normal.y < 0.2 || p.pos.z < -0.2 {
                let (yoke, line) = (smoothstep(0.415, 0.425, p.pos.y), smoothstep(0.395, 0.403, p.pos.y) * smoothstep(0.425, 0.417, p.pos.y));
                p.color = p.color.lerp(yoked, yoke).lerp(WHITE, line * 0.9);
            }
        }
        self.lay(Finish::Matt, Bone::Body, torso.moved(place));
        put(self, Finish::Matt, pipe(&[v(0.0, 0.50, -0.165), v(0.0, 0.36, -0.065), v(0.0, 0.20, -0.012), v(0.0, 0.10, 0.0)], 0.0055), grey(0.45));
        put(self, Finish::Matt, block((0.115, 0.050, 0.008), 0.004).moved(Transform::from_xyz(0.075, 0.405, -0.083).with_rotation(Quat::from_rotation_x(-0.34))), WHITE);
        put(self, Finish::Matt, block((0.088, 0.016, 0.010), 0.003).moved(Transform::from_xyz(0.075, 0.405, -0.081).with_rotation(Quat::from_rotation_x(-0.34))), accent);
        // Harness
        for s in [-1.0, 1.0] {
            let belt = [v(s * 0.13, 0.55, -0.24), v(s * 0.12, 0.42, -0.105), v(s * 0.08, 0.22, -0.04), v(0.0, 0.06, 0.0)];
            put(self, Finish::Matt, pipe(&belt, 0.021), grey(0.16));
            put(self, Finish::Metal, block((0.050, 0.034, 0.014), 0.005).moved(Transform::from_xyz(s * 0.112, 0.345, -0.063).with_rotation(Quat::from_rotation_x(-0.34))), grey(0.8));
        }
        // Legs, going under the dash
        for s in [-1.0, 1.0] {
            let leg = [v(s * 0.1, 0.02, -0.02), v(s * 0.15, 0.17, 0.34), v(s * 0.13, 0.04, 0.72)];
            // Folds of the cloth at the hip and behind the knee
            let fold = |f: f32| 1.0 + 0.05 * (f * 40.0).sin() * (-((f - 0.45) * 7.0).powi(2)).exp() + 0.04 * (f * 46.0).sin() * (-(f * 6.0).powi(2)).exp();
            self.lay(Finish::Matt, Bone::Body, striped(Shape::tube(&curve(&leg, 20), |f| (0.095 - f * 0.03) * fold(f), 40), v(s * 0.97, 0.22, 0.0), suit, accent).moved(place));
            // Knee pad, boot
            put(self, Finish::Matt, Shape::sphere(0.062, 16).moved(Transform::from_xyz(s * 0.15, 0.195, 0.35).with_scale(v(1.0, 0.75, 1.25))), CARBON);
            put(self, Finish::Matt, block((0.1, 0.13, 0.24), 0.045).moved(Transform::from_xyz(s * 0.13, 0.03, 0.78).with_rotation(Quat::from_rotation_x(-0.5))), BLACK);
        }
        // Collar, and the padded shoulders
        put(self, Finish::Matt, Shape::lathe_y(&[(-0.02, 0.150), (0.03, 0.142), (0.065, 0.124), (0.085, 0.100), (0.09, 0.07)], 24).smooth(0.8).moved(Transform::from_xyz(0.0, 0.53, -0.245)), grey(0.06));
        for s in [-1.0, 1.0] {
            // The strap of the shoulder, and the piping along the yoke
            put(self, Finish::Matt, pipe(&[v(s * 0.085, 0.545, -0.275), v(s * 0.15, 0.575, -0.262), v(s * 0.225, 0.560, -0.250)], 0.015), if suit == SUIT { grey(0.30) } else { accent });
        }
        // Arms to the steering wheel
        let hub = (self.steering.0 - at) / size;
        for s in [-1.0, 1.0] {
            let hand = hub + v(s * 0.165, 0.02, -0.01);
            // The sleeve is sewn on well inside the chest: the shoulder is one round slope from the neck to the arm
            let arm = [v(s * 0.06, 0.475, -0.235), v(s * 0.265, 0.450, -0.225), v(s * 0.400, 0.285, -0.06), hand + v(s * 0.02, -0.02, -0.08)];
            // A shoulder, an elbow and a forearm, rather than one tube; the cloth creases on both sides of the elbow
            let limb = |f: f32| lerp(0.106, 0.050, f.powf(0.9)) + 0.006 * (-((f - 0.74) * 6.0).powi(2)).exp() - 0.005 * (-((f - 0.56) * 9.0).powi(2)).exp();
            let fold = |f: f32| 1.0 + 0.06 * (f * 52.0).sin() * (-((f - 0.60) * 5.5).powi(2)).exp() + 0.035 * (f * 70.0).sin() * (-((f - 0.92) * 9.0).powi(2)).exp();
            self.lay(Finish::Matt, Bone::Body, striped(Shape::tube(&curve(&arm, 18), |f| limb(f) * fold(f), 44), v(s * 0.80, 0.60, 0.0), suit, if suit == SUIT { grey(0.22) } else { accent }).moved(place));
            // Glove: cuff, back of the hand, fingers and thumb closed on the rim
            let along = Quat::from_rotation_x(-self.steering.1) * Vec3::Z;
            let over = along.cross(Vec3::X).normalize();
            let wrist = (hand - arm[2]).normalize();
            put(self, Finish::Matt, Shape::tube(&[hand - wrist * 0.125, hand - wrist * 0.06], |f| 0.054 - f * 0.008, 14), WHITE);
            put(self, Finish::Matt, Shape::sphere(0.044, 16).moved(Transform::from_translation(hand - wrist * 0.035 + over * 0.012).with_scale(v(0.85, 0.85, 1.25))), accent);
            for k in 0..4 {
                let c = hand + along * (k as f32 - 1.5) * 0.024 + v(-s * 0.004, 0.0, 0.0);
                let bent: Vec<Vec3> = (0..=6).map(|j| { let a = -0.5 + j as f32 / 6.0 * 3.9; c + (Vec3::X * s * a.cos() + over * a.sin()) * 0.032 }).collect();
                put(self, Finish::Matt, Shape::tube(&bent, |f| 0.0135 - f * 0.003, 8), accent);
            }
            put(self, Finish::Matt, Shape::tube(&[hand - along * 0.03 - v(s * 0.02, 0.0, 0.0), hand + along * 0.012 - v(s * 0.04, 0.0, 0.0)], |_| 0.0145, 8), accent);
        }
        // Steering wheel, around its own axis
        let bone = Bone::Steering;
        self.put(Finish::Matt, bone, Shape::torus(0.165 * size, 0.019 * size, 36, 10), BLACK);
        self.put(Finish::Matt, bone, block((0.3 * size, 0.018, 0.05 * size), 0.008), CARBON);
        self.put(Finish::Matt, bone, block((0.05 * size, 0.018, 0.17 * size), 0.008).at(0.0, 0.0, -0.08 * size), CARBON);
        self.put(Finish::Metal, bone, Shape::lathe_y(&[(-0.02, 0.0), (-0.02, 0.035), (0.02, 0.035), (0.02, 0.0)], 18).smooth(0.6), grey(0.5));
        let tilt = Quat::from_rotation_x(-self.steering.1);
        let foot = self.steering.0 + tilt * v(0.0, -0.45, 0.0);
        self.body(Finish::Metal, Shape::tube(&[self.steering.0, foot], |_| 0.02, 10), grey(0.35));
        // Helmet: shell, chin guard, visor, trims
        let h = Bone::Head;
        let shell = Shape::sphere(0.185, 36).moved(Transform::from_scale(v(0.93, 1.0, 1.12)));
        self.put(Finish::Paint, h, shell.moved(Transform::from_scale(Vec3::splat(size))), WHITE);
        let chin = Shape::loft(&[(-0.10, 0.140, -0.160, -0.02, 2.5), (0.02, 0.160, -0.165, -0.02, 2.5), (0.11, 0.140, -0.160, -0.035, 2.5), (0.165, 0.098, -0.150, -0.045, 2.4), (0.196, 0.050, -0.135, -0.06, 2.2)], 28);
        // Of the same shell as the helmet: in another colour it seemed to float in front of the face
        self.put(Finish::Paint, h, chin.moved(Transform::from_scale(Vec3::splat(size))), WHITE);
        let visor: Vec<Vec<Vec3>> = (0..=8)
            .map(|j| {
                let b = (j as f32 / 8.0) * 0.62 - 0.22;
                (0..=20)
                    .map(|i| {
                        let a = (i as f32 / 20.0 - 0.5) * 2.5;
                        v(a.sin() * b.cos() * 0.93, b.sin(), a.cos() * b.cos() * 1.12) * 0.192 * size
                    })
                    .collect()
            })
            .collect();
        // Its rubber seal, the pivots, the vents and the small wing behind
        let rim = |row: usize| visor[row].iter().map(|p| *p * 1.006).collect::<Vec<_>>();
        for row in [0, 8] {
            self.put(Finish::Matt, h, Shape::tube(&rim(row), |_| 0.0065 * size, 8), BLACK);
        }
        for s in [-1.0f32, 1.0] {
            self.put(Finish::Metal, h, Shape::sphere(0.021, 14).moved(Transform::from_scale(Vec3::splat(size)) * Transform::from_xyz(s * 0.171, 0.012, 0.03).with_scale(v(0.5, 1.0, 1.0))), grey(0.3));
            for k in 0..2 {
                self.put(Finish::Matt, h, block((0.036, 0.009, 0.012), 0.003).moved(Transform::from_scale(Vec3::splat(size)) * Transform::from_xyz(s * 0.045, -0.088 - k as f32 * 0.02, 0.196 - k as f32 * 0.003)), BLACK);
            }
        }
        // The edge of the shell, trimmed with black rubber
        self.put(Finish::Matt, h, Shape::torus(0.150 * size, 0.012 * size, 30, 8).moved(Transform::from_xyz(0.0, -0.118 * size, 0.0).with_scale(v(0.93, 1.0, 1.12))), BLACK);
        self.put(Finish::Glass, h, Shape::grid(&visor, false).smooth(3.0), Vec4::ONE);
        // A band of the vehicle's colour over the crown
        let band: Vec<Vec<Vec3>> = (0..=24)
            .map(|j| {
                let a = 0.5 + j as f32 / 24.0 * 2.3;
                (0..=4)
                    .map(|i| {
                        let x = (i as f32 / 4.0 - 0.5) * 0.09;
                        v(x, a.sin() * 0.187, a.cos() * 0.187 * 1.12) * size * 1.004
                    })
                    .collect()
            })
            .collect();
        self.put(Finish::Paint, h, Shape::grid(&band, false).smooth(3.0).flipped_if_inward(), accent);
    }

    fn exhaust(&mut self, points: &[Vec3], radius: f32) {
        self.body(Finish::Metal, pipe(points, radius), grey(0.95));
        let n = points.len();
        let dir = (points[n - 1] - points[n - 2]).normalize();
        let end = points[n - 1];
        // A polished tip slipped over the pipe, blued by the heat where it begins, and its rolled edge
        self.body(Finish::Metal, Shape::tube(&[end - dir * 0.24, end - dir * 0.17, end - dir * 0.03, end - dir * 0.012], |f| radius * if f < 0.1 { 1.02 } else { 1.36 }, 24), grey(0.97));
        self.body(Finish::Metal, Shape::tube(&[end - dir * 0.27, end - dir * 0.235], |_| radius * 1.16, 20), Vec4::new(0.36, 0.40, 0.72, 1.0));
        self.body(Finish::Metal, Shape::tube(&[end - dir * 0.022, end + dir * 0.004], |_| radius * 1.46, 24), grey(0.97));
        self.body(Finish::Matt, Shape::tube(&[end - dir * 0.01, end + dir * 0.0065], |_| radius * 1.18, 20), grey(0.004));
        self.exhausts.push(points[n - 1]);
    }
    fn lamp(&mut self, finish: Finish, size: (f32, f32, f32), at: Vec3) {
        for s in [1.0, -1.0] {
            let p = v(at.x * s, at.y, at.z);
            self.body(Finish::Matt, block((size.0 + 0.04, size.1 + 0.04, size.2), 0.015).moved(Transform::from_translation(p - Vec3::Z * p.z.signum() * 0.02)), BLACK);
            if finish == Finish::Headlamp {
                // A dark bowl, polished reflectors with a small bulb in each, and a thin line of light along the foot
                let front = p + Vec3::Z * size.2 * 0.5;
                self.body(Finish::Matt, block(size, 0.012).moved(Transform::from_translation(p)), grey(0.02));
                let count = (size.0 / size.1 / 1.25).round().clamp(1.0, 3.0) as usize;
                let r = size.1 * 0.36;
                for k in 0..count {
                    let c = front + Vec3::new((k as f32 - (count - 1) as f32 / 2.0) * size.0 / count as f32 * 0.94, size.1 * 0.07, 0.0);
                    let turn = Quat::from_rotation_y(-FRAC_PI_2);
                    let bowl = Shape::lathe_x(&[(0.0, r * 0.30), (0.004, r * 0.55), (0.012, r * 0.86), (0.016, r), (0.008, r * 1.10), (-0.004, r * 1.12)], 20).smooth(0.5);
                    self.body(Finish::Metal, bowl.moved(Transform::from_translation(c).with_rotation(turn)), grey(0.92));
                    self.body(finish, Shape::sphere(1.0, 12).moved(Transform::from_translation(c).with_scale(Vec3::new(r * 0.70, r * 0.70, 0.016))), Vec4::ONE);
                }
                self.body(finish, block((size.0 * 0.90, size.1 * 0.07, 0.01), 0.003).moved(Transform::from_translation(front - Vec3::Y * size.1 * 0.42)), Vec4::ONE);
            } else {
                self.body(finish, block(size, 0.02).moved(Transform::from_translation(p)), Vec4::ONE);
                // A red glass, and behind it a line of light that burns paler
                let front = p - Vec3::Z * (size.2 * 0.5 + 0.001);
                self.body(Finish::Ember, block((size.0 * 0.80, size.1 * 0.46, 0.006), 0.003).moved(Transform::from_translation(front)), Vec4::ONE);
            }
            if finish == Finish::Headlamp {
                self.lamps.push(p);
            } else if finish == Finish::Brake {
                self.tails.push(p);
            }
        }
    }
}

impl Shape {
    /// For open sheets around the origin: their faces must look away from it
    fn flipped_if_inward(self) -> Self {
        let t = &self.indices[0..3];
        let p = [t[0], t[1], t[2]].map(|i| self.vertices[i as usize].pos);
        if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[0]) < 0.0 {
            let mut s = self.flipped();
            s.vertices.iter_mut().for_each(|v| v.normal = -v.normal);
            s
        } else {
            self
        }
    }
}

/// A sleeve or a leg with a band of another cloth down the side that looks towards `to`, with a clean edge
fn striped(mut shape: Shape, to: Vec3, cloth: Vec4, band: Vec4) -> Shape {
    let to = to.normalize();
    for p in &mut shape.vertices {
        p.color = cloth.lerp(band, smoothstep(0.80, 0.90, p.normal.normalize_or(Vec3::Y).dot(to)));
    }
    shape
}

/// Fine channels around the tread of a slick tyre, as shares of its half width
const CHANNELS: [f32; 4] = [-0.56, -0.19, 0.19, 0.56];

/// Tyre, rim, hub and dark parts of a wheel that faces +x
fn wheel_shapes(radius: f32, width: f32, knobbly: bool) -> (Shape, Shape, Shape, Shape) {
    let h = width / 2.0;
    let r = radius;
    let rim = r * if knobbly { 0.56 } else { 0.64 };
    let mut profile = vec![(-h * 0.8, rim), (-h * 0.97, rim + (r - rim) * 0.35), (-h, rim + (r - rim) * 0.62), (-h * 0.9, r * 0.955), (-h * 0.76, r * 0.99)];
    if knobbly {
        profile.extend([(-h * 0.3, r), (h * 0.3, r)]);
    } else {
        // Nearly slick: channels around the tread
        for c in CHANNELS {
            let (a, b) = (h * (c - 0.022), h * (c + 0.022));
            profile.extend([(a - 0.003, r), (a, r - 0.010), (b, r - 0.010), (b + 0.003, r)]);
        }
    }
    profile.extend([(h * 0.76, r * 0.99), (h * 0.9, r * 0.955), (h, rim + (r - rim) * 0.62), (h * 0.97, rim + (r - rim) * 0.35), (h * 0.8, rim)]);
    let mut tyre = Shape::lathe_x(&profile, 48).smooth(0.7);
    if knobbly {
        for i in 0..22 {
            for (k, side) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
                let a = (i as f32 + k as f32 * 0.5) / 22.0 * TAU;
                let lug = block((h * 0.52, 0.075, r * 0.15), 0.014).at(side * h * 0.66, r * 1.005, 0.0);
                tyre.add(&lug, Transform::from_rotation(Quat::from_rotation_x(a)));
            }
        }
    }
    if !knobbly {
        // The walls of the channels are thinner than a pixel: lit on their own they would sparkle as dashes
        for p in tyre.vertices.iter_mut().filter(|p| p.pos.x.abs() < h * 0.74) {
            let out = p.pos.with_x(0.0);
            p.normal = (out.normalize_or(Vec3::Y) + Vec3::X * p.pos.x / h * 0.42).normalize();
            // Each rib is worn in its own way
            let rib = CHANNELS.iter().filter(|c| **c * h < p.pos.x).count();
            let worn = [0.94, 1.08, 1.0, 1.10, 0.92][rib];
            p.color *= (Vec3::splat(if out.length() < r - 0.005 { 0.42 } else { worn })).extend(1.0);
        }
        // A raised line of moulded marks on the sidewall
        for i in 0..44 {
            for side in [-1.0f32, 1.0] {
                let a = (i as f32 + if side > 0.0 { 0.5 } else { 0.0 }) / 44.0 * TAU;
                let sipe = block((0.004, h * 0.05, 0.010), 0.0015).tinted(Vec4::new(0.25, 0.25, 0.25, 1.0)).moved(Transform::from_xyz(side * h * 0.985, r * 0.86, 0.0).with_rotation(Quat::from_rotation_y(side * 0.5) * Quat::from_rotation_z(-side * 0.10)));
                tyre.add(&sipe, Transform::from_rotation(Quat::from_rotation_x(a)));
            }
        }
    }
    // Rim: dished barrel with a lip
    let barrel = [(-h * 0.8, rim), (-h * 0.82, rim * 0.96), (-h * 0.5, rim * 0.86), (h * 0.45, rim * 0.86), (h * 0.78, rim * 0.93), (h * 0.86, rim * 0.985), (h * 0.8, rim)];
    let mut metal = Shape::lathe_x(&barrel, 48).flipped().smooth(0.6);
    let mut outer = metal.clone().flipped();
    outer.vertices.iter_mut().for_each(|p| p.normal = -p.normal);
    metal.add(&outer, Transform::IDENTITY);
    // Five double spokes, arching outwards to the lip
    for i in 0..5 {
        for d in [-0.13f32, 0.13] {
            let a = i as f32 / 5.0 * TAU;
            let dir = |b: f32| v(0.0, b.cos(), b.sin());
            let path = [dir(a + d * 0.6) * rim * 0.2 + v(h * 0.42, 0.0, 0.0), dir(a + d) * rim * 0.55 + v(h * 0.6, 0.0, 0.0), dir(a + d * 1.15) * rim * 0.93 + v(h * 0.7, 0.0, 0.0)];
            metal.add(&Shape::tube(&curve(&path, 5), |f| rim * (0.085 - f * 0.025), 8), Transform::IDENTITY);
        }
    }
    let hub = Shape::lathe_x(&[(-h * 0.2, 0.0), (-h * 0.2, rim * 0.27), (h * 0.45, rim * 0.27), (h * 0.6, rim * 0.18), (h * 0.66, rim * 0.1), (h * 0.66, 0.0)], 20).smooth(0.6);
    // Ventilated brake disc and the shadowed back of the wheel
    let disc = Shape::lathe_x(&[(-h * 0.02, 0.0), (-h * 0.02, rim * 0.7), (h * 0.06, rim * 0.7), (h * 0.06, 0.0)], 32).smooth(0.4);
    metal.add(&disc, Transform::IDENTITY);
    let back = Shape::lathe_x(&[(-h * 0.45, 0.0), (-h * 0.45, rim * 0.87), (-h * 0.4, rim * 0.87), (-h * 0.4, 0.0)], 24).smooth(0.4);
    (tyre, metal, hub, back)
}

/// Lays a sticker on a side of the vehicle, `s` being 1 on the left and -1 on the right
fn outward(s: f32) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(Vec3::Z * s, Vec3::X * s, Vec3::Y))
}

fn kart(color: Vec4) -> Model {
    use Finish::*;
    let mut m = Model::new(v(0.0, 1.53, -0.44), (v(0.0, 1.02, 0.2), 1.0));
    // Chassis: floor, side rails, bumpers
    m.body(Matt, block((1.18, 0.05, 2.6), 0.02).at(0.0, 0.17, 0.0), CARBON);
    m.pair(Metal, pipe(&[v(0.52, 0.22, -1.3), v(0.5, 0.22, -0.4), v(0.42, 0.22, 0.6), v(0.3, 0.22, 1.35)], 0.035), grey(0.25));
    m.body(Metal, pipe(&[v(-0.72, 0.3, -1.38), v(-0.6, 0.3, -1.5), v(0.0, 0.3, -1.54), v(0.6, 0.3, -1.5), v(0.72, 0.3, -1.38)], 0.04), grey(0.8));
    m.body(Metal, pipe(&[v(-0.6, 0.46, -1.45), v(0.0, 0.47, -1.51), v(0.6, 0.46, -1.45)], 0.03), grey(0.75));
    // Nose: a long cone that lifts over the front wing
    m.body(
        Paint,
        Shape::loft(
            &[
                (0.42, 0.40, 0.2, 0.62, 3.4),
                (0.62, 0.40, 0.2, 0.64, 3.2),
                (0.85, 0.36, 0.2, 0.6, 3.0),
                (1.1, 0.29, 0.2, 0.51, 2.8),
                (1.35, 0.21, 0.21, 0.42, 2.6),
                (1.52, 0.15, 0.23, 0.36, 2.4),
                (1.62, 0.09, 0.26, 0.33, 2.2),
            ],
            40,
        ),
        color,
    );
    // Cowl in front of the driver, with a small tinted screen
    m.body(
        Paint,
        Shape::loft(&[(0.3, 0.3, 0.55, 0.8, 3.0), (0.42, 0.33, 0.52, 0.82, 3.0), (0.62, 0.31, 0.5, 0.73, 2.8), (0.84, 0.24, 0.48, 0.6, 2.6)], 32),
        color,
    );
    let screen: Vec<Vec<Vec3>> = (0..=6)
        .map(|j| {
            let f = j as f32 / 6.0;
            (0..=14)
                .map(|i| {
                    let a = (i as f32 / 14.0 - 0.5) * 2.2;
                    v(a.sin() * (0.29 - f * 0.05), 0.79 + f * 0.17 - (1.0 - a.cos()) * 0.05, 0.36 + a.cos() * 0.16 - f * 0.1)
                })
                .collect()
        })
        .collect();
    m.body(Glass, Shape::grid(&screen, false).smooth(3.0), Vec4::ONE);
    // Front wing: two blades between end plates
    for (y, z, d, a) in [(0.17, 1.5, 0.36, 0.06), (0.25, 1.38, 0.2, 0.32f32)] {
        m.body(Matt, block((1.62, 0.028, d), 0.013).moved(Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(a))), CARBON);
    }
    m.pair(Paint, block((0.03, 0.2, 0.5), 0.014).at(0.81, 0.24, 1.44), color);
    // Side pods: an air intake at the front, tucked in at the back
    m.pair(
        Paint,
        Shape::loft(
            &[(-0.66, 0.05, 0.24, 0.56, 3.0), (-0.48, 0.13, 0.2, 0.70, 3.4), (-0.1, 0.19, 0.18, 0.76, 3.8), (0.28, 0.2, 0.18, 0.66, 4.2), (0.46, 0.18, 0.2, 0.54, 4.6)],
            32,
        )
        .at(0.72, 0.0, 0.0),
        color,
    );
    m.pair(Matt, block((0.3, 0.24, 0.02), 0.01).at(0.72, 0.36, 0.475), grey(0.008));
    m.pair(Matt, block((0.06, 0.05, 1.12), 0.02).at(0.93, 0.19, -0.05), CARBON);
    // Engine: block, cylinder with cooling fins, air box, chain guard
    m.body(Metal, block((0.5, 0.3, 0.46), 0.07).at(0.12, 0.48, -0.98), grey(0.55));
    // The cover of the crankcase, held by four bolts
    m.body(Metal, block((0.40, 0.20, 0.02), 0.012).moved(Transform::from_xyz(0.12, 0.48, -1.215).with_rotation(Quat::from_rotation_x(0.16))), grey(0.86));
    for (x, y) in [(-0.17, -0.07), (0.17, -0.07), (-0.17, 0.07), (0.17, 0.07)] {
        m.body(Metal, Shape::sphere(0.014, 10).at(0.12 + x, 0.48 + y, -1.226), grey(0.4));
    }
    // Thick round fins with a dark gap between them: each one draws its own line of light
    for k in 0..6 {
        let wide = 1.0 - 0.012 * (k as f32 - 2.0).abs();
        let edge: Vec<Vec3> = (0..=48)
            .map(|i| {
                // A square with generous corners
                let (s, c) = (i as f32 / 48.0 * TAU).sin_cos();
                let round = |x: f32| x.signum() * x.abs().powf(0.42);
                v(0.12 + round(c) * 0.178 * wide, 0.658 + k as f32 * 0.044, -0.98 + round(s) * 0.186 * wide)
            })
            .collect();
        m.body(Metal, Shape::tube(&edge, |_| 0.0135, 10), grey(0.93));
        m.body(Metal, block((0.345, 0.010, 0.36), 0.004).at(0.12, 0.658 + k as f32 * 0.044, -0.98), grey(0.55));
    }
    m.body(Matt, block((0.27, 0.24, 0.29), 0.02).at(0.12, 0.76, -0.98), grey(0.012));
    m.body(Metal, block((0.33, 0.062, 0.34), 0.029).at(0.12, 0.925, -0.98), grey(0.93));
    for x in [-0.07, 0.07] {
        m.body(Metal, Shape::sphere(0.022, 12).at(0.12 + x, 0.955, -1.06), grey(0.5));
    }
    // Oil tank, painted like the body
    m.body(Paint, block((0.26, 0.24, 0.22), 0.03).at(-0.32, 0.62, -1.0), color);
    m.body(Metal, Shape::lathe_x(&[(-0.62, 0.0), (-0.62, 0.032), (0.62, 0.032), (0.62, 0.0)], 14).smooth(0.5).at(0.0, 0.33, -0.95), grey(0.5));
    m.exhaust(&[v(0.3, 0.6, -0.95), v(0.44, 0.5, -1.05), v(0.42, 0.52, -1.3), v(0.36, 0.62, -1.56), v(0.36, 0.66, -1.7)], 0.052);
    m.exhaust(&[v(-0.06, 0.6, -1.1), v(-0.24, 0.5, -1.2), v(-0.34, 0.55, -1.4), v(-0.36, 0.62, -1.56), v(-0.36, 0.66, -1.7)], 0.052);
    // Dampers and their springs, on each side of the engine
    let (top, foot) = (v(0.47, 0.80, -1.06), v(0.60, 0.34, -1.00));
    m.pair(Metal, Shape::tube(&[top, foot], |f| if f < 0.5 { 0.018 } else { 0.030 }, 14), grey(0.85));
    let axis = (foot - top).normalize();
    let (a, b) = (axis.cross(Vec3::Z).normalize(), axis.cross(axis.cross(Vec3::Z)).normalize());
    let coil: Vec<Vec3> = (0..=96)
        .map(|k| {
            let f = k as f32 / 96.0;
            let turn = f * TAU * 7.0;
            top.lerp(foot, 0.10 + f * 0.72) + (a * turn.cos() + b * turn.sin()) * 0.050
        })
        .collect();
    m.pair(Paint, Shape::tube(&coil, |_| 0.0115, 8), rgb(0xffb81a));
    // Air filter: a drum of gauze between two polished caps, and the bowl of the carburettor under it
    for (x, wide, radius, tone) in [(0.47, 0.13, 0.088, 0.30), (0.40, 0.022, 0.097, 0.92), (0.54, 0.022, 0.097, 0.92)] {
        m.body(Metal, Shape::lathe_x(&[(-wide / 2.0, 0.0), (-wide / 2.0, radius), (wide / 2.0, radius), (wide / 2.0, 0.0)], 28).smooth(0.5).at(x - 0.02, 0.80, -0.93), grey(tone));
    }
    m.body(Metal, block((0.12, 0.10, 0.12), 0.03).at(0.335, 0.80, -0.95), grey(0.70));
    // Hoses and the wire of the spark plug
    m.body(Matt, pipe(&[v(-0.32, 0.72, -1.02), v(-0.27, 0.87, -1.08), v(-0.14, 0.88, -1.14), v(-0.05, 0.74, -1.16)], 0.015), BLACK);
    m.body(Matt, pipe(&[v(-0.24, 0.60, -1.12), v(-0.20, 0.50, -1.24), v(-0.12, 0.42, -1.22)], 0.012), BLACK);
    m.body(Matt, pipe(&[v(0.12, 0.95, -0.98), v(0.15, 1.05, -0.96), v(0.27, 1.02, -0.88), v(0.30, 0.86, -0.80)], 0.011), Vec4::new(0.70, 0.02, 0.015, 1.0));
    m.body(Metal, Shape::lathe_y(&[(0.0, 0.0), (0.0, 0.040), (0.03, 0.040), (0.035, 0.030), (0.035, 0.0)], 18).smooth(0.5).at(-0.32, 0.74, -1.0), grey(0.9));
    for (x, y) in [(-0.10, 0.09), (0.10, 0.09), (-0.10, -0.09), (0.10, -0.09)] {
        m.body(Metal, Shape::sphere(0.012, 8).at(-0.32 + x, 0.62 + y, -1.112), grey(0.6));
    }
    // Diffuser under the bumper
    m.body(Matt, block((1.06, 0.022, 0.40), 0.008).moved(Transform::from_xyz(0.0, 0.235, -1.36).with_rotation(Quat::from_rotation_x(0.26))), grey(0.055));
    for k in 0..7 {
        m.body(Matt, block((0.013, 0.085, 0.34), 0.005).moved(Transform::from_xyz((k as f32 - 3.0) * 0.165, 0.222, -1.35).with_rotation(Quat::from_rotation_x(0.16))), grey(0.075));
    }
    // Roll hoop
    m.body(Metal, pipe(&[v(-0.3, 0.3, -0.72), v(-0.28, 0.85, -0.76), v(-0.18, 1.10, -0.80), v(0.0, 1.16, -0.81), v(0.18, 1.10, -0.80), v(0.28, 0.85, -0.76), v(0.3, 0.3, -0.72)], 0.034), grey(0.82));
    // Rear wing on swan-neck struts
    for (y, z, d, a) in [(1.13, -1.36, 0.36, -0.12f32), (1.22, -1.56, 0.215, -0.85)] {
        m.body(Paint, block((1.42, 0.034, d), 0.016).moved(Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(a))), color);
    }
    // The blade is slightly domed: its shade runs from the sky at the top to the road at the bottom
    let dome: Vec<Vec<Vec3>> = (0..=12)
        .map(|j| {
            let u = j as f32 / 6.0 - 1.0;
            let (along, out) = (u * 0.104, 0.017 + 0.015 * (1.0 - u * u));
            [-0.704f32, 0.704].map(|x| v(x, 1.22 + 0.751 * along + 0.660 * out, -1.56 + 0.660 * along - 0.751 * out)).to_vec()
        })
        .collect();
    let dome = Shape::grid(&dome, false).smooth(1.2);
    let back = {
        let mut s = dome.clone().flipped();
        s.vertices.iter_mut().for_each(|p| p.normal = -p.normal);
        s
    };
    m.body(Paint, dome, color);
    m.body(Paint, back, color);
    // Its edges are rolled: two lines of light run along the blade
    for (y, z, r) in [(1.140, -1.630, 0.022), (1.300, -1.490, 0.017)] {
        m.body(Paint, Shape::tube(&[v(-0.705, y, z), v(0.705, y, z)], |_| r, 16), color);
    }
    // A polished beam carries the rear lamps, in housings of the colour of the body
    m.body(Metal, pipe(&[v(-0.66, 0.415, -1.43), v(0.0, 0.415, -1.43), v(0.66, 0.415, -1.43)], 0.036), grey(0.85));
    m.pair(Paint, block((0.275, 0.130, 0.05), 0.022).at(0.5, 0.42, -1.485), color);
    // The name of the race between the rear lamps, where those who follow look
    m.body(Matt, block((0.66, 0.155, 0.018), 0.008).at(0.0, 0.445, -1.552), CARBON);
    m.body(Metal, block((0.68, 0.012, 0.024), 0.005).at(0.0, 0.527, -1.552), grey(0.8));
    m.decals.push((Transform::from_xyz(0.0, 0.450, -1.564).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)), Vec2::new(0.58, 0.131)));
    m.pair(Metal, block((0.05, 0.10, 0.03), 0.008).at(0.5, 0.35, -1.49), grey(0.7));
    m.pair(Matt, block((0.034, 0.022, 0.57), 0.010).at(0.7205, 1.302, -1.42), CARBON);
    m.decals.push((Transform::from_xyz(0.0, 1.2428, -1.5860).with_rotation(Quat::from_rotation_x(-0.85)), Vec2::new(0.55, 0.124)));
    m.pair(Paint, block((0.03, 0.36, 0.56), 0.014).at(0.72, 1.12, -1.42), color);
    // The end plates carry the name too, over a skirt of carbon held by screws
    m.pair(Matt, block((0.012, 0.075, 0.57), 0.005).at(0.739, 0.975, -1.42), CARBON);
    for z in [-1.64, -1.42, -1.20] {
        m.pair(Metal, Shape::sphere(0.012, 8).at(0.744, 0.975, z), grey(0.8));
    }
    for s in [1.0f32, -1.0] {
        m.decals.push((Transform::from_xyz(s * 0.7375, 1.145, -1.42).with_rotation(outward(s)), Vec2::new(0.47, 0.106)));
    }
    m.pair(Metal, pipe(&[v(0.34, 0.42, -1.2), v(0.34, 0.85, -1.3), v(0.34, 1.2, -1.26), v(0.34, 1.16, -1.36)], 0.034), grey(0.8));
    m.lamp(Headlamp, (0.17, 0.075, 0.04), v(0.24, 0.4, 1.36));
    m.lamp(Brake, (0.2, 0.06, 0.03), v(0.5, 0.42, -1.5));
    m.driver(v(0.0, 0.69, -0.36), 1.16, SUIT, color);
    // A hoop of polished steel behind the head, and its padding
    m.put(Metal, Bone::Body, pipe(&[v(-0.34, 0.62, -0.80), v(-0.33, 1.02, -0.80), v(-0.25, 1.30, -0.79), v(-0.10, 1.425, -0.78), v(0.10, 1.425, -0.78), v(0.25, 1.30, -0.79), v(0.33, 1.02, -0.80), v(0.34, 0.62, -0.80)], 0.024), grey(0.9));
    m.put(Matt, Bone::Body, block((0.30, 0.17, 0.07), 0.03).at(0.0, 1.27, -0.755), grey(0.035));
    m.stripes(0.2, 0.05, WHITE);
    m.wheel(0.84, 0.98, 0.33, 0.29, 0.0, false);
    m.wheel(0.90, -0.95, 0.375, 0.47, 0.0, false);
    m
}

fn buggy(color: Vec4) -> Model {
    use Finish::*;
    let mut m = Model::new(v(0.0, 1.87, -0.28), (v(0.0, 1.42, 0.3), 1.0));
    m.body(Matt, block((1.05, 0.07, 2.5), 0.03).at(0.0, 0.76, 0.0), CARBON);
    m.body(Metal, block((0.8, 0.04, 0.7), 0.015).moved(Transform::from_xyz(0.0, 0.82, 1.38).with_rotation(Quat::from_rotation_x(-0.42))), grey(0.5));
    m.body(Paint, Shape::loft(&[(0.45, 0.46, 0.8, 1.24, 4.0), (0.8, 0.44, 0.82, 1.22, 3.6), (1.15, 0.36, 0.86, 1.13, 3.2), (1.42, 0.25, 0.92, 1.05, 2.8)], 36), color);
    m.pair(Paint, Shape::loft(&[(-0.72, 0.045, 0.86, 1.2, 3.5), (-0.3, 0.06, 0.82, 1.27, 4.0), (0.35, 0.06, 0.82, 1.24, 4.0), (0.62, 0.045, 0.86, 1.16, 3.5)], 24).at(0.58, 0.0, 0.0), color);
    m.body(Paint, Shape::loft(&[(-1.42, 0.3, 0.95, 1.22, 3.4), (-1.2, 0.42, 0.86, 1.36, 4.0), (-0.75, 0.46, 0.82, 1.42, 4.4), (-0.58, 0.44, 0.82, 1.4, 4.4)], 36), color);
    for k in 0..5 {
        m.body(Matt, block((0.6, 0.03, 0.05), 0.012).at(0.0, 1.43 - k as f32 * 0.008, -0.72 - k as f32 * 0.11), grey(0.02));
    }
    // Roll cage
    let (front, rear) = ([v(0.55, 0.86, 0.66), v(0.5, 1.7, 0.4), v(0.44, 2.2, 0.16)], [v(0.56, 0.86, -0.6), v(0.52, 1.7, -0.62), v(0.46, 2.32, -0.56)]);
    let bars: Vec<Vec<Vec3>> = vec![
        front.to_vec(),
        rear.to_vec(),
        vec![front[2], v(0.47, 2.33, -0.2), rear[2]],
        vec![v(0.5, 1.5, 0.47), v(0.44, 1.25, 1.0), v(0.34, 1.02, 1.46)],
        vec![rear[2], v(0.42, 1.85, -1.0), v(0.36, 1.3, -1.36)],
        vec![v(0.58, 0.86, 0.66), v(0.76, 0.86, 0.6), v(0.76, 0.86, -0.6), v(0.58, 0.86, -0.66)],
    ];
    for bar in &bars {
        m.pair(Metal, pipe(bar, 0.038), grey(0.62));
    }
    for (a, b) in [(front[2], front[2]), (rear[2], rear[2])] {
        m.body(Metal, Shape::tube(&[v(-a.x, a.y, a.z), b], |_| 0.038, 12), grey(0.62));
    }
    m.body(Metal, Shape::tube(&[v(-0.46, 2.32, -0.56), v(0.55, 0.95, -0.6)], |_| 0.03, 10), grey(0.62));
    m.body(Metal, pipe(&[v(-0.52, 0.9, 1.4), v(-0.3, 0.92, 1.6), v(0.3, 0.92, 1.6), v(0.52, 0.9, 1.4)], 0.045), grey(0.62));
    m.body(Metal, pipe(&[v(-0.5, 1.0, -1.4), v(-0.3, 1.0, -1.56), v(0.3, 1.0, -1.56), v(0.5, 1.0, -1.4)], 0.045), grey(0.62));
    // Light bar on the roof
    m.body(Matt, block((0.98, 0.12, 0.1), 0.03).at(0.0, 2.3, 0.16), BLACK);
    for i in 0..4 {
        m.body(Headlamp, block((0.18, 0.08, 0.03), 0.02).at(-0.345 + i as f32 * 0.23, 2.3, 0.215), Vec4::ONE);
    }
    // Suspension arms and coil springs, on each corner
    for z in [1.18f32, -1.18] {
        for dz in [0.25, -0.25] {
            m.pair(Metal, Shape::tube(&[v(0.5, 0.82, z + dz), v(0.96, 0.58, z)], |_| 0.028, 10), grey(0.18));
        }
        let (a, b) = (v(0.92, 0.7, z), v(0.52, 1.46, z - z.signum() * 0.3));
        let axis = (b - a).normalize();
        let (s, t) = axis.any_orthonormal_pair();
        let coil: Vec<Vec3> = (0..=112)
            .map(|k| {
                let f = k as f32 / 112.0;
                a.lerp(b, 0.12 + f * 0.76) + (s * (f * 7.0 * TAU).cos() + t * (f * 7.0 * TAU).sin()) * 0.075
            })
            .collect();
        m.pair(Paint, Shape::tube(&coil, |_| 0.014, 6), rgb(0xffc21a));
        m.pair(Metal, Shape::tube(&[a, b], |f| if f < 0.5 { 0.045 } else { 0.025 }, 10), grey(0.6));
    }
    m.lamp(Headlamp, (0.17, 0.09, 0.04), v(0.22, 1.02, 1.4));
    m.lamp(Brake, (0.16, 0.08, 0.03), v(0.24, 1.16, -1.43));
    m.exhaust(&[v(0.2, 1.3, -1.1), v(0.24, 1.42, -1.3), v(0.24, 1.62, -1.44), v(0.24, 1.76, -1.5)], 0.055);
    m.driver(v(0.0, 1.02, -0.2), 1.12, grey(0.09), color);
    m.stripes(0.17, 0.0, WHITE);
    m.wheel(1.2, 1.18, 0.62, 0.42, 0.0, true);
    m.wheel(1.2, -1.18, 0.62, 0.48, 0.0, true);
    m
}

fn truck(color: Vec4) -> Model {
    use Finish::*;
    let mut m = Model::new(v(0.0, 1.74, 0.78), (v(0.0, 1.32, 1.2), 0.8));
    m.pair(Matt, block((0.16, 0.2, 3.2), 0.03).at(0.38, 0.6, -0.1), CARBON);
    m.body(Matt, block((1.0, 0.1, 0.8), 0.03).at(0.0, 0.62, -0.7), CARBON);
    // Cab: lower shell, pillars, roof, deflector
    m.body(Paint, Shape::loft(&[(0.42, 0.86, 0.78, 1.42, 7.0), (0.6, 0.87, 0.76, 1.43, 7.0), (1.3, 0.87, 0.76, 1.42, 7.0), (1.55, 0.85, 0.78, 1.38, 6.0), (1.66, 0.8, 0.82, 1.3, 5.0)], 48), color);
    m.body(Paint, Shape::loft(&[(0.42, 0.85, 1.98, 2.13, 5.0), (0.55, 0.86, 1.97, 2.15, 5.0), (1.2, 0.85, 1.97, 2.14, 5.0), (1.46, 0.8, 1.98, 2.09, 4.0)], 40), color);
    m.body(Paint, Shape::loft(&[(0.34, 0.74, 2.1, 2.52, 3.6), (0.5, 0.74, 2.1, 2.5, 3.6), (0.85, 0.7, 2.1, 2.36, 3.2), (1.2, 0.6, 2.1, 2.18, 3.0)], 36), color);
    m.body(Paint, block((1.7, 0.66, 0.05), 0.02).at(0.0, 1.7, 0.45), color);
    m.pair(Paint, Shape::tube(&[v(0.83, 1.38, 1.56), v(0.79, 2.02, 1.38)], |_| 0.045, 10), color);
    m.pair(Paint, Shape::tube(&[v(0.84, 1.38, 0.5), v(0.82, 2.02, 0.5)], |_| 0.05, 10), color);
    m.body(Glass, quad_sheet([v(-0.78, 1.4, 1.57), v(0.78, 1.4, 1.57), v(0.74, 2.0, 1.4), v(-0.74, 2.0, 1.4)]), Vec4::ONE);
    for s in [1.0f32, -1.0] {
        let q = [v(s * 0.855, 1.4, 1.5), v(s * 0.855, 1.4, 0.54), v(s * 0.825, 2.0, 0.54), v(s * 0.825, 2.0, 1.36)];
        m.body(Glass, quad_sheet(if s > 0.0 { q } else { [q[1], q[0], q[3], q[2]] }), Vec4::ONE);
    }
    // Grille, bumper, mirrors, steps
    m.body(Matt, block((1.16, 0.36, 0.05), 0.03).at(0.0, 1.06, 1.655), grey(0.012));
    for k in 0..5 {
        m.body(Metal, block((1.08, 0.022, 0.03), 0.01).at(0.0, 0.93 + k as f32 * 0.065, 1.685), grey(0.75));
    }
    m.body(Metal, Shape::loft(&[(1.56, 0.93, 0.44, 0.72, 5.0), (1.72, 0.92, 0.44, 0.72, 5.0), (1.8, 0.86, 0.47, 0.69, 4.0)], 36), grey(0.7));
    m.pair(Matt, Shape::tube(&[v(0.84, 1.75, 1.42), v(1.06, 1.78, 1.45)], |_| 0.018, 8), BLACK);
    // Doors: their joints, a handle, a step; a sun visor, wipers, a badge, indicators and fog lamps
    for z in [0.56, 1.40] {
        m.pair(Matt, block((0.012, 0.86, 0.012), 0.004).at(0.868, 0.95, z), grey(0.006));
    }
    m.pair(Matt, block((0.012, 0.012, 0.84), 0.004).at(0.868, 0.53, 0.98), grey(0.006));
    m.pair(Metal, block((0.03, 0.035, 0.15), 0.01).at(0.878, 1.22, 0.68), grey(0.85));
    m.pair(Metal, block((0.14, 0.03, 0.40), 0.01).at(0.88, 0.50, 0.98), grey(0.55));
    m.body(Matt, block((1.62, 0.05, 0.30), 0.02).moved(Transform::from_xyz(0.0, 1.985, 1.56).with_rotation(Quat::from_rotation_x(0.30))), grey(0.02));
    for x in [-0.42f32, 0.30] {
        m.body(Matt, Shape::tube(&[v(x, 1.40, 1.60), v(x + 0.34, 1.62, 1.535)], |_| 0.011, 6), grey(0.01));
    }
    m.body(Matt, quad_sheet([v(-0.80, 1.36, 1.575), v(0.80, 1.36, 1.575), v(0.80, 1.41, 1.572), v(-0.80, 1.41, 1.572)]), grey(0.01));
    m.body(Metal, Shape::sphere(1.0, 16).moved(Transform::from_xyz(0.0, 1.30, 1.655).with_scale(v(0.085, 0.060, 0.016))), grey(0.95));
    m.pair(Paint, block((0.10, 0.13, 0.03), 0.012).at(0.795, 1.10, 1.655), Vec4::new(0.95, 0.26, 0.02, 1.0));
    m.body(Matt, block((0.86, 0.13, 0.03), 0.02).at(0.0, 0.575, 1.795), grey(0.008));
    m.pair(Metal, Shape::sphere(1.0, 14).moved(Transform::from_xyz(0.62, 0.575, 1.775).with_scale(v(0.075, 0.075, 0.03))), grey(0.95));
    m.pair(Matt, block((0.07, 0.32, 0.16), 0.03).at(1.08, 1.72, 1.45), BLACK);
    // Cargo box: ribbed panels, frame, stripe, rear doors
    m.body(Paint, block((1.8, 1.3, 1.95), 0.05).at(0.0, 1.68, -0.64), WHITE);
    for k in 0..9 {
        m.pair(Paint, block((0.025, 1.12, 0.045), 0.01).at(0.905, 1.68, -1.5 + k as f32 * 0.215), WHITE);
    }
    m.body(Paint, block((1.86, 0.2, 2.0), 0.03).at(0.0, 1.12, -0.64), color);
    m.body(Paint, block((1.86, 0.07, 2.0), 0.03).at(0.0, 2.33, -0.64), color);
    m.pair(Metal, Shape::tube(&[v(0.16, 1.1, -1.64), v(0.16, 2.28, -1.64)], |_| 0.018, 8), grey(0.6));
    // Two rear doors: their joint, hinges, handle, a reflective band, and the colours of the race on three sides
    m.body(Matt, block((0.014, 1.1, 0.012), 0.004).at(0.0, 1.70, -1.617), grey(0.02));
    for y in [1.32, 1.70, 2.10] {
        m.pair(Metal, block((0.16, 0.045, 0.03), 0.01).at(0.80, y, -1.622), grey(0.6));
    }
    m.pair(Metal, block((0.05, 0.16, 0.05), 0.015).at(0.16, 1.46, -1.65), grey(0.7));
    for k in 0..8 {
        let c = if k % 2 == 0 { Vec4::new(0.75, 0.03, 0.02, 1.0) } else { WHITE };
        m.body(Paint, block((0.215, 0.07, 0.012), 0.004).at((k as f32 - 3.5) * 0.22, 1.27, -1.622), c);
    }
    // Pressed panels: ribs above and below the name, aluminium edges with their rivets
    for y in [1.42, 1.47, 1.52, 1.57, 1.62, 2.16, 2.21] {
        m.pair(Paint, block((0.60, 0.018, 0.018), 0.007).at(0.46, y, -1.618), WHITE);
    }
    for s in [1.0f32, -1.0] {
        m.body(Metal, block((0.05, 1.12, 0.05), 0.012).at(s * 0.885, 1.76, -1.60), grey(0.72));
        for k in 0..12 {
            m.body(Metal, Shape::sphere(0.009, 6).at(s * 0.885, 1.27 + k as f32 * 0.088, -1.627), grey(0.45));
        }
    }
    m.pair(Metal, block((0.05, 0.05, 1.96), 0.012).at(0.905, 2.27, -0.64), grey(0.72));
    m.pair(Metal, block((0.05, 0.05, 1.96), 0.012).at(0.905, 1.24, -0.64), grey(0.72));
    // Marker lamps under the roof, a plate and mudguards at the back
    for x in [-0.66, -0.33, 0.0, 0.33, 0.66] {
        m.body(Paint, block((0.075, 0.032, 0.022), 0.009).at(x, 2.335, -1.648), Vec4::new(0.95, 0.24, 0.02, 1.0));
    }
    m.body(Paint, block((0.42, 0.10, 0.014), 0.006).at(0.0, 0.88, -1.652), WHITE);
    m.pair(Metal, pipe(&[v(0.05, 0.56, -1.66), v(0.6, 0.56, -1.68), v(0.88, 0.60, -1.60)], 0.035), grey(0.85));
    let rear = Quat::from_rotation_x(-FRAC_PI_2);
    m.decals.push((Transform::from_xyz(0.0, 1.90, -1.668).with_rotation(rear), Vec2::new(1.42, 0.32)));
    for s in [1.0f32, -1.0] {
        m.decals.push((Transform::from_xyz(s * 0.925, 1.74, -0.64).with_rotation(Quat::from_rotation_y(-s * FRAC_PI_2) * rear), Vec2::new(1.62, 0.366)));
    }
    m.pair(Matt, block((0.36, 0.42, 0.02), 0.008).at(0.8, 0.42, -1.68), grey(0.015));
    m.exhaust(&[v(0.62, 0.66, 0.25), v(0.8, 0.8, 0.36), v(0.8, 1.5, 0.36), v(0.8, 2.5, 0.36), v(0.8, 2.62, 0.3)], 0.06);
    m.lamp(Headlamp, (0.3, 0.16, 0.05), v(0.66, 0.92, 1.68));
    m.lamp(Brake, (0.26, 0.1, 0.03), v(0.66, 0.78, -1.68));
    m.driver(v(0.0, 1.0, 0.8), 0.98, grey(0.09), color);
    m.stripes(0.24, 0.08, WHITE);
    m.wheel(0.82, 1.02, 0.42, 0.32, 0.0, false);
    m.wheel(0.82, -0.32, 0.42, 0.36, 0.0, false);
    m.wheel(0.82, -1.2, 0.42, 0.36, 0.0, false);
    m
}

/// A flat pane given by its corners, facing away from the cab
fn quad_sheet(p: [Vec3; 4]) -> Shape {
    let mut s = Shape::default();
    let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
    let k = p.map(|q| s.vertex(q, n, Vec2::ZERO, Vec4::ONE));
    s.quad(k[0], k[1], k[2], k[3]);
    s
}

fn coupe(color: Vec4) -> Model {
    use Finish::*;
    let mut m = Model::new(v(0.17, 1.00, -0.22), (v(0.17, 0.72, 0.28), 1.1));
    // Lower body, from the splitter to the diffuser: pinched at the waist, wide at the axles
    m.body(
        Paint,
        Shape::loft(
            &[
                (-1.7, 0.66, 0.34, 0.66, 5.0),
                (-1.58, 0.74, 0.28, 0.74, 5.0),
                (-1.2, 0.76, 0.24, 0.79, 5.0),
                (-0.6, 0.74, 0.2, 0.75, 5.0),
                (0.0, 0.73, 0.2, 0.71, 5.0),
                (0.6, 0.74, 0.2, 0.7, 5.0),
                (1.1, 0.75, 0.22, 0.67, 4.6),
                (1.45, 0.72, 0.25, 0.58, 4.0),
                (1.66, 0.64, 0.28, 0.48, 3.4),
                (1.74, 0.56, 0.3, 0.42, 3.0),
            ],
            56,
        ),
        color,
    );
    // Flared arches
    for (z, r) in [(1.06f32, 0.36f32), (-1.06, 0.36)] {
        let arch: Vec<Vec<Vec3>> = (0..=20)
            .map(|j| {
                let a = j as f32 / 20.0 * PI;
                (0..=8)
                    .map(|i| {
                        let f = i as f32 / 8.0;
                        let radius = r + 0.05 + (f * FRAC_PI_2).cos() * 0.1;
                        v(0.7 + (f * FRAC_PI_2).sin() * 0.32, r + a.sin() * radius, z + a.cos() * radius)
                    })
                    .collect()
            })
            .collect();
        let sheet = Shape::grid(&arch, false).smooth(3.0);
        let mut other = sheet.clone().flipped();
        other.vertices.iter_mut().for_each(|p| p.normal = -p.normal);
        m.pair(Paint, sheet, color);
        m.pair(Paint, other, color);
    }
    // Greenhouse: glass all round, painted roof
    let cabin = Shape::loft(&[(-1.12, 0.46, 0.7, 0.8, 3.0), (-0.85, 0.54, 0.68, 1.0, 3.2), (-0.45, 0.57, 0.66, 1.14, 3.4), (0.0, 0.57, 0.66, 1.15, 3.4), (0.35, 0.55, 0.66, 1.0, 3.2), (0.72, 0.5, 0.64, 0.74, 3.0)], 44);
    m.body(Glass, cabin, Vec4::ONE);
    // Under the glass a dark cabin: the bodywork must not go on inside it
    m.body(Matt, Shape::loft(&[(-1.08, 0.44, 0.6, 0.812, 4.6), (-0.6, 0.53, 0.6, 0.768, 5.0), (0.0, 0.545, 0.6, 0.728, 5.0), (0.62, 0.49, 0.6, 0.722, 4.8)], 36), grey(0.016));
    // Pillars carry the roof, a black seal runs along the foot of the glass
    m.pair(Paint, pipe(&[v(0.50, 0.70, 0.71), v(0.525, 0.91, 0.43), v(0.47, 1.10, 0.13)], 0.030), color);
    m.pair(Matt, pipe(&[v(0.565, 0.72, -0.34), v(0.572, 0.90, -0.34), v(0.52, 1.09, -0.34)], 0.030), CARBON);
    m.pair(Paint, pipe(&[v(0.455, 1.08, -0.60), v(0.495, 0.95, -0.84), v(0.47, 0.78, -1.10)], 0.082), color);
    m.pair(Matt, pipe(&[v(0.47, 0.80, -1.12), v(0.555, 0.765, -0.6), v(0.565, 0.73, 0.0), v(0.51, 0.70, 0.70)], 0.016), CARBON);
    m.body(Paint, Shape::loft(&[(-0.72, 0.46, 1.05, 1.1, 3.0), (-0.45, 0.52, 1.08, 1.17, 3.0), (0.0, 0.52, 1.09, 1.18, 3.0), (0.16, 0.48, 1.07, 1.13, 3.0)], 36), color);
    // Splitter, skirts, diffuser with fins
    m.body(Matt, block((1.72, 0.03, 0.5), 0.012).at(0.0, 0.2, 1.62), CARBON);
    m.pair(Matt, block((0.12, 0.05, 1.3), 0.02).at(0.76, 0.2, 0.0), CARBON);
    m.body(Matt, block((1.3, 0.04, 0.4), 0.015).moved(Transform::from_xyz(0.0, 0.27, -1.66).with_rotation(Quat::from_rotation_x(0.3))), CARBON);
    for x in [-0.45, -0.15, 0.15, 0.45] {
        m.body(Matt, block((0.02, 0.16, 0.36), 0.008).at(x, 0.24, -1.68), CARBON);
    }
    // Bonnet vents and front intake
    m.pair(Matt, block((0.2, 0.02, 0.26), 0.008).moved(Transform::from_xyz(0.3, 0.69, 1.05).with_rotation(Quat::from_rotation_x(0.1))), grey(0.01));
    m.body(Matt, block((0.9, 0.13, 0.05), 0.03).at(0.0, 0.34, 1.7), grey(0.008));
    // Big wing on swan-neck struts
    m.body(Matt, block((1.66, 0.035, 0.36), 0.016).moved(Transform::from_xyz(0.0, 1.3, -1.56).with_rotation(Quat::from_rotation_x(-0.14))), CARBON);
    m.pair(Matt, block((0.022, 0.20, 0.47), 0.010).at(0.84, 1.28, -1.56), CARBON);
    m.pair(Paint, block((0.030, 0.035, 0.48), 0.012).at(0.84, 1.385, -1.56), color);
    m.pair(Paint, block((0.028, 0.12, 0.14), 0.012).moved(Transform::from_xyz(0.84, 1.17, -1.70).with_rotation(Quat::from_rotation_x(0.45))), color);
    for s in [1.0f32, -1.0] {
        m.decals.push((Transform::from_xyz(s * 0.8555, 1.28, -1.56).with_rotation(outward(s)), Vec2::new(0.40, 0.090)));
    }
    m.pair(Metal, pipe(&[v(0.4, 0.74, -1.3), v(0.4, 1.1, -1.34), v(0.4, 1.38, -1.42), v(0.4, 1.32, -1.54)], 0.024), grey(0.25));
    m.lamp(Headlamp, (0.34, 0.075, 0.05), v(0.46, 0.55, 1.6));
    m.lamp(Brake, (0.4, 0.06, 0.03), v(0.42, 0.62, -1.7));
    m.exhaust(&[v(0.13, 0.4, -1.3), v(0.13, 0.37, -1.6), v(0.13, 0.37, -1.78)], 0.055);
    m.exhaust(&[v(-0.13, 0.4, -1.3), v(-0.13, 0.37, -1.6), v(-0.13, 0.37, -1.78)], 0.055);
    m.driver(v(0.17, 0.36, -0.16), 0.82, grey(0.09), color);
    m.stripes(0.22, 0.06, WHITE);
    m.wheel(0.86, 1.06, 0.36, 0.28, 0.04, false);
    m.wheel(0.87, -1.06, 0.36, 0.34, 0.07, false);
    m
}

/// Where a vehicle stands and how it is turned, slides and tricks included
pub fn stance(pos: Vec3, rot: Quat, body: &aikart_sim::physics::Body) -> Transform {
    let mut at = Transform::from_translation(pos).with_rotation(rot * body.tilt * Quat::from_rotation_y(body.swing));
    if body.trick > 0.0 {
        // A full turn in the air, on the spot or on its side, about the middle of the vehicle
        let f = 1.0 - body.trick / aikart_sim::physics::TRICK_TIME;
        let angle = f * f * (3.0 - 2.0 * f) * std::f32::consts::TAU * (body.trick_kind as f32).signum();
        let turn = if body.trick_kind.abs() == 1 { Quat::from_rotation_y(angle) } else { Quat::from_rotation_z(angle) };
        let middle = Vec3::Y * 0.75;
        at.translation = at.translation + at.rotation * (middle - turn * middle);
        at.rotation *= turn;
    }
    at
}

/// Mouths of the exhausts and the way they point, for the flames of a boost
pub fn pipes(kind: VehicleKind) -> Vec<(Vec3, Vec3)> {
    match kind {
        VehicleKind::Kart => vec![(v(0.36, 0.66, -1.70), v(0.0, 0.27, -0.96)), (v(-0.36, 0.66, -1.70), v(0.0, 0.27, -0.96))],
        VehicleKind::Buggy => vec![(v(0.24, 1.76, -1.50), v(0.0, 0.92, -0.39))],
        VehicleKind::Truck => vec![(v(0.80, 2.62, 0.30), v(0.0, 0.89, -0.44))],
        VehicleKind::Drift => vec![(v(0.13, 0.37, -1.78), v(0.0, 0.10, -0.99)), (v(-0.13, 0.37, -1.78), v(0.0, 0.10, -0.99))],
    }
}

/// Finishes shared by all the vehicles
#[derive(Resource, Clone)]
pub struct Finishes(pub HashMap<Finish, Handle<StandardMaterial>>);
impl FromWorld for Finishes {
    fn from_world(world: &mut World) -> Self {
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let base = StandardMaterial::default();
        let mut map = HashMap::new();
        map.insert(
            Finish::Paint,
            materials.add(StandardMaterial { perceptual_roughness: 0.34, metallic: 0.55, reflectance: 0.22, clearcoat: 0.34, clearcoat_perceptual_roughness: 0.05, ..base.clone() }),
        );
        map.insert(Finish::Matt, materials.add(StandardMaterial { perceptual_roughness: 0.74, reflectance: 0.24, ..base.clone() }));
        map.insert(Finish::Metal, materials.add(StandardMaterial { perceptual_roughness: 0.11, metallic: 1.0, reflectance: 0.8, ..base.clone() }));
        map.insert(Finish::Rubber, materials.add(StandardMaterial { perceptual_roughness: 0.74, reflectance: 0.26, ..base.clone() }));
        map.insert(
            Finish::Glass,
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.03, 0.035, 0.045, 0.72),
                perceptual_roughness: 0.04,
                reflectance: 0.7,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..base.clone()
            }),
        );
        map.insert(
            Finish::Headlamp,
            materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.92, 0.95), perceptual_roughness: 0.12, emissive_exposure_weight: 1.0, opaque_render_method: OpaqueRendererMethod::Forward, emissive: LinearRgba::rgb(4200.0, 4000.0, 3600.0), ..base.clone() }),
        );
        map.insert(Finish::Ember, materials.add(StandardMaterial { base_color: Color::srgb(0.5, 0.05, 0.01), perceptual_roughness: 0.3, emissive: LinearRgba::rgb(7.0, 1.55, 0.34), ..base }));
        Self(map)
    }
}

#[derive(Component)]
pub struct KartRoot(pub usize);
#[derive(Component)]
pub(crate) struct Sprung(pub(crate) usize);
#[derive(Component)]
pub(crate) struct Helmet(usize);
#[derive(Component)]
pub(crate) struct SteeringWheel(usize, Quat);
#[derive(Component)]
pub(crate) struct WheelPivot {
    kart: usize,
    front: bool,
    camber: f32,
}
#[derive(Component)]
pub(crate) struct WheelSpin {
    kart: usize,
    ratio: f32,
}
#[derive(Component)]
pub(crate) struct BrakeLamp(usize);

pub fn spawn(commands: &mut Commands, race: &Race, library: &Library, finishes: &Finishes, shine: &super::materials::Shine, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let sticker = materials.add(StandardMaterial { base_color_texture: Some(library.logo.clone()), alpha_mode: AlphaMode::Mask(0.5), perceptual_roughness: 0.35, reflectance: 0.3, ..default() });
    for (i, kart_state) in race.world.karts.iter().enumerate() {
        let color = rgb(kart_state.color);
        let kind = kart_state.body.vehicle;
        let model = match kind {
            VehicleKind::Kart => kart(color),
            VehicleKind::Buggy => buggy(color),
            VehicleKind::Truck => truck(color),
            VehicleKind::Drift => coupe(color),
        };
        commands.spawn((
            Level,
            Shade(i),
            Mesh3d(meshes.add(shade(&model).mesh())),
            MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, depth_bias: 60.0, cull_mode: None, ..default() })),
            bevy::light::NotShadowCaster,
            Transform::default(),
        ));
        let brake = materials.add(StandardMaterial { base_color: Color::srgb(0.35, 0.01, 0.01), perceptual_roughness: 0.2, ..default() });
        let mut by_bone: HashMap<Bone, Vec<(Finish, Handle<Mesh>)>> = HashMap::new();
        for ((finish, bone), mut shape) in model.parts {
            let mesh = if matches!(finish, Finish::Paint | Finish::Metal | Finish::Matt | Finish::Rubber) {
                // The shader draws the gaps between the panels from the place on the bodywork
                for p in &mut shape.vertices {
                    p.uv = if bone == Bone::Body { Vec2::new(p.pos.z, p.pos.y) } else { Vec2::new(p.pos.z, -9.0) };
                }
                shape.textured()
            } else {
                shape.mesh()
            };
            by_bone.entry(bone).or_default().push((finish, meshes.add(mesh)));
        }
        let material = |f: Finish| finishes.0.get(&f).unwrap_or(&brake).clone();
        let attach = |parent: &mut ChildSpawnerCommands, bone: Bone| {
            for (finish, mesh) in by_bone.get(&bone).into_iter().flatten() {
                let polished = match finish {
                    Finish::Paint => Some(&shine.lacquer),
                    Finish::Metal => Some(&shine.chrome),
                    Finish::Glass => Some(&shine.glass),
                    Finish::Rubber | Finish::Matt => Some(&shine.rubber),
                    _ => None,
                };
                if let Some(polished) = polished {
                    parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(polished.clone())));
                    continue;
                }
                let mut e = parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material(*finish))));
                if *finish == Finish::Brake {
                    e.insert(BrakeLamp(i));
                }
            }
        };
        commands.spawn((Level, KartRoot(i), Transform::default(), Visibility::default())).with_children(|root| {
            root.spawn((Sprung(i), Transform::default(), Visibility::default())).with_children(|body| {
                attach(body, Bone::Body);
                // Stickers lie on the bodywork, to be read from behind
                for (at, size) in &model.decals {
                    let mut s = Shape::default();
                    let ids = [(1.0, -1.0, 0.0, 1.0), (-1.0, -1.0, 1.0, 1.0), (-1.0, 1.0, 1.0, 0.0), (1.0, 1.0, 0.0, 0.0f32)]
                        .map(|(x, z, a, b): (f32, f32, f32, f32)| s.vertex(v(x * size.x / 2.0, 0.0, z * size.y / 2.0), Vec3::Y, Vec2::new(a, b), Vec4::ONE));
                    s.quad(ids[0], ids[1], ids[2], ids[3]);
                    body.spawn((Mesh3d(meshes.add(s.textured())), MeshMaterial3d(sticker.clone()), *at, bevy::light::NotShadowCaster));
                }
                body.spawn((Helmet(i), Transform::from_translation(model.head), Visibility::default())).with_children(|p| attach(p, Bone::Head));
                let rest = Quat::from_rotation_x(-model.steering.1);
                body.spawn((SteeringWheel(i, rest), Transform::from_translation(model.steering.0).with_rotation(rest), Visibility::default()))
                    .with_children(|p| attach(p, Bone::Steering));
                for p in &model.tails {
                    let mut lamp = body.spawn((Transform::from_translation(*p), Visibility::default(), super::glints::Glint { light: Vec3::new(1.0, 0.03, 0.015) * 34.0, radius: 0.09, kart: Some(i) }));
                    if race.daylight.night > 0.5 {
                        lamp.insert(super::air::Halo::TAIL);
                    }
                }
                // Two lamps for the player, one in the middle for each of the others
                let middle = [model.lamps.iter().sum::<Vec3>() / model.lamps.len().max(1) as f32];
                {
                    for lamp in if i == 0 { &model.lamps[..model.lamps.len().min(2)] } else { &middle[..] } {
                        body.spawn((
                            Beam(i),
                            SpotLight { intensity: 0.0, range: 90.0, radius: 0.06, outer_angle: 0.62, inner_angle: 0.2, shadow_maps_enabled: false, color: Color::srgb(1.0, 0.95, 0.86), ..default() },
                            Transform::from_translation(*lamp + Vec3::Z * 0.1).looking_to(v(0.0, -0.1, 1.0), Vec3::Y),
                        ));
                    }
                }
            });
            if i == 0 {
                root.spawn((Bounce(i), PointLight { color: Color::srgb(1.0, 0.87, 0.72), intensity: 0.0, range: 6.0, radius: 0.5, ..default() }, Transform::from_xyz(0.8, 2.4, -2.4)));
            }
            for (k, w) in model.wheels.iter().enumerate() {
                let _ = w.width;
                root.spawn((
                    WheelPivot { kart: i, front: w.front, camber: w.camber },
                    Transform::from_translation(w.at),
                    Visibility::default(),
                ))
                .with_children(|p| {
                    p.spawn((WheelSpin { kart: i, ratio: kind.spec().wheel_radius / w.radius }, Transform::default(), Visibility::default()))
                        .with_children(|p| attach(p, Bone::Tyre(k)));
                });
            }
        });
    }
}

#[derive(Component)]
pub struct Beam(usize);

/// What the lamps of a vault, all together, send back on the vehicle: the one the camera follows never sinks into the dark
#[derive(Component)]
pub struct Bounce(usize);

pub fn bounce(race: Option<Res<Race>>, view: Res<View>, time: Res<Time>, mut lamps: Query<(&Bounce, &mut PointLight)>) {
    let Some(race) = race else { return };
    for (lamp, mut light) in &mut lamps {
        let inside = lamp.0 == view.kart && race.world.track.in_tunnel(race.world.karts[lamp.0].body.t);
        let goal = if inside { 900_000.0 * lerp(1.0, 0.0007, race.daylight.night) } else { 0.0 };
        let ease = if view.snap { 1.0 } else { 1.0 - (-4.0 * time.delta_secs()).exp() };
        let next = light.intensity + (goal - light.intensity) * ease;
        if (next - light.intensity).abs() > goal.max(1.0) * 1e-3 {
            light.intensity = next;
        }
    }
}

/// The dark patch under a vehicle: whatever the weather and the hour, it keeps it on the ground
#[derive(Component)]
pub(crate) struct Shade(usize);

fn shade(model: &Model) -> Shape {
    let reach = model.wheels.iter().fold(Vec2::ZERO, |r, w| r.max(Vec2::new(w.at.x.abs() + w.width * 0.5, w.at.z.abs() + w.radius * 0.5)));
    let (cols, rows) = (26usize, 36usize);
    let size = reach + Vec2::splat(0.95);
    let mut s = Shape::default();
    for j in 0..=rows {
        for i in 0..=cols {
            let p = Vec2::new(i as f32 / cols as f32 * 2.0 - 1.0, j as f32 / rows as f32 * 2.0 - 1.0) * size;
            // Under the floor, soft towards the outside: it must reach past the bumper, where the camera sees it
            let out = (p.abs() - reach * Vec2::new(0.92, 0.97)).max(Vec2::ZERO).length();
            let floor = 0.72 * smoothstep(0.84, 0.0, out);
            // Where the tyres touch, almost black
            let touch = model.wheels.iter().fold(0.0f32, |a, w| {
                let d = (p - w.at.xz()).abs() - Vec2::new(w.width * 0.42, 0.10);
                a.max(smoothstep(0.42, 0.0, d.max(Vec2::ZERO).length()))
            });
            let edge = smoothstep(1.0, 0.8, (p / size).abs().max_element());
            s.vertex(v(p.x, 0.0, p.y), Vec3::Y, Vec2::ZERO, Vec4::new(0.0, 0.0, 0.0, floor.max(touch * 0.95) * edge));
        }
    }
    let row = cols as u32 + 1;
    for j in 0..rows as u32 {
        for i in 0..cols as u32 {
            let a = j * row + i;
            s.quad(a, a + row, a + row + 1, a + 1);
        }
    }
    s
}

/// Polished steel mirrors the sky: under the clouds it is grey, never white
pub fn dull(race: Option<Res<Race>>, finishes: Res<Finishes>, shine: Res<super::materials::Shine>, mut last: Local<i32>, mut materials: ResMut<Assets<StandardMaterial>>, mut polished: ResMut<Assets<super::materials::CarMaterial>>) {
    let Some(race) = race else { return };
    // By steps: each change sends the vehicles to the card again
    let inside = race.world.track.in_tunnel(race.world.karts[0].body.t);
    let night = race.daylight.night > 0.5;
    let step = (super::sky::overcast(&race.world.weather.sky) * 8.0).round() as i32 + 1 + inside as i32 * 100 + night as i32 * 1000;
    if step == *last {
        return;
    }
    *last = step;
    for handle in [&shine.lacquer, &shine.chrome, &shine.gold, &shine.glass, &shine.rubber] {
        if let Some(m) = polished.get_mut(handle) {
            let options = &mut m.into_inner().extension.settings.options;
            options.y = inside as u32 as f32;
            // The coins must be seen from afar, whatever they mirror
            options.z = if night { 0.45 } else if inside { 720.0 } else { 1500.0 };
        }
    }
    let k = 1.0 - 0.52 * (step % 100 - 1) as f32 / 8.0;
    // Lit headlamps must show against the daylight that is left
    if let Some(m) = finishes.0.get(&Finish::Headlamp).and_then(|h| materials.get_mut(h)) {
        let lit = if night { 1.0 } else { 1.0 + 3.0 * (step % 100 - 1) as f32 / 8.0 + 3.0 * inside as u32 as f32 };
        m.into_inner().emissive = LinearRgba::rgb(4200.0 * lit, 4000.0 * lit, 3600.0 * lit);
    }
    if let Some(m) = finishes.0.get(&Finish::Metal).and_then(|h| materials.get_mut(h)) {
        m.into_inner().base_color = Color::linear_rgb(k * 0.88, k * 0.94, k * 1.04);
    }
}

/// Lays the patches on the road, fainter and wider as the vehicle leaves the ground
pub fn cast(race: Option<Res<Race>>, roots: Query<(&KartRoot, &Transform, &Visibility), Without<Shade>>, mut shades: Query<(&Shade, &mut Transform, &mut Visibility), Without<KartRoot>>) {
    let Some(race) = race else { return };
    let track = &race.world.track;
    for (shade, mut at, mut visible) in &mut shades {
        let Some((_, root, shown)) = roots.iter().find(|r| r.0 .0 == shade.0) else { continue };
        let b = &race.world.karts[shade.0].body;
        let pos = race.pose(shade.0).pos;
        let ground = if b.airborne || b.falling { track.frame(b.t).pos.y.min(pos.y) } else { pos.y };
        let height = pos.y - ground;
        let ahead = (root.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
        let up = if b.airborne { track.frame(b.t).tangent.cross(track.frame(b.t).left).normalize_or(Vec3::Y) } else { b.normal };
        let up = if up.y < 0.0 { -up } else { up };
        *at = Transform::from_translation(pos.with_y(ground) + up * 0.055).looking_to(-(ahead - up * ahead.dot(up)), up).with_scale(Vec3::splat(1.0 + height * 0.12));
        // Flat as it is, the uneven snow of the bank would cut it in triangles
        let banked = race.world.weather.snow_cover > 0.3 && track.locate(pos.x, pos.z).1.abs() > track.width() / 2.0 - 0.6;
        visible.set_if_neq(if b.falling || banked || height > 2.2 || *shown == Visibility::Hidden { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// Places the vehicles between two steps of the simulation
pub fn pose(
    race: Option<Res<Race>>,
    time: Res<Time>,
    mut roots: Query<(&KartRoot, &mut Transform, &mut Visibility)>,
    mut bodies: Query<(&Sprung, &mut Transform), Without<KartRoot>>,
    mut pivots: Query<(&WheelPivot, &mut Transform), (Without<KartRoot>, Without<Sprung>)>,
    mut spins: Query<(&WheelSpin, &mut Transform), (Without<KartRoot>, Without<Sprung>, Without<WheelPivot>)>,
    mut heads: Query<(&Helmet, &mut Transform), (Without<KartRoot>, Without<Sprung>, Without<WheelPivot>, Without<WheelSpin>)>,
    mut steering: Query<(&SteeringWheel, &mut Transform), (Without<KartRoot>, Without<Sprung>, Without<WheelPivot>, Without<WheelSpin>, Without<Helmet>)>,
    lamps: Query<(&BrakeLamp, &MeshMaterial3d<StandardMaterial>)>,
    mut beams: Query<(&Beam, &mut SpotLight, &mut Visibility), Without<KartRoot>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    daylight: Res<super::sky::Daylight>,
    view: Res<View>,
    camera: Single<&Transform, (With<Camera3d>, Without<KartRoot>, Without<Sprung>, Without<WheelPivot>, Without<WheelSpin>, Without<Helmet>, Without<SteeringWheel>)>,
) {
    let Some(race) = race else { return };
    // Nobody may stand between the eye and the vehicle it follows
    let (eye, seen) = (camera.translation, race.pose(view.kart).pos + Vec3::Y * 0.8);
    let line = seen - eye;
    let hides = |p: Vec3| {
        let f = (p - eye).dot(line) / line.length_squared().max(0.01);
        let reach = (p - eye - line * f.clamp(0.0, 1.0)).length();
        view.fixed.is_none() && f < 0.8 && reach < 1.9
    };
    // Nor fill the picture with its flank
    let brushes = |p: Vec3, kind: VehicleKind| view.fixed.is_none() && p.distance(eye) < if kind == VehicleKind::Truck { 4.6 } else { 2.9 };
    let karts = &race.world.karts;
    let now = time.elapsed_secs();
    for (root, mut at, mut visible) in &mut roots {
        let k = &karts[root.0];
        let pose = race.pose(root.0);
        *at = stance(pose.pos, pose.rot, &k.body);
        let blink = k.respawn > 0.0 && (now * 9.0).fract() < 0.4;
        *visible = if k.out || blink || (view.alone && root.0 > 0) || (root.0 != view.kart && (hides(pose.pos + Vec3::Y * 0.8) || brushes(pose.pos + Vec3::Y * 1.0, k.body.vehicle))) { Visibility::Hidden } else { Visibility::Inherited };
    }
    for (body, mut at) in &mut bodies {
        let b = &karts[body.0].body;
        let pace = (b.forward.abs() / 26.0).min(1.0);
        let d = b.wheel_spin * b.spec().wheel_radius;
        let seed = body.0 as f32 * 7.3;
        // Fine texture of the road under way, tremor of the engine at rest
        let road = ((d * 9.3 + seed).sin() * 0.5 + (d * 15.7 + seed * 2.0).sin() * 0.3) * (0.003 + 0.006 * pace);
        let idle = (now * 74.0 + seed).sin() * 0.0022 * (1.0 - pace);
        at.translation.y = b.susp.heave + road + idle;
        at.rotation = Quat::from_euler(EulerRot::XZY, b.susp.pitch + road * 0.5, b.susp.roll + idle * 0.8, 0.0);
    }
    for (pivot, mut at) in &mut pivots {
        let b = &karts[pivot.kart].body;
        let steer = if pivot.front { b.wheel_angle } else { 0.0 };
        at.rotation = Quat::from_rotation_y(steer) * Quat::from_rotation_z(pivot.camber);
    }
    for (spin, mut at) in &mut spins {
        let b = &karts[spin.kart].body;
        let ahead = b.forward / b.spec().wheel_radius * STEP * (race.blend - 1.0);
        at.rotation = Quat::from_rotation_x((b.wheel_spin + ahead) * spin.ratio);
    }
    for (head, mut at) in &mut heads {
        let b = &karts[head.0].body;
        let look = Quat::from_euler(EulerRot::YXZ, b.wheel_angle * 0.8, -b.susp.pitch * 0.6, -b.susp.roll * 0.9 - b.wheel_angle * 0.55);
        at.rotation = look;
    }
    for (wheel, mut at) in &mut steering {
        at.rotation = wheel.1 * Quat::from_rotation_y(karts[wheel.0].body.wheel_angle * 2.6);
    }
    for (lamp, material) in &lamps {
        let on = karts[lamp.0].body.braking;
        // In a tunnel the same lamp would burn white
        let eased = if race.world.track.in_tunnel(karts[lamp.0].body.t) { 0.7 } else { 1.0 };
        if let Some(m) = materials.get_mut(&material.0) {
            let glow = eased * if on { 3.4 } else { 1.25 } * if daylight.night > 0.5 { 0.3 } else { 1.0 };
            // Red at its rim, and a heart that burns paler by day
            let heart = if daylight.night > 0.5 { 0.004 } else { 0.008 };
            let wanted = LinearRgba::rgb(glow, glow * heart, glow * heart * 0.6);
            if m.emissive != wanted {
                m.into_inner().emissive = wanted;
            }
        }
    }
    let inside = race.world.track.in_tunnel(karts[0].body.t);
    for (beam, mut light, mut visible) in &mut beams {
        let night = daylight.night > 0.5;
        // Those who follow must not bleach the back of the player's kart
        let full = if !night { 400_000.0 } else if beam.0 == 0 { 195_000.0 } else { 9_000.0 };
        // Right behind another vehicle one dips the headlights, or its back would turn white
        let pose = race.pose(beam.0);
        let ahead = pose.rot * Vec3::Z;
        let gap = (0..karts.len()).filter(|i| *i != beam.0).map(|i| race.pose(i).pos - pose.pos).filter(|d| d.dot(ahead) > 0.5 && d.normalize().dot(ahead) > 0.72).map(|d| d.length()).fold(16.0f32, f32::min);
        // Turned towards the trees, full beams would burn the first trunk white
        let b = &karts[beam.0].body;
        let along = ahead.dot(race.world.track.frame(b.t).heading);
        let clear = lerp(0.14, 1.0, smoothstep(0.72, 0.97, along)) * if b.off_road { 0.45 } else { 1.0 };
        light.intensity = full * (gap / 16.0).powi(2).max(0.08) * clear;
        visible.set_if_neq(if night || (inside && beam.0 == 0) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// The whole vehicle and its driver in one piece, for the ghost of the best lap
pub fn phantom(kind: VehicleKind) -> Shape {
    let white = Vec4::ONE;
    let model = match kind {
        VehicleKind::Kart => kart(white),
        VehicleKind::Buggy => buggy(white),
        VehicleKind::Truck => truck(white),
        VehicleKind::Drift => coupe(white),
    };
    let mut whole = Shape::default();
    for ((_, bone), shape) in &model.parts {
        let at = match bone {
            Bone::Body => Transform::IDENTITY,
            Bone::Head => Transform::from_translation(model.head),
            Bone::Steering => Transform::from_translation(model.steering.0).with_rotation(Quat::from_rotation_x(-model.steering.1)),
            Bone::Tyre(k) => Transform::from_translation(model.wheels[*k].at),
        };
        whole.add(shape, at);
    }
    whole
}
