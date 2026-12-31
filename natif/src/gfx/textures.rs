//! Every surface texture of the game, computed at start-up on all processor cores.
//!
//! Ground layers go into two texture arrays:
//! - albedo (sRGB) + height in alpha, used to interlock the layers when they blend
//! - normal xy + roughness + occlusion

use aikart_sim::noise::{cells_tiled, fbm_tiled, lerp, smoothstep};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::parallel_rows;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};

pub const LAYER_SIZE: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Layer {
    Grass = 0,
    Meadow = 1,
    Dirt = 2,
    Rock = 3,
    Asphalt = 4,
    Gravel = 5,
    Concrete = 6,
    Snow = 7,
    Plaster = 8,
    Masonry = 9,
    Tiles = 10,
    Planks = 11,
    /// Lichen-covered stone, for the rock seen from above
    Boulder = 12,
    /// Snow rolled by the wheels
    Packed = 13,
}
const LAYERS: [Layer; 14] = [
    Layer::Grass,
    Layer::Meadow,
    Layer::Dirt,
    Layer::Rock,
    Layer::Asphalt,
    Layer::Gravel,
    Layer::Concrete,
    Layer::Snow,
    Layer::Plaster,
    Layer::Masonry,
    Layer::Tiles,
    Layer::Planks,
    Layer::Boulder,
    Layer::Packed,
];

/// One texel of a surface. Colours are sRGB values in 0..1.
#[derive(Clone, Copy)]
struct Texel {
    color: Vec3,
    height: f32,
    rough: f32,
    ao: f32,
}

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t.clamp(0.0, 1.0)
}
fn rgb(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r, g, b)
}
fn hex(c: u32) -> Vec3 {
    Vec3::new((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32) / 255.0
}

/// A square canvas that wraps around, on which strokes are laid by height
struct Canvas {
    size: usize,
    texels: Vec<Texel>,
}

impl Canvas {
    fn new(size: usize, f: impl Fn(f32, f32) -> Texel + Sync) -> Self {
        let texels = parallel_rows(size, |y| {
            (0..size).map(|x| f((x as f32 + 0.5) / size as f32, (y as f32 + 0.5) / size as f32)).collect()
        });
        Self { size, texels }
    }

    /// A curved blade from root to tip, lit across its width, highest at the tip
    #[allow(clippy::too_many_arguments)]
    fn blade(&mut self, x: f32, y: f32, angle: f32, length: f32, width: f32, bend: f32, root: Vec3, tip: Vec3, h: (f32, f32)) {
        let steps = (length * 1.5) as usize + 2;
        let (mut px, mut py, mut a) = (x, y, angle);
        let step = length / steps as f32;
        for s in 0..steps {
            let f = s as f32 / steps as f32;
            let half = width * 0.5 * (1.0 - f * f) + 0.35;
            let (nx, ny) = (-a.sin(), a.cos());
            let reach = half.ceil() as i32;
            for k in -reach..=reach {
                let d = k as f32 / half;
                if d.abs() > 1.0 {
                    continue;
                }
                let ix = (px + nx * k as f32).floor() as i32;
                let iy = (py + ny * k as f32).floor() as i32;
                let n = self.size as i32;
                let i = (iy.rem_euclid(n) * n + ix.rem_euclid(n)) as usize;
                let height = lerp(h.0, h.1, f) - d * d * 0.03;
                let t = &mut self.texels[i];
                if height > t.height {
                    // Fold along the midrib: one half catches more light
                    let shade = 1.0 + d * 0.13;
                    t.color = mix(root, tip, f) * shade;
                    t.height = height;
                    t.rough = lerp(0.82, 0.62, f);
                    t.ao = lerp(0.45, 1.0, smoothstep(0.15, 0.75, height));
                }
            }
            px += a.cos() * step;
            py += a.sin() * step;
            a += bend / steps as f32;
        }
    }

    fn disc(&mut self, x: f32, y: f32, r: f32, color: Vec3, height: f32, rough: f32) {
        let reach = r.ceil() as i32;
        let n = self.size as i32;
        for j in -reach..=reach {
            for i in -reach..=reach {
                let d = ((i * i + j * j) as f32).sqrt() / r;
                if d > 1.0 {
                    continue;
                }
                let (ix, iy) = ((x as i32 + i).rem_euclid(n), (y as i32 + j).rem_euclid(n));
                let t = &mut self.texels[(iy * n + ix) as usize];
                let h = height + (1.0 - d * d).sqrt() * 0.08;
                if h > t.height {
                    *t = Texel { color: color * (0.8 + 0.25 * (1.0 - d)), height: h, rough, ao: 1.0 };
                }
            }
        }
    }
}

fn grass(size: usize) -> Canvas {
    let mut c = Canvas::new(size, |u, v| {
        let n = fbm_tiled(u * 12.0, v * 12.0, 12, 11, 5);
        let fine = fbm_tiled(u * 90.0, v * 90.0, 90, 12, 3);
        Texel {
            color: mix(hex(0x2b2417), hex(0x4a3f28), n * 0.5 + 0.5 + fine * 0.2),
            height: 0.12 + n * 0.05 + fine * 0.03,
            rough: 0.95,
            ao: 0.5,
        }
    });
    let mut rng = Rng::new(901);
    let s = size as f32;
    for i in 0..26_000 {
        let layer = i as f32 / 26_000.0;
        let (x, y) = (rng.f() * s, rng.f() * s);
        let patch = fbm_tiled(x / s * 5.0, y / s * 5.0, 5, 13, 3) * 0.5 + 0.5;
        let dry = rng.f() < 0.09 + patch * 0.08;
        let green = mix(hex(0x34521b), hex(0x5d7c2c), patch * 0.7 + rng.f() * 0.4);
        let tip = if dry { hex(0xa08f52) } else { mix(green * 1.25, hex(0x86a040), rng.f() * 0.5) };
        let root = if dry { hex(0x6a5a34) } else { green * 0.62 };
        let base = 0.12 + layer * 0.35;
        c.blade(
            x,
            y,
            rng.f() * std::f32::consts::TAU,
            rng.range(16.0, 46.0),
            rng.range(1.6, 3.4),
            rng.centered() * 1.6,
            root,
            tip,
            (base, base + rng.range(0.18, 0.42)),
        );
    }
    c
}

fn meadow(size: usize) -> Canvas {
    let mut c = Canvas::new(size, |u, v| {
        let n = fbm_tiled(u * 10.0, v * 10.0, 10, 31, 5);
        Texel {
            color: mix(hex(0x3a2f1c), hex(0x5d4c2c), n * 0.5 + 0.5),
            height: 0.12 + n * 0.06,
            rough: 0.95,
            ao: 0.5,
        }
    });
    let mut rng = Rng::new(902);
    let s = size as f32;
    for i in 0..21_000 {
        let layer = i as f32 / 21_000.0;
        let (x, y) = (rng.f() * s, rng.f() * s);
        let patch = fbm_tiled(x / s * 4.0, y / s * 4.0, 4, 33, 3) * 0.5 + 0.5;
        let dry = rng.f() < 0.25 + patch * 0.35;
        let green = mix(hex(0x4d5f22), hex(0x7a8a38), rng.f());
        let (root, tip) = if dry {
            (hex(0x7b683a), mix(hex(0xb9a263), hex(0xd2c080), rng.f()))
        } else {
            (green * 0.65, green * 1.25)
        };
        let base = 0.12 + layer * 0.35;
        c.blade(
            x,
            y,
            rng.f() * std::f32::consts::TAU,
            rng.range(22.0, 62.0),
            rng.range(1.4, 2.8),
            rng.centered() * 1.1,
            root,
            tip,
            (base, base + rng.range(0.2, 0.42)),
        );
    }
    // Clover
    for _ in 0..620 {
        let (x, y) = (rng.f() * s, rng.f() * s);
        let a = rng.f() * std::f32::consts::TAU;
        let green = mix(hex(0x3c6424), hex(0x568436), rng.f());
        let r = rng.range(4.0, 7.0);
        let h = rng.range(0.55, 0.8);
        for k in 0..3 {
            let b = a + k as f32 * std::f32::consts::TAU / 3.0;
            c.disc(x + b.cos() * r, y + b.sin() * r, r * 0.85, green, h, 0.6);
        }
    }
    c
}

fn dirt(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let broad = fbm_tiled(u * 6.0, v * 6.0, 6, 41, 5);
        let grain = fbm_tiled(u * 120.0, v * 120.0, 120, 42, 3);
        let warp = fbm_tiled(u * 14.0, v * 14.0, 14, 43, 3) * 0.02;
        let mut t = Texel {
            color: mix(hex(0x6d5638), hex(0xa58a5e), broad * 0.6 + 0.5 + grain * 0.18),
            height: 0.3 + broad * 0.1 + grain * 0.05,
            rough: 0.93,
            ao: 0.88 + broad * 0.12,
        };
        // Pebbles of three sizes, half buried
        for (scale, seed, share, top) in [(18.0, 51, 0.22, 0.42), (38.0, 52, 0.3, 0.26), (80.0, 53, 0.4, 0.14)] {
            let (d, _, id) = cells_tiled((u + warp) * scale, (v - warp) * scale, scale as i32, seed);
            if id < share {
                let r = 0.24 + id / share * 0.2;
                let edge = 1.0 - d / r;
                if edge > 0.0 {
                    let dome = (1.0 - (d / r).powi(2)).max(0.0).sqrt();
                    let h = 0.3 + broad * 0.1 + dome * top;
                    if h > t.height {
                        let tone = (id * 971.0).fract();
                        let stone = mix(hex(0x8c7f6b), hex(0xb9ad97), tone);
                        t = Texel {
                            color: stone * (0.86 + grain * 0.12),
                            height: h,
                            rough: 0.8,
                            ao: smoothstep(0.0, 0.35, edge) * 0.5 + 0.5,
                        };
                    }
                } else if d < r * 1.35 {
                    t.ao *= 0.72 + (d / r - 1.0) * 0.8;
                }
            }
        }
        t
    })
}

