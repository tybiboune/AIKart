// Game modes, on top of the ordinary race:
// - timetrial: alone on the track (no items), against the ghost of your best lap (kept per circuit)
// - elimination: each time the leader completes a lap, the last kart is out; the last one left wins
// - drift: alone, 90 s to score as many drift points as possible (longer, tighter drifts and chained ones score more)
// - battle: a small walled arena, items only; three hits and a kart is out; the last one standing wins
// - daily: an ordinary race on the circuit of the day (the same random track all day), best time kept
import * as THREE from 'three';
import { scene } from './game.js';
import { createAdvancedKart, removeKart } from './scenery.js';
import { emitSmokeParticles, emitSparkParticles } from './particles.js';
import { playSfx } from './audio.js';
import { playerVehicleKey } from './profile.js';

export const MODES = {
    race:        { label: 'Course',           icon: '🏁', opponents: true,  items: true,  coins: true },
    timetrial:   { label: 'Contre-la-montre', icon: '⏱️', opponents: false, items: false, coins: true },
    elimination: { label: 'Élimination',      icon: '💥', opponents: true,  items: true,  coins: true,  endless: true },
    drift:       { label: 'Dérapage',         icon: '🌀', opponents: false, items: false, coins: false, timeLimit: 90 },
    battle:      { label: 'Bataille',         icon: '⚔️', opponents: true,  items: true,  coins: false, endless: true, timeLimit: 150, battle: true },
    daily:       { label: 'Circuit du jour',  icon: '📅', opponents: true,  items: true,  coins: true },
};
// The rules page shown before entering a mode from the menu
export const MODE_RULES = {
    race: {
        tagline: 'La course classique : sois le premier à passer la ligne.',
        rules: [
            ['🏁', 'Fais les tours du circuit contre tous les adversaires : le premier à finir le dernier tour gagne.'],
            ['🎁', 'Roule dans les boîtes pour gagner un objet (Espace pour l\'utiliser). Plus tu es loin derrière, meilleur il est.'],
            ['🌀', 'Maintiens Maj en virage pour déraper, relâche pour un turbo. Les bandes fléchées et les tremplins aident aussi.'],
            ['🪙', 'Chaque pièce te rend un peu plus rapide (10 au maximum). Un choc ou un objet t\'en fait perdre. Prends les 5 pièces d\'une rangée d\'un coup : turbo pièces !'],
            ['⚠️', 'Ne tombe pas de la piste ! Tu peux pousser les autres… et eux aussi.'],
            ['😤', 'Perds contre un adversaire et il devient ton rival : il te cherchera à chaque course.'],
        ],
    },
    timetrial: {
        tagline: 'Toi, la piste et le chrono.',
        rules: [
            ['🚫', 'Pas d\'adversaires, pas d\'objets : seulement ton pilotage.'],
            ['🔁', 'Enchaîne les tours sans fin et améliore ton meilleur tour.'],
            ['👻', 'Ton meilleur tour devient un fantôme qui roule avec toi : bats-le !'],
            ['🪙', 'Les pièces sur la piste te rendent un peu plus rapide.'],
            ['💾', 'Le record et le fantôme sont gardés pour chaque circuit (pas pour les circuits aléatoires).'],
        ],
    },
    elimination: {
        tagline: 'Ne sois jamais le dernier.',
        rules: [
            ['🏎️', 'Une course contre tous les adversaires, avec les objets.'],
            ['💥', 'Chaque fois que le premier boucle un tour, le dernier de la course est éliminé.'],
            ['♾️', 'Pas de ligne d\'arrivée : on tourne jusqu\'à ce qu\'il n\'en reste qu\'un.'],
            ['🏆', 'Le dernier en lice gagne. Si c\'est toi qui es dernier, c\'est fini !'],
        ],
    },
    drift: {
        tagline: '90 secondes pour glisser le plus possible.',
        rules: [
            ['⌨️', 'Maintiens Maj en tournant pour déraper : plus tu vas vite et longtemps, plus tu marques.'],
            ['🔥', 'Les étincelles changent de couleur avec la durée : relâche Maj pour un turbo et un bonus de points.'],
            ['✖️', 'Enchaîne un nouveau dérapage en moins de 2 s pour monter le multiplicateur, jusqu\'à x5.'],
            ['💢', 'Une chute ou un gros choc remet le multiplicateur à x1.'],
            ['💾', 'Seul sur la piste, sans objets. Le meilleur score est gardé pour chaque circuit.'],
        ],
    },
    battle: {
        tagline: 'Pas de course : une arène, des objets et 3 vies.',
        rules: [
            ['🏟️', 'Une arène fermée par des barrières : roule où tu veux, il n\'y a pas de tours.'],
            ['🎁', 'Ramasse les boîtes et touche les autres : missile, huile, ressort, aimant…'],
            ['❤️', 'Chaque coup reçu te coûte une vie (tu en as 3). Juste après, tu es protégé 2 s.'],
            ['🛡️', 'Le bouclier absorbe un coup.'],
            ['🏆', 'Le dernier debout gagne. Au bout de 150 s, c\'est celui qui a le plus de vies.'],
        ],
    },
    daily: {
        tagline: 'Un nouveau circuit chaque jour.',
        rules: [
            ['📅', 'Un circuit et une météo tirés au hasard pour la journée : les mêmes pour tout le monde.'],
            ['🏁', 'Une course normale en 3 tours, contre les adversaires, avec les objets.'],
            ['⏱️', 'Ton meilleur temps du jour est gardé : rejoue pour l\'améliorer.'],
            ['🌅', 'Demain, un autre circuit.'],
        ],
    },
};

