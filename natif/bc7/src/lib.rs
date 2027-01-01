//! BC7 compression: four bytes per texel become one, and the card reads the result as it is.
//! Each square of 4 x 4 texels tries mode 6 (one line of sixteen values through the four channels), then,
//! where that is not exact enough, modes 4 and 5 (one channel apart from the three others).

const FOUR: [i32; 4] = [0, 21, 43, 64];
const EIGHT: [i32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const SIXTEEN: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

type Texel = [f32; 4];
type Square = [Texel; 16];

/// What is left to gain below this is invisible (sum of the squared errors of a square)
const GOOD: f32 = 16.0 * 4.0 * 2.5;

fn mixed(a: i32, b: i32, w: i32) -> i32 {
    ((64 - w) * a + w * b + 32) >> 6
}

/// The bits of a block, the lowest first
#[derive(Default)]
struct Bits {
    value: u128,
    at: u32,
}
impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.value |= (v as u128) << self.at;
        self.at += n;
    }
}

/// The line that runs best through the texels, over the channels that `of` keeps: its two ends
fn line(s: &Square, of: [f32; 4]) -> (Texel, Texel) {
    let mut mean = [0.0f32; 4];
    for t in s {
        for c in 0..4 {
            mean[c] += t[c] / 16.0;
        }
    }
    let mut spread = [[0.0f32; 4]; 4];
    for t in s {
        let d: Texel = std::array::from_fn(|c| (t[c] - mean[c]) * of[c]);
        for a in 0..4 {
            for b in 0..4 {
                spread[a][b] += d[a] * d[b];
            }
        }
    }
    // The strongest direction, found by repeated products from the widest channel
    let widest = (0..4).max_by(|a, b| spread[*a][*a].total_cmp(&spread[*b][*b])).unwrap_or(0);
    let mut way = spread[widest];
    for _ in 0..4 {
        let next: Texel = std::array::from_fn(|a| (0..4).map(|b| spread[a][b] * way[b]).sum());
        let long = next.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if long < 1e-9 {
            break;
        }
        way = next.map(|v| v / long);
    }
    let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
    if long < 1e-9 {
        return (mean, mean);
    }
    let way = way.map(|v| v / long);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for t in s {
        let along: f32 = (0..4).map(|c| (t[c] - mean[c]) * of[c] * way[c]).sum();
        low = low.min(along);
        high = high.max(along);
    }
    let end = |k: f32| std::array::from_fn(|c| (mean[c] + way[c] * k).clamp(0.0, 255.0));
    (end(low), end(high))
}

/// The ends that suit the chosen weights best (least squares), channel by channel
fn refit(s: &Square, weights: &[f32; 16]) -> Option<(Texel, Texel)> {
    let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
    let (mut a, mut b) = ([0.0f32; 4], [0.0f32; 4]);
    for (t, w) in s.iter().zip(weights) {
        let u = 1.0 - w;
        aa += u * u;
        ab += u * w;
        bb += w * w;
        for c in 0..4 {
            a[c] += u * t[c];
            b[c] += w * t[c];
        }
    }
    let d = aa * bb - ab * ab;
    (d > 1e-4).then(|| {
        (
            std::array::from_fn(|c| ((a[c] * bb - b[c] * ab) / d).clamp(0.0, 255.0)),
            std::array::from_fn(|c| ((b[c] * aa - a[c] * ab) / d).clamp(0.0, 255.0)),
        )
    })
}

/// The nearest step of the line for each texel, and the error that remains over the channels kept by `of`
fn choose<const N: usize>(s: &Square, a: [i32; 4], b: [i32; 4], steps: &[i32; N], of: [f32; 4]) -> ([u8; 16], f32) {
    let palette: [Texel; N] = std::array::from_fn(|k| {
        let w = steps[k];
        std::array::from_fn::<i32, 4, _>(|c| mixed(a[c], b[c], w)).map(|v| v as f32)
    });
    // Where the texel falls along the line tells the step, give or take one
    let way: Texel = std::array::from_fn(|c| (palette[N - 1][c] - palette[0][c]) * of[c]);
    let long: f32 = (0..4).map(|c| way[c] * way[c]).sum();
    let way = way.map(|v| v * (N - 1) as f32 / long.max(1e-9));
    let (mut index, mut total) = ([0u8; 16], 0.0);
    for (i, t) in s.iter().enumerate() {
        let mut best = f32::MAX;
        let near = ((0..4).map(|c| (t[c] - palette[0][c]) * way[c]).sum::<f32>() + 0.5).clamp(0.0, (N - 1) as f32) as usize;
        for k in near.saturating_sub(1)..(near + 2).min(N) {
            let p = &palette[k];
            let e: f32 = (0..4).map(|c| (t[c] - p[c]) * (t[c] - p[c]) * of[c]).sum();
            if e < best {
                (best, index[i]) = (e, k as u8);
            }
        }
        total += best;
    }
    (index, total)
}

