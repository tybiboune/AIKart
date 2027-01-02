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
    /// Dead leaves, moss and twigs under the trees
    Litter = 14,
    Moss = 15,
    /// Old paving stones
    Paving = 16,
    /// Pale beds of the cliffs by the sea
    Limestone = 17,
    /// Dressed stone: arches, sills, copings
    Ashlar = 18,
    /// Black rock with salt and weed, washed by the waves
    Reef = 19,
    /// Dead leaves of autumn
    Fallen = 20,
    /// Pale earth and small stones of Provence
    Ochre = 21,
    /// The great walls of the gorge: grey stone, rusty beds, black streaks where the water runs
    Gorge = 22,
    /// Limewash that comes off in scales
    Worn = 23,
    /// Limewash faded by the rain
    Faded = 24,
    /// Striped cloth of the awnings
    Cloth = 25,
    /// Granite of the heights, with its orange and green lichens
    Lichen = 26,
    /// Eight windows side by side, four with their lace, four with a lamp
    Panes = 27,
    /// Ripe wheat seen from above
    Wheat = 28,
    /// Roughly squared stones of several quarries, moss in their joints: the lining of the tunnels
    Lining = 29,
}
const LAYERS: [Layer; 30] = [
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
    Layer::Litter,
    Layer::Moss,
    Layer::Paving,
    Layer::Limestone,
    Layer::Ashlar,
    Layer::Reef,
    Layer::Fallen,
    Layer::Ochre,
    Layer::Gorge,
    Layer::Worn,
    Layer::Faded,
    Layer::Cloth,
    Layer::Lichen,
    Layer::Panes,
    Layer::Wheat,
    Layer::Lining,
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
    // The dark joints pull down what is next to them: each stone becomes round
    let joints: Vec<f32> = (0..n * n).map(|i| smoothstep(-0.03, -0.17, fine[i] - broad[i])).collect();
    let sunk = blur(&blur(&joints, 9), 9);
    let mean = grey.iter().sum::<f32>() / (n * n) as f32;
    let texels = (0..n * n)
        .map(|i| {
            let relief = (fine[i] - broad[i]) * 1.5 + (grey[i] - fine[i]) * 0.5 + (broad[i] - wide[i]) * 0.9;
            let hollow = smoothstep(0.0, -0.16, fine[i] - broad[i]);
            Texel {
                // The large light and dark areas would betray the repetition from afar
                color: color[i] * light * (1.0 + (mean / wide[i].max(0.05) - 1.0) * 0.8),
                height: (0.66 + relief * 0.62 - joints[i] * 0.22 - sunk[i] * 0.62).clamp(0.0, 1.0),
                rough: 0.86 - (grey[i] - mean) * 0.2,
                ao: 1.0 - hollow * 0.55,
            }
        })
        .collect();
    Canvas { size: n, texels }
}

/// Gives a surface the relief drawn beside it: white stands out, black is the bottom of the joints.
/// `trust`: how far that drawing is followed; the rest, and the grain, are read from the picture
fn carved(mut canvas: Canvas, relief: &[u8], trust: f32) -> Canvas {
    let image = picture(relief, "jpg");
    let (n, size) = (canvas.size, image.width() as usize);
    let data = image.data.expect("decoded picture");
    let step = data.len() / (size * size);
    let high: Vec<f32> = (0..n * n).map(|i| data[((i / n) * size / n * size + (i % n) * size / n) * step] as f32 / 255.0).collect();
    let (low, top) = high.iter().fold((1.0f32, 0.0f32), |(a, b), h| (a.min(*h), b.max(*h)));
    // The flanks of a stone are steep at the joint, then round off
    let high: Vec<f32> = high.iter().map(|h| ((h - low) / (top - low).max(0.01)).powf(0.72)).collect();
    for (i, t) in canvas.texels.iter_mut().enumerate() {
        let (x, y) = (i % n, i / n);
        // What stands around hides the sky from the hollows
        let around = [(0, 6), (6, 0), (0, n - 6), (n - 6, 0), (13, 13), (n - 13, 13), (13, n - 13), (n - 13, n - 13)].iter().map(|(a, b)| high[(y + b) % n * n + (x + a) % n]).sum::<f32>() / 8.0;
        let grain = (t.height - 0.66) * 0.30;
        t.height = (t.height * (1.0 - trust) + (0.06 + 0.82 * high[i] + grain) * trust).clamp(0.0, 1.0);
        t.ao = (t.ao * (1.0 - 0.72 * trust * smoothstep(0.02, 0.36, around - high[i]))).max(0.08);
    }
    canvas
}