/// Decodes a picture shipped with the game
fn picture(bytes: &[u8], extension: &str) -> Image {
    Image::from_buffer(bytes, bevy::image::ImageType::Extension(extension), default(), true, ImageSampler::Default, RenderAssetUsages::all()).expect("picture of the game")
}

/// A painted surface: its relief is read from its light and shade, once the broad differences of colour are removed
fn painted(bytes: &[u8], light: f32) -> Canvas {
    let image = picture(bytes, "jpg");
    let n = image.width() as usize;
    let data = image.data.expect("decoded picture");
    let step = data.len() / (n * n);
    let color: Vec<Vec3> = (0..n * n).map(|i| Vec3::new(data[i * step] as f32, data[i * step + 1] as f32, data[i * step + 2] as f32) / 255.0).collect();
    let grey: Vec<f32> = color.iter().map(|c| c.dot(Vec3::new(0.3, 0.59, 0.11))).collect();
    // Average over a square around each point, in two passes that wrap around the edges
    let blur = |from: &[f32], reach: usize| -> Vec<f32> {
        let pass = |from: &[f32], along: usize, across: usize| -> Vec<f32> {
            let mut out = vec![0.0; n * n];
            for line in 0..n {
                let at = |k: usize| from[line * across + (k % n) * along];
                let mut sum: f32 = (0..=2 * reach).map(|k| at(k + n - reach)).sum();
                for k in 0..n {
                    out[line * across + k * along] = sum / (2 * reach + 1) as f32;
                    sum += at(k + reach + 1) - at(k + n - reach);
                }
            }
            out
        };
        pass(&pass(from, 1, n), n, 1)
    };
    let (fine, broad, wide) = (blur(&grey, 2), blur(&grey, 28), blur(&grey, 120));
    let mean = grey.iter().sum::<f32>() / (n * n) as f32;
    let texels = (0..n * n)
        .map(|i| {
            let relief = (fine[i] - broad[i]) * 1.5 + (grey[i] - fine[i]) * 0.5 + (broad[i] - wide[i]) * 0.9;
            let hollow = smoothstep(0.0, -0.16, fine[i] - broad[i]);
            Texel {
                // The large light and dark areas would betray the repetition from afar
                color: color[i] * light * (1.0 + (mean / wide[i].max(0.05) - 1.0) * 0.8),
                height: (0.5 + relief).clamp(0.0, 1.0),
                rough: 0.86 - (grey[i] - mean) * 0.2,
                ao: 1.0 - hollow * 0.55,
            }
        })
        .collect();
    Canvas { size: n, texels }
}

