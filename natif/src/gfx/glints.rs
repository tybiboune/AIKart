//! Lamps mirrored by the wet road: the long broken streaks of light that make a rainy night.
//! The lights of the scene stop after a few metres, and what is mirrored comes from much further,
//! so the materials of the road and of the pavement get the list of the lamps around the camera.

use super::kart::Beam;
use super::materials::{BuildingMaterial, RoadMaterial, GLINTS};
use super::WorldClimate;
use crate::game::Race;
use aikart_sim::noise::lerp;
use bevy::prelude::*;

/// Something bright enough to leave a streak on wet ground
#[derive(Component, Clone, Copy)]
pub struct Glint {
    /// Candelas
    pub light: Vec3,
    /// Half of its size, in metres
    pub radius: f32,
    /// Tail lamp of this kart: brighter when it brakes
    pub kart: Option<usize>,
}

/// Lamps further than this are left to the reflections of the screen
const REACH: f32 = 130.0;

pub fn update(
    glints: Query<(&Glint, &GlobalTransform)>,
    beams: Query<(), With<Beam>>,
    camera: Single<&Transform, With<Camera3d>>,
    race: Option<Res<Race>>,
    climate: Res<WorldClimate>,
    (daylight, time): (Res<super::sky::Daylight>, Res<Time>),
    mut roads: ResMut<Assets<RoadMaterial>>,
    mut buildings: ResMut<Assets<BuildingMaterial>>,
    (mut dry, mut lit): (Local<bool>, Local<bool>),
) {
    let Some(race) = race else { return };
    // At night a road of ice reflects them as well as water does
    let icy = climate.0.ground.y > 0.02 && daylight.night > 0.5;
    // In the gloom of a storm the tail lamps show in the road by day too
    let gloomy = climate.0.wind.z > 0.3 || climate.0.ground.w > 0.1;
    // Under a vault the lanterns always show in the polished bitumen
    let eye = camera.translation;
    let vaulted = race.world.track.tunnels.iter().any(|s| {
        [0.0, 0.5, 1.0].iter().any(|k| race.world.track.frame(aikart_sim::track::wrap(s.start + s.len * k)).pos.distance(eye) < REACH + s.len * race.world.track.length * 0.25)
    });
    let wet = (climate.0.ground.x > 0.02 || icy) && (!beams.is_empty() || gloomy) || vaulted;
    if !wet && *dry {
        return;
    }
    *dry = !wet;
    let mut list = [Vec4::ZERO; GLINTS * 2];
    if wet {
        let (eye, ahead) = (camera.translation, *camera.forward());
        let mut near: Vec<(f32, Vec3, &Glint)> = glints
            .iter()
            .filter_map(|(g, at)| {
                // The place in the scene is that of the last picture: the kart has moved on since
                let p = at.translation() + g.kart.map_or(Vec3::ZERO, |i| race.world.karts[i].body.vel * time.delta_secs());
                let to = p - eye;
                // Behind the camera, a lamp only shows in the road at one's feet
                (to.dot(ahead) > -2.0 && to.length() < REACH).then(|| (to.length(), p, g))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, (far, p, g)) in near.iter().take(GLINTS).enumerate() {
            let power = match g.kart {
                Some(i) => {
                    let pressed = if race.world.karts[i].body.braking { 5.0 } else { 1.0 };
                    pressed * lerp(420.0, 1.0, daylight.night)
                }
                None => 1.0,
            };
            let fade = ((REACH - far) / 30.0).clamp(0.0, 1.0);
            list[k * 2] = p.extend(g.radius);
            list[k * 2 + 1] = (g.light * power * fade).extend(1.0);
        }
    }
    for (_, m) in roads.iter_mut() {
        m.extension.settings.glints = list;
    }
    // By day only the road is worth it: every house wears the other material
    if daylight.night <= 0.5 && !*lit {
        return;
    }
    *lit = daylight.night > 0.5 && wet;
    for (_, m) in buildings.iter_mut() {
        m.extension.settings.glints = list;
    }
}

