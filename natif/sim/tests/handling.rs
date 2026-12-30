//! What the player feels, measured: the wheel answers at once, a drift turns tighter than the wheel alone, and
//! every piece of good driving is paid with speed.
use aikart_sim::track::*;
use aikart_sim::vehicle::VehicleKind;
use aikart_sim::world::*;

fn alone(vehicle: VehicleKind) -> World {
    let mut w = World::new(RaceConfig {
        level: LevelSpec { number: 1, kind: LevelKind::Arena, seed: 3, style: None },
        mode: Mode::Drift,
        laps: 2,
        weather: Some(0),
        night: false,
        vehicle,
        color: 0,
        skill: 1.0,
        rival: None,
        ghost: None,
    });
    w.start_countdown();
    while !matches!(w.phase, Phase::Racing) {
        w.step(&Controls::default());
    }
    w
}
/// The kart runs on the spot, in the middle of a flat road: nothing disturbs the measure
fn tread(w: &mut World, c: &Controls) {
    let p = w.track.road_point(0.25, 0.0);
    let b = &mut w.karts[0].body;
    (b.pos.x, b.pos.z, b.t) = (p.x, p.z, 0.25);
    w.step(c);
}
fn hold(w: &mut World, c: Controls, seconds: f32) {
    for _ in 0..(seconds / STEP) as usize {
        tread(w, &c);
    }
}
const GO: Controls = Controls { throttle: 1.0, brake: 0.0, steer: 0.0, drift: false, use_item: false };

/// Radius of the path over the last moments
fn radius(w: &mut World, c: Controls) -> f32 {
    let a = w.player().body.vel;
    hold(w, c, 0.25);
    let b = w.player().body.vel;
    let turn = a.with_y(0.0).angle_between(b.with_y(0.0)) / 0.25;
    b.length() / turn.max(1e-3)
}

#[test]
fn the_kart_obeys() {
    for kind in VehicleKind::ALL {
        let mut w = alone(kind);
        hold(&mut w, GO, 1.6);
        let pace = w.player().body.forward;
        // Time for the nose to reach two thirds of its full rate of turn
        let turn = Controls { steer: 1.0, ..GO };
        let mut seen = vec![];
        for _ in 0..60 {
            tread(&mut w, &turn);
            seen.push(w.player().body.steer_rate);
        }
        let full = seen.last().copied().unwrap();
        let answer = seen.iter().position(|r| *r > full * 0.66).unwrap() as f32 * STEP;
        let grip = radius(&mut w, turn);

        let mut w = alone(kind);
        hold(&mut w, GO, 1.6);
        let slide = Controls { steer: 1.0, drift: true, ..GO };
        hold(&mut w, slide, 0.55);
        let inside = radius(&mut w, slide);
        hold(&mut w, slide, 1.2);
        let level = w.player().body.drift_level;
        tread(&mut w, &GO);
        let paid = w.player().body.mini_turbo;
        println!(
            "{:<12} {pace:.1} m/s après 1,6 s, volant {:.0} ms, rayon {grip:.1} m, en dérapage {inside:.1} m, étincelles {level}, turbo {paid:.2} s",
            kind.spec().label,
            answer * 1000.0
        );
        assert!(answer < 0.13, "the wheel answers late: {answer}");
        assert!(inside < grip * 0.85, "a drift must turn tighter");
        assert!(level >= 1 && paid > 0.5, "the drift was not paid");
    }
}

#[test]
fn a_well_timed_throttle_launches_the_kart() {
    let race = |held: f32| {
        let mut w = alone(VehicleKind::Kart);
        w = World::new(w.config.clone());
        w.start_countdown();
        while let Phase::Countdown(left) = w.phase {
            w.step(&if left < held { GO } else { Controls::default() });
        }
        hold(&mut w, GO, 1.2);
        w.player().body.vel.length()
    };
    let (none, early, perfect) = (race(0.0), race(2.8), race(0.6));
    println!("départ : {none:.1} m/s, trop tôt {early:.1}, parfait {perfect:.1}");
    assert!(perfect > none + 2.0 && early < none + 0.5 && perfect < 30.0);
}

#[test]
fn a_figure_is_paid_on_landing() {
    let mut w = alone(VehicleKind::Kart);
    hold(&mut w, GO, 1.5);
    w.karts[0].body.vy = 8.0;
    w.karts[0].body.airborne = true;
    hold(&mut w, GO, 0.12);
    w.step(&Controls { drift: true, ..GO });
    assert!(w.player().body.tricked);
    hold(&mut w, GO, 0.9);
    assert!(!w.player().body.airborne && w.player().body.mini_turbo > 0.1);
}
