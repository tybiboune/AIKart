//! Value noise and fractal noise shared by the terrain, the scenery and the textures.

fn hash(ix: i32, iz: i32, seed: i32) -> f32 {
    let mut h = ix
        .wrapping_mul(374_761_393)
        .wrapping_add(iz.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(982_451_653));
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    h ^= ((h as u32) >> 16) as i32;
    (h as u32) as f32 / 4_294_967_295.0
}

/// Smooth noise in [-1, 1]
pub fn value(x: f32, z: f32, seed: i32) -> f32 {
    let (ix, iz) = (x.floor(), z.floor());
    let (fx, fz) = (x - ix, z - iz);
    let (ix, iz) = (ix as i32, iz as i32);
    let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let a = hash(ix, iz, seed);
    let b = hash(ix.wrapping_add(1), iz, seed);
    let c = hash(ix, iz.wrapping_add(1), seed);
    let d = hash(ix.wrapping_add(1), iz.wrapping_add(1), seed);
    ((a * (1.0 - ux) + b * ux) * (1.0 - uz) + (c * (1.0 - ux) + d * ux) * uz) * 2.0 - 1.0
}

/// Fractal noise in [-1, 1]
pub fn fbm(x: f32, z: f32, seed: i32, octaves: i32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..octaves {
        sum += value(x * freq, z * freq, seed.wrapping_add(o * 17)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

/// Fractal noise that repeats every `period` units (for tileable textures)
pub fn fbm_tiled(x: f32, y: f32, period: i32, seed: i32, octaves: i32) -> f32 {
    let (mut sum, mut amp, mut norm) = (0.0, 0.5, 0.0);
    let mut p = period;
    let (mut fx, mut fy) = (x, y);
    for o in 0..octaves {
        sum += value_tiled(fx, fy, p, seed.wrapping_add(o * 17)) * amp;
        norm += amp;
        amp *= 0.5;
        fx *= 2.0;
        fy *= 2.0;
        p *= 2;
    }
    sum / norm
}
fn value_tiled(x: f32, y: f32, p: i32, seed: i32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ix, iy) = (ix as i32, iy as i32);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: i32, b: i32| hash(a.rem_euclid(p), b.rem_euclid(p), seed);
    ((h(ix, iy) * (1.0 - ux) + h(ix + 1, iy) * ux) * (1.0 - uy)
        + (h(ix, iy + 1) * (1.0 - ux) + h(ix + 1, iy + 1) * ux) * uy)
        * 2.0
        - 1.0
}

/// Tileable cellular noise: (distance to the nearest point, distance to the second, id 0..1 of the cell)
pub fn cells_tiled(x: f32, y: f32, p: i32, seed: i32) -> (f32, f32, f32) {
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + i, cy + j);
            let (wx, wy) = (gx.rem_euclid(p), gy.rem_euclid(p));
            let px = gx as f32 + hash(wx, wy, seed);
            let py = gy as f32 + hash(wx, wy, seed + 71);
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = hash(wx, wy, seed + 131);
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id)
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
