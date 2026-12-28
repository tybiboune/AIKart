import * as THREE from 'three';
import { createSoftParticleTexture } from './textures.js';

// Weather is a set of continuous parameters, driven by a scenario of keyframes over the race.
// Some scenarios stay the same all race, others evolve (sun -> grey -> rain -> storm...).
export const weather = {
    cloud: 0,   // overcast sky, dimmer sun
    rain: 0,    // rain intensity
    fog: 0,     // fog density
    snow: 0,    // snowfall intensity
    storm: 0,   // lightning
    flash: 0,   // current lightning flash brightness
    wet: 0,     // road wetness (follows rain slowly)
    snowCover: 0, // snow lying on the ground (follows snowfall slowly)
    treeSnow: 0,  // snow on the trees, building up from the top (very slowly)
    strikes: 0,   // lightning strike counter (each increment = a new bolt)
};

const PRESETS = {
    clear:    { cloud: 0.0,  rain: 0.0, fog: 0.0,  snow: 0.0, storm: 0 },
    cloudy:   { cloud: 0.6,  rain: 0.0, fog: 0.1,  snow: 0.0, storm: 0 },
    overcast: { cloud: 0.9,  rain: 0.0, fog: 0.2,  snow: 0.0, storm: 0 },
    drizzle:  { cloud: 0.85, rain: 0.35, fog: 0.25, snow: 0.0, storm: 0 },
    rain:     { cloud: 0.95, rain: 0.75, fog: 0.3,  snow: 0.0, storm: 0 },
    storm:    { cloud: 1.0,  rain: 1.0, fog: 0.4,  snow: 0.0, storm: 1 },
    fog:      { cloud: 0.5,  rain: 0.0, fog: 1.0,  snow: 0.0, storm: 0 },
    snow:     { cloud: 0.8,  rain: 0.0, fog: 0.4,  snow: 1.0, storm: 0 },
};

// keys: [fraction of the expected race duration, preset]; messages: fraction -> banner text
export const SCENARIOS = [
    { name: 'Ensoleillé', icon: '☀️', weight: 3.0, keys: [[0, 'clear']] },
    { name: 'Nuageux', icon: '⛅', weight: 1.4, keys: [[0, 'cloudy']] },
    { name: 'Pluie', icon: '🌧️', weight: 1.2, keys: [[0, 'rain']] },
    { name: 'Orage', icon: '⛈️', weight: 0.8, keys: [[0, 'storm']] },
    { name: 'Brouillard', icon: '🌁', weight: 0.9, keys: [[0, 'fog']] },
    { name: 'Neige', icon: '❄️', weight: 0.4, mountainWeight: 2.2, keys: [[0, 'snow']] },
    { name: 'Dégradation orageuse', icon: '🌦️', weight: 1.6,
      keys: [[0, 'clear'], [0.2, 'clear'], [0.45, 'overcast'], [0.65, 'rain'], [0.85, 'storm']],
      messages: { 0.3: 'Le ciel se couvre…', 0.55: 'Les premières gouttes !', 0.78: 'Orage !' } },
    { name: 'Éclaircie', icon: '🌤️', weight: 1.0,
      keys: [[0, 'rain'], [0.3, 'rain'], [0.6, 'cloudy'], [0.85, 'clear']],
      messages: { 0.5: 'La pluie se calme…', 0.8: 'Éclaircie !' } },
    { name: 'Brume matinale', icon: '🌁', weight: 0.8,
      keys: [[0, 'fog'], [0.3, 'fog'], [0.7, 'clear']],
      messages: { 0.55: 'La brume se lève' } },
    { name: 'Giboulées', icon: '🌦️', weight: 0.8,
      keys: [[0, 'cloudy'], [0.25, 'drizzle'], [0.45, 'cloudy'], [0.7, 'rain'], [0.9, 'cloudy']],
      messages: { 0.2: 'Averse !', 0.65: 'Nouvelle averse !' } },
    { name: 'Tempête de neige', icon: '🌨️', weight: 0.15, mountainWeight: 1.2,
      keys: [[0, 'cloudy'], [0.3, 'snow'], [0.8, 'snow']],
      messages: { 0.2: 'Il commence à neiger…' } },
];