const STORAGE_KEY = 'aikart.records';
let records = {};
try { records = JSON.parse(localStorage.getItem(STORAGE_KEY)) || {}; } catch (error) { records = {}; }
function saveRecords() { try { localStorage.setItem(STORAGE_KEY, JSON.stringify(records)); } catch (error) { /* not kept */ } }

let mode = 'race';
try { const saved = localStorage.getItem('aikart.mode'); if (saved && MODES[saved] && !MODES[saved].battle && saved !== 'daily') mode = saved; } catch (error) { /* default */ }
export function getMode() { return mode; }
export function modeRules() { return MODES[mode]; }
/** The mode for the next circuit picked in the menu (race, timetrial, elimination, drift) */
export function setMode(name) {
    if (!MODES[name]) return;
    mode = name;
    if (!MODES[name].battle && name !== 'daily') { try { localStorage.setItem('aikart.mode', name); } catch (error) { /* not kept */ } }
}

// The circuit of the day: a seed from the date (the same for everyone, all day)
export function dailySeed() {
    const d = new Date();
    const key = d.getFullYear() * 10000 + (d.getMonth() + 1) * 100 + d.getDate();
    let h = key ^ 0x5bd1e995;
    h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
    h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
    return { seed: (h ^ (h >>> 15)) >>> 0, key: String(key) };
}

// ---------------------------------------------------------------------------------------------------
// Race state for the current mode
let run = null;
/**
 * Start of a race. trackKey: identifies the circuit for records (null: not kept between sessions).
 * agents: every kart ({ group, state, isPlayer, ai, out, name }).
 */
export function beginMode(trackKey, agents, playerColor) {
    endMode();
    const rules = MODES[mode];
    run = { key: trackKey, rules, nextElimination: 1, eliminated: [], time: 0, ended: null,
        drift: { score: 0, combo: 1, comboTimer: 0, wasDrifting: false, lastTurbo: 0 },
        lives: new Map(), ghost: null, recording: [], recordTimer: 0, lapStart: 0 };
    agents.forEach(agent => { agent.out = false; });
    if (!rules.opponents) agents.forEach(agent => { if (!agent.isPlayer) takeOut(agent, false); });
    if (rules.battle) agents.forEach(agent => run.lives.set(agent, 3));
    if (mode === 'timetrial') {
        const saved = trackKey && records[trackKey] && records[trackKey].ghost;
        run.best = trackKey && records[trackKey] ? records[trackKey].bestLap : Infinity;
        run.ghostSamples = saved || null;
        if (saved) buildGhost(playerColor);
    }
}
export function endMode() {
    if (run && run.ghost) removeKart(run.ghost);
    run = null;
}

function takeOut(agent, effect = true) {
    agent.out = true;
    if (agent.ai) agent.ai.out = true;
    if (effect) { emitSmokeParticles(agent.group, 40); emitSparkParticles(agent.group.position.clone().setY(agent.group.position.y + 1), 30); playSfx('eliminated', agent.group.position); }
    if (!agent.isPlayer) {
        agent.group.visible = false;
        if (agent.group.userData.fakeShadow) agent.group.userData.fakeShadow.visible = false;
    }
}

/** Battle: a kart was hit (by an item) */
export function onHit(agent) {
    if (!run || !run.rules.battle || agent.out) return null;
    const lives = (run.lives.get(agent) ?? 3) - 1;
    run.lives.set(agent, lives);
    if (lives <= 0) { takeOut(agent); run.eliminated.push(agent); }
    return { lives: Math.max(0, lives), out: lives <= 0 };
}
export function livesOf(agent) { return run && run.lives.has(agent) ? run.lives.get(agent) : null; }

/**
 * Each frame of the race. Returns null, or { reason } when the race is over for the player.
 * info: { player (agent), playerState, raceTime, lapStart, lapTime }
 */
