//! The four vehicles and their physics settings.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum VehicleKind {
    #[default]
    Kart,
    Buggy,
    Truck,
    Drift,
}
pub struct VehicleSpec {
    pub label: &'static str,
    pub blurb: &'static str,
    pub accel: f32,
    pub top: f32,
    pub grip: f32,
    pub mass: f32,
    pub half_width: f32,
    pub height: f32,
    /// Lower: longer, floatier jumps
    pub gravity: f32,
    pub spring: f32,
    pub damping: f32,
    pub travel: f32,
    /// Share of the grass penalty it ignores
    pub off_road: f32,
    /// Rain and snow count that much more
    pub wet_slip: f32,
    /// Share of an item hit it shrugs off
    pub spin_resist: f32,
    pub drift_rate: f32,
    pub wheel_radius: f32,
}
const BASE: VehicleSpec = VehicleSpec {
    label: "Kart",
    blurb: "Le classique : bon partout, sans point faible",
    accel: 1.0,
    top: 1.0,
    grip: 1.0,
    mass: 1.0,
    half_width: 1.07,
    height: 1.85,
    gravity: 1.0,
    spring: 1.0,
    damping: 1.0,
    travel: 1.0,
    off_road: 0.0,
    wet_slip: 1.0,
    spin_resist: 0.0,
    drift_rate: 1.0,
    wheel_radius: 0.33,
};
static SPECS: [VehicleSpec; 4] = [
    BASE,
    VehicleSpec {
        label: "Super buggy",
        blurb: "Énormes roues et suspensions souples : saute loin, passe dans l'herbe, mais se fait bousculer",
        accel: 1.06,
        top: 0.97,
        grip: 0.96,
        mass: 0.8,
        half_width: 1.62,
        height: 2.45,
        gravity: 0.7,
        spring: 0.32,
        damping: 0.42,
        travel: 2.6,
        off_road: 0.7,
        wheel_radius: 0.62,
        ..BASE
    },
    VehicleSpec {
        label: "Camion",
        blurb: "Lourd : pousse tout le monde, l'huile et les missiles le secouent à peine, mais il glisse sous la pluie",
        accel: 0.82,
        top: 1.04,
        mass: 1.6,
        half_width: 1.16,
        height: 2.4,
        spring: 0.75,
        travel: 0.7,
        wet_slip: 1.35,
        spin_resist: 0.55,
        wheel_radius: 0.42,
        ..BASE
    },
    VehicleSpec {
        label: "Drift",
        blurb: "Le plus nerveux et le plus rapide, ses dérapages chargent vite le turbo, mais il colle à peine à la route",
        accel: 1.3,
        top: 1.1,
        grip: 0.76,
        mass: 0.95,
        half_width: 1.15,
        height: 1.3,
        drift_rate: 1.5,
        travel: 0.8,
        wheel_radius: 0.36,
        ..BASE
    },
];
impl VehicleKind {
    pub const ALL: [VehicleKind; 4] = [Self::Kart, Self::Buggy, Self::Truck, Self::Drift];
    pub fn spec(self) -> &'static VehicleSpec {
        &SPECS[self as usize]
    }
}
/// Four free colours, one more per championship round won, gold for the champion
pub const KART_COLORS: [u32; 13] = [
    0xe53935, 0x1e88e5, 0x43a047, 0xfdd835, 0xff7043, 0x8e24aa, 0x00acc1, 0xec407a, 0x6d4c41, 0x212121, 0xf5f5f5,
    0x7cb342, 0xd4af37,
];