/// The same, brought to a given average colour: the tint of each wall or roof is chosen elsewhere
fn repainted(bytes: &[u8], average: Vec3) -> Canvas {
    let mut canvas = painted(bytes, 1.0);
    let mean = canvas.texels.iter().map(|t| t.color).sum::<Vec3>() / canvas.texels.len() as f32;
    for t in &mut canvas.texels {
        t.color = (t.color * average / mean).min(Vec3::ONE);
    }
    canvas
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
    let mut out = packed(size, true, mips, data, false);
    out.sampler = repeat_sampler(8);
    out
}
pub fn adverts() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/panneaux.jpg"), "jpg"))
}
/// A curtain of falling water, which repeats from top to bottom
pub fn fall() -> Image {
    plate_color(include_bytes!("../../art/textures/cascade.png"))
}
/// The ranges that close the view, as tall as an eighth of their length: they join their own mirror image on both sides
pub fn summits(which: Summits) -> Image {
    let bytes: &[u8] = match which {
        Summits::High => include_bytes!("../../art/textures/sommets-ete.png"),
        Summits::Snowy => include_bytes!("../../art/textures/sommets-hiver.png"),
        Summits::Wooded => include_bytes!("../../art/textures/sommets-bois.png"),
        Summits::Limestone => include_bytes!("../../art/textures/sommets-provence.png"),
    };
    let mut image = with_levels(picture(bytes, "png"));
    image.sampler = clamped();
    image
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Summits {
    High,
    Snowy,
    Wooded,
    Limestone,
}
fn clamped() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, anisotropy_clamp: 8, ..default() })
}
/// Sixteen splashes and clouds of spray, white with soft edges
pub fn foam() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/planche-ecume.png"), "png"))
}
/// Sixteen butterflies, wings open
pub fn butterflies() -> Image {
    plate_color(include_bytes!("../../art/textures/planche-papillons.png"))
}
/// Eight veils of ice clouds
pub fn veils() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/voiles.png"), "png"))
}
/// Eight heaps of cloud, sculpted and lit once and for all. Upper half: light when the sun is on the left, on the right
/// and above, and their cover; lower half: light when it is behind the eye, when it is behind them, and their depth
pub fn heaps() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/nuages-cumulus.png"), "png"))
}
pub fn logo() -> Image {
    with_levels(picture(include_bytes!("../../art/textures/logo.png"), "png"))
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

/// Curved clay tiles: each row rests on the one below. v runs up the slope.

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
        Layer::Worn => 15.0,
        Layer::Faded => 11.0,
        Layer::Cloth => 4.0,
        Layer::Lichen => 24.0,
        Layer::Panes => 2.0,
        Layer::Wheat => 24.0,
        Layer::Lining => 22.0,
        Layer::Masonry => 30.0,
        Layer::Tiles => 46.0,
        Layer::Planks => 16.0,
        Layer::Boulder => 26.0,
        Layer::Packed => 14.0,
        Layer::Litter | Layer::Fallen => 26.0,
        Layer::Ochre => 16.0,
        Layer::Moss => 22.0,
        Layer::Paving => 24.0,
        Layer::Limestone => 30.0,
        Layer::Ashlar => 9.0,
        Layer::Reef => 30.0,
        Layer::Gorge => 34.0,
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

/// The same picture four times smaller for the card. `cutout`: its last channel is a transparency
fn packed(size: Extent3d, srgb: bool, mips: u32, data: Vec<u8>, cutout: bool) -> Image {
    let (w, h) = (size.width as usize, size.height as usize);
    let raw = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
    if w % 4 != 0 || h % 4 != 0 {
        return image(size, TextureDimension::D2, raw, mips, data);
    }
    let data = bc7::encode_levels(&data, w, h, size.depth_or_array_layers as usize, mips as usize, cutout);
    image(size, TextureDimension::D2, if srgb { TextureFormat::Bc7RgbaUnormSrgb } else { TextureFormat::Bc7RgbaUnorm }, mips, data)
}

/// Does a list of jobs a few at a time (each holds a hundred megabytes while it lasts), and returns them in order
fn together<T: Send>(jobs: &[&(dyn Fn() -> T + Sync)]) -> Vec<T> {
    let (turn, done) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new((0..jobs.len()).map(|_| None).collect::<Vec<Option<T>>>()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(6) {
            s.spawn(|| {
                while let Some((k, job)) = Some(turn.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).and_then(|k| Some((k, jobs.get(k)?))) {
                    let made = job();
                    done.lock().expect("texture worker")[k] = Some(made);
                }
            });
        }
    });
    done.into_inner().expect("texture worker").into_iter().map(|m| m.expect("every job is done")).collect()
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
    /// Cypress, bougainvillea and olive in place of the trees of the north
    pub south: Image,
    pub south_surface: Image,
    /// Cut-out pictures in cells of 4 x 4: mushrooms, moss, cones and dead leaves / wild flowers and tall grass
    pub floor: Image,
    pub floor_surface: Image,
    pub flowers: Image,
    pub flowers_surface: Image,
    /// Grasses, clover, ivy, moss, stones, leaves and brambles / what grows on walls
    pub skirt: Image,
    pub skirt_surface: Image,
    pub walls: Image,
    pub walls_surface: Image,
    pub autumn: Image,
    pub autumn_surface: Image,
    pub provence: Image,
    pub provence_surface: Image,
    /// Rows of the fields / leaves on the ground
    pub crops: Image,
    pub crops_surface: Image,
    pub alpine: Image,
    pub alpine_surface: Image,
    pub animals: Image,
    pub animals_surface: Image,
    pub dead_leaves: Image,
    pub dead_leaves_surface: Image,
    /// Village life: doors and shop fronts / market stalls, barrels, benches / linen and garlands
    pub fronts: Image,
    pub fronts_surface: Image,
    pub market: Image,
    pub market_surface: Image,
    pub linen: Image,
    pub linen_surface: Image,
    pub pine: Image,
    pub pine_surface: Image,
    pub fir: Image,
    pub fir_surface: Image,
    pub bark: Image,
    pub bark_surface: Image,
    /// Plates of a plane tree, cream, green and grey
    pub plane: Image,
    pub plane_surface: Image,
    /// Painted boards of the shops, hung from their ironwork
    pub signs: Image,
    pub signs_surface: Image,
    /// The same bark under moss
    pub mossy: Image,
    pub birch: Image,
    pub birch_surface: Image,
    pub beech: Image,
    pub beech_surface: Image,
    /// Bare crooked boughs, the last four under moss and lichen
    pub dead_wood: Image,
    pub dead_wood_surface: Image,
    /// Whole firs above, their boughs seen from the side below; the same under the snow
    pub firs: Image,
    pub firs_surface: Image,
    pub white_firs: Image,
    pub white_firs_surface: Image,
}

