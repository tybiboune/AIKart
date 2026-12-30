//! The great crossing: always drawable, drivable from end to end, its road clear of the land.
use aikart_sim::ai::{Driver, PERSONALITIES};
use aikart_sim::rng::Rng;
use aikart_sim::terrain::{Terrain, WATER_LEVEL};
use aikart_sim::track::{Layout, LevelKind, LevelSpec, Track, CROSSING};
use aikart_sim::vehicle::VehicleKind;
use aikart_sim::world::{Controls, Mode, RaceConfig, World, STEP};

fn spec(seed: u32) -> LevelSpec {
    LevelSpec { number: CROSSING, kind: LevelKind::Circuit, seed, style: None }
}

#[test]
fn every_seed_gives_an_island() {
    std::thread::scope(|s| {
        for seed in 1..=8 {
            s.spawn(move || {
                let track = Track::build(spec(seed));
                assert_eq!(track.layout, Layout::Crossing, "seed {seed}");
                let n = track.samples.len();
                let bridges = (0..n).filter(|&i| track.bridge[i]).count() as f32 / n as f32 * track.length;
                let tunnels: f32 = track.tunnels.iter().map(|t| t.len * track.length).sum();
                let top = track.samples.iter().map(|p| p.y).fold(f32::MIN, f32::max);
                let edge = track.samples.iter().map(|p| p.x.abs().max(p.z.abs())).fold(0.0, f32::max);
                println!("chutes crossing {seed}: {:.0} m, bridges {bridges:.0} m, {} tunnels {tunnels:.0} m, top {top:.0} m, radius {:.1} m, edge {edge:.0}", track.length, track.tunnels.len(), track.min_radius());
                assert!((3500.0..6500.0).contains(&track.length));
                assert!(edge < 800.0 && top > 70.0 && bridges > 100.0);
            });
        }
    });
}

#[test]
fn land_stays_below_the_road() {
    let track = Track::build(spec(1));
    let terrain = Terrain::build(&track);
    let steps = track.length as usize;
    let mut picture = String::new();
    for k in 0..steps {
        let t = k as f32 / steps as f32;
        let p = track.frame(t).pos;
        let gap = p.y - terrain.height(p.x, p.z);
        assert!(gap > 0.3, "land {gap:.1} m below the road at {k} m");
        assert!(p.y > WATER_LEVEL + 1.0);
        if k % 60 == 0 {
            picture += &format!("{k}: y {:.0} land {:.0}{}{}\n", p.y, gap, if track.on_bridge(t) { " bridge" } else { "" }, if track.in_tunnel(t) { " tunnel" } else { "" });
        }
    }
    println!("{picture}");
    if let Ok(path) = std::env::var("CROSSING_MAP") {
        // Relief, water and road as a picture, to look at
        let n = 900;
        let mut out = format!("P6 {n} {n} 255\n").into_bytes();
        for j in 0..n {
            for i in 0..n {
                let (x, z) = ((i as f32 + 0.5) * 2.0 - 900.0, (j as f32 + 0.5) * 2.0 - 900.0);
                let h = terrain.height(x, z);
                let light = (terrain.normal(x, z).dot(glam::Vec3::new(-0.5, 0.7, -0.5)) * 1.2).clamp(0.2, 1.3);
                let (t, d) = track.closest(x, z);
                let c = if d < 5.0 {
                    if track.on_bridge(t) { [255.0, 80.0, 40.0] } else if track.in_tunnel(t) { [90.0, 60.0, 255.0] } else if t < 0.004 { [255.0, 255.0, 0.0] } else { [250.0, 250.0, 250.0] }
                } else if h < WATER_LEVEL {
                    [40.0, 90.0 + h * 2.0, 170.0]
                } else {
                    let s = terrain.splat_at(x, z);
                    [70.0 + h * 0.8 + s.w * 90.0 + s.z * 90.0, 120.0 + h * 0.5 + s.z * 40.0, 60.0 + h * 0.6 + s.w * 70.0].map(|c| c * light)
                };
                out.extend(c.map(|v| v.clamp(0.0, 255.0) as u8));
            }
        }
        std::fs::write(path, out).unwrap();
    }
}

#[test]
fn rivals_reach_the_line() {
    let mut world = World::new(RaceConfig {
        level: spec(1),
        mode: Mode::Race,
        laps: 1,
        weather: Some(0),
        night: false,
        vehicle: VehicleKind::Kart,
        color: 0xe53935,
        skill: 1.0,
        rival: None,
        ghost: None,
    });
    // The rivals wait for a player who stays behind
    world.karts[0].driver = Some(Driver::new(&mut Rng::new(5), PERSONALITIES[6], 0.0));
    world.start_countdown();
    let (mut falls, mut seconds) = (0, 0.0);
    for step in 0..(480.0 / STEP) as usize {
        if step % (20.0 / STEP) as usize == 0 && std::env::var("CROSSING_MAP").is_ok() {
            let line: Vec<String> = world.karts.iter().map(|k| format!("{:.0}/{:.0}", k.progress() * world.track.length, k.body.vel.length())).collect();
            println!("{:.0} s: {}", step as f32 * STEP, line.join("  "));
        }
        world.step(&Controls::default());
        falls += world.events.drain(..).filter(|e| matches!(e, aikart_sim::world::Event::Fall { .. })).count();
        if world.karts.iter().all(|k| k.progress() >= 1.0) {
            seconds = step as f32 * STEP;
            break;
        }
    }
    println!("chutes crossing race: everybody home after {seconds:.0} s, {falls} falls");
    assert!(seconds > 0.0, "somebody never arrived");
}
