//! Whole races run headless: circuits are valid, karts stay on the road, every mode ends.
use aikart_sim::ai::{Driver, PERSONALITIES};
use aikart_sim::rng::Rng;
use aikart_sim::track::*;
use aikart_sim::vehicle::VehicleKind;
use aikart_sim::world::*;

fn config(number: u32, seed: u32, mode: Mode, weather: Option<usize>) -> RaceConfig {
    let kind = if mode == Mode::Battle { LevelKind::Arena } else { LevelKind::Circuit };
    RaceConfig {
        level: LevelSpec { number, kind, seed, style: None },
        mode,
        laps: 2,
        weather,
        night: false,
        vehicle: VehicleKind::Kart,
        color: 0xe53935,
        skill: 1.2,
        rival: Some(("Zoé".into(), 0.05)),
        ghost: None,
    }
}
/// The player's kart is driven by an AI driver
fn autopilot(w: &mut World) {
    w.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[6], 0.0));
    w.start_countdown();
}
struct Report {
    time: f32,
    falls: usize,
    top: f32,
    laps: i32,
}
fn run(w: &mut World, seconds: f32) -> Report {
    let mut r = Report { time: 0.0, falls: 0, top: 0.0, laps: 0 };
    for _ in 0..(seconds / STEP) as usize {
        w.step(&Controls::default());
        for e in w.events.drain(..) {
            if matches!(e, Event::Fall { .. }) {
                r.falls += 1;
            }
        }
        for k in &w.karts {
            assert!(k.body.pos.is_finite() && k.body.rot.is_finite(), "kart lost its position");
            assert!(k.body.vel.length() < 90.0, "absurd speed {}", k.body.vel.length());
            r.top = r.top.max(k.body.forward);
        }
        if w.phase == Phase::Finished {
            break;
        }
    }
    r.time = w.time;
    r.laps = w.karts.iter().map(|k| k.lap).max().unwrap();
    r
}

#[test]
fn predefined_circuits_race_to_the_end() {
    std::thread::scope(|s| {
        for level in 1..=LAST_PREDEFINED {
            s.spawn(move || {
                let mut w = World::new(config(level, 40 + level, Mode::Race, Some(0)));
                autopilot(&mut w);
                let r = run(&mut w, 240.0);
                println!(
                    "circuit {level}: {:.0} m, rayon mini {:.0} m, tunnel {}, fini {:.1} s, chutes {}, pointe {:.1} m/s",
                    w.track.length, w.track.min_radius(), w.track.tunnels.len(), r.time, r.falls, r.top
                );
                assert_eq!(w.phase, Phase::Finished, "circuit {level} never finished");
                assert!(w.track.min_radius() > 9.0, "circuit {level}: a bend is too tight");
                assert!(r.falls < 12, "circuit {level}: {} falls", r.falls);
            });
        }
    });
}

#[test]
fn random_circuits_are_drivable() {
    std::thread::scope(|s| {
        for seed in 0..8u32 {
            s.spawn(move || {
                let mut w = World::new(config(0, 1000 + seed * 77, Mode::Race, None));
                autopilot(&mut w);
                let r = run(&mut w, 300.0);
                println!(
                    "graine {seed}: {:?} {:?} {:.0} m, météo {}, fini {:.1} s, chutes {}",
                    w.track.style, w.track.layout, w.track.length, w.weather.scenario, r.time, r.falls
                );
                assert_eq!(w.phase, Phase::Finished);
            });
        }
    });
}

#[test]
fn every_mode_ends() {
    for mode in [Mode::Elimination, Mode::Battle, Mode::Drift] {
        let mut w = World::new(config(2, 9, mode, Some(0)));
        autopilot(&mut w);
        let r = run(&mut w, 420.0);
        println!("{mode:?}: {:.1} s, tours {}, rang {:?}", r.time, r.laps, w.final_rank);
        assert_eq!(w.phase, Phase::Finished, "{mode:?} never ended");
    }
    let mut w = World::new(config(1, 9, Mode::TimeTrial, Some(0)));
    autopilot(&mut w);
    run(&mut w, 60.0);
    let ghost = w.ghost.as_ref().expect("a ghost after a lap");
    assert!(ghost.at(ghost.time / 2.0).is_some());
}

#[test]
fn ground_stays_below_the_road() {
    for number in [0, 2, 6, 7] {
        let w = World::new(config(number, 3, Mode::Race, Some(0)));
        let half = w.track.width() / 2.0;
        for i in 0..2000 {
            let t = i as f32 / 2000.0;
            for side in [-half, 0.0, half] {
                let p = w.track.road_point(t, side);
                let h = w.terrain.height(p.x, p.z);
                // (under a bridge the other road may pass: the land only has to stay below this one)
                assert!(h < p.y - 0.3, "circuit {number}, t {t}: land {h} over road {}", p.y);
            }
        }
    }
}

#[test]
fn same_seed_same_circuit() {
    let (a, b) = (Track::build(config(0, 77, Mode::Race, None).level), Track::build(config(0, 77, Mode::Race, None).level));
    assert_eq!(a.samples, b.samples);
}

#[test]
fn a_step_is_cheap() {
    let mut w = World::new(config(4, 1, Mode::Race, Some(0)));
    autopilot(&mut w);
    run(&mut w, 8.0);
    let start = std::time::Instant::now();
    run(&mut w, 10.0);
    let each = start.elapsed().as_secs_f64() / 1200.0 * 1e6;
    println!("un pas de simulation : {each:.1} µs");
    assert!(each < 1000.0);
}

/// Skilled rivals throw their karts into the bends, and stay on the road
#[test]
fn skilled_rivals_drift() {
    let results: Vec<(usize, usize, usize, f32)> = std::thread::scope(|s| {
        let runs: Vec<_> = (1..=LAST_PREDEFINED)
            .map(|level| {
                s.spawn(move || {
                    let mut c = config(level, level, Mode::Race, None);
                    c.skill = 1.6;
                    let mut w = World::new(c);
                    autopilot(&mut w);
                    let (mut drifts, mut turbos, mut falls) = (0, 0, 0);
                    let mut before = vec![(0.0, 0.0); w.karts.len()];
                    for _ in 0..(240.0 / STEP) as usize {
                        w.step(&Controls::default());
                        falls += w.events.drain(..).filter(|e| matches!(e, Event::Fall { .. })).count();
                        for (k, old) in w.karts.iter().zip(&mut before) {
                            drifts += (old.0 == 0.0 && k.body.drift != 0.0) as usize;
                            turbos += (old.0 != 0.0 && k.body.drift == 0.0 && k.body.mini_turbo > old.1) as usize;
                            *old = (k.body.drift, k.body.mini_turbo);
                        }
                        if w.phase == Phase::Finished {
                            break;
                        }
                    }
                    (drifts, turbos, falls, w.time)
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    println!("drifts, turbos, falls, seconds: {results:?}");
    assert!(results.iter().map(|r| r.1).sum::<usize>() > 20, "no turbo from a drift: {results:?}");
}
