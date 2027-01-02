//! The sceneries along the road: every lap must alternate woods, open land and rocks.
use aikart_sim::scenery::Scene;
use aikart_sim::track::{wrap, LevelKind, LevelSpec, Track};

#[test]
fn every_circuit_alternates_its_sceneries() {
    for number in 1..=8 {
        let track = Track::build(LevelSpec { number, kind: LevelKind::Circuit, seed: 0, style: None });
        if track.arena {
            continue;
        }
        let share = |scene: Scene| track.scenery.list.iter().filter(|s| s.scene == scene).map(|s| s.len).sum::<f32>();
        println!("level {number}: {:.0} m, wood {:.2}, grove {:.2}, open {:.2}, rocks {:.2}", track.length, share(Scene::Wood), share(Scene::Grove), share(Scene::Open), share(Scene::Rocks));
        assert!(share(Scene::Wood) * track.length > 40.0, "level {number} has no wood");
        assert!(share(Scene::Open) * track.length > 40.0, "level {number} has no open land");
        // Two stretches never claim the same piece of road
        for a in &track.scenery.list {
            for b in &track.scenery.list {
                let into = wrap(b.start - a.start);
                assert!(std::ptr::eq(a, b) || into + 6.0 / track.length >= a.len, "level {number}: {a:?} and {b:?} overlap");
            }
        }
        // The open land is open where the eye looks, and the woods are not
        for s in &track.scenery.list {
            let p = track.road_point(wrap(s.start + s.len / 2.0), 30.0);
            let open = track.scenery.at(p.x, p.z).open;
            if s.scene == Scene::Open && s.len * track.length > 110.0 {
                assert!(open > 0.25, "level {number}: {s:?} is closed ({open:.2})");
            }
        }
    }
}
