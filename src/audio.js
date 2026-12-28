// Synthesised kart sounds (Web Audio, nothing to download): the player's engine through the gears, the nearest
// opponent's engine, tyres squealing on a slide (hissing on a wet road), kerb rumble, gravel on the shoulders,
// thumps for impacts and landings, ticks as a drift charges, a whoosh for the turbos, scraping on walls,
// and the sound effects of items, coins and boost pads (playSfx). M toggles the sound.
import * as THREE from 'three';

let context = null, master = null;
let muted = false;
try { muted = localStorage.getItem('aikart-muted') === '1'; } catch { /* storage blocked: sound on */ }
const voices = {};
let noiseBuffer = null;

// Browsers only start audio after a key press or a click
export function ensureAudio() {
    if (context) { if (context.state === 'suspended') context.resume(); return; }
    const AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextClass) return;
    context = new AudioContextClass();
    master = context.createGain();
    master.gain.value = muted ? 0 : 0.55;
    const compressor = context.createDynamicsCompressor();
    master.connect(compressor).connect(context.destination);

    noiseBuffer = context.createBuffer(1, context.sampleRate * 2, context.sampleRate);
    const data = noiseBuffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;

    voices.engine = createEngine(1.0, 0);
    voices.rival = createEngine(0.55, 0);
    voices.squeal = createNoise('bandpass', 1900, 4);
    voices.hiss = createNoise('lowpass', 1100, 0.7);
    voices.gravel = createNoise('lowpass', 520, 1.2);
    voices.rumble = createRumble();
    voices.scrape = createNoise('bandpass', 2600, 3); // metal on a wall or a barrier
}

export function toggleMute() {
    muted = !muted;
    try { localStorage.setItem('aikart-muted', muted ? '1' : '0'); } catch { /* not remembered */ }
    if (master) master.gain.setTargetAtTime(muted ? 0 : 0.55, context.currentTime, 0.05);
    return muted;
}

// Engine: a sawtooth and a square an octave down, through a low-pass that opens with the throttle
function createEngine(level, pan) {
    const saw = context.createOscillator(); saw.type = 'sawtooth';
    const sub = context.createOscillator(); sub.type = 'square';
    const filter = context.createBiquadFilter(); filter.type = 'lowpass'; filter.Q.value = 2.5;
    const gain = context.createGain(); gain.gain.value = 0;
    const panner = context.createStereoPanner(); panner.pan.value = pan;
    const subGain = context.createGain(); subGain.gain.value = 0.6;
    saw.connect(filter); sub.connect(subGain).connect(filter);
    filter.connect(gain).connect(panner).connect(master);
    saw.start(); sub.start();
    return { saw, sub, filter, gain, panner, level };
}
function createNoise(type, frequency, q) {
    const source = context.createBufferSource(); source.buffer = noiseBuffer; source.loop = true;
    const filter = context.createBiquadFilter(); filter.type = type; filter.frequency.value = frequency; filter.Q.value = q;
    const gain = context.createGain(); gain.gain.value = 0;
    source.connect(filter).connect(gain).connect(master);
    source.start();
    return { source, filter, gain };
}
function createRumble() {
    const oscillator = context.createOscillator(); oscillator.type = 'square'; oscillator.frequency.value = 34;
    const filter = context.createBiquadFilter(); filter.type = 'lowpass'; filter.frequency.value = 220;
    const gain = context.createGain(); gain.gain.value = 0;
    oscillator.connect(filter).connect(gain).connect(master);
    oscillator.start();
    return { oscillator, filter, gain };
}
const set = (param, value, time = 0.05) => param.setTargetAtTime(value, context.currentTime, time);