pub fn build_all() -> TextureSet {
    let (albedo, surface) = ground_arrays();
    let mut made = together(&[
        &|| foliage_atlas(Leafage::Summer),
        &|| foliage_atlas(Leafage::Frost),
        &|| foliage_atlas(Leafage::South),
        &|| foliage_atlas(Leafage::Autumn),
        &|| foliage_atlas(Leafage::Provence),
        &|| plate(include_bytes!("../../art/textures/planche-cultures.png")),
        &|| plate(include_bytes!("../../art/textures/planche-alpine.png")),
        &|| plate(include_bytes!("../../art/textures/planche-petits-animaux.png")),
        &|| plate(include_bytes!("../../art/textures/planche-feuilles-automne.png")),
        &|| plate(include_bytes!("../../art/textures/planche-sol-foret.png")),
        &|| plate(include_bytes!("../../art/textures/planche-fleurs.png")),
        &|| plate(include_bytes!("../../art/textures/planche-pied-arbre.png")),
        &|| plate(include_bytes!("../../art/textures/planche-murs.png")),
        &|| plate(include_bytes!("../../art/textures/planche-portes.png")),
        &|| plate(include_bytes!("../../art/textures/planche-marche.png")),
        &|| plate(include_bytes!("../../art/textures/planche-linge.png")),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-pin.jpg"), Some((include_bytes!("../../art/textures/ecorce-pin-relief.jpg"), 0.7)), 0.9),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-sapin.jpg"), Some((include_bytes!("../../art/textures/ecorce-sapin-relief.jpg"), 0.7)), 0.9),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-chene.jpg"), Some((include_bytes!("../../art/textures/ecorce-chene-relief.jpg"), 0.7)), 0.9),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-platane.jpg"), None, 0.9),
        &|| plate(include_bytes!("../../art/textures/planche-enseignes.png")),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-moussue.jpg"), None, 0.8),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-bouleau.jpg"), Some((include_bytes!("../../art/textures/ecorce-bouleau-relief.jpg"), 0.5)), 0.9),
        &|| bark_maps(include_bytes!("../../art/textures/ecorce-sapin.jpg"), Some((include_bytes!("../../art/textures/ecorce-sapin-relief.jpg"), 0.35)), 1.05),
        &|| plate(include_bytes!("../../art/textures/planche-bois-mort.png")),
        &|| plate(include_bytes!("../../art/textures/sapins.png")),
        &|| plate(include_bytes!("../../art/textures/sapins-neige.png")),
    ])
    .into_iter();
    let mut next = || made.next().expect("one pair for each job");
    let (foliage, foliage_surface) = next();
    let (frosted, frosted_surface) = next();
    let (south, south_surface) = next();
    let (autumn, autumn_surface) = next();
    let (provence, provence_surface) = next();
    let (crops, crops_surface) = next();
    let (alpine, alpine_surface) = next();
    let (animals, animals_surface) = next();
    let (dead_leaves, dead_leaves_surface) = next();
    let (floor, floor_surface) = next();
    let (flowers, flowers_surface) = next();
    let (skirt, skirt_surface) = next();
    let (walls, walls_surface) = next();
    let (fronts, fronts_surface) = next();
    let (market, market_surface) = next();
    let (linen, linen_surface) = next();
    let (pine, pine_surface) = next();
    let (fir, fir_surface) = next();
    let (bark, bark_surface) = next();
    let (plane, plane_surface) = next();
    let (signs, signs_surface) = next();
    let (mossy, _) = next();
    let (birch, birch_surface) = next();
    let (beech, beech_surface) = next();
    let (dead_wood, dead_wood_surface) = next();
    let (firs, firs_surface) = next();
    let (white_firs, white_firs_surface) = next();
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
        south,
        south_surface,
        floor,
        floor_surface,
        flowers,
        flowers_surface,
        skirt,
        skirt_surface,
        walls,
        walls_surface,
        autumn,
        autumn_surface,
        provence,
        provence_surface,
        crops,
        crops_surface,
        alpine,
        alpine_surface,
        animals,
        animals_surface,
        dead_leaves,
        dead_leaves_surface,
        fronts,
        fronts_surface,
        market,
        market_surface,
        linen,
        linen_surface,
        pine,
        pine_surface,
        fir,
        fir_surface,
        bark,
        bark_surface,
        plane,
        plane_surface,
        signs,
        signs_surface,
        mossy,
        birch,
        birch_surface,
        beech,
        beech_surface,
        dead_wood,
        dead_wood_surface,
        firs,
        firs_surface,
        white_firs,
        white_firs_surface,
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
    let layer_of = |layer: Layer| {
        let canvas = match layer {
            Layer::Grass => grass(LAYER_SIZE),
            Layer::Meadow => repainted(include_bytes!("../../art/textures/prairie-fleurie.jpg"), Vec3::new(0.40, 0.45, 0.20)),
            Layer::Dirt => dirt(LAYER_SIZE),
            Layer::Rock => carved(repainted(include_bytes!("../../art/textures/falaise-blocs.jpg"), Vec3::new(0.545, 0.525, 0.490)), include_bytes!("../../art/textures/falaise-blocs-relief.jpg"), 0.40),
            Layer::Boulder => carved(painted(include_bytes!("../../art/textures/rocher-pose.jpg"), 1.0), include_bytes!("../../art/textures/rocher-pose-relief.jpg"), 0.40),
            Layer::Asphalt => repainted(include_bytes!("../../art/textures/asphalte.jpg"), Vec3::new(0.235, 0.235, 0.24)),
            Layer::Limestone => carved(repainted(include_bytes!("../../art/textures/falaise-calcaire.jpg"), Vec3::new(0.80, 0.745, 0.65)), include_bytes!("../../art/textures/falaise-calcaire-relief.jpg"), 0.25),
            Layer::Ashlar => repainted(include_bytes!("../../art/textures/pierre-taille.jpg"), Vec3::new(0.86, 0.84, 0.80)),
            Layer::Gorge => carved(painted(include_bytes!("../../art/textures/falaise-gorges.jpg"), 1.0), include_bytes!("../../art/textures/falaise-gorges-relief.jpg"), 0.25),
            Layer::Reef => painted(include_bytes!("../../art/textures/rocher-marin.jpg"), 1.0),
            Layer::Gravel => gravel(LAYER_SIZE),
            Layer::Concrete => concrete(LAYER_SIZE),
            Layer::Snow => painted(include_bytes!("../../art/textures/neige-fraiche.jpg"), 1.05),
            Layer::Packed => painted(include_bytes!("../../art/textures/neige-tassee.jpg"), 1.0),
            Layer::Litter => painted(include_bytes!("../../art/textures/sous-bois.jpg"), 0.92),
            Layer::Fallen => painted(include_bytes!("../../art/textures/sol-automne.jpg"), 1.0),
            Layer::Ochre => painted(include_bytes!("../../art/textures/terre-provence.jpg"), 0.95),
            Layer::Moss => painted(include_bytes!("../../art/textures/mousse.jpg"), 0.72),
            Layer::Plaster => repainted(include_bytes!("../../art/textures/crepi-ocre.jpg"), Vec3::new(0.875, 0.865, 0.84)),
            Layer::Worn => repainted(include_bytes!("../../art/textures/crepi-jaune.jpg"), Vec3::new(0.86, 0.85, 0.83)),
            Layer::Faded => repainted(include_bytes!("../../art/textures/crepi-bleu.jpg"), Vec3::new(0.86, 0.85, 0.83)),
            Layer::Cloth => painted(include_bytes!("../../art/textures/toile-rayee.jpg"), 1.0),
            Layer::Lichen => painted(include_bytes!("../../art/textures/roche-altitude.jpg"), 0.80),
            Layer::Lining => carved(painted(include_bytes!("../../art/textures/pierres-tunnel.jpg"), 1.28), include_bytes!("../../art/textures/pierres-tunnel-relief.jpg"), 0.85),
            Layer::Wheat => painted(include_bytes!("../../art/textures/champ-ble.jpg"), 0.9),
            Layer::Panes => painted(include_bytes!("../../art/textures/fenetres.jpg"), 1.0),
            Layer::Masonry => carved(repainted(include_bytes!("../../art/textures/mur-pierres.jpg"), Vec3::new(0.68, 0.64, 0.575)), include_bytes!("../../art/textures/mur-pierres-relief.jpg"), 0.85),
            Layer::Paving => carved(repainted(include_bytes!("../../art/textures/paves.jpg"), Vec3::new(0.60, 0.565, 0.51)), include_bytes!("../../art/textures/paves-relief.jpg"), 0.75),
            Layer::Tiles => carved(repainted(include_bytes!("../../art/textures/tuiles-anciennes.jpg"), Vec3::new(0.80, 0.78, 0.75)), include_bytes!("../../art/textures/tuiles-anciennes-relief.jpg"), 0.75),
            Layer::Planks => repainted(include_bytes!("../../art/textures/bardage-bois.jpg"), Vec3::new(0.76, 0.735, 0.70)),
        };
        encode(shade(&canvas, relief(layer)), LAYER_SIZE)
    };
    let jobs: Vec<_> = LAYERS.iter().map(|layer| move || layer_of(*layer)).collect();
    let jobs: Vec<&(dyn Fn() -> (Vec<u8>, Vec<u8>, u32) + Sync)> = jobs.iter().map(|j| j as _).collect();
    let (mut color, mut surface, mut mips) = (vec![], vec![], 1);
    for (c, s, m) in together(&jobs) {
        color.extend(c);
        surface.extend(s);
        mips = m;
    }
    let size = Extent3d {
        width: LAYER_SIZE as u32,
        height: LAYER_SIZE as u32,
        depth_or_array_layers: LAYERS.len() as u32,
    };
    let finish = |mut i: Image| {
        i.texture_view_descriptor =
            Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
        i.sampler = repeat_sampler(16);
        i
    };
    // (the relief of the stones is what the eye looks for: it stays as it is, compression would blur it)
    (finish(packed(size, true, mips, color, false)), finish(image(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, mips, surface)))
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