/// A picture with all its smaller versions, so that it does not sparkle from afar
fn with_levels(image: Image) -> Image {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut level = image.data.expect("decoded picture");
    let mut data = level.clone();
    let (mut a, mut b, mut mips) = (w, h, 1);
    while a > 1 && b > 1 {
        let (na, nb) = (a / 2, b / 2);
        level = parallel_rows(nb, |y| {
            (0..na)
                .flat_map(|x| {
                    let p = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| ((2 * y + j) * a + 2 * x + i) * 4);
                    let alpha = p.map(|k| level[k + 3] as f32 / 255.0);
                    let sum = alpha.iter().sum::<f32>();
                    let c = |k: usize| if sum <= 0.0 { level[p[0] + k] } else { byte(to_srgb((0..4).map(|q| to_linear(level[p[q] + k] as f32 / 255.0) * alpha[q]).sum::<f32>() / sum)) };
                    [c(0), c(1), c(2), byte(sum / 4.0)]
                })
                .collect()
        });
        data.extend(&level);
        (a, b, mips) = (na, nb, mips + 1);
    }
    let size = Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
    let mut out = self::image(size, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, mips, data);
    out.sampler = repeat_sampler(8);
    out
}
pub fn adverts() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/panneaux.jpg"), "jpg"))
}
pub fn logo() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/logo.png"), "png"))
}

fn asphalt(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let broad = fbm_tiled(u * 5.0, v * 5.0, 5, 81, 4);
        let (a1, a2, id) = cells_tiled(u * 150.0, v * 150.0, 150, 82);
        let (b1, _, id2) = cells_tiled(u * 72.0, v * 72.0, 72, 83);
        let grain = fbm_tiled(u * 256.0, v * 256.0, 256, 84, 2);
        // Stone chips standing out of the binder
        let chip = smoothstep(0.02, 0.22, a2 - a1);
        let big = if id2 < 0.3 { smoothstep(0.42, 0.25, b1) } else { 0.0 };
        let tone = if big > 0.5 { (id2 * 37.0).fract() } else { id };
        let binder = hex(0x26272a);
        let stone = mix(hex(0x3c3d40), hex(0x77746f), tone * tone);
        let cover = chip.max(big);
        let height = 0.35 + cover * 0.3 * (0.6 + tone * 0.6) + grain * 0.05 + broad * 0.05;
        Texel {
            color: mix(binder, stone, cover * 0.75) * (0.96 + broad * 0.16 + grain * 0.06),
            height,
            rough: lerp(0.93, 0.78, cover),
            ao: 0.62 + cover * 0.38,
        }
    })
}

fn gravel(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let wx = fbm_tiled(u * 30.0, v * 30.0, 30, 91, 2) * 0.006;
        let broad = fbm_tiled(u * 5.0, v * 5.0, 5, 92, 3);
        let mut best = Texel { color: hex(0x4c4438), height: 0.1, rough: 0.95, ao: 0.35 };
        for (scale, seed, lift) in [(30.0, 93, 0.0), (44.0, 94, 0.05), (63.0, 95, 0.1)] {
            let (d1, d2, id) = cells_tiled((u + wx) * scale, (v + wx) * scale, scale as i32, seed);
            let edge = smoothstep(0.0, 0.32, d2 - d1);
            let h = 0.12 + edge.sqrt() * 0.42 * (0.5 + id * 0.7) + lift * id + broad * 0.05;
            if h > best.height && d2 - d1 > 0.05 {
                let grain = fbm_tiled(u * 180.0, v * 180.0, 180, 96, 2);
                let tone = (id * 613.0).fract();
                let stone = mix(mix(hex(0x7d766b), hex(0xb3aa9a), tone), hex(0x8f7a60), (id * 131.0).fract() * 0.5);
                best = Texel {
                    color: stone * (0.9 + grain * 0.14),
                    height: h,
                    rough: 0.82,
                    ao: 0.4 + edge * 0.6,
                };
            }
        }
        best
    })
}

fn concrete(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let broad = fbm_tiled(u * 4.0, v * 4.0, 4, 101, 5);
        let grain = fbm_tiled(u * 170.0, v * 170.0, 170, 102, 3);
        let (d, _, id) = cells_tiled(u * 42.0, v * 42.0, 42, 103);
        let pore = if id < 0.35 { 1.0 - smoothstep(0.04, 0.05 + id * 0.35, d) } else { 0.0 };
        // Formwork: four joints per tile, tie holes on a grid
        let joint = |x: f32| {
            let f = (x * 2.0).fract();
            1.0 - smoothstep(0.0, 0.006, f.min(1.0 - f))
        };
        let seam = joint(u).max(joint(v));
        let hole_u = ((u * 4.0).fract() - 0.5) / 4.0;
        let hole_v = ((v * 4.0).fract() - 0.5) / 4.0;
        let hole = 1.0 - smoothstep(0.009, 0.012, hole_u.hypot(hole_v));
        let streak = smoothstep(0.1, 0.7, fbm_tiled(u * 16.0, v * 16.0, 16, 105, 3)) * 0.16;
        let base = mix(hex(0x8a877f), hex(0xaaa69c), broad * 0.6 + 0.5);
        Texel {
            color: base * (1.0 + grain * 0.08 - pore * 0.35 - seam * 0.4 - hole * 0.55 - streak),
            height: (0.6 + grain * 0.02 + broad * 0.03 - pore * 0.12 - seam * 0.2 - hole * 0.4).max(0.0),
            rough: 0.78 + grain * 0.06 + pore * 0.1,
            ao: 1.0 - seam * 0.5 - hole * 0.7 - pore * 0.3,
        }
    })
}

// The four layers of the buildings are pale: the colour of each house multiplies them.

fn plaster(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let broad = fbm_tiled(u * 4.0, v * 4.0, 4, 141, 5);
        let trowel = fbm_tiled(u * 22.0, v * 22.0, 22, 144, 4);
        let grain = fbm_tiled(u * 200.0, v * 200.0, 200, 145, 3);
        let line = (fbm_tiled(u * 5.0, v * 5.0, 5, 146, 5)).abs();
        let crack = (1.0 - smoothstep(0.0, 0.006, line)) * smoothstep(0.1, 0.35, fbm_tiled(u * 3.0, v * 3.0, 3, 147, 2));
        let tone = 0.87 + broad * 0.09 + trowel * 0.05 + grain * 0.03;
        Texel {
            color: rgb(tone, tone * 0.99, tone * 0.965) * (1.0 - crack * 0.3),
            height: (0.55 + trowel * 0.16 + grain * 0.06 - crack * 0.25).clamp(0.0, 1.0),
            rough: 0.9 + grain * 0.05,
            ao: 1.0 - crack * 0.4,
        }
    })
}