let scenario = SCENARIOS[0];
let expectedDuration = 120;
let shownMessages = new Set();
let flashTimer = 0;
let secondFlash = 0;

// A championship round sets its own weather (scenario name), until the next pick
let weatherOverride = null;
export function setWeatherOverride(name) { weatherOverride = name; }
export function pickWeather(trackStyle) {
    // Test / preference override: ?weather=Orage (scenario name, case-insensitive)
    const forced = new URLSearchParams(location.search).get('weather') || weatherOverride;
    weatherOverride = null;
    const match = forced && SCENARIOS.find(s => s.name.toLowerCase() === forced.toLowerCase());
    if (match) return match;
    const mountain = trackStyle === 'montagne';
    const weightOf = s => (mountain && s.mountainWeight) ? s.mountainWeight : s.weight;
    const total = SCENARIOS.reduce((sum, s) => sum + weightOf(s), 0);
    let roll = Math.random() * total;
    for (const s of SCENARIOS) {
        roll -= weightOf(s);
        if (roll <= 0) return s;
    }
    return SCENARIOS[0];
}

function evaluate(fraction, out) {
    const keys = scenario.keys;
    let a = keys[0], b = keys[keys.length - 1];
    for (let i = 0; i < keys.length - 1; i++) {
        if (fraction >= keys[i][0] && fraction <= keys[i + 1][0]) { a = keys[i]; b = keys[i + 1]; break; }
    }
    if (fraction >= keys[keys.length - 1][0]) a = b = keys[keys.length - 1];
    const span = b[0] - a[0];
    let t = span > 0 ? (fraction - a[0]) / span : 0;
    t = t * t * (3 - 2 * t);
    const pa = PRESETS[a[1]], pb = PRESETS[b[1]];
    for (const k of ['cloud', 'rain', 'fog', 'snow', 'storm']) out[k] = pa[k] + (pb[k] - pa[k]) * t;
    return out;
}

// Starts a scenario for the race; returns it (name + icon) for the HUD
export function startWeather(selected, raceDuration) {
    scenario = selected;
    expectedDuration = Math.max(40, raceDuration);
    shownMessages = new Set();
    evaluate(0, weather);
    weather.wet = 0; // even in the rain, the road starts dry and soaks up during the race
    weather.snowCover = weather.snow > 0.3 ? 0.9 : 0;
    weather.treeSnow = weather.snow > 0.3 ? 0.06 : 0; // already snowing: a light dusting on the tree tops
    weather.flash = 0;
    flashTimer = 3 + Math.random() * 5;
    return scenario;
}

export function resetWeather() {
    startWeather(SCENARIOS[0], 100);
    weather.wet = 0;
    weather.snowCover = 0;
    weather.treeSnow = 0;
}

// Icon for the current conditions
export function weatherIcon(state = weather, night = false) {
    if (state.storm > 0.5) return '⛈️';
    if (state.snow > 0.3) return '🌨️';
    if (state.rain > 0.3) return '🌧️';
    if (state.rain > 0.1) return '🌦️';
    if (state.fog > 0.6) return '🌁';
    if (state.cloud > 0.75) return '☁️';
    if (state.cloud > 0.3) return night ? '☁️' : '⛅';
    return night ? '🌙' : '☀️';
}

// --- Precipitation particles (follow the camera) ---
const RAIN_MAX = 9000, SNOW_MAX = 6000, SPLASH_MAX = 4000;
const BOX = { x: 70, y: 40, z: 70 };
let rainLines = null, rainRender = null, rainState = null, rainSpeeds = null;
let snowPoints = null, snowRender = null, snowState = null, snowPhases = null;
let splashPoints = null, splashPositions = null, splashVelocities = null, splashLife = null, splashNext = 0, splashBudget = 0;
let precipitationDensity = 1;
export function setPrecipitationDensity(fraction) { precipitationDensity = Math.max(0.3, fraction); }