/// Cells of the foliage atlas (4 x 4): oak, birch, fern / fir branch, bush, beech / ivy, pine, four wild flowers;
/// the last column and the last row hold other bouquets of the same trees
pub const FOLIAGE_CELLS: usize = 4;
pub const OAK: [(u8, u8); 3] = [(0, 0), (3, 0), (3, 1)];
pub const BEECH: [(u8, u8); 3] = [(2, 1), (3, 2), (3, 3)];
pub const BIRCH: [(u8, u8); 2] = [(1, 0), (0, 3)];
pub const PINE: [(u8, u8); 2] = [(1, 2), (2, 3)];
/// Sparse twigs for the outline of the oaks; in the south a branch of cypress
pub const TWIG: [(u8, u8); 2] = [(0, 1), (1, 3)];
/// One of the bouquets of a tree, as painted or seen in a mirror
pub fn bouquet(cells: &[(u8, u8)], rng: &mut Rng) -> Rect {
    let c = *rng.pick(cells);
    let r = foliage_cell(Vec2::new(c.0 as f32, c.1 as f32));
    if rng.chance(0.5) { r } else { Rect { min: Vec2::new(r.max.x, r.min.y), max: Vec2::new(r.min.x, r.max.y) } }
}
/// A whole fir on the plate of the firs, and one of their boughs; `turned`: seen in a mirror
pub fn whole_fir(k: usize, turned: bool) -> Rect {
    let (a, b) = ((k % 4) as f32 * 0.25 + 0.001, (k % 4) as f32 * 0.25 + 0.249);
    let (a, b) = if turned { (b, a) } else { (a, b) };
    Rect { min: Vec2::new(a, 0.001), max: Vec2::new(b, 0.499) }
}
pub fn fir_bough(k: usize) -> Rect {
    let corner = Vec2::new((k % 2) as f32 * 0.5, 0.5 + (k / 2 % 2) as f32 * 0.25);
    Rect::from_corners(corner + 0.002, corner + Vec2::new(0.498, 0.248))
}
/// Where a cell lies in the atlas
pub fn foliage_cell(cell: Vec2) -> Rect {
    let n = FOLIAGE_CELLS as f32;
    Rect::from_corners((cell + Vec2::splat(0.007)) / n, (cell + Vec2::splat(0.993)) / n)
}