/// Rubble stones laid in rough courses, pointed with lime
fn masonry(size: usize) -> Canvas {
    Canvas::new(size, |u, v| {
        let wx = fbm_tiled(u * 14.0, v * 14.0, 14, 151, 3) * 0.022;
        let wy = fbm_tiled(u * 14.0, v * 14.0, 14, 152, 3) * 0.013;
        let (d1, d2, id) = cells_tiled((u + wx) * 9.0, (v + wy) * 18.0, 9, 153);
        let edge = d2 - d1;
        let stone = smoothstep(0.06, 0.2, edge);
        let grain = fbm_tiled(u * 90.0, v * 90.0, 90, 154, 4);
        let face = fbm_tiled(u * 24.0, v * 24.0, 24, 155, 4);
        let tone = (id * 713.0).fract();
        let warm = (id * 391.0).fract();
        let block = mix(mix(hex(0x8e8678), hex(0xcfc5b2), tone), hex(0xc2a27c), warm * warm * 0.7);
        let mortar = mix(hex(0xb8ad9a), hex(0xcabfac), grain * 0.5 + 0.5);
        Texel {
            color: mix(mortar * 0.86, block * (0.95 + face * 0.18 + grain * 0.1), stone),
            height: (0.22 + stone * (0.42 + (id - 0.5) * 0.3) + face * 0.12 * stone + grain * 0.04).clamp(0.0, 1.0),
            rough: 0.88 + grain * 0.06,
            ao: 0.5 + smoothstep(0.02, 0.26, edge) * 0.5,
        }
    })
}

/// Curved clay tiles: each row rests on the one below. v runs up the slope.
fn tiles(size: usize) -> Canvas {
    const ROWS: f32 = 8.0;
    const COLUMNS: f32 = 10.0;
    Canvas::new(size, |u, v| {
        let row = (v * ROWS).floor();
        let up = (v * ROWS).fract();
        let shifted = u * COLUMNS + if row as i32 % 2 == 0 { 0.5 } else { 0.0 };
        let column = shifted.floor().rem_euclid(COLUMNS);
        let id = hash3(column as i32, row as i32, 0, 161);
        let other = hash3(column as i32, row as i32, 1, 162);
        let across = (shifted.fract() - 0.5) * 2.0 + (other - 0.5) * 0.1;
        let dome = (1.0 - across * across).max(0.0).sqrt();
        // The rounded lower lip of the tile
        let lip = smoothstep(0.0, 0.05, up - (id - 0.5) * 0.06);
        let grain = fbm_tiled(u * 120.0, v * 120.0, 120, 163, 3);
        let moss = smoothstep(0.12, 0.5, fbm_tiled(u * 6.0, v * 6.0, 6, 164, 5)) * smoothstep(0.75, 0.2, dome);
        let under = 1.0 - smoothstep(0.78, 1.0, up);
        let tone = 0.62 + id * 0.34 + grain * 0.08;
        let clay = Vec3::new(tone, tone * (0.93 + other * 0.09), tone * (0.88 + other * 0.12));
        Texel {
            color: mix(clay, hex(0x6c7050), moss * 0.5) * (0.62 + 0.38 * under) * (0.72 + 0.28 * dome),
            height: (0.12 + dome * 0.42 + (1.0 - up) * 0.3 * lip + (id - 0.5) * 0.05).clamp(0.0, 1.0),
            rough: 0.78 + grain * 0.08 + moss * 0.1,
            ao: (0.4 + 0.6 * smoothstep(0.0, 0.5, dome)) * (0.45 + 0.55 * under),
        }
    })
}

/// Upright boards with their grain, knots and joints
fn planks(size: usize) -> Canvas {
    const BOARDS: f32 = 12.0;
    Canvas::new(size, |u, v| {
        let board = (u * BOARDS).floor();
        let across = (u * BOARDS).fract();
        let id = hash3(board as i32, 0, 0, 171);
        let slide = (id * 16.0).floor() / 16.0;
        let fibre = fbm_tiled(u * 96.0, (v + slide) * 6.0, 6, 172, 4);
        let ring = ((across * 3.0 + fbm_tiled(u * 12.0, (v + slide) * 3.0, 3, 173, 3) * 2.2) * 6.0).sin() * 0.5 + 0.5;
        let gap = 1.0 - smoothstep(0.015, 0.06, across.min(1.0 - across));
        let tone = 0.7 + id * 0.24 + fibre * 0.2 - ring * 0.08;
        Texel {
            color: Vec3::new(tone, tone * 0.96, tone * 0.9) * (1.0 - gap * 0.75),
            height: (0.62 + (id - 0.5) * 0.12 + fibre * 0.12 - ring * 0.05 - gap * 0.45).clamp(0.0, 1.0),
            rough: 0.74 + fibre * 0.12,
            ao: 1.0 - gap * 0.6,
        }
    })
}