export function updateMode(deltaTime, agents, info) {
    if (!run || run.ended) return run ? run.ended : null;
    run.time = info.raceTime;
    const rules = run.rules;
    const field = agents.filter(a => !a.out);
    if (mode === 'elimination') {
        const leaderLap = Math.floor(Math.max(...field.map(a => a.progress)));
        if (leaderLap >= run.nextElimination && field.length > 1) {
            run.nextElimination++;
            const last = field.reduce((worst, a) => (a.progress < worst.progress ? a : worst), field[0]);
            takeOut(last);
            run.eliminated.push(last);
            run.lastOut = last;
            if (last.isPlayer) return (run.ended = { reason: 'eliminated', rank: field.length });
            if (field.length - 1 === 1) return (run.ended = { reason: 'won', rank: 1 });
        }
    }
    if (rules.battle) {
        if (info.player.out) return (run.ended = { reason: 'eliminated', rank: field.length + 1 });
        if (field.length === 1) return (run.ended = { reason: 'won', rank: 1 });
    }
    if (mode === 'drift') updateDriftScore(deltaTime, info.playerState);
    if (mode === 'timetrial') updateGhost(deltaTime, info);
    if (rules.timeLimit && info.raceTime >= rules.timeLimit) {
        if (rules.battle) {
            // Most lives left wins
            const mine = run.lives.get(info.player) ?? 0;
            const better = field.filter(a => !a.isPlayer && (run.lives.get(a) ?? 0) > mine).length;
            return (run.ended = { reason: 'time', rank: better + 1 });
        }
        return (run.ended = { reason: 'time', rank: 1 });
    }
    return null;
}

// --- Drift challenge ---
function updateDriftScore(deltaTime, state) {
    const d = run.drift;
    if (state.falling || state.impact > 3) { d.combo = 1; d.comboTimer = 0; }
    if (state.drift && !state.airborne) {
        if (!d.wasDrifting && d.comboTimer > 0) d.combo = Math.min(5, d.combo + 1); // chained drift
        d.score += Math.abs(state.forwardSpeed) * deltaTime * (1 + state.driftLevel) * d.combo;
        d.comboTimer = 2;
    } else if (d.comboTimer > 0) {
        d.comboTimer -= deltaTime;
        if (d.comboTimer <= 0) d.combo = 1;
    }
    if (state.miniTurbo > d.lastTurbo + 0.2) d.score += 60 * state.miniTurboLevel * d.combo; // turbo bonus
    d.lastTurbo = state.miniTurbo;
    d.wasDrifting = !!state.drift;
}

// --- Time trial: ghost of the best lap ---
function buildGhost(color) {
    const ghost = createAdvancedKart(color, false, playerVehicleKey()); // (the player's vehicle)
    ghost.traverse(object => {
        if (object.isMesh && object.material) {
            const materials = Array.isArray(object.material) ? object.material : [object.material];
            object.material = materials.map(m => { const c = m.clone(); c.transparent = true; c.opacity = 0.35; c.depthWrite = false; return c; });
            if (object.material.length === 1) object.material = object.material[0];
            object.castShadow = false;
        }
        if (object.isLight) object.visible = false;
    });
    if (ghost.userData.fakeShadow) ghost.userData.fakeShadow.visible = false;
    scene.add(ghost);
    run.ghost = ghost;
}
const ghostEuler = new THREE.Euler();
function updateGhost(deltaTime, info) {
    // Record the player's lap (20 samples a second)
    run.recordTimer -= deltaTime;
    if (run.recordTimer <= 0) {
        run.recordTimer = 0.05;
        const p = info.player.group.position;
        run.recording.push([+(info.lapTime).toFixed(2), +p.x.toFixed(2), +p.y.toFixed(2), +p.z.toFixed(2), +info.player.group.rotation.y.toFixed(3)]);
    }
    // Play the ghost at the same time into its lap
    if (run.ghost && run.ghostSamples && run.ghostSamples.length > 1) {
        const samples = run.ghostSamples, time = info.lapTime;
        let i = 0;
        while (i < samples.length - 2 && samples[i + 1][0] < time) i++;
        const a = samples[i], b = samples[i + 1];
        const f = THREE.MathUtils.clamp((time - a[0]) / Math.max(0.001, b[0] - a[0]), 0, 1);
        run.ghost.visible = time <= samples[samples.length - 1][0];
        run.ghost.position.set(a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, a[3] + (b[3] - a[3]) * f);
        let dy = b[4] - a[4]; dy -= Math.round(dy / (Math.PI * 2)) * Math.PI * 2;
        run.ghost.rotation.set(0, a[4] + dy * f, 0);
    }
}
/** The player completed a lap (time trial: best lap and ghost) */
export function onPlayerLap(lapTime) {
    if (!run || mode !== 'timetrial') return null;
    const recording = run.recording;
    run.recording = [];
    run.recordTimer = 0;
    // (the ghost restarts from the line)
    let improved = false;
    if (lapTime < run.best) {
        improved = true;
        run.best = lapTime;
        run.ghostSamples = recording;
        if (!run.ghost && recording.length > 1) buildGhost(0xffffff);
        if (run.key) {
            records[run.key] = { ...(records[run.key] || {}), bestLap: lapTime, ghost: recording };
            saveRecords();
        }
    }
    return improved;
}