/// One of the four pictures that share the last cell: foxgloves, daisies / lavender, broom
pub fn flower_cell(k: usize) -> Rect {
    let corner = Vec2::splat(2.0) + Vec2::new((k % 2) as f32, (k / 2) as f32) * 0.5;
    Rect::from_corners((corner + 0.01) / FOLIAGE_CELLS as f32, (corner + 0.49) / FOLIAGE_CELLS as f32)
}

/// Where a picture lies in a plate of 4 x 4
pub fn plate_cell(k: usize) -> Rect {
    let corner = Vec2::new((k % 4) as f32, (k / 4) as f32);
    Rect::from_corners((corner + 0.012) / 4.0, (corner + 0.988) / 4.0)
}
/// A plate of cut-out pictures; their colour already runs on under the transparent rim
fn plate(bytes: &[u8]) -> (Image, Image) {
    let (level, n) = plate_level(bytes, 0.8);
    encode_cutout(level, n)
}
/// The colours of a plate alone; its relief is too fine to be worth the memory
pub fn plate_color(bytes: &[u8]) -> Image {
    let (level, n) = plate_level(bytes, 0.0);
    encode_cutout(level, n).0
}
/// The surface of a picture without relief
pub fn plain_surface() -> Image {
    let extent = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
    image(extent, TextureDimension::D2, TextureFormat::Rgba8Unorm, 1, vec![128, 128, 179, 242])
}
/// The pixels of a plate, and its side
fn plate_level(bytes: &[u8], relief: f32) -> (Vec<Shaded>, usize) {
    let picture = picture(bytes, "png");
    let n = picture.width() as usize;
    let data = picture.data.expect("decoded picture");
    let color = |x: usize, y: usize| {
        let k = (y.min(n - 1) * n + x.min(n - 1)) * 4;
        Vec4::new(data[k] as f32, data[k + 1] as f32, data[k + 2] as f32, data[k + 3] as f32) / 255.0
    };
    let grey = |x: usize, y: usize| color(x, y).truncate().element_sum() / 3.0;
    let level = (0..n * n)
        .map(|k| {
            let (x, y) = (k % n, k / n);
            let c = color(x, y);
            let slope = Vec2::new(grey(x.saturating_sub(1), y) - grey(x + 1, y), grey(x, y.saturating_sub(1)) - grey(x, y + 1));
            Shaded {
                color: Vec4::new(to_linear(c.x), to_linear(c.y), to_linear(c.z), c.w),
                normal: (slope * relief).extend(1.0).normalize(),
                rough: 0.7,
                ao: 0.95,
            }
        })
        .collect();
    (level, n)
}