/// How strong the relief of a layer is, in texels of height
fn relief(layer: Layer) -> f32 {
    match layer {
        Layer::Grass => 9.0,
        Layer::Meadow => 9.0,
        Layer::Dirt => 14.0,
        Layer::Rock => 34.0,
        Layer::Asphalt => 2.6,
        Layer::Gravel => 15.0,
        Layer::Concrete => 7.0,
        Layer::Snow => 12.0,
        Layer::Plaster => 9.0,
        Layer::Masonry => 30.0,
        Layer::Tiles => 46.0,
        Layer::Planks => 16.0,
        Layer::Boulder => 26.0,
        Layer::Packed => 14.0,
    }
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Linear colour + height, and normal + roughness + occlusion, at one mip level
#[derive(Clone, Copy)]
struct Shaded {
    color: Vec4,
    normal: Vec3,
    rough: f32,
    ao: f32,
}

fn shade(canvas: &Canvas, relief: f32) -> Vec<Shaded> {
    let n = canvas.size;
    parallel_rows(n, |y| {
        (0..n)
            .map(|x| {
                let at = |dx: usize, dy: usize| canvas.texels[((y + dy) % n) * n + (x + dx) % n].height;
                let gx = (at(1, 0) - at(n - 1, 0)) * 0.5 + (at(1, 1) - at(n - 1, 1) + at(1, n - 1) - at(n - 1, n - 1)) * 0.25;
                let gy = (at(0, 1) - at(0, n - 1)) * 0.5 + (at(1, 1) - at(1, n - 1) + at(n - 1, 1) - at(n - 1, n - 1)) * 0.25;
                let t = canvas.texels[y * n + x];
                let c = t.color.clamp(Vec3::ZERO, Vec3::ONE);
                Shaded {
                    color: Vec4::new(to_linear(c.x), to_linear(c.y), to_linear(c.z), t.height.clamp(0.0, 1.0)),
                    normal: Vec3::new(-gx * relief * 0.5, -gy * relief * 0.5, 1.0).normalize(),
                    rough: t.rough.clamp(0.04, 1.0),
                    ao: t.ao.clamp(0.0, 1.0),
                }
            })
            .collect()
    })
}

/// Halves a level. Averaged normals get shorter: the lost relief is turned into roughness,
/// so distant surfaces do not sparkle.
fn halve(level: &[Shaded], n: usize) -> Vec<Shaded> {
    let half = n / 2;
    parallel_rows(half, |y| {
        (0..half)
            .map(|x| {
                let s = [
                    level[2 * y * n + 2 * x],
                    level[2 * y * n + 2 * x + 1],
                    level[(2 * y + 1) * n + 2 * x],
                    level[(2 * y + 1) * n + 2 * x + 1],
                ];
                let sum = |f: fn(&Shaded) -> f32| s.iter().map(f).sum::<f32>() / 4.0;
                let color = s.iter().map(|t| t.color).sum::<Vec4>() / 4.0;
                let normal = s.iter().map(|t| t.normal).sum::<Vec3>() / 4.0;
                let length = normal.length().clamp(0.2, 1.0);
                let rough = sum(|t| t.rough);
                let alpha = rough * rough;
                let spread = (1.0 - length) * 0.8;
                Shaded {
                    color,
                    normal: normal / length,
                    rough: (alpha * alpha + spread).min(1.0).sqrt().sqrt(),
                    ao: sum(|t| t.ao),
                }
            })
            .collect()
    })
}

pub fn repeat_sampler(anisotropy: u16) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: anisotropy,
        ..default()
    })
}
pub fn clamp_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// Builds an image whose bytes already contain every mip level (layer by layer)
fn image(size: Extent3d, dimension: TextureDimension, format: TextureFormat, mips: u32, data: Vec<u8>) -> Image {
    let mut image = Image::new_uninit(size, dimension, format, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count = mips;
    image.data = Some(data);
    image
}

/// The finished textures, before they are handed to the engine
pub struct TextureSet {
    pub albedo: Image,
    pub surface: Image,
    pub noise: Image,
    pub cloud_shape: Image,
    pub cloud_detail: Image,
    pub foliage: Image,
    pub foliage_surface: Image,
    pub frosted: Image,
    pub frosted_surface: Image,
    pub bark: Image,
    pub bark_surface: Image,
}

pub fn build_all() -> TextureSet {
    let (albedo, surface) = ground_arrays();
    let (foliage, foliage_surface) = foliage_atlas(false);
    let (frosted, frosted_surface) = foliage_atlas(true);
    let (bark, bark_surface) = bark_maps();
    TextureSet {
        albedo,
        surface,
        noise: noise_map(),
        cloud_shape: cloud_shape(),
        cloud_detail: cloud_detail(),
        foliage,
        foliage_surface,
        frosted,
        frosted_surface,
        bark,
        bark_surface,
    }
}

/// Encodes a surface and all its mip levels: (albedo bytes, normal/roughness/occlusion bytes)
fn encode(mut level: Vec<Shaded>, size: usize) -> (Vec<u8>, Vec<u8>, u32) {
    let (mut color, mut surface, mut n, mut mips) = (vec![], vec![], size, 0);
    loop {
        for t in &level {
            color.extend([byte(to_srgb(t.color.x)), byte(to_srgb(t.color.y)), byte(to_srgb(t.color.z)), byte(t.color.w)]);
            surface.extend([byte(t.normal.x * 0.5 + 0.5), byte(t.normal.y * 0.5 + 0.5), byte(t.rough), byte(t.ao)]);
        }
        mips += 1;
        if n == 1 {
            return (color, surface, mips);
        }
        level = halve(&level, n);
        n /= 2;
    }
}

fn ground_arrays() -> (Image, Image) {
    let (mut color, mut surface, mut mips) = (vec![], vec![], 1);
    for layer in LAYERS {
        let canvas = match layer {
            Layer::Grass => grass(LAYER_SIZE),
            Layer::Meadow => meadow(LAYER_SIZE),
            Layer::Dirt => dirt(LAYER_SIZE),
            Layer::Rock => painted(include_bytes!("../../art/textures/falaise.jpg"), 0.9),
            Layer::Boulder => painted(include_bytes!("../../art/textures/roche-moussue.jpg"), 0.95),
            Layer::Asphalt => asphalt(LAYER_SIZE),
            Layer::Gravel => gravel(LAYER_SIZE),
            Layer::Concrete => concrete(LAYER_SIZE),
            Layer::Snow => painted(include_bytes!("../../art/textures/neige-fraiche.jpg"), 1.05),
            Layer::Packed => painted(include_bytes!("../../art/textures/neige-tassee.jpg"), 1.0),
            Layer::Plaster => plaster(LAYER_SIZE),
            Layer::Masonry => masonry(LAYER_SIZE),
            Layer::Tiles => tiles(LAYER_SIZE),
            Layer::Planks => planks(LAYER_SIZE),
        };
        let (c, s, m) = encode(shade(&canvas, relief(layer)), LAYER_SIZE);
        color.extend(c);
        surface.extend(s);
        mips = m;
    }
    let size = Extent3d {
        width: LAYER_SIZE as u32,
        height: LAYER_SIZE as u32,
        depth_or_array_layers: LAYERS.len() as u32,
    };
    let finish = |format, data| {
        let mut i = image(size, TextureDimension::D2, format, mips, data);
        i.texture_view_descriptor =
            Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
        i.sampler = repeat_sampler(16);
        i
    };
    (finish(TextureFormat::Rgba8UnormSrgb, color), finish(TextureFormat::Rgba8Unorm, surface))
}

/// Four independent tileable noises, for macro variation, wind and wetness
fn noise_map() -> Image {
    const N: usize = 512;
    let mut level: Vec<Vec4> = parallel_rows(N, |y| {
        (0..N)
            .map(|x| {
                let (u, v) = (x as f32 / N as f32, y as f32 / N as f32);
                let (d1, _, _) = cells_tiled(u * 12.0, v * 12.0, 12, 124);
                Vec4::new(
                    fbm_tiled(u * 6.0, v * 6.0, 6, 121, 6) * 0.5 + 0.5,
                    fbm_tiled(u * 9.0, v * 9.0, 9, 122, 5) * 0.5 + 0.5,
                    fbm_tiled(u * 32.0, v * 32.0, 32, 123, 4) * 0.5 + 0.5,
                    d1.min(1.0),
                )
            })
            .collect()
    });
    let (mut data, mut n, mut mips) = (vec![], N, 0);
    loop {
        data.extend(level.iter().flat_map(|t| [byte(t.x), byte(t.y), byte(t.z), byte(t.w)]));
        mips += 1;
        if n == 1 {
            break;
        }
        let half = n / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (2 * (i % half), 2 * (i / half));
                (level[y * n + x] + level[y * n + x + 1] + level[(y + 1) * n + x] + level[(y + 1) * n + x + 1]) / 4.0
            })
            .collect();
        n = half;
    }
    let size = Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 };
    let mut i = image(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, mips, data);
    i.sampler = repeat_sampler(4);
    i
}

