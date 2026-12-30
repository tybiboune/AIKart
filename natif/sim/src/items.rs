//! Items from the boxes: defensive at the front of the race, strong at the back.
use super::rng::Rng;
use glam::Vec3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Boost,
    Oil,
    Shield,
    Missile,
    Magnet,
    Spring,
    Cloud,
}
impl Item {
    pub const ALL: [Item; 7] =
        [Self::Boost, Self::Oil, Self::Shield, Self::Missile, Self::Magnet, Self::Spring, Self::Cloud];
    pub fn label(self) -> &'static str {
        ["BOOST", "HUILE", "BOUCLIER", "MISSILE", "AIMANT", "RESSORT", "NUAGE"][self as usize]
    }
}
const FRONT: [f32; 7] = [15.0, 35.0, 30.0, 0.0, 5.0, 15.0, 0.0];
const BACK: [f32; 7] = [25.0, 0.0, 0.0, 25.0, 20.0, 10.0, 20.0];
const BATTLE: [f32; 7] = [18.0, 22.0, 20.0, 18.0, 8.0, 14.0, 0.0];

/// position: 0 = leading, 1 = last
pub fn roll(rng: &mut Rng, position: f32, battle: bool) -> Item {
    let w = |i: usize| if battle { BATTLE[i] } else { FRONT[i] + (BACK[i] - FRONT[i]) * position };
    let mut roll = rng.f() * (0..7).map(w).sum::<f32>();
    for i in 0..7 {
        roll -= w(i);
        if roll <= 0.0 {
            return Item::ALL[i];
        }
    }
    Item::Boost
}

#[derive(Clone, Debug)]
pub struct Slick {
    pub pos: Vec3,
    pub normal: Vec3,
    pub owner: usize,
    pub age: f32,
    pub yaw: f32,
    pub hits: u32,
    /// Bit per kart already caught
    pub caught: u32,
}
#[derive(Clone, Debug)]
pub struct Missile {
    pub pos: Vec3,
    pub prev: Vec3,
    pub vel: Vec3,
    pub target: Option<usize>,
    pub owner: usize,
    pub age: f32,
}
#[derive(Clone, Debug)]
pub struct RainCloud {
    pub pos: Vec3,
    pub target: usize,
    pub timer: f32,
}
#[derive(Clone, Debug)]
pub struct Magnet {
    pub owner: usize,
    pub target: Option<usize>,
    pub timer: f32,
}
#[derive(Default)]
pub struct Items {
    pub slicks: Vec<Slick>,
    pub missiles: Vec<Missile>,
    pub clouds: Vec<RainCloud>,
    pub magnets: Vec<Magnet>,
}