struct Leaves {
    size: usize,
    color: Vec<Vec4>,
    normal: Vec<Vec3>,
    height: Vec<f32>,
}
impl Leaves {
    /// A branch painted from the front, on a transparent ground: its relief is read from its light and shade
    fn branch(&mut self, cell: (usize, usize), bytes: &[u8], light: f32) {
        self.tinted(cell, bytes, Vec3::splat(light));
    }
    /// Summer leaves drawn from the autumn ones: in those each leaf has a tone of its own, and that is what lets the
    /// eye read them one by one. Red becomes the deep green of the shade, gold the fresh green of the sunlit tips.
    fn greened(&mut self, cell: (usize, usize), deep: Vec3, fresh: Vec3) {
        let half = self.size / FOLIAGE_CELLS;
        for y in 0..half {
            for x in 0..half {
                let c = &mut self.color[(cell.1 * half + y) * self.size + cell.0 * half + x];
                let light = c.truncate().max_element();
                if light < 0.005 {
                    continue;
                }
                let gold = smoothstep(0.34, 0.86, c.y / light);
                // The wood of the twigs is grey next to any leaf
                let wood = smoothstep(0.44, 0.60, c.z / light);
                let green = deep.lerp(fresh, gold) * light * 1.12;
                *c = green.lerp(c.truncate() * 0.8, wood).min(Vec3::ONE).extend(c.w);
            }
        }
    }