// Level surfaces, provided by the track: height of what a drop lands on, and height of any roof (tunnels)
let surfaceHeightAt = () => 0;
let roofHeightAt = () => -Infinity;
export function setWeatherSurfaces(surfaces) {
    surfaceHeightAt = surfaces.surfaceHeightAt;
    roofHeightAt = surfaces.roofHeightAt;
}

export function initWeather(scene) {
    rainState = new Float32Array(RAIN_MAX * 3);
    rainRender = new Float32Array(RAIN_MAX * 6);
    rainSpeeds = new Float32Array(RAIN_MAX);
    for (let i = 0; i < RAIN_MAX; i++) {
        rainState.set([(Math.random() - 0.5) * BOX.x, Math.random() * BOX.y, (Math.random() - 0.5) * BOX.z], i * 3);
        rainSpeeds[i] = 32 + Math.random() * 14;
    }
    const rainGeometry = new THREE.BufferGeometry();
    rainGeometry.setAttribute('position', new THREE.BufferAttribute(rainRender, 3));
    rainLines = new THREE.LineSegments(rainGeometry, new THREE.LineBasicMaterial({ color: 0xb4c2d0, transparent: true, opacity: 0.45, depthWrite: false }));
    rainLines.frustumCulled = false;
    rainLines.layers.set(1);
    rainLines.visible = false;
    scene.add(rainLines);

    const sprite = createSoftParticleTexture();
    snowState = new Float32Array(SNOW_MAX * 3);
    snowRender = new Float32Array(SNOW_MAX * 3);
    snowPhases = new Float32Array(SNOW_MAX);
    for (let i = 0; i < SNOW_MAX; i++) {
        snowState.set([(Math.random() - 0.5) * BOX.x, Math.random() * BOX.y, (Math.random() - 0.5) * BOX.z], i * 3);
        snowPhases[i] = Math.random() * Math.PI * 2;
    }
    const snowGeometry = new THREE.BufferGeometry();
    snowGeometry.setAttribute('position', new THREE.BufferAttribute(snowRender, 3));
    snowPoints = new THREE.Points(snowGeometry, new THREE.PointsMaterial({
        color: 0xffffff, size: 0.35, map: sprite, transparent: true, opacity: 0.9, depthWrite: false,
    }));
    snowPoints.frustumCulled = false;
    snowPoints.layers.set(1);
    snowPoints.visible = false;
    scene.add(snowPoints);

    // Splash droplets: tiny drops thrown up and out where rain hits a surface
    splashPositions = new Float32Array(SPLASH_MAX * 3).fill(-10000);
    splashVelocities = new Float32Array(SPLASH_MAX * 3);
    splashLife = new Float32Array(SPLASH_MAX);
    const splashGeometry = new THREE.BufferGeometry();
    splashGeometry.setAttribute('position', new THREE.BufferAttribute(splashPositions, 3));
    splashPoints = new THREE.Points(splashGeometry, new THREE.PointsMaterial({
        color: 0xb8c8d8, size: 0.07, map: sprite, transparent: true, opacity: 0.95, depthWrite: false, blending: THREE.AdditiveBlending,
    }));
    splashPoints.frustumCulled = false;
    splashPoints.layers.set(1);
    scene.add(splashPoints);
}

// Keeps a coordinate inside [center - size/2, center + size/2)
const wrap = (value, center, size) => center - size / 2 + ((((value - (center - size / 2)) % size) + size) % size);
const HIDDEN = -10000;

