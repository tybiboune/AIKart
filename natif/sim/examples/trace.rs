//! The last second of karts that leave the road for no visible reason
use aikart_sim::{ai::*, rng::Rng, track::*, vehicle::VehicleKind, world::*};
use std::collections::VecDeque;
fn main() {
    let mut shown = 0;
    for (seed, number) in [(0, 2), (1, 4), (2, 6), (3, 7)] {
        let mut w = World::new(RaceConfig {
            level: LevelSpec { number, kind: LevelKind::Circuit, seed, style: None },
            mode: Mode::Race, laps: 2, weather: Some(0), night: false, vehicle: VehicleKind::Kart,
            color: 0xe53935, skill: 1.2, rival: None, ghost: None,
        });
        w.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[6], 0.0));
        w.start_countdown();
        let mut hist: Vec<VecDeque<String>> = vec![VecDeque::new(); 8];
        let mut hit = [-9.0f32; 8];
        let mut n = 0;
        while w.phase != Phase::Finished && w.time < 200.0 {
            w.step(&Controls::default());
            n += 1;
            for (i, k) in w.karts.iter().enumerate() {
                let b = &k.body;
                if b.impact > 1.5 || b.drift != 0.0 || b.air_time > 0.25 { hit[i] = w.time; }
                if n % 18 == 0 {
                    let f = w.track.frame(b.t);
                    let a = f.heading.angle_between(w.track.frame(b.t + 0.01).heading);
                    let yaw = b.heading().dot(f.left).asin().to_degrees();
                    hist[i].push_back(format!("t{:.3} lat{:+.1} v{:.0} glisse{:+.1} cap{yaw:+.0}° vol{:+.2} virage{a:.2} {}", b.t, b.lateral, b.forward, b.lateral_speed, b.steer_rate, if b.kerb {"vib"} else {""}));
                    if hist[i].len() > 9 { hist[i].pop_front(); }
                }
            }
            for e in std::mem::take(&mut w.events) {
                if let Event::Fall { kart } = e && w.time - hit[kart] > 1.5 && shown < 7 {
                    shown += 1;
                    println!("{:?} tunnel {:?}", w.karts[kart].body.vehicle, w.track.tunnels);
                    for h in &hist[kart] { println!("  {h}"); }
                }
            }
        }
    }
}