fn hash3(x: i32, y: i32, z: i32, seed: i32) -> f32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_440_662_683))
        .wrapping_add(seed.wrapping_mul(982_451_653));
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    h ^= ((h as u32) >> 16) as i32;
    (h as u32) as f32 / 4_294_967_295.0
}
fn value3(p: Vec3, period: i32, seed: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (i.x as i32, i.y as i32, i.z as i32);
    let h = |a: i32, b: i32, c: i32| {
        hash3((x + a).rem_euclid(period), (y + b).rem_euclid(period), (z + c).rem_euclid(period), seed)
    };
    let plane = |c: i32| lerp(lerp(h(0, 0, c), h(1, 0, c), f.x), lerp(h(0, 1, c), h(1, 1, c), f.x), f.y);
    lerp(plane(0), plane(1), f.z)
}
/// Inverted cellular noise: round billows
fn billow(p: Vec3, period: i32, seed: i32) -> f32 {
    let i = p.floor();
    let mut best = 9.0f32;
    for c in -1..=1 {
        for b in -1..=1 {
            for a in -1..=1 {
                let (x, y, z) = (i.x as i32 + a, i.y as i32 + b, i.z as i32 + c);
                let (wx, wy, wz) = (x.rem_euclid(period), y.rem_euclid(period), z.rem_euclid(period));
                let q = Vec3::new(
                    x as f32 + hash3(wx, wy, wz, seed),
                    y as f32 + hash3(wx, wy, wz, seed + 7),
                    z as f32 + hash3(wx, wy, wz, seed + 13),
                );
                best = best.min(q.distance_squared(p));
            }
        }
    }
    1.0 - best.sqrt().min(1.0)
}

fn volume(n: usize, f: impl Fn(Vec3) -> f32 + Sync) -> Image {
    let data = parallel_rows(n, |z| {
        (0..n * n)
            .map(|i| byte(f(Vec3::new((i % n) as f32, (i / n) as f32, z as f32) / n as f32)))
            .collect()
    });
    let size = Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: n as u32 };
    let mut i = image(size, TextureDimension::D3, TextureFormat::R8Unorm, 1, data);
    i.sampler = repeat_sampler(1);
    i
}
fn cloud_shape() -> Image {
    volume(96, |p| {
        let smooth = value3(p * 4.0, 4, 1) * 0.5 + value3(p * 8.0, 8, 2) * 0.3 + value3(p * 16.0, 16, 3) * 0.2;
        let puffs = billow(p * 4.0, 4, 4) * 0.6 + billow(p * 9.0, 9, 5) * 0.28 + billow(p * 18.0, 18, 6) * 0.12;
        // Billows eat into the smooth noise: soft inside, cauliflower outside
        ((smooth - (1.0 - puffs) * 0.62) / (1.0 - (1.0 - puffs) * 0.62) * 1.35).clamp(0.0, 1.0)
    })
}
fn cloud_detail() -> Image {
    volume(32, |p| billow(p * 3.0, 3, 21) * 0.6 + billow(p * 6.0, 6, 22) * 0.3 + billow(p * 12.0, 12, 23) * 0.1)
}

/// Cells of the foliage atlas (2 x 2): broad leaves, birch leaves, fir branch, bush
pub const FOLIAGE_CELLS: usize = 2;