fn weights<const N: usize>(index: &[u8; 16], steps: &[i32; N]) -> [f32; 16] {
    index.map(|k| steps[k as usize] as f32 / 64.0)
}

/// Writes the indices; the first one must not need its highest bit
fn put_indices(out: &mut Bits, index: &[u8; 16], bits: u32) {
    for (i, k) in index.iter().enumerate() {
        out.put(*k as u32, if i == 0 { bits - 1 } else { bits });
    }
}

/// Also gives the channel that the line follows least
fn mode6(s: &Square) -> (u128, f32, usize) {
    let all = [1.0; 4];
    // Seven bits for each channel, and a last one which the four share
    let fine = |e: Texel| -> ([i32; 4], i32) {
        let with = |p: i32| -> ([i32; 4], f32) {
            let q: [i32; 4] = e.map(|v| (((v - p as f32) * 0.5 + 0.5) as i32).clamp(0, 127));
            let error = (0..4).map(|c| { let d = (q[c] * 2 + p) as f32 - e[c]; d * d }).sum();
            (q, error)
        };
        let (zero, one) = (with(0), with(1));
        if zero.1 <= one.1 { (zero.0, 0) } else { (one.0, 1) }
    };
    let (mut ends, mut best) = (line(s, all), (0u128, f32::MAX, 3));
    for _ in 0..3 {
        let ((mut a, mut pa), (mut b, mut pb)) = (fine(ends.0), fine(ends.1));
        let (mut index, error) = choose(s, a.map(|v| v * 2 + pa), b.map(|v| v * 2 + pb), &SIXTEEN, all);
        let next = refit(s, &weights(&index, &SIXTEEN));
        if error < best.1 {
            if index[0] > 7 {
                index = index.map(|k| 15 - k);
                (a, pa, b, pb) = (b, pb, a, pa);
            }
            let ends8 = (a.map(|v| v * 2 + pa), b.map(|v| v * 2 + pb));
            let mut out = Bits::default();
            out.put(1 << 6, 7);
            for c in 0..4 {
                out.put(a[c] as u32, 7);
                out.put(b[c] as u32, 7);
            }
            out.put(pa as u32, 1);
            out.put(pb as u32, 1);
            put_indices(&mut out, &index, 4);
            let left = |c: usize| (0..16).map(|i| { let d = s[i][c] - mixed(ends8.0[c], ends8.1[c], SIXTEEN[index[i] as usize]) as f32; d * d }).sum::<f32>();
            let left: [f32; 4] = std::array::from_fn(left);
            best = (out.value, error, (0..4).max_by(|a, b| left[*a].total_cmp(&left[*b])).unwrap_or(3));
        }
        match next {
            Some(e) if error > GOOD * 0.25 => ends = e,
            _ => break,
        }
    }
    best
}

/// A value on `bits` bits, and what the card makes of it
fn short(v: f32, bits: u32) -> i32 {
    ((v * ((1 << bits) - 1) as f32 / 255.0 + 0.5) as i32).clamp(0, (1 << bits) - 1)
}
fn long(v: i32, bits: u32) -> i32 {
    (v << (8 - bits)) | (v >> (2 * bits - 8))
}

struct Part {
    a: [i32; 4],
    b: [i32; 4],
    index: [u8; 16],
    error: f32,
}
/// One line over some of the channels, with ends on `bits` bits
fn part<const N: usize>(s: &Square, of: [f32; 4], bits: u32, steps: &[i32; N]) -> Part {
    let (mut ends, mut best) = (line(s, of), Part { a: [0; 4], b: [0; 4], index: [0; 16], error: f32::MAX });
    for _ in 0..2 {
        let (a, b) = (ends.0.map(|v| short(v, bits)), ends.1.map(|v| short(v, bits)));
        let (index, error) = choose(s, a.map(|v| long(v, bits)), b.map(|v| long(v, bits)), steps, of);
        if error < best.error {
            best = Part { a, b, index, error };
        }
        match refit(s, &weights(&index, steps)) {
            Some(e) if error > 0.0 => ends = e,
            _ => break,
        }
    }
    if best.index[0] as usize >= N / 2 {
        best.index = best.index.map(|k| (N - 1) as u8 - k);
        std::mem::swap(&mut best.a, &mut best.b);
    }
    best
}