    fn tinted(&mut self, cell: (usize, usize), bytes: &[u8], light: Vec3) {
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
                // The rim still holds the colour of the paper: it will take that of the leaf beside it
                self.color[k] = if a > 0.9 { (c * light).clamp(Vec3::splat(0.004), Vec3::ONE).extend(a) } else { Vec3::ZERO.extend(a) };
                self.height[k] = 0.3;
                self.normal[k] = Vec3::new((grey(x - 2, y) - grey(x + 2, y)) * 0.9, (grey(x, y - 2) - grey(x, y + 2)) * 0.9, 1.0).normalize();
            }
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
#[derive(Clone, Copy, PartialEq)]
enum Leafage {
    Summer,
    Frost,
    /// Cypresses, olive trees and bougainvillea
    South,
    Autumn,
    /// Plane trees and olive trees
    Provence,
}
fn foliage_atlas(kind: Leafage) -> (Image, Image) {
    let frosted = kind == Leafage::Frost;
    const N: usize = 2048;
    let half = (N / FOLIAGE_CELLS) as f32;
    let mut l = Leaves { size: N, color: vec![Vec4::ZERO; N * N], normal: vec![Vec3::Z; N * N], height: vec![0.0; N * N] };
    let mut rng = Rng::new(7);
    let up = -std::f32::consts::FRAC_PI_2;
    let bark = hex(0x4a3826);
    // Leafy sprays: twigs fanning out from the bottom centre, leaves along them
    for (cell, count, len, width, colors) in [
        ((1, 0), 74, (27.0, 40.0), 0.72, [0x5d7f2c, 0x8ba347]),
        ((1, 1), 88, (24.0, 38.0), 0.6, [0x35521f, 0x5a7a30]),
    ] {
        // In summer every branch comes from a picture
        if !frosted || cell != (1, 1) {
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
    // Branches drawn by hand, one to a cell
    macro_rules! art { ($name:literal) => { include_bytes!(concat!("../../art/textures/", $name, ".png")) }; }
    if frosted {
        for cell in [(0, 0), (3, 0), (3, 1), (1, 0), (0, 3), (2, 1), (3, 2), (3, 3)] {
            l.branch(cell, art!("branche-givree"), 0.95);
        }
        l.branch((2, 0), art!("fougere-neige"), 0.95);
        l.branch((0, 2), art!("lierre-neige"), 1.0);
    } else {
        type Three = [&'static [u8]; 3];
        type Two = [&'static [u8]; 2];
        let golden_oaks: Three = [art!("bouquet-chene-automne-1"), art!("bouquet-chene-automne-2"), art!("bouquet-chene-automne-3")];
        let golden_beeches: Three = [art!("bouquet-hetre-automne-1"), art!("bouquet-hetre-automne-2"), art!("bouquet-hetre-automne-3")];
        let twigs: Two = [art!("rameau-contour-1"), art!("rameau-contour-2")];
        let (oak, beech, birch, bush, twig): (Three, Three, Two, &[u8], Two) = match kind {
            Leafage::South => (golden_oaks, golden_beeches, [art!("branche-bougainvillier"); 2], art!("branche-olivier"), [art!("branche-cypres"); 2]),
            Leafage::Autumn => (
                golden_oaks,
                golden_beeches,
                [art!("branche-bouleau-automne"); 2],
                art!("branche-hetre-automne"),
                [art!("rameau-contour-automne-1"), art!("rameau-contour-automne-2")],
            ),
            Leafage::Provence => ([art!("branche-platane"); 3], [art!("branche-olivier"); 3], [art!("branche-olivier"); 2], art!("branche-noisetier"), twigs),
            _ => (golden_oaks, golden_beeches, [art!("bouquet-bouleau-1"), art!("bouquet-bouleau-2")], art!("branche-noisetier"), twigs),
        };
        let south = kind == Leafage::South;
        let at = |c: (u8, u8)| (c.0 as usize, c.1 as usize);
        for (k, c) in OAK.into_iter().enumerate() {
            if matches!(kind, Leafage::Provence | Leafage::Autumn) {
                l.tinted(at(c), oak[k], Vec3::splat(0.92));
            } else {
                l.tinted(at(c), golden_oaks[k], Vec3::ONE);
                l.greened(at(c), Vec3::new(0.27, 0.43, 0.17), Vec3::new(0.62, 0.74, 0.25));
            }
        }
        for (k, c) in BEECH.into_iter().enumerate() {
            if matches!(kind, Leafage::Provence | Leafage::Autumn) {
                l.tinted(at(c), beech[k], Vec3::splat(0.88));
            } else {
                l.tinted(at(c), golden_beeches[k], Vec3::ONE);
                l.greened(at(c), Vec3::new(0.34, 0.50, 0.18), Vec3::new(0.72, 0.82, 0.28));
            }
        }
        for (k, c) in BIRCH.into_iter().enumerate() {
            l.branch(at(c), birch[k], if south { 0.95 } else { 1.08 });
        }
        for (k, c) in TWIG.into_iter().enumerate() {
            l.branch(at(c), twig[k], if south { 0.92 } else { 0.86 });
        }
        l.branch((1, 1), bush, if south { 0.92 } else { 0.85 });
        l.branch((2, 0), art!("fougere"), 0.9);
        l.branch((0, 2), if kind == Leafage::Provence { art!("branche-vigne") } else { art!("lierre") }, 0.9);
        l.branch((2, 2), art!("fleurs"), 0.95);
        if kind == Leafage::Autumn {
            // The ferns have rusted
            let cell = N / FOLIAGE_CELLS;
            for y in 0..cell {
                for x in 2 * cell..3 * cell {
                    let c = &mut l.color[y * N + x];
                    let light = c.x * 0.3 + c.y * 0.6 + c.z * 0.1;
                    *c = (c.truncate() * 0.2 + light * Vec3::new(1.42, 0.78, 0.30) * 0.95).min(Vec3::ONE).extend(c.w);
                }
            }
        }
    }
    l.branch((1, 2), art!("bouquet-pin-1"), 0.95);
    l.branch((2, 3), art!("bouquet-pin-2"), 0.95);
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
                        l.color[k] = (known.iter().sum::<Vec3>() / known.len() as f32).extend(before[k].w);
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
            *c = average.extend(c.w);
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
    let mut a = packed(extent, true, mips, color, true);
    let mut b = packed(extent, false, mips, surface, false);
    a.sampler = clamp_sampler();
    b.sampler = clamp_sampler();
    (a, b)
}

fn bark_maps(bytes: &[u8], relief: Option<(&[u8], f32)>, light: f32) -> (Image, Image) {
    let canvas = painted(bytes, light);
    let canvas = match relief {
        Some((relief, trust)) => carved(canvas, relief, trust),
        None => canvas,
    };
    let n = canvas.size;
    let (color, surface, mips) = encode(shade(&canvas, 30.0), n);
    let size = Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 };
    let mut a = packed(size, true, mips, color, false);
    let mut b = image(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, mips, surface);
    a.sampler = repeat_sampler(8);
    b.sampler = repeat_sampler(8);
    (a, b)
}