struct Leaves {
    size: usize,
    color: Vec<Vec4>,
    normal: Vec<Vec3>,
    height: Vec<f32>,
}
impl Leaves {
    /// A branch painted from the front, on a transparent ground: its relief is read from its light and shade
    fn branch(&mut self, cell: (usize, usize), bytes: &[u8], light: f32) {
        let picture = picture(bytes, "png");
        let half = self.size / FOLIAGE_CELLS;
        assert_eq!(picture.width() as usize, half, "a branch fills its cell");
        let data = picture.data.expect("decoded picture");
        let at = |x: usize, y: usize| {
            let k = (y.min(half - 1) * half + x.min(half - 1)) * 4;
            (Vec3::new(data[k] as f32, data[k + 1] as f32, data[k + 2] as f32) / 255.0, data[k + 3] as f32 / 255.0)
        };
        let grey = |x: usize, y: usize| {
            let (c, a) = at(x, y);
            c.element_sum() / 3.0 * a
        };
        for y in 2..half - 2 {
            for x in 2..half - 2 {
                let (c, a) = at(x, y);
                if a < 0.35 {
                    continue;
                }
                let k = (cell.1 * half + y) * self.size + cell.0 * half + x;
                self.color[k] = (c * light).clamp(Vec3::ZERO, Vec3::ONE).extend(a);
                self.height[k] = 0.3;
                self.normal[k] = Vec3::new((grey(x - 2, y) - grey(x + 2, y)) * 0.9, (grey(x, y - 2) - grey(x, y + 2)) * 0.9, 1.0).normalize();
            }
        }
    }
    /// Bare twigs under the frost, forking from the bottom of the cell
    fn bare(&mut self, cell: (usize, usize), rng: &mut Rng, from: Vec2, angle: f32, len: f32, width: f32, left: usize) {
        let to = from + Vec2::from_angle(angle) * len;
        self.twig(cell, from, to, width, hex(0x66605f));
        // Rime grows on the side of the sky
        self.twig_at(cell, from - Vec2::new(0.0, width * 0.75), to - Vec2::new(0.0, width * 0.75), width * 0.7, hex(0xd3dbe6) * rng.range(0.8, 1.0), 0.03);
        if left == 0 {
            return;
        }
        for k in 0..if left > 2 { 4 } else { 3 } {
            let f = 0.38 + 0.62 * (k as f32 + rng.f()) / 4.0;
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let (turn, shorter) = (side * rng.range(0.3, 0.8), rng.range(0.48, 0.72));
            self.bare(cell, rng, from.lerp(to, f.min(1.0)), angle + turn, len * shorter, width * 0.66, left - 1);
        }
    }
    /// A leaf with its midrib and veins, cupped so that it catches light
    fn leaf(&mut self, cell: (usize, usize), at: Vec2, angle: f32, len: f32, width: f32, tint: Vec3, depth: f32) {
        let half = self.size / FOLIAGE_CELLS;
        let (ox, oy) = (cell.0 * half, cell.1 * half);
        let dir = Vec2::from_angle(angle);
        let side = Vec2::new(-dir.y, dir.x);
        let reach = len.max(width).ceil() as i32 + 1;
        let centre = at + dir * len * 0.5;
        for j in -reach..=reach {
            for i in -reach..=reach {
                let p = centre + Vec2::new(i as f32, j as f32);
                if p.x < 2.0 || p.y < 2.0 || p.x >= half as f32 - 2.0 || p.y >= half as f32 - 2.0 {
                    continue;
                }
                let q = p - at;
                let (a, b) = (q.dot(dir) / len, q.dot(side));
                if !(0.0..=1.0).contains(&a) {
                    continue;
                }
                let profile = (a * std::f32::consts::PI).sin().powf(0.75) * (1.0 - a * 0.25) * width * 0.5;
                if profile <= 0.3 || b.abs() > profile {
                    continue;
                }
                let d = b / profile;
                let k = (oy + p.y as usize) * self.size + ox + p.x as usize;
                if depth + a * 0.02 < self.height[k] {
                    continue;
                }
                let vein = (1.0 - smoothstep(0.0, 0.12, d.abs()))
                    .max((1.0 - smoothstep(0.0, 0.16, ((a * 7.0 - d.abs() * 1.6).fract() - 0.5).abs())) * 0.35);
                let c = tint * (0.85 + 0.2 * a - vein * 0.0) + Vec3::new(0.05, 0.07, 0.02) * vein;
                self.color[k] = c.clamp(Vec3::ZERO, Vec3::ONE).extend(1.0);
                self.height[k] = depth + a * 0.02;
                let n = side * d * 0.55 + dir * (a - 0.5) * 0.35;
                self.normal[k] = Vec3::new(n.x, n.y, 1.0).normalize();
            }
        }
    }
    fn twig(&mut self, cell: (usize, usize), from: Vec2, to: Vec2, width: f32, color: Vec3) {
        self.twig_at(cell, from, to, width, color, 0.02);
    }
    fn twig_at(&mut self, cell: (usize, usize), from: Vec2, to: Vec2, width: f32, color: Vec3, depth: f32) {
        let half = self.size / FOLIAGE_CELLS;
        let (ox, oy) = (cell.0 * half, cell.1 * half);
        let steps = from.distance(to) as usize + 1;
        for s in 0..=steps {
            let f = s as f32 / steps as f32;
            let p = from.lerp(to, f);
            let w = lerp(width, width * 0.4, f).max(1.0);
            let r = w.ceil() as i32;
            for j in -r..=r {
                for i in -r..=r {
                    let q = p + Vec2::new(i as f32, j as f32);
                    if (i * i + j * j) as f32 > w * w || q.x < 2.0 || q.y < 2.0 || q.x >= half as f32 - 2.0 || q.y >= half as f32 - 2.0 {
                        continue;
                    }
                    let k = (oy + q.y as usize) * self.size + ox + q.x as usize;
                    if self.height[k] <= depth {
                        self.color[k] = color.extend(1.0);
                        self.height[k] = depth;
                    }
                }
            }
        }
    }
}