/// Modes 4 and 5: one channel has its own line
fn apart(s: &Square, alone: usize) -> (u128, f32) {
    const COLOUR: [f32; 4] = [1.0, 1.0, 1.0, 0.0];
    const ALONE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    let mut best = (0u128, f32::MAX);
    // The channel worth setting apart, then the last one, often unlike the others
    let turns = [(alone as u32 + 1) % 4, 0];
    for turn in turns.into_iter().take(if alone == 3 { 1 } else { 2 }) {
        if best.1 < GOOD {
            break;
        }
        // The channel that stands alone takes the place of the last one
        let s: Square = s.map(|mut t| {
            if turn > 0 {
                t.swap(3, turn as usize - 1);
            }
            t
        });
        let colour = part(&s, COLOUR, 7, &FOUR);
        if colour.error < best.1 {
            let alone = part(&s, ALONE, 8, &FOUR);
            if colour.error + alone.error < best.1 {
                let mut out = Bits::default();
                out.put(1 << 5, 6);
                out.put(turn, 2);
                for c in 0..3 {
                    out.put(colour.a[c] as u32, 7);
                    out.put(colour.b[c] as u32, 7);
                }
                out.put(alone.a[3] as u32, 8);
                out.put(alone.b[3] as u32, 8);
                put_indices(&mut out, &colour.index, 2);
                put_indices(&mut out, &alone.index, 2);
                best = (out.value, colour.error + alone.error);
            }
        }
        for finer_colour in [false, true] {
            let colour = if finer_colour { part(&s, COLOUR, 5, &EIGHT) } else { part(&s, COLOUR, 5, &FOUR) };
            if colour.error >= best.1 {
                continue;
            }
            let alone = if finer_colour { part(&s, ALONE, 6, &FOUR) } else { part(&s, ALONE, 6, &EIGHT) };
            if colour.error + alone.error < best.1 {
                let mut out = Bits::default();
                out.put(1 << 4, 5);
                out.put(turn, 2);
                out.put(finer_colour as u32, 1);
                for c in 0..3 {
                    out.put(colour.a[c] as u32, 5);
                    out.put(colour.b[c] as u32, 5);
                }
                out.put(alone.a[3] as u32, 6);
                out.put(alone.b[3] as u32, 6);
                // The coarse indices come first, whoever they belong to
                let (coarse, fine) = if finer_colour { (&alone.index, &colour.index) } else { (&colour.index, &alone.index) };
                put_indices(&mut out, coarse, 2);
                put_indices(&mut out, fine, 3);
                best = (out.value, colour.error + alone.error);
            }
        }
    }
    best
}

fn block(mut s: Square, cutout: bool) -> [u8; 16] {
    if cutout {
        // Nobody sees the colour of what is transparent: it takes that of its neighbours, which leaves more room for them
        let solid: f32 = s.iter().map(|t| t[3]).sum();
        if solid > 0.0 {
            let mean: [f32; 3] = std::array::from_fn(|c| s.iter().map(|t| t[c] * t[3]).sum::<f32>() / solid);
            for t in s.iter_mut().filter(|t| t[3] < 12.0) {
                t[..3].copy_from_slice(&mean);
            }
        }
    }
    let best = mode6(&s);
    if best.1 > GOOD {
        let other = apart(&s, best.2);
        if other.1 < best.1 {
            return other.0.to_le_bytes();
        }
    }
    best.0.to_le_bytes()
}

/// Compresses one picture of `w` x `h` texels of four bytes. `cutout`: the last channel is a transparency
pub fn encode(rgba: &[u8], w: usize, h: usize, cutout: bool) -> Vec<u8> {
    assert_eq!(rgba.len(), w * h * 4);
    let (across, down) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = vec![0u8; across * down * 16];
    let threads = if down < 16 { 1 } else { std::thread::available_parallelism().map_or(4, |n| n.get()) };
    let rows = down.div_ceil(threads);
    std::thread::scope(|scope| {
        for (part, chunk) in out.chunks_mut(rows * across * 16).enumerate() {
            let mut job = move || {
                for (k, place) in chunk.chunks_mut(16).enumerate() {
                    let (bx, by) = (k % across, part * rows + k / across);
                    let s: Square = std::array::from_fn(|i| {
                        let (x, y) = ((bx * 4 + i % 4).min(w - 1), (by * 4 + i / 4).min(h - 1));
                        let at = (y * w + x) * 4;
                        std::array::from_fn(|c| rgba[at + c] as f32)
                    });
                    place.copy_from_slice(&block(s, cutout));
                }
            };
            if threads == 1 { job() } else { drop(scope.spawn(job)) }
        }
    });
    out
}

/// Compresses a picture with all its levels, and all its layers one after the other, as the card expects them
pub fn encode_levels(rgba: &[u8], w: usize, h: usize, layers: usize, levels: usize, cutout: bool) -> Vec<u8> {
    let (mut out, mut from) = (vec![], 0);
    for _ in 0..layers {
        for level in 0..levels {
            let (a, b) = ((w >> level).max(1), (h >> level).max(1));
            out.extend(encode(&rgba[from..from + a * b * 4], a, b, cutout));
            from += a * b * 4;
        }
    }
    assert_eq!(from, rgba.len(), "every level has been read");
    out
}