function updateRain(deltaTime, camera) {
    const count = Math.floor(RAIN_MAX * weather.rain * precipitationDensity);
    rainLines.visible = count > 0;
    if (!count) return;
    const cx = camera.position.x, cy = camera.position.y - 8, cz = camera.position.z;
    const windX = 4 + weather.storm * 6;
    for (let i = 0; i < count; i++) {
        const s = i * 3, o = i * 6;
        const x = wrap(rainState[s] + windX * deltaTime, cx, BOX.x);
        let y = rainState[s + 1] - rainSpeeds[i] * deltaTime;
        const z = wrap(rainState[s + 2], cz, BOX.z);
        if (y < cy - BOX.y / 2) y += BOX.y;
        if (y > cy + BOX.y / 2) y -= BOX.y;
        rainState[s] = x; rainState[s + 1] = y; rainState[s + 2] = z;
        if (y < roofHeightAt(x, z)) {
            // Sheltered (inside a tunnel): not drawn
            rainRender[o] = rainRender[o + 3] = 0; rainRender[o + 1] = rainRender[o + 4] = HIDDEN; rainRender[o + 2] = rainRender[o + 5] = 0;
        } else {
            rainRender[o] = x; rainRender[o + 1] = y; rainRender[o + 2] = z;
            rainRender[o + 3] = x - windX * 0.03; rainRender[o + 4] = y - 0.9; rainRender[o + 5] = z;
        }
    }
    rainLines.geometry.setDrawRange(0, count * 2);
    rainLines.geometry.attributes.position.needsUpdate = true;
    rainLines.material.opacity = 0.25 + 0.3 * weather.rain;
}

function updateSnow(deltaTime, time, camera) {
    const count = Math.floor(SNOW_MAX * weather.snow * precipitationDensity);
    snowPoints.visible = count > 0;
    if (!count) return;
    const cx = camera.position.x, cy = camera.position.y - 6, cz = camera.position.z;
    for (let i = 0; i < count; i++) {
        const o = i * 3;
        const sway = Math.sin(time * 1.3 + snowPhases[i]) * 0.8;
        const x = wrap(snowState[o] + (sway + 1.2) * deltaTime, cx, BOX.x);
        let y = snowState[o + 1] - (2.2 + (i % 5) * 0.3) * deltaTime;
        if (y < cy - BOX.y / 2) y += BOX.y;
        if (y > cy + BOX.y / 2) y -= BOX.y;
        const z = wrap(snowState[o + 2] + Math.cos(time + snowPhases[i]) * 0.5 * deltaTime, cz, BOX.z);
        snowState[o] = x; snowState[o + 1] = y; snowState[o + 2] = z;
        const sheltered = y < roofHeightAt(x, z);
        snowRender[o] = x; snowRender[o + 1] = sheltered ? HIDDEN : y; snowRender[o + 2] = z;
    }
    snowPoints.geometry.setDrawRange(0, count);
    snowPoints.geometry.attributes.position.needsUpdate = true;
}