/** The race is over: records and lines for the results screen */
export function modeResults(info) {
    if (!run) return null;
    const lines = [];
    let title = null;
    if (mode === 'timetrial') {
        title = 'Contre-la-montre terminé';
        lines.push(['Meilleur tour', isFinite(run.best) ? formatTime(run.best) : '-']);
        lines.push(['Record du circuit', run.key ? 'enregistré (fantôme)' : 'circuit aléatoire : non gardé']);
    } else if (mode === 'drift') {
        const score = Math.round(run.drift.score);
        const key = run.key ? 'drift:' + run.key : null;
        const best = key && records[key] ? records[key].best : 0;
        if (key && score > best) { records[key] = { best: score }; saveRecords(); }
        title = score > best && key ? `Nouveau record de dérapage : ${score} pts !` : `Dérapage : ${score} pts`;
        lines.push(['Score', `${score} pts`], ['Record', `${Math.max(score, best)} pts`]);
    } else if (mode === 'elimination') {
        title = run.ended && run.ended.reason === 'won' ? 'Dernier en lice : victoire !' : `Éliminé · ${run.ended ? run.ended.rank : '?'}e`;
    } else if (mode === 'battle') {
        title = run.ended && run.ended.rank === 1 ? 'Bataille gagnée !' : run.ended && run.ended.reason === 'time' ? 'Fin du temps' : 'Éliminé de la bataille';
        lines.push(['Vies restantes', String(Math.max(0, run.lives.get(info.player) ?? 0))]);
        if (!(run.ended && run.ended.rank === 1) && info.agents) {
            // Who is ahead: the opponent still in with the most lives
            const best = info.agents.filter(a => !a.isPlayer && !a.out).reduce((top, a) => (!top || (run.lives.get(a) ?? 0) > (run.lives.get(top) ?? 0) ? a : top), null);
            if (best) lines.push([run.ended.reason === 'time' ? 'Vainqueur' : 'En tête', `${best.name || '?'} (${run.lives.get(best) ?? 0} ❤️)`]);
        }
    } else if (mode === 'daily') {
        const day = dailySeed().key;
        const key = 'daily:' + day;
        const best = records[key] ? records[key].best : Infinity;
        if (info.finished && info.raceTime < best) { records[key] = { best: info.raceTime }; saveRecords(); }
        title = 'Circuit du jour';
        lines.push(['Meilleur temps du jour', formatTime(Math.min(best, info.finished ? info.raceTime : Infinity))]);
    }
    return { title, lines, rank: run.ended ? run.ended.rank : null };
}
function formatTime(seconds) {
    if (!isFinite(seconds)) return '-';
    const m = Math.floor(seconds / 60), s = Math.floor(seconds % 60), cs = Math.floor((seconds * 100) % 100);
    return `${m}:${String(s).padStart(2, '0')}.${String(cs).padStart(2, '0')}`;
}

/** What the mode shows in the HUD (or '') */
export function modeHUD(info) {
    if (!run) return '';
    if (mode === 'drift') {
        const left = Math.max(0, run.rules.timeLimit - info.raceTime);
        return `🌀 ${Math.round(run.drift.score)} pts${run.drift.combo > 1 ? ` · x${run.drift.combo}` : ''} · ${Math.ceil(left)} s`;
    }
    if (mode === 'timetrial') {
        return `⏱️ Record ${isFinite(run.best) ? formatTime(run.best) : '-'}`;
    }
    if (mode === 'elimination') {
        const left = info.agents.filter(a => !a.out).length;
        return `💥 ${left} en course${run.lastOut && run.lastOut.name ? ` · ${run.lastOut.name} éliminé` : ''}`;
    }
    if (run.rules.battle) {
        const lives = run.lives.get(info.player) ?? 0;
        const left = Math.max(0, run.rules.timeLimit - info.raceTime);
        return `${'❤️'.repeat(Math.max(0, lives))}${'🖤'.repeat(Math.max(0, 3 - lives))} · ${info.agents.filter(a => !a.out).length} en lice · ${Math.ceil(left)} s`;
    }
    return '';
}
