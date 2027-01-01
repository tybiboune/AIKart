//! How long the compression takes: one picture, several times, alone and on all threads
fn main() {
    let raw = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    for (w, h) in [(1024, 1024), (1024, 60)] {
        for _ in 0..4 {
            let start = std::time::Instant::now();
            let out = bc7::encode(&raw[..w * h * 4], w, h, false);
            let t = start.elapsed().as_secs_f64();
            println!("{w}x{h}: {:.1} ms, {:.2} us a block", t * 1e3, t * 1e6 / (out.len() / 16) as f64);
        }
    }
}
