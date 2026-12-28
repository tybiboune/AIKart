// The player's profile, kept in the browser: vehicle, colour (more colours unlocked by winning
// championship rounds), and a rival among the opponents, who races the player harder each time he loses to them.
import { getChampionship, isChampionshipWon, ROUNDS } from './championship.js';

const STORAGE_KEY = 'aikart.profile';

// Vehicles: each has its own model (vehiclemodels.js) and one or two behaviours you can feel.
// accel / top / grip: multipliers of the shared kart physics; mass: in collisions. Physics (kartphysics.js):
// gravity (lower: longer, floatier jumps), spring / damping / travel of the body suspension, bumps (body shake
// on the road), offRoad (share of the grass penalty it ignores), wetSlip (rain and snow count that much more),
// spinResist (share of an item hit it shrugs off), driftRate (how fast a drift charges its mini-turbo).
// halfWidth / height: its size (walls and tunnel roofs, the chase camera)
export const VEHICLES = {
    kart:  { label: 'Kart',        icon: '🏎️', blurb: 'Le classique : bon partout, sans point faible',
             accel: 1.0, top: 1.0, grip: 1.0, mass: 1.0, halfWidth: 1.07, height: 1.85 },
    buggy: { label: 'Super buggy', icon: '🦘', blurb: 'Énormes roues et suspensions très souples : saute loin, passe dans l\'herbe, mais se fait bousculer',
             accel: 1.06, top: 0.97, grip: 0.96, mass: 0.8, halfWidth: 1.62, height: 2.45, gravity: 0.7, spring: 0.32, damping: 0.42, travel: 2.6, bumps: 2.4, offRoad: 0.7 },
    truck: { label: 'Camion',      icon: '🚚', blurb: 'Lourd : pousse tout le monde, l\'huile et les missiles le secouent à peine, mais il glisse sous la pluie',
             accel: 0.82, top: 1.04, grip: 1.0, mass: 1.6, halfWidth: 1.16, height: 2.4, spring: 0.75, travel: 0.7, wetSlip: 1.35, spinResist: 0.55 },
    drift: { label: 'Drift',       icon: '🌀', blurb: 'Le plus nerveux et le plus rapide, ses dérapages chargent vite le turbo… mais il colle à peine à la route',
             accel: 1.3, top: 1.1, grip: 0.76, mass: 0.95, halfWidth: 1.15, height: 1.3, driftRate: 1.5, travel: 0.8 },
};
const VEHICLE_PHYSICS = { halfWidth: 1.07, height: 1.85, gravity: 1, spring: 1, damping: 1, travel: 1, bumps: 1, offRoad: 0, wetSlip: 1, spinResist: 0, driftRate: 1 };
/** A vehicle with every physics setting filled in (for kartphysics.js) */
export function vehicleSpec(key) {
    return { key, ...VEHICLE_PHYSICS, ...(VEHICLES[key] || VEHICLES.kart) };
}
const OLD_CLASSES = { light: 'buggy', balanced: 'kart', heavy: 'truck' }; // (the kart classes before the vehicles)

// Colours: four to start with, one more per championship round ever won, gold for a whole championship
export const KART_COLORS = [
    0xe53935, 0x1e88e5, 0x43a047, 0xfdd835,            // free
    0xff7043, 0x8e24aa, 0x00acc1, 0xec407a,            // rounds 1 to 4
    0x6d4c41, 0x212121, 0xf5f5f5, 0x7cb342,            // rounds 5 to 8
    0xd4af37,                                          // champion: gold
];

// Opponents' names (a personality goes with each kart, see ai.js)
const DRIVER_NAMES = ['Léa', 'Hugo', 'Inès', 'Malo', 'Chloé', 'Nino', 'Jade', 'Sacha', 'Lou', 'Gabin', 'Zoé', 'Timéo', 'Rose', 'Basile', 'Mila', 'Oscar'];

let profile = { vehicle: 'kart', color: KART_COLORS[0], bestRound: 0, champion: false, rival: null };
try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY));
    if (saved && typeof saved === 'object') profile = { ...profile, ...saved };
    if (saved && saved.kartClass && !saved.vehicle) profile.vehicle = OLD_CLASSES[saved.kartClass] || 'kart';
    delete profile.kartClass;
} catch (error) { /* storage unavailable: defaults */ }
function save() {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(profile)); } catch (error) { /* not kept */ }
}

export function getProfile() { return profile; }
export function playerVehicleKey() { return VEHICLES[profile.vehicle] ? profile.vehicle : 'kart'; }
export function setPlayerVehicle(key) { if (VEHICLES[key]) { profile.vehicle = key; save(); } }

// Championship progress unlocks colours (the best round ever reached counts, even after a restart)
function refreshUnlocks() {
    const championship = getChampionship();
    if (championship) profile.bestRound = Math.max(profile.bestRound || 0, championship.round);
    if (isChampionshipWon()) { profile.champion = true; profile.bestRound = ROUNDS; }
}
export function unlockedColorCount() {
    refreshUnlocks();
    return Math.min(KART_COLORS.length, 4 + (profile.bestRound || 0) + (profile.champion ? 1 : 0));
}
export function playerColor() {
    const index = KART_COLORS.indexOf(profile.color);
    return index >= 0 && index < unlockedColorCount() ? profile.color : KART_COLORS[0];
}
export function setPlayerColor(color) {
    const index = KART_COLORS.indexOf(color);
    if (index >= 0 && index < unlockedColorCount()) { profile.color = color; save(); }
}

// --- Names and rival ---
/** Names for the opponents of a race; the rival (if any) is among them, returns { names, rivalIndex } */
export function pickDriverNames(count) {
    const pool = DRIVER_NAMES.filter(name => !profile.rival || name !== profile.rival.name);
    for (let i = pool.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [pool[i], pool[j]] = [pool[j], pool[i]]; }
    const names = pool.slice(0, count);
    let rivalIndex = -1;
    if (profile.rival) { rivalIndex = Math.floor(Math.random() * count); names[rivalIndex] = profile.rival.name; }
    return { names, rivalIndex };
}
export function rival() { return profile.rival; }
/** How much harder the rival races (grows each time the player beats them) */
export function rivalBoost() { return profile.rival ? Math.min(0.15, 0.03 + 0.03 * (profile.rival.losses || 0)) : 0; }
/**
 * After a race: playerAhead = the player finished ahead of the rival. The first time, the opponent who beat
 * the player becomes the rival (bestOpponentName); a rival beaten four times in a row gives way to a new one.
 * Returns a line for the results screen, or ''.
 */
export function recordRivalry(playerAhead, bestOpponentName) {
    if (!profile.rival) {
        if (!playerAhead && bestOpponentName) {
            profile.rival = { name: bestOpponentName, wins: 0, losses: 0, streak: 0 };
            save();
            return `😤 ${bestOpponentName} t'a battu : c'est ton rival désormais !`;
        }
        return '';
    }
    const r = profile.rival;
    if (playerAhead) {
        r.losses = (r.losses || 0) + 1; r.streak = (r.streak || 0) + 1;
        if (r.streak >= 4) {
            const line = `🏳️ ${r.name} abandonne la rivalité (4 défaites de suite)`;
            profile.rival = null; save();
            return line;
        }
        save();
        return `✅ Tu as battu ton rival ${r.name} (${r.losses} – ${r.wins}) · il sera plus coriace`;
    }
    r.wins = (r.wins || 0) + 1; r.streak = 0;
    save();
    return `❌ Ton rival ${r.name} t'a devancé (${r.losses} – ${r.wins})`;
}