// One-shot thump (impacts, landings): a falling sine plus a burst of filtered noise
function thump(strength, pitch = 75) {
    const now = context.currentTime;
    const body = context.createOscillator(); body.type = 'sine';
    body.frequency.setValueAtTime(pitch * 1.6, now);
    body.frequency.exponentialRampToValueAtTime(pitch * 0.6, now + 0.18);
    const bodyGain = context.createGain();
    bodyGain.gain.setValueAtTime(0.0001, now);
    bodyGain.gain.exponentialRampToValueAtTime(0.9 * strength, now + 0.008);
    bodyGain.gain.exponentialRampToValueAtTime(0.0001, now + 0.25);
    body.connect(bodyGain).connect(master);
    body.start(now); body.stop(now + 0.3);
    const crash = context.createBufferSource(); crash.buffer = noiseBuffer;
    crash.playbackRate.value = 0.7 + Math.random() * 0.3;
    const crashFilter = context.createBiquadFilter(); crashFilter.type = 'lowpass'; crashFilter.frequency.value = 1400 + 2400 * strength;
    const crashGain = context.createGain();
    crashGain.gain.setValueAtTime(0.0001, now);
    crashGain.gain.exponentialRampToValueAtTime(0.5 * strength, now + 0.005);
    crashGain.gain.exponentialRampToValueAtTime(0.0001, now + 0.12 + 0.12 * strength);
    crash.connect(crashFilter).connect(crashGain).connect(master);
    crash.start(now, Math.random()); crash.stop(now + 0.3);
}
// Short tick, higher for each drift level
function tick(level) {
    const now = context.currentTime;
    const oscillator = context.createOscillator(); oscillator.type = 'triangle';
    oscillator.frequency.value = [0, 880, 1175, 1568][level] || 1568;
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(0.25, now + 0.005);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.12);
    oscillator.connect(gain).connect(master);
    oscillator.start(now); oscillator.stop(now + 0.15);
}
// Whoosh: noise swept up through a band-pass
function whoosh(strength) {
    const now = context.currentTime;
    const source = context.createBufferSource(); source.buffer = noiseBuffer;
    const filter = context.createBiquadFilter(); filter.type = 'bandpass'; filter.Q.value = 1.5;
    filter.frequency.setValueAtTime(400, now);
    filter.frequency.exponentialRampToValueAtTime(3000, now + 0.35);
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(0.35 * strength, now + 0.06);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.6);
    source.connect(filter).connect(gain).connect(master);
    source.start(now, Math.random()); source.stop(now + 0.65);
}