// Raindrops bursting into several droplets on the road, the ground and the lakes, around the camera
const splashForward = new THREE.Vector3();
function updateSplashes(deltaTime, camera) {
    let alive = false;
    for (let i = 0; i < SPLASH_MAX; i++) {
        if (splashLife[i] <= 0) continue;
        alive = true;
        const o = i * 3;
        splashLife[i] -= deltaTime;
        if (splashLife[i] <= 0) { splashPositions[o + 1] = HIDDEN; continue; }
        splashVelocities[o + 1] -= 14 * deltaTime;
        splashPositions[o] += splashVelocities[o] * deltaTime;
        splashPositions[o + 1] += splashVelocities[o + 1] * deltaTime;
        splashPositions[o + 2] += splashVelocities[o + 2] * deltaTime;
    }

    // New impacts: rate follows the rain intensity
    splashBudget += weather.rain * precipitationDensity * 650 * deltaTime;
    camera.getWorldDirection(splashForward);
    splashForward.y = 0;
    splashForward.normalize();
    while (splashBudget >= 1) {
        splashBudget -= 1;
        // Mostly in front of the camera, where the player looks
        const angle = Math.random() * Math.PI * 2;
        const radius = Math.sqrt(Math.random()) * 26;
        const x = camera.position.x + splashForward.x * 14 + Math.cos(angle) * radius;
        const z = camera.position.z + splashForward.z * 14 + Math.sin(angle) * radius;
        const y = surfaceHeightAt(x, z);
        if (y < roofHeightAt(x, z)) continue; // no rain under a roof
        const droplets = 5 + Math.floor(Math.random() * 4);
        for (let d = 0; d < droplets; d++) {
            const i = splashNext;
            splashNext = (splashNext + 1) % SPLASH_MAX;
            const o = i * 3;
            const dir = Math.random() * Math.PI * 2;
            const out = 0.4 + Math.random() * 0.9;
            splashPositions[o] = x; splashPositions[o + 1] = y + 0.03; splashPositions[o + 2] = z;
            splashVelocities[o] = Math.cos(dir) * out;
            splashVelocities[o + 1] = 0.9 + Math.random() * 1.1;
            splashVelocities[o + 2] = Math.sin(dir) * out;
            splashLife[i] = 0.18 + Math.random() * 0.14;
        }
        alive = true;
    }
    splashPoints.visible = alive;
    if (alive) splashPoints.geometry.attributes.position.needsUpdate = true;
}

/**
 * Advances the weather. raceTime drives evolving scenarios.
 * Returns a banner message when the weather visibly changes, otherwise null.
 */
export function updateWeather(deltaTime, time, raceTime, camera, racing) {
    let message = null;
    if (racing) {
        const fraction = raceTime / expectedDuration;
        evaluate(fraction, weather);
        if (scenario.messages) {
            for (const [at, text] of Object.entries(scenario.messages)) {
                if (fraction >= Number(at) && !shownMessages.has(at)) { shownMessages.add(at); message = text; }
            }
        }
    }
    // Road soaks up over ~30 s of rain and dries over ~1 min; snow settles slowly
    if (weather.rain > 0.15) weather.wet = Math.min(1, weather.wet + deltaTime * Math.min(1, weather.rain / 0.6) / 30); // ~30 s to soak
    else weather.wet = Math.max(0, weather.wet - deltaTime / 60); // ~1 min to dry
    const coverTarget = weather.snow > 0.3 ? 0.9 : 0;
    weather.snowCover += (coverTarget - weather.snowCover) * Math.min(1, deltaTime * (coverTarget > weather.snowCover ? 0.06 : 0.02));
    // Trees whiten from the top, much more slowly (about two and a half minutes of snowfall to reach the ground)
    if (weather.snow > 0.3) weather.treeSnow = Math.min(1, weather.treeSnow + deltaTime * weather.snow / 150);
    else weather.treeSnow = Math.max(0, weather.treeSnow - deltaTime * 0.006);

    // Lightning: random double flashes during storms
    weather.flash = Math.max(0, weather.flash - deltaTime * 5);
    // Lightning in storms, and now and then in heavy rain too
    if (weather.storm > 0.5 || weather.rain > 0.6) {
        flashTimer -= deltaTime;
        if (flashTimer <= 0) {
            weather.flash = 1;
            weather.strikes++; // a visible bolt goes with each flash
            secondFlash = 0.12 + Math.random() * 0.1;
            flashTimer = weather.storm > 0.5 ? 4 + Math.random() * 9 : 9 + Math.random() * 14;
        }
        if (secondFlash > 0) {
            secondFlash -= deltaTime;
            if (secondFlash <= 0) weather.flash = 0.8;
        }
    }

    if (rainLines && camera) {
        updateRain(deltaTime, camera);
        updateSnow(deltaTime, time, camera);
        updateSplashes(deltaTime, camera);
    }
    return message;
}