/// `frosted`: the same cells in winter: bare twigs under the rime, a fir branch and a bush loaded with snow
fn foliage_atlas(frosted: bool) -> (Image, Image) {
    const N: usize = 1024;
    let half = (N / FOLIAGE_CELLS) as f32;
    let mut l = Leaves { size: N, color: vec![Vec4::ZERO; N * N], normal: vec![Vec3::Z; N * N], height: vec![0.0; N * N] };
    let mut rng = Rng::new(7);
    let up = -std::f32::consts::FRAC_PI_2;
    let bark = hex(0x4a3826);
    // Leafy sprays: twigs fanning out from the bottom centre, leaves along them
    for (cell, count, len, width, colors) in [
        ((0, 0), 46, (44.0, 66.0), 0.56, [0x3a5a1e, 0x5c7f2e]),
        ((1, 0), 74, (27.0, 40.0), 0.72, [0x5d7f2c, 0x8ba347]),
        ((1, 1), 88, (24.0, 38.0), 0.6, [0x35521f, 0x5a7a30]),
    ] {
        if frosted && cell != (1, 1) {
            continue;
        }
        let root = Vec2::new(half * 0.5, half - 6.0);
        let twigs: Vec<(Vec2, f32)> = (0..9)
            .map(|k| {
                let a = up + (k as f32 / 8.0 - 0.5) * 2.5 + rng.centered() * 0.15;
                (root + Vec2::from_angle(a) * half * rng.range(0.55, 0.86), a)
            })
            .collect();
        for (tip, _) in &twigs {
            l.twig(cell, root, *tip, 3.2, bark);
        }
        for i in 0..count {
            let (tip, a) = twigs[i % twigs.len()];
            let f = rng.range(0.22, 1.0);
            let p = root.lerp(tip, f);
            let side = rng.sign();
            let length = rng.range(len.0, len.1);
            let tint = mix(hex(colors[0]), hex(colors[1]), rng.f()) * rng.range(0.85, 1.1);
            l.leaf(cell, p, a + side * rng.range(0.25, 1.1), length, length * width, tint, 0.05 + i as f32 * 0.004);
            if frosted && rng.chance(0.62) {
                // A cap of snow that leaves the point of the leaf free
                let white = hex(0xeef3f9) * rng.range(0.9, 1.0);
                l.leaf(cell, p - Vec2::Y * 5.0, a + side * rng.range(0.2, 0.9), length * 0.85, length * width * 1.15, white, 0.06 + i as f32 * 0.004);
            }
        }
    }
    if frosted {
        let root = Vec2::new(half * 0.5, half - 4.0);
        for (cell, stems, width) in [((0, 0), 4, 4.0), ((1, 0), 5, 3.0)] {
            for k in 0..stems {
                let a = up + (k as f32 / (stems - 1) as f32 - 0.5) * 1.9;
                let len = half * rng.range(0.4, 0.5);
                l.bare(cell, &mut rng, root, a, len, width, 4);
            }
        }
        l.branch((0, 1), include_bytes!("../../art/textures/branche-sapin-neige.png"), 1.0);
    } else {
        l.branch((0, 1), include_bytes!("../../art/textures/branche-sapin.png"), 0.86);
    }
    // Colour bleeds under the transparent texels so that the edges do not darken
    for _ in 0..12 {
        let before = l.color.clone();
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let k = y * N + x;
                if before[k].truncate() == Vec3::ZERO {
                    let around = [k - 1, k + 1, k - N, k + N];
                    let known: Vec<Vec3> =
                        around.iter().map(|&j| before[j].truncate()).filter(|c| *c != Vec3::ZERO).collect();
                    if !known.is_empty() {
                        l.color[k] = (known.iter().sum::<Vec3>() / known.len() as f32).extend(0.0);
                    }
                }
            }
        }
    }
    let average = {
        let solid: Vec<Vec3> = l.color.iter().filter(|c| c.w > 0.5).map(|c| c.truncate()).collect();
        solid.iter().sum::<Vec3>() / solid.len().max(1) as f32
    };
    for c in &mut l.color {
        if c.truncate() == Vec3::ZERO {
            *c = average.extend(0.0);
        }
    }
    let level: Vec<Shaded> = (0..N * N)
        .map(|k| Shaded {
            color: Vec4::new(to_linear(l.color[k].x), to_linear(l.color[k].y), to_linear(l.color[k].z), l.color[k].w),
            normal: l.normal[k],
            rough: 0.62,
            ao: 0.7 + smoothstep(0.0, 0.3, l.height[k]) * 0.3,
        })
        .collect();
    encode_cutout(level, N)
}

/// Mip levels of a cut-out texture: the covered area stays the same at every distance,
/// so trees do not go bald as they move away.
fn encode_cutout(mut level: Vec<Shaded>, size: usize) -> (Image, Image) {
    let coverage = |l: &[Shaded], scale: f32| {
        l.iter().filter(|t| t.color.w * scale > 0.5).count() as f32 / l.len() as f32
    };
    let target = coverage(&level, 1.0);
    let (mut color, mut surface, mut n, mut mips) = (vec![], vec![], size, 0);
    loop {
        let scale = if mips == 0 {
            1.0
        } else {
            let (mut lo, mut hi) = (0.25, 6.0);
            for _ in 0..12 {
                let mid = (lo + hi) * 0.5;
                if coverage(&level, mid) < target { lo = mid } else { hi = mid }
            }
            hi
        };
        for t in &level {
            color.extend([
                byte(to_srgb(t.color.x)),
                byte(to_srgb(t.color.y)),
                byte(to_srgb(t.color.z)),
                byte(t.color.w * scale),
            ]);
            surface.extend([byte(t.normal.x * 0.5 + 0.5), byte(t.normal.y * 0.5 + 0.5), byte(t.rough), byte(t.ao)]);
        }
        mips += 1;
        // The atlas cells must not run into each other
        if n <= 16 {
            break;
        }
        level = halve(&level, n);
        n /= 2;
    }
    let extent = Extent3d { width: size as u32, height: size as u32, depth_or_array_layers: 1 };
    let mut a = image(extent, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, mips, color);
    let mut b = image(extent, TextureDimension::D2, TextureFormat::Rgba8Unorm, mips, surface);
    a.sampler = clamp_sampler();
    b.sampler = clamp_sampler();
    (a, b)
}

fn bark_maps() -> (Image, Image) {
    const N: usize = 512;
    let canvas = Canvas::new(N, |u, v| {
        let warp = fbm_tiled(u * 5.0, v * 5.0, 5, 131, 4) * 0.05;
        // Tall plates separated by deep furrows
        let (d1, d2, id) = cells_tiled((u + warp) * 8.0, (v + warp * 0.5) * 4.0, 4, 132);
        let furrow = 1.0 - smoothstep(0.02, 0.24, d2 - d1);
        let fibre = fbm_tiled(u * 64.0, v * 8.0, 8, 133, 3);
        let grain = fbm_tiled(u * 90.0, v * 90.0, 90, 134, 3);
        let tone = 0.45 + id * 0.35 + fibre * 0.25 + grain * 0.12;
        Texel {
            color: mix(hex(0x4f4031), hex(0x8b7862), tone) * (1.0 - furrow * 0.55),
            height: (0.6 + id * 0.15 + fibre * 0.1 + grain * 0.05 - furrow * 0.45).clamp(0.0, 1.0),
            rough: 0.9,
            ao: 1.0 - furrow * 0.6,
        }
    });
    let (color, surface, mips) = encode(shade(&canvas, 16.0), N);
    let size = Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 };
    let mut a = image(size, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, mips, color);
    let mut b = image(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, mips, surface);
    a.sampler = repeat_sampler(8);
    b.sampler = repeat_sampler(8);
    (a, b)
}