// --- Sound effects of the items, coins and track features ---
// Each one is placed in the world: quieter with distance from the camera, panned to its side
let listener = null;
const sfxRight = new THREE.Vector3(), sfxTo = new THREE.Vector3();
function sfxOutput(position, level) {
    let volume = level, pan = 0;
    if (position && listener) {
        sfxTo.subVectors(position, listener.position);
        const distance = sfxTo.length();
        volume *= 1 / (1 + distance / 14);
        sfxRight.set(1, 0, 0).applyQuaternion(listener.quaternion);
        pan = THREE.MathUtils.clamp(sfxTo.dot(sfxRight) / Math.max(distance, 1), -0.85, 0.85);
    }
    if (volume < 0.02) return null;
    const gain = context.createGain(); gain.gain.value = volume;
    const panner = context.createStereoPanner(); panner.pan.value = pan;
    gain.connect(panner).connect(master);
    return gain;
}
// A tone with a pitch glide and a quick attack / exponential decay
function tone(out, { type = 'sine', from, to = from, start = 0, length = 0.2, level = 0.3, glide = 'exp', vibrato = 0, vibratoRate = 0 }) {
    const now = context.currentTime + start;
    const oscillator = context.createOscillator(); oscillator.type = type;
    oscillator.frequency.setValueAtTime(from, now);
    if (to !== from) {
        if (glide === 'exp') oscillator.frequency.exponentialRampToValueAtTime(to, now + length);
        else oscillator.frequency.linearRampToValueAtTime(to, now + length);
    }
    if (vibrato) {
        const lfo = context.createOscillator(); lfo.frequency.value = vibratoRate;
        const depth = context.createGain(); depth.gain.value = vibrato;
        lfo.connect(depth).connect(oscillator.frequency);
        lfo.start(now); lfo.stop(now + length + 0.05);
    }
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(level, now + Math.min(0.012, length / 4));
    gain.gain.exponentialRampToValueAtTime(0.0001, now + length);
    oscillator.connect(gain).connect(out);
    oscillator.start(now); oscillator.stop(now + length + 0.05);
}
// A burst of filtered noise, its filter swept from one frequency to another
function noise(out, { type = 'lowpass', from, to = from, q = 1, start = 0, attack = 0.005, length = 0.3, level = 0.4 }) {
    const now = context.currentTime + start;
    const source = context.createBufferSource(); source.buffer = noiseBuffer;
    const filter = context.createBiquadFilter(); filter.type = type; filter.Q.value = q;
    filter.frequency.setValueAtTime(from, now);
    if (to !== from) filter.frequency.exponentialRampToValueAtTime(to, now + length);
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(level, now + attack);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + length);
    source.connect(filter).connect(gain).connect(out);
    source.start(now, Math.random()); source.stop(now + length + 0.05);
}
const SFX = {
    // Coin: the classic two-note ding, a little higher with each coin held
    coin(out, { count = 0 }) {
        const up = Math.pow(2, Math.min(10, count) / 24);
        tone(out, { type: 'square', from: 988 * up, length: 0.08, level: 0.12 });
        tone(out, { type: 'square', from: 1319 * up, start: 0.07, length: 0.3, level: 0.12 });
    },
    // Coins lost: a quick tumble down
    coinLoss(out) {
        [1319, 1047, 880, 659].forEach((f, i) => tone(out, { type: 'triangle', from: f, start: i * 0.05, length: 0.12, level: 0.18 }));
    },
    // Coin rush (a whole row of coins): a quick fanfare up to a held chord, with a whoosh
    coinRush(out) {
        [784, 988, 1175, 1568].forEach((f, i) => tone(out, { type: 'square', from: f, start: i * 0.07, length: 0.12, level: 0.11 }));
        [1568, 1976, 2349].forEach(f => tone(out, { type: 'square', from: f, start: 0.3, length: 0.6, level: 0.07, vibrato: 12, vibratoRate: 7 }));
        noise(out, { type: 'bandpass', from: 500, to: 3500, q: 1.2, start: 0.25, attack: 0.08, length: 0.8, level: 0.3 });
    },
    // Item box: a sparkling arpeggio up
    itemBox(out) {
        [1047, 1319, 1568, 2093, 2637].forEach((f, i) => tone(out, { type: 'triangle', from: f, start: i * 0.04, length: 0.18, level: 0.16 }));
        noise(out, { type: 'highpass', from: 6000, length: 0.25, level: 0.06 });
    },
    // Boost of an opponent (the player's own boost has its whoosh in updateAudio)
    boost(out) {
        noise(out, { type: 'bandpass', from: 400, to: 3200, q: 1.5, attack: 0.06, length: 0.6, level: 0.3 });
    },
    // Oil: a wet splat and a glug
    oil(out) {
        noise(out, { type: 'lowpass', from: 1400, to: 200, length: 0.3, level: 0.45 });
        tone(out, { from: 320, to: 70, length: 0.25, level: 0.35 });
        tone(out, { from: 180, to: 60, start: 0.12, length: 0.2, level: 0.25 });
    },
    // Shield: a bright shimmer rising
    shieldUp(out) {
        tone(out, { from: 400, to: 1400, length: 0.5, level: 0.18, vibrato: 25, vibratoRate: 18 });
        tone(out, { type: 'triangle', from: 800, to: 2800, length: 0.5, level: 0.08 });
    },
    // Shield taking a hit: breaking glass
    shieldBreak(out) {
        noise(out, { type: 'highpass', from: 3000, length: 0.35, level: 0.35 });
        [2093, 2794, 3520, 4186].forEach((f, i) => tone(out, { from: f, start: i * 0.03, length: 0.4 - i * 0.05, level: 0.12 }));
    },
    // Missile launch: a hiss and a rising roar
    missileLaunch(out) {
        noise(out, { type: 'bandpass', from: 600, to: 2400, q: 0.8, attack: 0.03, length: 0.9, level: 0.4 });
        tone(out, { type: 'sawtooth', from: 90, to: 260, length: 0.8, level: 0.12, glide: 'lin' });
        noise(out, { type: 'lowpass', from: 900, length: 0.12, level: 0.4 });
    },
    // Explosion: a deep boom, a crack and a rumble that fades
    explosion(out, { big = 1 }) {
        tone(out, { from: 110, to: 32, length: 0.9 * big, level: 0.7 });
        noise(out, { type: 'lowpass', from: 3500, to: 120, length: 1.3 * big, level: 0.7 });
        noise(out, { type: 'highpass', from: 2500, length: 0.15, level: 0.35 });
        noise(out, { type: 'lowpass', from: 300, to: 80, start: 0.1, attack: 0.1, length: 1.4 * big, level: 0.3 });
    },
    // Magnet: a wobbling electric hum
    magnet(out) {
        tone(out, { type: 'sawtooth', from: 110, to: 220, length: 1.0, level: 0.1, vibrato: 30, vibratoRate: 9 });
        tone(out, { from: 660, to: 880, length: 0.9, level: 0.08, vibrato: 60, vibratoRate: 9 });
    },
    // Spring: boing
    spring(out) {
        tone(out, { from: 160, to: 620, length: 0.12, level: 0.35, glide: 'lin' });
        tone(out, { from: 620, to: 240, start: 0.1, length: 0.5, level: 0.3, vibrato: 40, vibratoRate: 14 });
    },
    // Rain cloud: a grumble of thunder
    cloud(out) {
        noise(out, { type: 'lowpass', from: 500, to: 90, attack: 0.15, length: 1.6, level: 0.5 });
        noise(out, { type: 'bandpass', from: 1500, to: 400, q: 0.7, start: 0.05, length: 0.4, level: 0.18 });
    },
    // Spun out by an item: a falling slide whistle
    spin(out) {
        tone(out, { type: 'triangle', from: 1300, to: 260, length: 0.7, level: 0.2, vibrato: 50, vibratoRate: 12 });
    },
    // Boost pad: an electric zap
    pad(out) {
        tone(out, { type: 'sawtooth', from: 220, to: 1800, length: 0.25, level: 0.12 });
        noise(out, { type: 'bandpass', from: 800, to: 4000, q: 2, length: 0.35, level: 0.2 });
    },
    // A kart out of the race (battle, elimination): explosion and a sad fall
    eliminated(out) {
        SFX.explosion(out, { big: 1.2 });
        [523, 494, 466, 440].forEach((f, i) => tone(out, { type: 'square', from: f, start: 0.35 + i * 0.22, length: i === 3 ? 0.6 : 0.2, level: 0.08 }));
    },
};
/** Plays a sound effect; position: where it happens (null: right at the camera) */
export function playSfx(name, position = null, options = {}) {
    if (!context || !master || muted || context.state !== 'running' || !SFX[name]) return;
    const out = sfxOutput(position, options.level ?? 1);
    if (out) SFX[name](out, options);
}

