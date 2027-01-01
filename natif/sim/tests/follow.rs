//! The eye that follows the kart: it must lag when something happens, and only then.

use aikart_sim::follow::Follow;
use glam::Vec3;

/// Drives a point for `seconds`: turn rate and acceleration are given at each instant. Returns (left, ahead, late) at each picture
fn drive(rate: f32, seconds: f32, motion: impl Fn(f32) -> (f32, f32)) -> Vec<(f32, f32, f32)> {
    let (mut pos, mut angle, mut speed) = (Vec3::ZERO, 0.0f32, 24.0f32);
    let way = |a: f32| Vec3::new(a.sin(), 0.0, a.cos());
    let mut eye = Follow::at(pos, way(0.0) * speed, way(0.0));
    let fine = 20;
    (0..(seconds * rate) as u32)
        .map(|k| {
            for j in 0..fine {
                let dt = 1.0 / (rate * fine as f32);
                let (turn, push) = motion((k as f32 + j as f32 / fine as f32) / rate);
                angle += turn * dt;
                speed += push * dt;
                pos += way(angle) * speed * dt;
            }
            eye.step(pos, way(angle) * speed, way(angle), 1.0 / rate);
            let lead = eye.lead(pos);
            (lead.x, lead.y, (angle - eye.angle).sin().asin())
        })
        .collect()
}

#[test]
fn steady_speed_leaves_nothing_behind() {
    for (left, ahead, late) in drive(60.0, 4.0, |_| (0.0, 0.0)) {
        assert!(left.abs() < 0.02 && ahead.abs() < 0.02 && late.abs() < 0.001, "{left} {ahead} {late}");
    }
}

#[test]
fn a_bend_shows_the_flank_then_the_view_comes_round() {
    let run = drive(60.0, 5.0, |t| (if (1.0..2.5).contains(&t) { 1.1 } else { 0.0 }, 0.0));
    let first = run[63];
    assert!(first.2 > 0.03 && first.0 < 0.15, "the view must start after the kart: {first:?}");
    let held = run[145];
    assert!((0.20..0.42).contains(&held.2), "late by {} rad", held.2);
    assert!((0.4..1.3).contains(&held.0), "{} m inside", held.0);
    let end = run.last().unwrap();
    assert!(end.0.abs() < 0.03 && end.2.abs() < 0.01, "settled: {end:?}");
    // It comes back without swinging to the other side
    assert!(run.iter().all(|p| p.2 > -0.03 && p.0 > -0.15));
}

#[test]
fn the_kart_darts_ahead_and_comes_back() {
    let run = drive(60.0, 6.0, |t| (0.0, if (1.0..2.0).contains(&t) { 12.0 } else if (4.0..5.0).contains(&t) { -14.0 } else { 0.0 }));
    assert!((0.25..0.8).contains(&run[118].1), "{} m ahead", run[118].1);
    assert!((-0.8..-0.25).contains(&run[298].1), "{} m back", run[298].1);
}

#[test]
fn same_feel_at_any_pace() {
    let bend = |t: f32| (if t > 1.0 { 1.1 } else { 0.0 }, 0.0);
    let (slow, fast) = (drive(25.0, 2.0, bend), drive(120.0, 2.0, bend));
    let (a, b) = (slow.last().unwrap(), fast.last().unwrap());
    assert!((a.0 - b.0).abs() < 0.12 && (a.2 - b.2).abs() < 0.03, "{a:?} {b:?}");
}
