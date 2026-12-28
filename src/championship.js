// Championship: 8 rounds on random tracks, planned to cover every kind of environment, length and weather.
// Only a win opens the next round. Each round keeps its own seed, so replaying it rebuilds the very same
// track (layout, scenery, sky and weather). Progress is kept in the browser between sessions.
import { SCENARIOS } from './weather.js';

const STORAGE_KEY = 'aikart.championship';
export const ROUNDS = 8;
const LONG_ROUNDS = [3, 7];          // the 4th round and the final: a long one-lap route
const STYLE_NAMES = { plaine: 'Plaine', collines: 'Collines', montagne: 'Montagne' };

let state = null; // { plan: [round spec], round: index of the round to win next, results: [{ rank, time } | null] }
try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY));
    if (saved && Array.isArray(saved.plan) && saved.plan.length === ROUNDS) state = saved;
} catch (error) { /* storage unavailable: no saved championship */ }

function save() {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch (error) { /* not kept */ }
}

const shuffle = list => {
    const copy = list.slice();
    for (let i = copy.length - 1; i > 0; i--) {
        const j = Math.floor(Math.random() * (i + 1));
        [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
};

/** Plans a new championship: varied environments, lengths and weather, a little harder round after round */
export function newChampionship() {
    // Weather: a different scenario each round (snow storms are kept for the mountains)
    const weathers = shuffle(SCENARIOS.map(s => s.name));
    // Environments: each style at least twice over the 6 ordinary rounds, in a random order
    const styles = shuffle(['plaine', 'plaine', 'collines', 'collines', 'montagne', 'montagne']);
    const nightRounds = shuffle([1, 2, 4, 5, 6, 7]).slice(0, 2);
    const plan = [];
    let styleIndex = 0;
    for (let i = 0; i < ROUNDS; i++) {
        const long = LONG_ROUNDS.includes(i);
        plan.push({
            seed: Math.floor(Math.random() * 2 ** 31),
            long,
            style: long ? null : styles[styleIndex++],
            laps: long ? 1 : 2 + Math.floor(i / 3),       // 2, 2, 3, 3, 3, 4 laps
            weather: weathers[i % weathers.length],
            night: nightRounds.includes(i),
        });
    }
    // The snow storm only where it belongs: swap it onto a mountain round
    const storm = plan.findIndex(r => r.weather === 'Tempête de neige');
    const mountain = plan.findIndex(r => r.style === 'montagne');
    if (storm >= 0 && plan[storm].style !== 'montagne' && mountain >= 0) {
        [plan[storm].weather, plan[mountain].weather] = [plan[mountain].weather, plan[storm].weather];
    }
    state = { plan, round: 0, results: new Array(ROUNDS).fill(null) };
    save();
    return state;
}

export function getChampionship() { return state; }

/** The round to play next (null if there is no championship or it is won) */
export function currentRound() {
    if (!state || state.round >= ROUNDS) return null;
    return { index: state.round, spec: state.plan[state.round] };
}

export function isChampionshipWon() { return !!state && state.round >= ROUNDS; }

/** After a round: a win opens the next one. Returns true if the round was won */
export function recordRound(index, rank, time) {
    if (!state) return false;
    const won = rank === 1;
    const previous = state.results[index];
    if (won && (!previous || previous.rank !== 1 || time < previous.time)) state.results[index] = { rank, time };
    else if (!won && !previous) state.results[index] = { rank, time };
    if (won && state.round === index) state.round = index + 1;
    save();
    return won;
}

/** Short description of a round, e.g. "Collines · 3 tours · Pluie" */
export function describeRound(spec) {
    const scenario = SCENARIOS.find(s => s.name === spec.weather);
    const where = spec.long ? 'Grande traversée' : STYLE_NAMES[spec.style] || spec.style;
    const laps = spec.long ? '1 tour' : `${spec.laps} tours`;
    return `${where} · ${laps} · ${scenario ? scenario.icon + ' ' : ''}${spec.weather}${spec.night ? ' · 🌙' : ''}`;
}

// --- Seeded randomness: the same seed rebuilds the same round ---
// The level build restarts the sequence at each of its phases (reseedRandom), so something created only once
// per session (a texture, a material) can never shift what comes after it.
let originalRandom = null, activeSeed = null;
function mulberry32(seed) {
    let a = seed >>> 0;
    return () => {
        a = (a + 0x6d2b79f5) >>> 0;
        let t = a;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}
export function useSeededRandom(seed) {
    if (!originalRandom) originalRandom = Math.random;
    activeSeed = seed >>> 0;
    Math.random = mulberry32(activeSeed);
}
/** A build phase starts: its own sequence, from the round's seed and the phase's name (no effect outside a round) */
export function reseedRandom(label) {
    if (activeSeed === null) return;
    let h = activeSeed ^ 0x9e3779b9;
    for (let i = 0; i < label.length; i++) h = Math.imul(h ^ label.charCodeAt(i), 0x01000193);
    Math.random = mulberry32(h);
}
export function restoreRandom() {
    if (originalRandom) Math.random = originalRandom;
    originalRandom = null;
    activeSeed = null;
}
