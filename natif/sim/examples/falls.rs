//! Why karts leave the road: what each was doing a moment before
use aikart_sim::{ai::*, rng::Rng, track::*, vehicle::VehicleKind, world::*};
use std::collections::BTreeMap;
fn main() {
    let mut causes: BTreeMap<String, usize> = BTreeMap::new();
    let mut vehicles: BTreeMap<String, usize> = BTreeMap::new();
    for number in [2, 4, 6] {
        for seed in 0..4 {
            let mut w = World::new(RaceConfig {
                level: LevelSpec { number, kind: LevelKind::Circuit, seed, style: None },
                mode: Mode::Race, laps: 2, weather: Some(0), night: false, vehicle: VehicleKind::Kart,
                color: 0xe53935, skill: 1.2, rival: None, ghost: None,
            });
            w.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[6], 0.0));
            w.start_countdown();
            // last time of: bump, spin by item, drift, ramp / airborne, spring
            let mut last = vec![[-9.0f32; 5]; 8];
            while w.phase != Phase::Finished && w.time < 200.0 {
                w.step(&Controls::default());
                let now = w.time;
                for (i, k) in w.karts.iter().enumerate() {
                    if k.body.impact > 1.5 { last[i][0] = now; }
                    if k.body.drift != 0.0 { last[i][2] = now; }
                    if k.body.air_time > 0.25 { last[i][3] = now; }
                }
                for e in std::mem::take(&mut w.events) {
                    match e {
                        Event::Spin { kart } => last[kart][1] = now,
                        Event::Spring { kart } => last[kart][4] = now,
                        Event::Fall { kart } => {
                            let names = ["choc", "objet", "derapage", "saut", "ressort"];
                            let c: Vec<_> = (0..5).filter(|c| now - last[kart][*c] < 1.5).map(|c| names[c]).collect();
                            *causes.entry(c.join("+")).or_default() += 1;
                            *vehicles.entry(format!("{:?}", w.karts[kart].body.vehicle)).or_default() += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    println!("{causes:#?}\n{vehicles:?}");
}