// Engine note from the speed: a 5-speed box, revs climbing through each gear then dropping at the change
const gearTops = [8, 14, 20, 27, 34, 60];
function engineRevs(speed, throttle, wheelspin) {
    const s = Math.abs(speed);
    let gear = 0;
    while (gear < gearTops.length - 1 && s > gearTops[gear]) gear++;
    const low = gear === 0 ? 0 : gearTops[gear - 1];
    const inGear = THREE.MathUtils.clamp((s - low) / (gearTops[gear] - low), 0, 1);
    const revs = (gear === 0 ? 0.18 + 0.7 * inGear : 0.45 + 0.5 * inGear) + 0.12 * throttle + 0.25 * wheelspin;
    return Math.min(1.15, revs);
}

let lastDriftLevel = 0, lastMiniTurbo = 0, lastBoost = false, lastThump = 0, lastAirborne = false;
const toKart = new THREE.Vector3();
const cameraRight = new THREE.Vector3();
/**
 * Called every frame. player: { state, throttle, boosting }; rival: the nearest AI kart { mesh, state } or null;
 * camera: for distance and stereo; active: false in the menus (engines fade out)
 */
export function updateAudio(player, rival, camera, active) {
    if (!context || !master) return;
    listener = camera;
    const state = player && player.state;
    if (!active || !state) {
        [voices.engine, voices.rival, voices.squeal, voices.hiss, voices.gravel, voices.rumble, voices.scrape].forEach(v => set(v.gain.gain, 0, 0.15));
        return;
    }
    const speed = Math.abs(state.forwardSpeed);
    const wheelspin = state.airborne ? 0.6 : (state.drift ? 0.3 : 0);
    const revs = engineRevs(speed, player.throttle, wheelspin);
    const engine = voices.engine;
    const frequency = 38 + revs * 120;
    set(engine.saw.frequency, frequency, 0.03);
    set(engine.sub.frequency, frequency / 2, 0.03);
    set(engine.filter.frequency, 380 + 1500 * player.throttle + 900 * revs, 0.05);
    set(engine.gain.gain, 0.16 + 0.12 * player.throttle, 0.08);

    // Nearest opponent: quieter with distance, panned to its side
    const rivalVoice = voices.rival;
    if (rival && rival.mesh && !rival.state.falling) {
        toKart.subVectors(rival.mesh.position, camera.position);
        const distance = toKart.length();
        cameraRight.set(1, 0, 0).applyQuaternion(camera.quaternion);
        const rivalRevs = engineRevs(rival.state.forwardSpeed, 1, rival.state.drift ? 0.3 : 0);
        set(rivalVoice.saw.frequency, 41 + rivalRevs * 118, 0.05);
        set(rivalVoice.sub.frequency, (41 + rivalRevs * 118) / 2, 0.05);
        set(rivalVoice.filter.frequency, 700 + 900 * rivalRevs, 0.1);
        set(rivalVoice.panner.pan, THREE.MathUtils.clamp(toKart.dot(cameraRight) / Math.max(distance, 1), -0.9, 0.9), 0.1);
        set(rivalVoice.gain.gain, 0.16 / (1 + distance / 7), 0.1);
    } else {
        set(rivalVoice.gain.gain, 0, 0.2);
    }

    // Tyres: squeal on a dry road, hiss on a wet one; gravel on the shoulder; kerb rumble
    const wet = Math.min(1, player.wet);
    const onRoad = state.surface === 'road' && !state.airborne;
    const slide = onRoad ? state.slide : 0;
    set(voices.squeal.gain.gain, slide * 0.22 * (1 - 0.8 * wet) * Math.min(1, speed / 10), 0.04);
    set(voices.squeal.filter.frequency, 1700 + 500 * slide + (state.drift ? 300 : 0), 0.05);
    set(voices.hiss.gain.gain, onRoad ? wet * Math.min(1, speed / 25) * (0.08 + 0.18 * slide + 0.25 * state.puddle) : 0, 0.08);
    set(voices.gravel.gain.gain, state.surface !== 'road' && !state.airborne && !state.falling ? Math.min(1, speed / 12) * 0.35 : 0, 0.05);
    set(voices.rumble.gain.gain, onRoad && state.kerb ? Math.min(1, speed / 15) * 0.22 : 0, 0.03);
    set(voices.rumble.oscillator.frequency, 18 + speed * 1.6, 0.05);
    // Scraping along a wall or into the scenery
    const scrape = Math.min(1, (state.scrape || 0) / 12);
    set(voices.scrape.gain.gain, scrape * 0.3, scrape > 0 ? 0.02 : 0.08);
    set(voices.scrape.filter.frequency, 1800 + 1600 * scrape + Math.random() * 600, 0.03);
    // Take-off from a ramp or a spring
    if (state.airborne && !lastAirborne && state.vy > 4) whoosh(0.45);
    lastAirborne = !!state.airborne;

    // One-shots (thumps at most every 0.12 s: a long scrape doesn't turn into a buzz)
    const now = context.currentTime;
    if (now - lastThump > 0.12) {
        if (state.impact > 1) { thump(Math.min(1, state.impact / 10)); lastThump = now; }
        else if (state.landing > 2.5) { thump(Math.min(0.6, state.landing / 14), 55); lastThump = now; }
    }
    if (state.driftLevel > lastDriftLevel) tick(state.driftLevel);
    lastDriftLevel = state.driftLevel;
    if (state.miniTurbo > lastMiniTurbo + 0.2) whoosh(0.5 + 0.2 * state.miniTurboLevel);
    lastMiniTurbo = state.miniTurbo;
    if (player.boosting && !lastBoost) whoosh(1);
    lastBoost = player.boosting;
}
