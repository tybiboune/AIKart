import { loadingPause, scene, lastPredefinedLevel, levelConfigs, updateSky, targetLaps, lapCount, setCurrentLevel, setTargetLaps, setLapCount, setCurrentCheckpointIndex, setCanCompleteLap, setJustCompletedLap, setIsCurrentlyInTunnel, setGameStatus, levelSelectOverlay, sunDirection } from './game.js';
import { setPlayerHasItem, setBoostActive, setBoostTimer, setPlayerIsRespawning, setPlayerRespawnTimer, setPlayerSlowdownTimer } from './player.js';
import { numAiKarts, createAllKarts } from './ai.js';
import { itemBoxes, sceneryObjects, createScenery, createItemBoxes, createCloudShadows, cloudShadows, createHouse } from './scenery.js';
import { createCheckerboardTexture, resetProgressCache } from './utils.js';
import { setItemHUD, setLapHUD, setPositionHUD } from './hud.js';
import { buildTerrain, buildVegetation, bakeGroundOcclusion, TERRAIN_SIZE, WATER_LEVEL, setTerrainScale, setSnowLine, CAPPED_FOG_FRAGMENT, fbm } from './terrain.js';
import { generateLongRoute, LONG_TERRAIN_SIZE, LONG_TERRAIN_SEGMENTS } from './longroute.js';
import { addNightLights, setLampPools, setLampStrength } from './nightlights.js';
import { registerLightEmitter, clearGlobalIllumination } from './gi.js';
import { addBaseShade, registerFootprint, clearFootprints, buildGroundContactShade } from './contactshade.js';
import { reseedRandom } from './championship.js';
import { setWeatherSurfaces } from './weather.js';
import { buildDenseDecor, applyDecorDensity, clearDecorAround } from './decor.js';
import { buildLife, clearLife } from './life.js';
import { buildTrackFeatures, clearTrackFeatures } from './trackfx.js';
import { clearItems } from './items.js';
import { modeRules } from './modes.js';
import { currentQuality } from './quality.js';
import { createAsphaltTexture, createGrassTexture, createCliffTexture, createConcreteTexture, createBannerTexture, createStoneTexture, textureRandom } from './textures.js';

import * as THREE from 'three';
import { mergeGeometries as mergeBufferGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

// Track Parameters
export let trackGroup = null;
export let trackCurve = null;
export let groundMesh = null;
export let decorGroup = null; // Non-drivable level decoration (finish arch, outer ground...)
export const trackWidth = 8;
// Road width along the track (long routes vary it: narrow village streets, wide highway...); null = trackWidth everywhere
let roadWidths = null;
let roadBanks = null; // per sample: height change per metre towards the left edge (banked / off-camber road)
export function bankAt(t) {
    if (!roadBanks) return 0;
    return roadBanks[Math.round((((t % 1) + 1) % 1) * TRACK_SAMPLES) % TRACK_SAMPLES];
}
export function widthAt(t) {
    if (!roadWidths) return trackWidth;
    return roadWidths[Math.round((((t % 1) + 1) % 1) * TRACK_SAMPLES) % TRACK_SAMPLES];
}
// Shoulder: a strip of gravel and grass on each side of the road, a little lower, before the drop of the embankment.
// Driving onto it slows the kart and makes it slide, but it can rejoin the road; only past it does it fall off.
// None on bridges (guard rails) or in tunnels (walls).
export const SHOULDER_WIDTH = 1.8;
export const SHOULDER_DROP = 0.25;            // outer edge, below the road edge
export const KERB_WIDTH_FRACTION = 26 / 512;  // red / white kerbs painted along the road edges (asphalt texture)
export function shoulderAt(t) { return isArena || isTInTunnel(t) || isTOnBridge(t) ? 0 : SHOULDER_WIDTH; }

// Puddles: where the road holds water after rain. One map in road coordinates (across, along), shared by the
// asphalt shader (darker, mirror-like water) and the karts (almost no grip).
const PUDDLE_COLUMNS = 16;
let puddleData = null, puddleRows = 0;
const puddleUniforms = { puddleMap: { value: new THREE.DataTexture(new Uint8Array(1), 1, 1, THREE.RedFormat) }, puddleScale: { value: 0 } };
function buildPuddles(curve) {
    const length = curve.getLength();
    puddleRows = Math.min(8192, Math.ceil(length / 2));
    const cell = length / puddleRows;
    puddleData = new Uint8Array(PUDDLE_COLUMNS * puddleRows);
    const count = Math.round(length / 28);
    for (let k = 0; k < count; k++) {
        const row = Math.random() * puddleRows;
        // Mostly along the edges, where the water runs off to
        const across = Math.random() < 0.65 ? (Math.random() < 0.5 ? 0.14 : 0.86) + (Math.random() - 0.5) * 0.1 : 0.3 + Math.random() * 0.4;
        const col = across * PUDDLE_COLUMNS;
        const reach = (1.5 + Math.random() * 3.5) / cell;           // half length along the road, in rows
        const spread = (0.07 + Math.random() * 0.1) * PUDDLE_COLUMNS; // half width, in columns
        for (let r = Math.floor(row - reach); r <= Math.ceil(row + reach); r++) {
            const rr = ((r % puddleRows) + puddleRows) % puddleRows;
            for (let c = Math.max(0, Math.floor(col - spread)); c <= Math.min(PUDDLE_COLUMNS - 1, Math.ceil(col + spread)); c++) {
                const d = Math.hypot((r + 0.5 - row) / reach, (c + 0.5 - col) / spread);
                const value = Math.round(255 * THREE.MathUtils.clamp((1 - d) * 2.2, 0, 1));
                const index = rr * PUDDLE_COLUMNS + c;
                if (value > puddleData[index]) puddleData[index] = value;
            }
        }
    }
    const texture = new THREE.DataTexture(puddleData, PUDDLE_COLUMNS, puddleRows, THREE.RedFormat, THREE.UnsignedByteType);
    texture.wrapS = THREE.ClampToEdgeWrapping;
    texture.wrapT = THREE.RepeatWrapping;
    texture.magFilter = texture.minFilter = THREE.LinearFilter;
    texture.needsUpdate = true;
    if (puddleUniforms.puddleMap.value) puddleUniforms.puddleMap.value.dispose();
    puddleUniforms.puddleMap.value = texture;
    puddleUniforms.puddleScale.value = trackWidth / length; // road uv v (distance / trackWidth) to the map's 0..1
}
// 0..1: how deep in a puddle a point of the road is (t along the track, lateral in metres from the centre, > 0 left)
export function puddleAt(t, lateral) {
    if (!puddleData) return 0;
    const u = 0.5 - lateral / widthAt(t);
    if (u < 0 || u > 1) return 0;
    const column = Math.min(PUDDLE_COLUMNS - 1, Math.floor(u * PUDDLE_COLUMNS));
    const row = Math.floor((((t % 1) + 1) % 1) * puddleRows) % puddleRows;
    return puddleData[row * PUDDLE_COLUMNS + column] / 255;
}

// Each sample takes the width of the nearest route point, then the changes are smoothed over ~50 m
function computeRoadWidths() {
    roadWidths = null;
    roadBanks = null;
    if (isArena) { roadWidths = new Float32Array(TRACK_SAMPLES).fill(ARENA_WIDTH); return; }
    if (!isLongRoute || !longRoute) return;
    const n = TRACK_SAMPLES, points = longRoute.points, widths = longRoute.widths;
    const raw = new Float32Array(n);
    const flat = new Uint8Array(n); // streets stay level
    for (let i = 0; i < n; i++) {
        const p = trackSamples[i];
        let best = 0, bestD = Infinity;
        for (let k = 0; k < points.length; k++) {
            const d = (points[k].x - p.x) ** 2 + (points[k].z - p.z) ** 2;
            if (d < bestD) { bestD = d; best = k; }
        }
        raw[i] = widths[best];
        flat[i] = ['city', 'alley', 'village'].includes(longRoute.types[best]) ? 1 : 0;
    }
    const span = Math.max(4, Math.round(25 / (trackCurve.getLength() / n)));
    const smoothed = new Float32Array(n);
    for (let i = 0; i < n; i++) {
        let sum = 0;
        for (let k = -span; k <= span; k++) sum += raw[(i + k + n) % n];
        smoothed[i] = sum / (2 * span + 1);
    }
    roadWidths = smoothed;

    // Banking: into the bends (steeper bends lean more), plus a few off-camber stretches for the sensation
    const length = trackCurve.getLength(), metres = length / n;
    const t0 = new THREE.Vector3(), t1 = new THREE.Vector3();
    const reach = Math.max(2, Math.round(10 / metres));
    const phase1 = Math.random() * 10, phase2 = Math.random() * 10;
    const rawBank = new Float32Array(n);
    for (let i = 0; i < n; i++) {
        trackCurve.getTangentAt(((i - reach + n) % n) / n, t0).setY(0).normalize();
        trackCurve.getTangentAt(((i + reach) % n) / n, t1).setY(0).normalize();
        const turn = ((t1.x - t0.x) * t0.z - (t1.z - t0.z) * t0.x) / (2 * reach * metres); // ~curvature, > 0 = left bend
        let bank = -THREE.MathUtils.clamp(turn * 3.2, -0.12, 0.12);
        const d = i * metres;
        const wave = Math.sin(d / 170 + phase1) * Math.sin(d / 63 + phase2);
        if (Math.abs(wave) > 0.55) bank += Math.sign(wave) * (Math.abs(wave) - 0.55) * 0.26;
        rawBank[i] = flat[i] || i < n * 0.015 || i > n * 0.985 ? 0 : bank;
    }
    roadBanks = new Float32Array(n);
    const bankSpan = Math.max(4, Math.round(18 / metres));
    for (let i = 0; i < n; i++) {
        let sum = 0;
        for (let k = -bankSpan; k <= bankSpan; k++) sum += rawBank[(i + k + n) % n];
        roadBanks[i] = sum / (2 * bankSpan + 1);
    }
}
export const trackThickness = 0.05;
export let finishLineZPos = -5.0;
export let finishLineArea = null;
export let checkpoints = [];
export function resetCheckpoints() {
    checkpoints.forEach(cp => {
        if (cp) {
            cp.passed = false;
        }
    });
}
export let trackLineMaterial = null; // Kept for compatibility (centre line is now baked in the asphalt texture)

// Equally spaced samples along the curve (index / TRACK_SAMPLES = progress t); more of them on long routes (~2.5 m apart)
export let TRACK_SAMPLES = 400;
export let trackSamples = null;

// Spatial index of the samples (square cells), so "closest point of the road" stays fast on long routes
const SAMPLE_CELL = 32;
let sampleGrid = null; // { cells: Array of index lists, columns, origin }
function buildSampleGrid() {
    const columns = Math.ceil(TERRAIN_SIZE / SAMPLE_CELL) + 8;
    const origin = -(columns / 2) * SAMPLE_CELL;
    const cells = new Array(columns * columns).fill(null);
    for (let i = 0; i < TRACK_SAMPLES; i++) {
        const p = trackSamples[i];
        const cx = Math.floor((p.x - origin) / SAMPLE_CELL), cz = Math.floor((p.z - origin) / SAMPLE_CELL);
        if (cx < 0 || cz < 0 || cx >= columns || cz >= columns) continue;
        const k = cz * columns + cx;
        (cells[k] || (cells[k] = [])).push(i);
    }
    sampleGrid = { cells, columns, origin };
}

// Tunnel Parameters
export let tunnelGroup = null;
export let tunnelLights = [];
export let tunnelSegments = [];
export const tunnelRadius = 5.5;
// Centre height above the road: the tube meets the road just outside its edges
export const tunnelHeightOffset = 3.4;
export const tunnelLightIntensity = 14; // dim: tunnels are dark so the headlights stand out
// Double-sided so the tunnel stays opaque even if the camera clips through a wall
export const tunnelMaterial = new THREE.MeshStandardMaterial({ color: 0x55554f, side: THREE.DoubleSide, roughness: 0.9 });
export const tunnelCameraDistance = 4.8; // close behind the kart inside tunnels
export const tunnelCameraHeight = 2.3;

const predefinedTrackScale = 1.5;
// 'plaine' | 'collines' | 'montagne' (drives terrain relief and weather odds)
export let trackStyle = 'plaine';
let randomTrackAttempt = 0; // later attempts generate gentler layouts so a valid track is always found
// Random layouts: 'boucle' (twisty loop), 'epingles' (hairpin bays / U-turns),
// 'huit' (figure eight crossing itself on a bridge), 'sommet' (climbs a mountain and comes back down)
export let trackLayout = 'boucle';
let terrainPeak = null; // { x, z, height, sigma } for 'sommet'

// Long one-lap routes across a big island (see longroute.js): chosen from the menu, or sometimes for a random level
let longRouteRequested = false;
export let isLongRoute = false;
export let isArena = false; // battle arena: a small walled oval (no shoulders, walls all round)
export const ARENA_WIDTH = 18;
export function requestLongRoute(on) { longRouteRequested = on; }
// A championship round fixes some choices of the next random level: { long, style, laps, night }
let levelOverrides = {};
export function setLevelOverrides(overrides) { levelOverrides = overrides || {}; }
let longRoute = null;
let roadHiddenFlags = null; // per sample: inside a mountain tunnel (the mountain above is left untouched)
let suspensionFlags = null; // per sample: on the suspension bridge over the river gorge
let tunnelPortals = [];     // sample indices where the road enters / leaves the mountain

// Bridges: where the road passes over another part of itself
const BRIDGE_CLEARANCE = 8;     // minimum height between the two road surfaces at a crossing
const BRIDGE_ZONE = 18;         // horizontal reach of a bridge deck around the road below
const BRIDGE_DECK_DEPTH = 1.3;
let bridgeFlags = null;         // per sample: road is a bridge deck
let underBridgeFlags = null;    // per sample: road passes under a bridge
let lowerRoadY = null;          // per bridge sample: height of the road below
export let bridgeSegments = []; // [{ startT, endT }]
export function isTOnBridge(t) {
    if (!bridgeFlags) return false;
    const i = Math.round((((t % 1) + 1) % 1) * TRACK_SAMPLES) % TRACK_SAMPLES;
    return bridgeFlags[i];
}

function analyseBridges() {
    const n = TRACK_SAMPLES;
    bridgeFlags = new Array(n).fill(false);
    underBridgeFlags = new Array(n).fill(false);
    lowerRoadY = new Float32Array(n).fill(Infinity);
    const minSeparation = Math.ceil(n * 0.06);
    for (let i = 0; i < n; i++) {
        const a = trackSamples[i];
        for (let j = 0; j < n; j++) {
            const along = Math.min(Math.abs(i - j), n - Math.abs(i - j));
            if (along < minSeparation) continue;
            const b = trackSamples[j];
            if (b.y > a.y - BRIDGE_CLEARANCE + 0.5) continue;
            const dx = a.x - b.x, dz = a.z - b.z;
            if (dx * dx + dz * dz > BRIDGE_ZONE * BRIDGE_ZONE) continue;
            bridgeFlags[i] = true;
            underBridgeFlags[j] = true;
            lowerRoadY[i] = Math.min(lowerRoadY[i], b.y);
        }
    }
    collectBridgeSegments();
}
function collectBridgeSegments() {
    const n = TRACK_SAMPLES;
    bridgeSegments = [];
    for (let i = 0; i < n; i++) {
        if (bridgeFlags[i] && !bridgeFlags[(i - 1 + n) % n]) {
            let j = i;
            while (bridgeFlags[(j + 1) % n] && j - i < n) j++;
            bridgeSegments.push({ startT: i / n, endT: ((j % n) + 1) / n });
        }
    }
}

// Long routes: the bridge over the river gorge and the tunnel through the mountain, found from the terrain
function markLongRouteFeatures() {
    const n = TRACK_SAMPLES;
    suspensionFlags = new Array(n).fill(false);
    roadHiddenFlags = new Array(n).fill(false);
    for (let i = 0; i < n; i++) {
        const p = trackSamples[i];
        const river = longRoute.riverInfo(p.x, p.z);
        const ground = longRoute.farHeight(p.x, p.z);
        // Over a river close by; around the ravine, the whole stretch high above the land (a tall viaduct).
        // Elsewhere the land is filled up under the road (mountain switchbacks stay on embankments).
        if (river.distance <= 70 ? ground < p.y - 4 : river.ravine && river.distance < 260 && ground < p.y - 8) {
            // The gorge gets the suspension bridge; the other river an ordinary bridge on pillars
            bridgeFlags[i] = true;
            suspensionFlags[i] = river.gorge;
            lowerRoadY[i] = Math.min(lowerRoadY[i], ground);
        }
    }
    collectBridgeSegments();
    // Tunnel: the longest stretch where the mountain rises well above the road
    let best = null;
    for (let i = 0; i < n; i++) {
        const p = trackSamples[i];
        if (longRoute.farHeight(p.x, p.z) - (p.y + trackLiftOffset) < 18 || bridgeFlags[i]) continue;
        let j = i;
        while (j + 1 < n && !bridgeFlags[j + 1]) {
            const q = trackSamples[j + 1];
            if (longRoute.farHeight(q.x, q.z) - (q.y + trackLiftOffset) < 18) break;
            j++;
        }
        if (!best || j - i > best.to - best.from) best = { from: i, to: j };
        i = j;
    }
    const forced = [];
    tunnelPortals = [];
    if (best && best.to - best.from >= 8) {
        const metres = trackCurve.getLength() / n;
        const maxSamples = Math.round(420 / metres);
        if (best.to - best.from > maxSamples) { // very long: tunnel through the middle, deep cuttings on both sides
            const mid = Math.round((best.from + best.to) / 2);
            best = { from: mid - Math.round(maxSamples / 2), to: mid + Math.round(maxSamples / 2) };
        }
        for (let i = best.from; i <= best.to; i++) roadHiddenFlags[i] = true;
        tunnelPortals = [best.from, best.to];
        const margin = Math.round(2.5 / metres); // the tube just reaches the headwall at each portal
        const startT = Math.max(0, best.from - margin) / n, endT = Math.min(n - 1, best.to + margin) / n;
        forced.push({ startT, endT, tLength: endT - startT, length: (endT - startT) * trackCurve.getLength() });
    }
    return forced;
}
// Height the terrain follows near the road: under a bridge, the ground drops to the road below (or the gorge floor)
function roadBaseHeight(x, z, closest) {
    const i = Math.round(closest.t * TRACK_SAMPLES) % TRACK_SAMPLES;
    if (bridgeFlags && bridgeFlags[i] && isFinite(lowerRoadY[i])) return lowerRoadY[i];
    return trackSamples[i].y;
}

// Playability limits for generated tracks
const MIN_TURN_RADIUS = 11;   // tightest allowed bend (metres)
const MAX_GRADE = 0.32;       // steepest allowed slope (rise over run)

// Track Extrusion and Lift
export const trackExtrusionDepth = 15.0;
export const trackLiftOffset = 3.0;

// Shared level materials (textures created lazily, once)
let asphaltMaterial = null;
let highwayMaterial = null;
let cliffMaterial = null;
let outerGrassMaterial = null;
let tunnelShellMaterial = null;
let bridgeMaterial = null;
let shoulderMaterial = null;
const shoulderColor = new THREE.Color(0xc8bf98); // dusty grass and gravel
// Snow lying on the ground covers the shoulders too
export function setShoulderSnow(amount) {
    if (shoulderMaterial) shoulderMaterial.color.copy(shoulderColor).lerp(new THREE.Color(0xf4f6fa), Math.min(1, amount));
}
// Wet asphalt: close to the camera, seen from above, it keeps its texture with a moderate gloss; further away and
// at a low angle (looking along the road) it turns into a mirror-like sheen, as a wet road does
const roadWetness = { value: 0 };
function addWetSheen(material) {
    material.onBeforeCompile = shader => {
        shader.uniforms.roadWetness = roadWetness;
        shader.uniforms.puddleMap = puddleUniforms.puddleMap;
        shader.uniforms.puddleScale = puddleUniforms.puddleScale;
        shader.fragmentShader = 'uniform float roadWetness;\nuniform sampler2D puddleMap;\nuniform float puddleScale;\n' + shader.fragmentShader
            .replace('#include <map_fragment>', `#include <map_fragment>
    // Puddles fill up once the road is soaked: darker, and still as a mirror
    float wetPuddle = texture2D( puddleMap, vec2( vMapUv.x, vMapUv.y * puddleScale ) ).r * smoothstep( 0.35, 0.85, roadWetness );
    diffuseColor.rgb *= 1.0 - 0.45 * wetPuddle;`)
            .replace('#include <roughnessmap_fragment>', `#include <roughnessmap_fragment>
    {
        float facing = abs( dot( normalize( vNormal ), normalize( vViewPosition ) ) );
        float sheen = roadWetness * max( pow( 1.0 - facing, 3.0 ), 0.6 * smoothstep( 15.0, 140.0, length( vViewPosition ) ) );
        roughnessFactor = mix( roughnessFactor, 0.06, sheen );
        roughnessFactor = mix( roughnessFactor, 0.015, wetPuddle );
    }`);
    };
}
// Strength of the puddles for the karts (same fade-in as the shader)
export function puddleWetness() { return THREE.MathUtils.smoothstep(roadWetness.value, 0.35, 0.85); }
function ensureMaterials() {
    if (asphaltMaterial) return;
    asphaltMaterial = new THREE.MeshStandardMaterial({ map: createAsphaltTexture(), roughness: 0.82, metalness: 0.0, vertexColors: true });
    highwayMaterial = new THREE.MeshStandardMaterial({ map: createAsphaltTexture(4), roughness: 0.82, metalness: 0.0, vertexColors: true });
    const cliffTexture = createCliffTexture();
    cliffMaterial = new THREE.MeshStandardMaterial({ map: cliffTexture, roughness: 0.95, side: THREE.DoubleSide });
    const grassTexture = createGrassTexture();
    grassTexture.repeat.set(90, 90);
    const outerGrassTexture = grassTexture.clone();
    outerGrassTexture.repeat.set(500, 500);
    outerGrassTexture.needsUpdate = true;
    outerGrassMaterial = new THREE.MeshStandardMaterial({ map: outerGrassTexture, roughness: 1.0, color: 0xd8e8c8 });
    outerGrassMaterial.onBeforeCompile = shader => {
        shader.fragmentShader = shader.fragmentShader.replace('#include <fog_fragment>', CAPPED_FOG_FRAGMENT);
    };
    const concrete = createConcreteTexture();
    concrete.repeat.set(6, 2);
    tunnelMaterial.map = concrete;
    bridgeMaterial = new THREE.MeshStandardMaterial({ map: concrete, color: 0xb9b6ae, roughness: 0.85, side: THREE.DoubleSide });
    tunnelMaterial.needsUpdate = true;
    tunnelShellMaterial = new THREE.MeshStandardMaterial({ color: 0x8fbf6a, map: grassTexture, roughness: 1.0, side: THREE.DoubleSide });
    const shoulderTexture = createGrassTexture();
    shoulderMaterial = new THREE.MeshStandardMaterial({ map: shoulderTexture, color: shoulderColor.clone(), roughness: 1.0, side: THREE.DoubleSide });
    [asphaltMaterial, highwayMaterial].forEach(addWetSheen);
    // Street lamps and headlights light these surfaces (following their shape)
    [asphaltMaterial, highwayMaterial, bridgeMaterial, cliffMaterial, tunnelMaterial, shoulderMaterial].forEach(addNightLights);
}

// Wet asphalt is darker and glossy (reflects the sky through the environment map)
export function setRoadWetness(wetness) {
    if (!asphaltMaterial) return;
    asphaltMaterial.roughness = 0.82 - 0.45 * wetness; // (near the camera; further away the sheen takes over)
    roadWetness.value = wetness;
    asphaltMaterial.color.setScalar(1 - 0.38 * wetness);
    highwayMaterial.roughness = asphaltMaterial.roughness;
    highwayMaterial.color.copy(asphaltMaterial.color);
}

// --- Shelter map: height of the tunnel roofs on a 2D grid (rain and snow don't fall below it) ---
const SHELTER_CELL = 1.5;
let shelterGrid = null; // Float32Array of roof heights (-Infinity = open sky)
function buildShelterMap() {
    shelterGrid = null;
    if (!trackCurve || (tunnelSegments.length === 0 && bridgeSegments.length === 0)) return;
    const cells = Math.ceil(TERRAIN_SIZE / SHELTER_CELL);
    shelterGrid = new Float32Array(cells * cells).fill(-Infinity);
    // Bridge decks
    if (bridgeFlags) {
        for (let i = 0; i < TRACK_SAMPLES; i++) {
            if (!bridgeFlags[i]) continue;
            const deckReach = widthAt(i / TRACK_SAMPLES) / 2 + 0.3;
            const p = trackSamples[i];
            const roof = p.y + trackLiftOffset;
            const minX = Math.max(0, Math.floor((p.x - deckReach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const maxX = Math.min(cells - 1, Math.ceil((p.x + deckReach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const minZ = Math.max(0, Math.floor((p.z - deckReach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const maxZ = Math.min(cells - 1, Math.ceil((p.z + deckReach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            for (let iz = minZ; iz <= maxZ; iz++) for (let ix = minX; ix <= maxX; ix++) {
                const cx = (ix + 0.5) * SHELTER_CELL - TERRAIN_SIZE / 2, cz = (iz + 0.5) * SHELTER_CELL - TERRAIN_SIZE / 2;
                if ((cx - p.x) ** 2 + (cz - p.z) ** 2 > deckReach * deckReach) continue;
                shelterGrid[iz * cells + ix] = Math.max(shelterGrid[iz * cells + ix], roof);
            }
        }
    }
    const reach = tunnelRadius + 1.6; // outer shell + a little margin
    const point = new THREE.Vector3();
    tunnelSegments.forEach(segment => {
        const steps = Math.ceil(segment.length / 0.75);
        for (let s = 0; s <= steps; s++) {
            const t = (segment.startT + (s / steps) * segment.tLength) % 1;
            trackCurve.getPointAt(t, point);
            const roof = point.y + trackLiftOffset + tunnelHeightOffset + tunnelRadius + 1.4;
            const minX = Math.max(0, Math.floor((point.x - reach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const maxX = Math.min(cells - 1, Math.ceil((point.x + reach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const minZ = Math.max(0, Math.floor((point.z - reach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            const maxZ = Math.min(cells - 1, Math.ceil((point.z + reach + TERRAIN_SIZE / 2) / SHELTER_CELL));
            for (let iz = minZ; iz <= maxZ; iz++) {
                for (let ix = minX; ix <= maxX; ix++) {
                    const cx = (ix + 0.5) * SHELTER_CELL - TERRAIN_SIZE / 2, cz = (iz + 0.5) * SHELTER_CELL - TERRAIN_SIZE / 2;
                    if ((cx - point.x) ** 2 + (cz - point.z) ** 2 > reach * reach) continue;
                    const index = iz * cells + ix;
                    if (roof > shelterGrid[index]) shelterGrid[index] = roof;
                }
            }
        }
    });
}

export function roofHeightAt(x, z) {
    if (!shelterGrid) return -Infinity;
    const cells = Math.ceil(TERRAIN_SIZE / SHELTER_CELL);
    const ix = Math.floor((x + TERRAIN_SIZE / 2) / SHELTER_CELL), iz = Math.floor((z + TERRAIN_SIZE / 2) / SHELTER_CELL);
    if (ix < 0 || iz < 0 || ix >= cells || iz >= cells) return -Infinity;
    return shelterGrid[iz * cells + ix];
}

// Height of whatever is at (x, z): the road surface, a lake surface or the ground
export function surfaceHeightAt(x, z) {
    const closest = closestTrackPointXZ(x, z);
    if (trackSamples && closest.distance < widthAt(closest.t) / 2) {
        return trackSamples[Math.round(closest.t * TRACK_SAMPLES) % TRACK_SAMPLES].y + trackLiftOffset;
    }
    return Math.max(getGroundHeightAt(x, z), WATER_LEVEL);
}

// --- Utility function to check if a position is within a defined tunnel ---
export function isTInTunnel(t) {
    if (!tunnelSegments || tunnelSegments.length === 0) {
        return false;
    }
    const normalizedT = (t % 1.0 + 1.0) % 1.0;

    for (const segment of tunnelSegments) {
        if (segment.startT > segment.endT) { // Case where segment wraps around 0/1
            if (normalizedT >= segment.startT || normalizedT <= segment.endT) {
                return true;
            }
        } else { // Normal case
            if (normalizedT >= segment.startT && normalizedT <= segment.endT) {
                return true;
            }
        }
    }
    return false;
}

// Closest point of the track centre line on the XZ plane: { t, distance }
// maxRange: beyond it the answer is only "far" (distance Infinity) - much faster for terrain and scenery building
export function closestTrackPointXZ(x, z, maxRange = Infinity) {
    if (!trackSamples) return { t: 0, distance: Infinity };
    let bestIndex = 0;
    let bestDistSq = Infinity;
    if (sampleGrid) {
        // Rings of cells around the point; stop once nothing unvisited can be closer
        const { cells, columns, origin } = sampleGrid;
        const cx = Math.floor((x - origin) / SAMPLE_CELL), cz = Math.floor((z - origin) / SAMPLE_CELL);
        let found = false;
        for (let r = 0; r <= 6; r++) {
            if (!found && (r - 1) * SAMPLE_CELL > maxRange) return { t: 0, distance: Infinity };
            for (let dz = -r; dz <= r; dz++) {
                const row = cz + dz;
                if (row < 0 || row >= columns) continue;
                for (let dx = -r; dx <= r; dx += (Math.abs(dz) === r ? 1 : 2 * r || 1)) {
                    const column = cx + dx;
                    if (column < 0 || column >= columns) continue;
                    const cell = cells[row * columns + column];
                    if (!cell) continue;
                    for (const i of cell) {
                        const p = trackSamples[i];
                        const d = (p.x - x) ** 2 + (p.z - z) ** 2;
                        if (d < bestDistSq) { bestDistSq = d; bestIndex = i; found = true; }
                    }
                }
            }
            if (found && bestDistSq <= (r * SAMPLE_CELL) ** 2) return { t: bestIndex / TRACK_SAMPLES, distance: Math.sqrt(bestDistSq) };
        }
        if (found) return { t: bestIndex / TRACK_SAMPLES, distance: Math.sqrt(bestDistSq) };
        if (maxRange < Infinity) return { t: 0, distance: Infinity };
        // Far from the road: coarse scan, then refine around the best coarse sample
        for (let i = 0; i < TRACK_SAMPLES; i += 8) {
            const p = trackSamples[i];
            const d = (p.x - x) ** 2 + (p.z - z) ** 2;
            if (d < bestDistSq) { bestDistSq = d; bestIndex = i; }
        }
        const coarse = bestIndex;
        for (let k = -8; k <= 8; k++) {
            const i = (coarse + k + TRACK_SAMPLES) % TRACK_SAMPLES;
            const p = trackSamples[i];
            const d = (p.x - x) ** 2 + (p.z - z) ** 2;
            if (d < bestDistSq) { bestDistSq = d; bestIndex = i; }
        }
        return { t: bestIndex / TRACK_SAMPLES, distance: Math.sqrt(bestDistSq) };
    }
    for (let i = 0; i < TRACK_SAMPLES; i++) {
        const p = trackSamples[i];
        const dx = p.x - x, dz = p.z - z;
        const d = dx * dx + dz * dz;
        if (d < bestDistSq) { bestDistSq = d; bestIndex = i; }
    }
    return { t: bestIndex / TRACK_SAMPLES, distance: Math.sqrt(bestDistSq) };
}

export function isPositionOnTrack(position, curve, checkWidth) {
    if (!curve || !trackSamples) return false;
    return closestTrackPointXZ(position.x, position.z).distance < checkWidth / 2;
}

// Height of the terrain at a given XZ position (bilinear lookup in the ground grid)
let groundGrid = null; // { size, segments, heights }
const OUTER_GROUND_Y = -0.6;
export function getGroundHeightAt(x, z) {
    if (!groundGrid) return 0;
    const { size, segments, heights } = groundGrid;
    const cell = size / segments;
    const fx = (x + size / 2) / cell;
    const fz = (z + size / 2) / cell;
    if (fx < 0 || fz < 0 || fx >= segments || fz >= segments) return OUTER_GROUND_Y;
    const ix = Math.floor(fx), iz = Math.floor(fz);
    const sx = fx - ix, sz = fz - iz;
    const row = segments + 1;
    const h00 = heights[iz * row + ix], h10 = heights[iz * row + ix + 1];
    const h01 = heights[(iz + 1) * row + ix], h11 = heights[(iz + 1) * row + ix + 1];
    return (h00 * (1 - sx) + h10 * sx) * (1 - sz) + (h01 * (1 - sx) + h11 * sx) * sz;
}

// --- Chargement d'un niveau ---
export async function loadLevel(levelNumber) {
    setCurrentLevel(levelNumber);
    reseedRandom('sky'); // (championship rounds: each build phase has its own seeded sequence)

    // Définit le nombre de tours et paramètres ciel
    if (levelNumber <= lastPredefinedLevel) {
         setTargetLaps(levelConfigs[levelNumber].targetLaps);
         updateSky(levelConfigs[levelNumber].skyParams);
    } else {
         setTargetLaps(Math.max(2, 2 + Math.floor((levelNumber - (lastPredefinedLevel + 1)) / 2)));
         const baseLevelIndex = (levelNumber - (lastPredefinedLevel + 1)) % lastPredefinedLevel;
         const baseParams = levelConfigs[baseLevelIndex + 1].skyParams;
         const randomSkyParams = {
             night: levelOverrides.night ?? (new URLSearchParams(location.search).has('night') || (!new URLSearchParams(location.search).has('day') && Math.random() < 0.25)), // now and then, a race by night (?night / ?day force it)
             turbidity: Math.max(1, baseParams.turbidity + (Math.random() - 0.5) * 4),
             rayleigh: Math.max(0.1, baseParams.rayleigh + (Math.random() - 0.5) * 0.5),
             elevation: Math.max(4, Math.min(40, baseParams.elevation + (Math.random() - 0.5) * 10)),
             azimuth: (baseParams.azimuth + (Math.random() - 0.5) * 60 + 360) % 360
         };
         updateSky(randomSkyParams);
    }

    // Réinitialiser l'état
    setLapCount(0);
    setCurrentCheckpointIndex(0);
    setCanCompleteLap(false);
    setJustCompletedLap(false);
    setPlayerHasItem(null);
    setBoostActive(false);
    setBoostTimer(0);
    setIsCurrentlyInTunnel(false);
    setPlayerIsRespawning(false);
    setPlayerRespawnTimer(0);
    setPlayerSlowdownTimer(0);

    clearLevelGeometry(); // Nettoie piste, décor, tunnels précédents
    reseedRandom('route');

    // Long one-lap route: asked from the menu, or now and then for a random level
    isArena = !!levelOverrides.arena;
    isLongRoute = !isArena && levelNumber > lastPredefinedLevel && (levelOverrides.long ?? (longRouteRequested || Math.random() < 0.3));
    if (levelOverrides.laps) setTargetLaps(levelOverrides.laps);
    longRouteRequested = false;

    // Random tracks may fail to build: retry a few times (a long route falls back to a normal one if it keeps failing)
    let attempts = 0;
    do {
        if (attempts > 0) clearLevelGeometry();
        if (isLongRoute && attempts >= 12) isLongRoute = false;
        randomTrackAttempt = attempts;
        await createTrackAndPath(levelNumber);
        attempts++;
    } while (!trackCurve && levelNumber > lastPredefinedLevel && attempts < 40);
    if (trackCurve && isLongRoute) setTargetLaps(1);
    levelOverrides = {};

    if (trackCurve) {
        defineCheckpointsAndFinish(levelNumber);
        reseedRandom('scenery');
        createScenery(levelNumber);
        await loadingPause('Villes et villages…', 0.84);
        reseedRandom('town');
        const townBlocks = buildTown();
        // Background life: crowd, animals, railway and road, boats, turbines... (life.js)
        reseedRandom('life');
        const lifeAreas = buildLife({ townBlocks, fields: isLongRoute && longRoute ? longRoute.fields : [] });
        // Keep the forests, bushes and grass out of the houses' footprints and gardens (and the railway, road, stands...)
        clearDecorAround(decorGroup, sceneryObjects.map(o => ({ x: o.mesh.position.x, z: o.mesh.position.z, radius: o.radius + 5 })).concat(townBlocks, lifeAreas));
        await loadingPause('Lumière et ombres…', 0.92);
        bakeLevelOcclusion();
        reseedRandom('items');
        createItemBoxes(levelNumber);
        // Jump ramps, boost pads, coins (not on the item box rows)
        buildTrackFeatures({ itemBoxTs: itemBoxes.map(box => closestTrackPointXZ(box.mesh.position.x, box.mesh.position.z).t), withCoins: modeRules().coins });
        createCloudShadows();
        await loadingPause('Pilotes en place…', 0.98);
        reseedRandom('karts');
        createAllKarts();

        setLapHUD(lapCount, targetLaps);
        setItemHUD(null);
        setPositionHUD(numAiKarts + 1, numAiKarts + 1);
    } else {
         console.error(`ERREUR CRITIQUE: Échec de la création de trackCurve pour le niveau ${levelNumber}. Chargement annulé.`);
         setGameStatus('level_select');
         if (levelSelectOverlay) levelSelectOverlay.style.display = 'flex';
    }
}

function disposeObject(root, disposeMaterials) {
    root.traverse(child => {
        if (child.geometry) child.geometry.dispose();
        if (disposeMaterials && child.material) {
            const materials = Array.isArray(child.material) ? child.material : [child.material];
            materials.forEach(m => m.dispose());
        }
    });
}

// --- Nettoyage de la géométrie du niveau ---
export function clearLevelGeometry() {
    clearGlobalIllumination();
    clearFootprints();
    if (trackGroup) {
        scene.remove(trackGroup);
        disposeObject(trackGroup, false);
        trackGroup = null;
    }
    if (decorGroup) {
        scene.remove(decorGroup);
        disposeObject(decorGroup, false);
        decorGroup = null;
    }
    sceneryObjects.forEach(obj => {
        if (obj.mesh) {
            scene.remove(obj.mesh);
            disposeObject(obj.mesh, false); // Les matériaux sont partagés
        }
    });
    sceneryObjects.length = 0;
    itemBoxes.forEach(box => { if (box.mesh) scene.remove(box.mesh); });
    itemBoxes.length = 0;
    cloudShadows.forEach(shadow => scene.remove(shadow));
    cloudShadows.length = 0;
    if (groundMesh) {
        scene.remove(groundMesh);
        groundMesh.traverse(child => { if (child.geometry) child.geometry.dispose(); }); // terrain tiles
        groundMesh = null;
    }
    groundGrid = null;
    shelterGrid = null;
    sampleGrid = null;
    nightLighting.windows = null; nightLighting.lampHeads = null;
    streetLamps = null;
    clearTrackFeatures();
    clearItems();
    clearLife();
    setLampPools([]);
    roadWidths = null;
    roadBanks = null;
    roadHiddenFlags = null;
    suspensionFlags = null;
    if (tunnelGroup) {
        scene.remove(tunnelGroup);
        disposeObject(tunnelGroup, false);
        tunnelGroup = null;
    }
    tunnelSegments.length = 0;
    tunnelLights.length = 0;

    checkpoints.length = 0;
    finishLineArea = null;
    trackCurve = null;
    trackSamples = null;
    resetProgressCache();
}

// Battle arena: barriers of red and white blocks along both edges (the karts bounce off them)
function buildArenaWalls(curve) {
    const length = curve.getLength();
    const spacing = 1.2;
    const count = Math.floor(length / spacing);
    const geometry = new THREE.BoxGeometry(1.15, 1.1, 0.7).translate(0, 0.55, 0);
    const walls = new THREE.InstancedMesh(geometry, new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.6 }), count * 2);
    const matrix = new THREE.Matrix4(), quaternion = new THREE.Quaternion(), position = new THREE.Vector3(), scale = new THREE.Vector3(1, 1, 1);
    const point = new THREE.Vector3(), tangent = new THREE.Vector3(), side = new THREE.Vector3(), color = new THREE.Color();
    for (let i = 0; i < count; i++) {
        const t = i / count;
        curve.getPointAt(t, point);
        curve.getTangentAt(t, tangent).setY(0).normalize();
        side.crossVectors(new THREE.Vector3(0, 1, 0), tangent).normalize();
        quaternion.setFromAxisAngle(new THREE.Vector3(0, 1, 0), Math.atan2(tangent.x, tangent.z) + Math.PI / 2);
        [-1, 1].forEach((s, k) => {
            const half = ARENA_WIDTH / 2 + 0.35;
            position.set(point.x + side.x * half * s, point.y + trackLiftOffset, point.z + side.z * half * s);
            matrix.compose(position, quaternion, scale);
            walls.setMatrixAt(i * 2 + k, matrix);
            walls.setColorAt(i * 2 + k, color.setHex(i % 2 ? 0xd7262b : 0xf2f2f2));
        });
    }
    walls.castShadow = walls.receiveShadow = true;
    walls.name = 'ArenaWalls';
    return walls;
}

// --- Géométrie de la piste: surface roulante + parois latérales ---
function createTrackMeshes(curve, numSegments) {
    const totalLength = curve.getLength();
    const wallTile = 4; // world units per texture repeat on the walls

    const topPositions = [], topUvs = [], topIndices = [], topColors = [], highwayIndices = [];
    const wallPositions = [], wallUvs = [], wallIndices = [], deckIndices = [];
    const shoulderPositions = [], shoulderUvs = [], shoulderIndices = [];
    const onBridge = i => bridgeFlags && bridgeFlags[Math.round(((i % numSegments) / numSegments) * TRACK_SAMPLES) % TRACK_SAMPLES];
    const point = new THREE.Vector3();
    const tangent = new THREE.Vector3();
    const side = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0);

    for (let i = 0; i <= numSegments; i++) {
        const t = (i % numSegments) / numSegments;
        curve.getPointAt(t, point);
        curve.getTangentAt(t, tangent);
        tangent.y = 0;
        tangent.normalize();
        side.crossVectors(up, tangent).normalize(); // Points to the left of the driving direction

        const topY = point.y + trackLiftOffset;
        const bottomY = topY - (onBridge(i) ? BRIDGE_DECK_DEPTH : trackExtrusionDepth);
        const width = widthAt(t), halfWidth = width / 2;
        const lx = point.x + side.x * halfWidth, lz = point.z + side.z * halfWidth;
        const rx = point.x - side.x * halfWidth, rz = point.z - side.z * halfWidth;
        const distance = (i / numSegments) * totalLength;
        const lean = bankAt(t) * halfWidth; // banked road: one edge higher than the other
        const ly = topY + lean, ry = topY - lean;

        topPositions.push(lx, ly, lz, rx, ry, rz);
        // Baked occlusion: the road is darker where a bridge deck passes over it
        const sampleIndex = Math.round(t * TRACK_SAMPLES) % TRACK_SAMPLES;
        const shade = underBridgeFlags && underBridgeFlags[sampleIndex] ? 0.5 : 1;
        topColors.push(shade, shade, shade, shade, shade, shade);
        topUvs.push(0, distance / trackWidth, 1, distance / trackWidth);

        // Shoulders: from just below each road edge out to the top of the embankment wall
        const shoulder = shoulderAt(t), drop = shoulder > 0 ? SHOULDER_DROP : 0, step = shoulder > 0 ? 0.04 : 0;
        const lox = lx + side.x * shoulder, loz = lz + side.z * shoulder, loy = ly - drop;
        const rox = rx - side.x * shoulder, roz = rz - side.z * shoulder, roy = ry - drop;
        shoulderPositions.push(lox, loy, loz, lx, ly - step, lz, rx, ry - step, rz, rox, roy, roz);
        const sv = distance / 3, su = shoulder / 3;
        shoulderUvs.push(0, sv, su, sv, 0, sv, su, sv);

        // Left wall (top, bottom) then right wall (top, bottom), at the outer edge of the shoulders
        wallPositions.push(lox, loy, loz, lox, bottomY, loz, rox, roy, roz, rox, bottomY, roz);
        const wu = distance / wallTile;
        const wvBottom = 1 - trackExtrusionDepth / wallTile;
        wallUvs.push(wu, 1, wu, wvBottom, wu, 1, wu, wvBottom);
    }

    for (let i = 0; i < numSegments; i++) {
        const a = i * 2, b = a + 1, c = a + 2, d = a + 3;
        (widthAt(i / numSegments) > 12 ? highwayIndices : topIndices).push(a, b, c, b, d, c);

        const lt = i * 4, lb = lt + 1, rt = lt + 2, rb = lt + 3;
        const nlt = lt + 4, nlb = lt + 5, nrt = lt + 6, nrb = lt + 7;
        const target = onBridge(i) || onBridge(i + 1) ? deckIndices : wallIndices;
        target.push(lt, nlt, lb, nlt, nlb, lb);
        target.push(rt, rb, nrt, nrt, rb, nrb);
        target.push(lb, nlb, rb, rb, nlb, nrb); // underside

        if (shoulderAt(i / numSegments) > 0 || shoulderAt((i + 1) / numSegments) > 0) {
            const s = i * 4, n = s + 4;
            shoulderIndices.push(s, s + 1, n, s + 1, n + 1, n);         // left: outer edge, road edge
            shoulderIndices.push(s + 2, s + 3, n + 2, s + 3, n + 3, n + 2); // right: road edge, outer edge
        }
    }

    const topGeometry = new THREE.BufferGeometry();
    topGeometry.setAttribute('position', new THREE.Float32BufferAttribute(topPositions, 3));
    topGeometry.setAttribute('uv', new THREE.Float32BufferAttribute(topUvs, 2));
    topGeometry.setAttribute('color', new THREE.Float32BufferAttribute(topColors, 3));
    topGeometry.setIndex(topIndices.concat(highwayIndices));
    topGeometry.addGroup(0, topIndices.length, 0);
    topGeometry.addGroup(topIndices.length, highwayIndices.length, 1); // highway: 4-lane markings
    topGeometry.computeVertexNormals();
    const topMesh = new THREE.Mesh(topGeometry, [asphaltMaterial, highwayMaterial]);
    topMesh.receiveShadow = true;
    topMesh.name = 'TrackSurface';

    const wallGeometry = new THREE.BufferGeometry();
    wallGeometry.setAttribute('position', new THREE.Float32BufferAttribute(wallPositions, 3));
    wallGeometry.setAttribute('uv', new THREE.Float32BufferAttribute(wallUvs, 2));
    wallGeometry.setIndex(wallIndices);
    wallGeometry.computeVertexNormals();
    const wallMesh = new THREE.Mesh(wallGeometry, cliffMaterial);
    wallMesh.receiveShadow = true;
    wallMesh.castShadow = true;
    wallMesh.name = 'TrackWalls';
    const meshes = [topMesh, wallMesh];

    if (isArena) meshes.push(buildArenaWalls(curve));

    const shoulderGeometry = new THREE.BufferGeometry();
    shoulderGeometry.setAttribute('position', new THREE.Float32BufferAttribute(shoulderPositions, 3));
    shoulderGeometry.setAttribute('uv', new THREE.Float32BufferAttribute(shoulderUvs, 2));
    shoulderGeometry.setIndex(shoulderIndices);
    shoulderGeometry.computeVertexNormals();
    const shoulderMesh = new THREE.Mesh(shoulderGeometry, shoulderMaterial);
    shoulderMesh.receiveShadow = true;
    shoulderMesh.name = 'TrackShoulders';
    meshes.push(shoulderMesh);
    buildPuddles(curve);

    if (deckIndices.length) {
        const deckGeometry = new THREE.BufferGeometry();
        deckGeometry.setAttribute('position', wallGeometry.attributes.position);
        deckGeometry.setAttribute('uv', wallGeometry.attributes.uv);
        deckGeometry.setIndex(deckIndices);
        deckGeometry.computeVertexNormals();
        const deckMesh = new THREE.Mesh(deckGeometry, bridgeMaterial);
        deckMesh.castShadow = true;
        deckMesh.receiveShadow = true;
        deckMesh.name = 'BridgeDeck';
        meshes.push(deckMesh);
    }
    return meshes;
}

// --- Création des tunnels ---
// forced: tunnel segments decided beforehand (long routes: through the mountain); otherwise one is placed at random
export function createTunnelSegmentsAndGeometry(curve, forced = null) {
    tunnelSegments.length = 0;
    if (forced) forced.forEach(segment => tunnelSegments.push(segment));
    if (isArena) return; // (no tunnel in the battle arena)
    if (!curve || !curve.points || curve.points.length < 4) {
        console.warn("Courbe invalide pour la création de tunnels.");
        return;
    }

    const totalLength = curve.getLength();
    const minSegmentTLength = 1 / 7;
    const maxSegmentTLength = 1 / 4;
    // The starting grid sits just before t = 0: keep tunnels away from it
    const isNearStart = t => t > 0.88 || t < 0.06;

    for (let attempt = 0; attempt < 40 && tunnelSegments.length === 0 && !forced; attempt++) {
        const segmentTLength = minSegmentTLength + Math.random() * (maxSegmentTLength - minSegmentTLength);
        const startT = Math.random();
        const endT = (startT + segmentTLength) % 1.0;
        let overlapsStart = false;
        for (let s = 0; s <= 40; s++) {
            const t = (startT + (s / 40) * segmentTLength) % 1.0;
            const i = Math.round(t * TRACK_SAMPLES) % TRACK_SAMPLES;
            if (isNearStart(t) || (bridgeFlags && (bridgeFlags[i] || underBridgeFlags[i]))) { overlapsStart = true; break; }
        }
        if (!overlapsStart) {
            tunnelSegments.push({ startT, endT, tLength: segmentTLength, length: segmentTLength * totalLength });
        }
    }

    tunnelGroup = new THREE.Group();
    tunnelGroup.name = "TunnelGroup";
    tunnelLights.length = 0;

    const stripMaterial = new THREE.MeshStandardMaterial({ color: 0xffe2b0, emissive: 0xffd08a, emissiveIntensity: 2.5 });

    tunnelSegments.forEach(segment => {
        const numPointsInSegment = Math.max(12, Math.floor(segment.length / 3));
        const segmentPoints = [];
        for (let i = 0; i <= numPointsInSegment; i++) {
            const t = (segment.startT + (i / numPointsInSegment) * segment.tLength) % 1.0;
            const point = curve.getPointAt(t);
            point.y += trackLiftOffset + tunnelHeightOffset;
            segmentPoints.push(point);
        }

        const segmentCurve = new THREE.CatmullRomCurve3(segmentPoints, false);
        const tubularSegments = Math.max(16, Math.floor(segment.length));

        const innerGeometry = new THREE.TubeGeometry(segmentCurve, tubularSegments, tunnelRadius, 20, false);
        const innerMesh = new THREE.Mesh(innerGeometry, tunnelMaterial);
        innerMesh.receiveShadow = true;
        tunnelGroup.add(innerMesh);

        const shellGeometry = new THREE.TubeGeometry(segmentCurve, tubularSegments, tunnelRadius + 1.4, 20, false);
        // (through a mountain the outside of the tube is rock, not a grassy mound)
        const shellMesh = new THREE.Mesh(shellGeometry, isLongRoute ? cliffMaterial : tunnelShellMaterial);
        shellMesh.castShadow = true;
        shellMesh.receiveShadow = true;
        tunnelGroup.add(shellMesh);

        // Portals at both ends
        const portalGeometry = new THREE.TorusGeometry(tunnelRadius + 0.7, 0.75, 8, 28);
        const portalMaterial = new THREE.MeshStandardMaterial({ color: 0x6f6a64, roughness: 0.9 });
        [0, 1].forEach(end => {
            const p = segmentCurve.getPointAt(end);
            const tan = segmentCurve.getTangentAt(end);
            const portal = new THREE.Mesh(portalGeometry, portalMaterial);
            portal.position.copy(p);
            portal.lookAt(p.clone().add(tan));
            portal.castShadow = true;
            tunnelGroup.add(portal);
        });

        // Light strips along the ceiling
        const stripGeometry = new THREE.BoxGeometry(0.5, 0.12, 2.2);
        const stripSpacing = 7;
        const numStrips = Math.floor(segmentCurve.getLength() / stripSpacing);
        for (let i = 1; i < numStrips; i++) {
            const u = i / numStrips;
            const p = segmentCurve.getPointAt(u);
            const tan = segmentCurve.getTangentAt(u);
            const strip = new THREE.Mesh(stripGeometry, stripMaterial);
            strip.position.copy(p);
            strip.position.y += tunnelRadius - 0.25;
            strip.lookAt(strip.position.clone().add(tan));
            tunnelGroup.add(strip);
        }

        // A few real lights (kept low for performance)
        const numLights = 4;
        for (let i = 0; i < numLights; i++) {
            const lightPos = segmentCurve.getPointAt((i + 0.5) / numLights);
            const pointLight = new THREE.PointLight(0xffd8a8, 0, 30, 1.2);
            pointLight.position.copy(lightPos);
            pointLight.position.y += tunnelRadius * 0.6;
            tunnelGroup.add(pointLight);
            tunnelLights.push(pointLight);
        }
    });

    scene.add(tunnelGroup);
}

// --- Bridges: pillars down to the ground and guard rails along the deck ---
function buildBridgeStructures() {
    const group = new THREE.Group();
    group.name = 'Bridges';
    if (!bridgeFlags || bridgeSegments.length === 0) return group;
    const n = TRACK_SAMPLES;
    const point = new THREE.Vector3(), tangent = new THREE.Vector3(), side = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0);
    const pillarMaterial = new THREE.MeshStandardMaterial({ map: bridgeMaterial.map, color: 0xa9a59c, roughness: 0.9 });
    const railMaterial = new THREE.MeshStandardMaterial({ color: 0xd8dde3, metalness: 0.7, roughness: 0.35 });
    const pillarGeometry = new THREE.CylinderGeometry(0.45, 0.55, 1, 10);
    pillarGeometry.translate(0, 0.5, 0);
    const postGeometry = new THREE.BoxGeometry(0.12, 1.0, 0.12);
    postGeometry.translate(0, 0.5, 0);
    const pillars = [], posts = [];
    const railPositions = [];

    // Distance from a point to the road passing under this bridge
    const distanceToLowerRoad = (x, z, i) => {
        let best = Infinity;
        for (let j = 0; j < n; j++) {
            const along = Math.min(Math.abs(i - j), n - Math.abs(i - j));
            if (along < n * 0.06 || !underBridgeFlags[j]) continue;
            const q = trackSamples[j];
            best = Math.min(best, Math.hypot(q.x - x, q.z - z));
        }
        return best;
    };

    const length = trackCurve.getLength();
    const step = Math.max(1, Math.round(n * 2 / length)); // ~2 m
    let lastPillar = -Infinity;
    for (let i = 0; i < n; i += step) {
        if (!bridgeFlags[i]) continue;
        const t = i / n;
        trackCurve.getPointAt(t, point);
        trackCurve.getTangentAt(t, tangent).setY(0).normalize();
        side.crossVectors(up, tangent).normalize();
        const top = point.y + trackLiftOffset;
        const halfWidth = widthAt(t) / 2;
        const lean = bankAt(t);
        [-1, 1].forEach(s => {
            const ex = point.x + side.x * (halfWidth - 0.15) * s, ez = point.z + side.z * (halfWidth - 0.15) * s;
            const edgeTop = top + lean * (halfWidth - 0.15) * s;
            posts.push([ex, edgeTop, ez]);
            railPositions.push([ex, edgeTop, ez, s, i]);
        });
        const along = (i / n) * length;
        if (along - lastPillar > 9 && !(suspensionFlags && suspensionFlags[i])) {
            [-1, 1].forEach(s => {
                const px = point.x + side.x * (halfWidth - 0.8) * s, pz = point.z + side.z * (halfWidth - 0.8) * s;
                if (distanceToLowerRoad(px, pz, i) < halfWidth + 2.5) return; // keep the road below clear
                const ground = getGroundHeightAt(px, pz);
                const height = top - BRIDGE_DECK_DEPTH - ground + 0.5;
                if (height > 0.8) pillars.push([px, ground - 0.5, pz, height]);
            });
            lastPillar = along;
        }
    }
    const matrix = new THREE.Matrix4();
    if (pillars.length) {
        const mesh = new THREE.InstancedMesh(pillarGeometry, pillarMaterial, pillars.length);
        mesh.name = 'BridgePillars';
        pillars.forEach(([x, y, z, h], k) => { const girth = 1 + h / 18; mesh.setMatrixAt(k, matrix.makeScale(girth, h, girth).setPosition(x, y, z)); });
        mesh.castShadow = true;
        mesh.receiveShadow = true;
        group.add(mesh);
    }
    if (posts.length) {
        const mesh = new THREE.InstancedMesh(postGeometry, railMaterial, posts.length);
        posts.forEach(([x, y, z], k) => mesh.setMatrixAt(k, matrix.makeTranslation(x, y, z)));
        mesh.castShadow = true;
        group.add(mesh);
    }
    // Two rail bars per side, joining consecutive posts
    const bars = [];
    [-1, 1].forEach(s => {
        const sidePosts = railPositions.filter(p => p[3] === s);
        for (let k = 0; k + 1 < sidePosts.length; k++) {
            const a = sidePosts[k], b = sidePosts[k + 1];
            if (b[4] - a[4] > step * 1.5) continue; // gap between two bridges
            [0.55, 0.95].forEach(h => {
                const ax = a[0], ay = a[1] + h, az = a[2], bx = b[0], by = b[1] + h, bz = b[2];
                bars.push(ax, ay - 0.06, az, bx, by - 0.06, bz, bx, by + 0.06, bz, ax, ay - 0.06, az, bx, by + 0.06, bz, ax, ay + 0.06, az);
            });
        }
    });
    if (bars.length) {
        const geometry = new THREE.BufferGeometry();
        geometry.setAttribute('position', new THREE.Float32BufferAttribute(bars, 3));
        geometry.computeVertexNormals();
        const rails = new THREE.Mesh(geometry, new THREE.MeshStandardMaterial({ color: 0xd8dde3, metalness: 0.7, roughness: 0.35, side: THREE.DoubleSide }));
        rails.castShadow = true;
        group.add(rails);
    }
    if (suspensionFlags) buildSuspensionBridges(group, pillarMaterial, railMaterial);
    return group;
}

// Suspension bridge over the gorge: two towers, a sagging main cable on each side, vertical hangers
function buildSuspensionBridges(group, towerMaterial, cableMaterial) {
    const n = TRACK_SAMPLES;
    const halfWidth = widthAt(suspensionFlags.indexOf(true) / n) / 2;
    const point = new THREE.Vector3(), tangent = new THREE.Vector3(), side = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0);
    const frame = i => {
        const t = i / n;
        trackCurve.getPointAt(t, point);
        trackCurve.getTangentAt(t, tangent).setY(0).normalize();
        side.crossVectors(up, tangent).normalize();
        return { x: point.x, y: point.y + trackLiftOffset, z: point.z, sx: side.x, sz: side.z, tx: tangent.x, tz: tangent.z };
    };
    for (let i = 0; i < n; i++) {
        if (!suspensionFlags[i] || suspensionFlags[(i - 1 + n) % n]) continue;
        let j = i;
        while (suspensionFlags[(j + 1) % n] && j - i < n) j++;
        // Anchor a little before and after the gorge, towers at a fifth from each end
        const metres = trackCurve.getLength() / n;
        const extra = Math.round(14 / metres);
        const a = i - extra, b = j + extra;
        const towerA = Math.round(a + (b - a) * 0.2), towerB = Math.round(a + (b - a) * 0.8);
        const towerHeight = 20;
        const deck = frame(Math.round((a + b) / 2)).y;
        const towerGeometry = new THREE.BoxGeometry(1.3, 1, 1.3);
        [towerA, towerB].forEach(k => {
            const f = frame(k);
            [-1, 1].forEach(s => {
                const x = f.x + f.sx * (halfWidth + 1.1) * s, z = f.z + f.sz * (halfWidth + 1.1) * s;
                const ground = getGroundHeightAt(x, z);
                const top = f.y + towerHeight;
                const leg = new THREE.Mesh(towerGeometry, towerMaterial);
                leg.scale.y = top - ground + 1;
                leg.position.set(x, (top + ground - 1) / 2, z);
                leg.rotation.y = Math.atan2(f.tx, f.tz);
                leg.castShadow = leg.receiveShadow = true;
                group.add(leg);
            });
            // Cross beams above the road
            [towerHeight - 1, towerHeight - 7].forEach(h => {
                const beam = new THREE.Mesh(new THREE.BoxGeometry(halfWidth * 2 + 3.5, 1.0, 1.1), towerMaterial);
                beam.position.set(f.x, f.y + h, f.z);
                beam.rotation.y = Math.atan2(f.tx, f.tz);
                beam.castShadow = true;
                group.add(beam);
            });
        });
        // Cable height: up from the anchors to the tower tops, sagging between the towers
        const cableY = k => {
            const f = frame(k);
            const topY = f.y + towerHeight - 0.5;
            if (k <= towerA) return THREE.MathUtils.lerp(f.y + 1, topY, Math.pow((k - a) / (towerA - a), 1.4));
            if (k >= towerB) return THREE.MathUtils.lerp(topY, f.y + 1, Math.pow((k - towerB) / (b - towerB), 0.7));
            const u = (k - towerA) / (towerB - towerA) * 2 - 1;
            return f.y + 2.2 + (topY - f.y - 2.2) * u * u;
        };
        const hangers = [];
        [-1, 1].forEach(s => {
            const points = [];
            for (let k = a; k <= b; k += 2) {
                const f = frame(k);
                const x = f.x + f.sx * (halfWidth + 0.5) * s, z = f.z + f.sz * (halfWidth + 0.5) * s;
                const cy = cableY(k);
                points.push(new THREE.Vector3(x, cy, z));
                if (k > towerA + 1 && k < towerB - 1 && (k - a) % Math.max(2, Math.round(5 / metres)) < 2) hangers.push([x, f.y, z, cy - f.y]);
            }
            const cable = new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3(points), points.length * 2, 0.2, 6, false), cableMaterial);
            cable.castShadow = true;
            group.add(cable);
        });
        if (hangers.length) {
            const hangerGeometry = new THREE.CylinderGeometry(0.05, 0.05, 1, 4);
            hangerGeometry.translate(0, 0.5, 0);
            const mesh = new THREE.InstancedMesh(hangerGeometry, cableMaterial, hangers.length);
            const matrix = new THREE.Matrix4();
            hangers.forEach(([x, y, z, h], k) => mesh.setMatrixAt(k, matrix.makeScale(1, h, 1).setPosition(x, y, z)));
            group.add(mesh);
        }
        i = j;
    }
}

// Fields: crop rows draped over the ground (one draw call for all of them)
let cropTexture = null;
function getCropTexture() {
    if (cropTexture) return cropTexture;
    const canvas = document.createElement('canvas');
    canvas.width = 64; canvas.height = 256;
    const ctx = canvas.getContext('2d');
    for (let y = 0; y < 256; y++) {
        const row = (y % 16) / 16;
        const shade = 0.72 + 0.28 * Math.pow(Math.sin(row * Math.PI), 2) + (textureRandom() - 0.5) * 0.06;
        const v = Math.round(Math.min(1, shade) * 255);
        ctx.fillStyle = `rgb(${v},${v},${v})`;
        ctx.fillRect(0, y, 64, 1);
    }
    for (let k = 0; k < 600; k++) { // speckles
        const v = Math.round(150 + textureRandom() * 105);
        ctx.fillStyle = `rgba(${v},${v},${v},0.5)`;
        ctx.fillRect(textureRandom() * 64, textureRandom() * 256, 1, 2);
    }
    cropTexture = new THREE.CanvasTexture(canvas);
    cropTexture.wrapS = cropTexture.wrapT = THREE.RepeatWrapping;
    cropTexture.colorSpace = THREE.SRGBColorSpace;
    cropTexture.anisotropy = 8;
    return cropTexture;
}
function buildFields(fields) {
    const crops = [0xd8b448, 0x86b04a, 0x7a5a3c, 0xe2d03c]; // wheat, young crops, ploughed, rapeseed
    const positions = [], uvs = [], colors = [], indices = [];
    const color = new THREE.Color();
    const N = 10, M = 8;
    fields.forEach(field => {
        const [a, b, c, d] = field.corners; // around the rectangle
        const base = positions.length / 3;
        color.setHex(crops[field.crop]).multiplyScalar(0.9 + Math.random() * 0.15);
        const lengthAB = Math.hypot(b[0] - a[0], b[1] - a[1]), lengthAD = Math.hypot(d[0] - a[0], d[1] - a[1]);
        for (let j = 0; j <= M; j++) {
            for (let i = 0; i <= N; i++) {
                const u = i / N, v = j / M;
                const x = a[0] + (b[0] - a[0]) * u + (d[0] - a[0]) * v, z = a[1] + (b[1] - a[1]) * u + (d[1] - a[1]) * v;
                positions.push(x, getGroundHeightAt(x, z) + 0.12, z);
                uvs.push(u * lengthAB / 30, v * lengthAD / 6); // rows every ~0.4 m... along the long side
                colors.push(color.r, color.g, color.b);
            }
        }
        for (let j = 0; j < M; j++) {
            for (let i = 0; i < N; i++) {
                const k = base + j * (N + 1) + i;
                indices.push(k, k + N + 1, k + 1, k + 1, k + N + 1, k + N + 2);
            }
        }
    });
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
    geometry.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    const material = new THREE.MeshStandardMaterial({ map: getCropTexture(), vertexColors: true, roughness: 0.95, side: THREE.DoubleSide,
        polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 });
    const mesh = new THREE.Mesh(geometry, material);
    mesh.receiveShadow = true;
    mesh.name = 'Fields';
    return mesh;
}

// Portal structures where the tunnel enters the mountain: a concrete block with an arched opening, as high as the
// rock around the mouth, so the opening cut in the ground (and the inside of the mountain) is never visible
function addPortalHeadwalls() {
    if (!tunnelGroup || tunnelPortals.length === 0) return;
    const material = new THREE.MeshStandardMaterial({ map: bridgeMaterial.map, color: 0x9a948a, roughness: 0.95 });
    const halfWidth = 12.5, depth = 6, opening = tunnelRadius + 1.35;
    tunnelPortals.forEach((i, end) => {
        const t = i / TRACK_SAMPLES;
        const p = trackCurve.getPointAt(t);
        const tangent = trackCurve.getTangentAt(t).setY(0).normalize();
        const into = end === 0 ? tangent.clone() : tangent.clone().negate(); // towards the inside of the mountain
        const side = new THREE.Vector3(into.z, 0, -into.x);
        const roadTop = p.y + trackLiftOffset;
        // Height of the rock around the mouth (the block reaches it)
        // (only right at the mouth: the opening in the ground is one cell deep; the mountain behind stays visible)
        let rock = roadTop + 12;
        for (let a = 0; a <= 6; a += 2) {
            for (let l = -9; l <= 9; l += 3) {
                rock = Math.max(rock, getGroundHeightAt(p.x + into.x * a + side.x * l, p.z + into.z * a + side.z * l));
            }
        }
        const top = Math.min(rock - roadTop + 1, 26);
        const outline = new THREE.Shape([new THREE.Vector2(-halfWidth, -4.5), new THREE.Vector2(halfWidth, -4.5), new THREE.Vector2(halfWidth, top), new THREE.Vector2(-halfWidth, top)]);
        const arch = new THREE.Path();
        arch.absarc(0, tunnelHeightOffset, opening, 0, Math.PI * 2, true);
        outline.holes.push(arch);
        const geometry = new THREE.ExtrudeGeometry(outline, { depth, bevelEnabled: false, curveSegments: 20 });
        // Concrete texture at a sensible scale (ExtrudeGeometry uv = local metres)
        const uv = geometry.attributes.uv;
        for (let k = 0; k < uv.count; k++) uv.setXY(k, uv.getX(k) / 6, uv.getY(k) / 6);
        const block = new THREE.Mesh(geometry, material);
        block.position.set(p.x, roadTop, p.z);
        block.lookAt(p.x + into.x, roadTop, p.z + into.z);
        block.castShadow = block.receiveShadow = true;
        tunnelGroup.add(block);
    });
}

// Settlements on long routes (the town and the villages): detailed houses facing the street, a church, street lamps,
// and simplified buildings behind them (houses with gable or hipped roofs, blocks, towers in the town centre).
// Returns the footprints ({ x, z, radius }) so the forests keep out of them.
function buildTown() {
    if (!isLongRoute || !longRoute || !trackCurve) return [];
    const settlements = [
        { center: longRoute.townCenter, radius: longRoute.townRadius, town: true },
        ...longRoute.villages.map(v => ({ center: new THREE.Vector3(v.x, 0, v.z), radius: v.radius, town: false })),
    ];
    const lamps = [], fillers = [], footprints = [];
    settlements.forEach(settlement => buildSettlement(settlement, lamps, fillers, footprints));
    buildFillerBuildings(fillers).forEach(f => footprints.push(f));
    // Highway: lamp posts on both sides
    const n = TRACK_SAMPLES, metres = trackCurve.getLength() / n, tangent = new THREE.Vector3();
    for (let i = 0; i < n; i += Math.max(1, Math.round(38 / metres))) {
        if (widthAt(i / n) < 12 || bridgeFlags[i]) continue;
        const p = trackSamples[i];
        trackCurve.getTangentAt(i / n, tangent).setY(0).normalize();
        const reach = widthAt(i / n) / 2 + 1.3, lean = bankAt(i / n);
        [-1, 1].forEach(s => lamps.push([p.x + tangent.z * reach * s, p.y + trackLiftOffset + lean * reach * s, p.z - tangent.x * reach * s, Math.atan2(-tangent.z * s, tangent.x * s)]));
    }
    buildStreetLamps(lamps);
    return footprints;
}

const tooCloseToBuildings = (x, z, margin) => sceneryObjects.some(o => Math.hypot(o.mesh.position.x - x, o.mesh.position.z - z) < o.radius + margin);

function buildSettlement({ center, radius, town }, lamps, fillers, footprints) {
    const n = TRACK_SAMPLES, metres = trackCurve.getLength() / n;
    const tangent = new THREE.Vector3();
    // Church: beside the road closest to the centre
    let nearest = 0, nearestD = Infinity;
    for (let i = 0; i < n; i++) {
        const d = Math.hypot(trackSamples[i].x - center.x, trackSamples[i].z - center.z);
        if (d < nearestD) { nearestD = d; nearest = i; }
    }
    if (nearestD < radius) {
        trackCurve.getTangentAt(nearest / n, tangent).setY(0).normalize();
        const p = trackSamples[nearest];
        for (const s of [1, -1]) {
            const distance = widthAt(nearest / n) / 2 + 17;
            const x = p.x + tangent.z * distance * s, z = p.z - tangent.x * distance * s;
            const road = closestTrackPointXZ(x, z);
            if (road.distance < widthAt(road.t) / 2 + 12 || getGroundHeightAt(x, z) < WATER_LEVEL + 1) continue;
            createChurch(x, z, Math.atan2(-tangent.z * s, tangent.x * s), town ? 1.2 : 1);
            footprints.push({ x, z, radius: 16 });
            break;
        }
    }
    // Houses along the street
    const step = Math.max(1, Math.round((town ? 17 : 21) / metres));
    let lampSide = 1;
    for (let i = 0; i < n; i += step) {
        const p = trackSamples[i];
        const d = Math.hypot(p.x - center.x, p.z - center.z);
        if (d > radius || bridgeFlags[i]) continue;
        trackCurve.getTangentAt(i / n, tangent).setY(0).normalize();
        const sx = tangent.z, sz = -tangent.x; // left of the driving direction
        const core = town && d < radius * 0.45;
        [-1, 1].forEach(s => {
            if (Math.random() < (town ? 0.12 : 0.3)) return; // gaps between the buildings
            const distance = widthAt(i / n) / 2 + (core ? 10 : 13) + Math.random() * 3;
            const x = p.x + sx * distance * s, z = p.z + sz * distance * s;
            const other = closestTrackPointXZ(x, z);
            if (other.distance < widthAt(other.t) / 2 + 8) return; // too close to another part of the road
            if (getGroundHeightAt(x, z) < WATER_LEVEL + 0.6 || tooCloseToBuildings(x, z, 5)) return;
            const yaw = Math.atan2(-sx * s, -sz * s); // front door towards the street
            const floors = core ? 3 + Math.floor(Math.random() * 3) : (Math.random() < 0.5 ? 2 : 1);
            createHouse(new THREE.Vector3(x, 0, z), { floors, yaw, wide: core && Math.random() < 0.5 });
        });
        lampSide = -lampSide;
        const lampReach = widthAt(i / n) / 2 + 1.3;
        lamps.push([p.x + sx * lampReach * lampSide, p.y + trackLiftOffset, p.z + sz * lampReach * lampSide, Math.atan2(-sx * lampSide, -sz * lampSide)]);
    }
    // Simplified buildings behind: denser towards the centre, a limited number (frame rate)
    const spots = [];
    const spacing = town ? 20 : 24;
    const reach = radius * 1.1;
    for (let gz = -reach; gz <= reach; gz += spacing) {
        for (let gx = -reach; gx <= reach; gx += spacing) {
            const x = center.x + gx + (Math.random() - 0.5) * 7, z = center.z + gz + (Math.random() - 0.5) * 7;
            const fromCenter = Math.hypot(x - center.x, z - center.z);
            if (Math.random() > 1.15 - fromCenter / reach) continue; // thinner towards the edge
            const road = closestTrackPointXZ(x, z);
            if (road.distance < widthAt(road.t) / 2 + 17 || tooCloseToBuildings(x, z, 7)) continue;
            const ground = getGroundHeightAt(x, z);
            if (ground < WATER_LEVEL + 0.8) continue;
            const slope = Math.abs(getGroundHeightAt(x + 5, z) - getGroundHeightAt(x - 5, z)) + Math.abs(getGroundHeightAt(x, z + 5) - getGroundHeightAt(x, z - 5));
            if (slope > 2.5) continue;
            trackCurve.getTangentAt(road.t, tangent);
            const inner = fromCenter / radius;
            const roll = Math.random();
            let kind, floors;
            if (town && inner < 0.45 && roll < 0.25) { kind = 'tower'; floors = 6 + Math.floor(Math.random() * 5); }
            else if (town && inner < 0.6 && roll < 0.6) { kind = 'block'; floors = 3 + Math.floor(Math.random() * 3); }
            else { kind = Math.random() < 0.6 ? 'gable' : 'hip'; floors = 1 + Math.floor(Math.random() * (town ? 3 : 2)); }
            const width = kind === 'tower' ? 11 + Math.random() * 5 : kind === 'block' ? 12 + Math.random() * 8 : 7 + Math.random() * 5;
            const depth = kind === 'tower' ? 11 + Math.random() * 4 : kind === 'block' ? 9 + Math.random() * 4 : 6 + Math.random() * 3;
            spots.push({ x, z, ground, kind, floors, width, depth, height: floors * 2.9 + 0.4,
                yaw: Math.atan2(tangent.x, tangent.z) + (Math.random() < 0.5 ? 0 : Math.PI / 2), fromCenter });
        }
    }
    spots.sort((a, b) => a.fromCenter - b.fromCenter);
    spots.slice(0, town ? 160 : 25).forEach(spot => fillers.push(spot));
}

// A church: nave with a gable roof, a bell tower with a pointed spire, door and clock (3 draw calls)
let churchMaterials = null;
function createChurch(x, z, yaw, scale = 1) {
    if (!churchMaterials) {
        churchMaterials = {
            stone: new THREE.MeshStandardMaterial({ map: createStoneTexture(), color: 0xe4ddd0, roughness: 0.92 }),
            slate: new THREE.MeshStandardMaterial({ color: 0x4b525c, roughness: 0.7, flatShading: true }),
            detail: new THREE.MeshStandardMaterial({ color: 0x3b2a1e, roughness: 0.8 }),
        };
        addBaseShade(churchMaterials.stone, 1); // (the church stands 1 m into the ground)
    }
    const parts = { stone: [], slate: [], detail: [] };
    const put = (key, geometry, px, py, pz, ry = 0) => {
        const g = geometry.index ? geometry.toNonIndexed() : geometry;
        g.deleteAttribute('uv');
        g.applyMatrix4(new THREE.Matrix4().compose(new THREE.Vector3(px, py, pz), new THREE.Quaternion().setFromEuler(new THREE.Euler(0, ry, 0)), new THREE.Vector3(1, 1, 1)));
        parts[key].push(g);
    };
    // Nave (along z, the front with the tower facing +z), stone base under the walls
    put('stone', new THREE.BoxGeometry(9, 10, 20), 0, 4, -2);
    const roofShape = new THREE.Shape([new THREE.Vector2(-5.2, 0), new THREE.Vector2(5.2, 0), new THREE.Vector2(0, 5.5)]);
    put('slate', new THREE.ExtrudeGeometry(roofShape, { depth: 21, bevelEnabled: false }).translate(0, 9, -12.5), 0, 0, 0);
    // Choir: a lower, narrower part at the back
    put('stone', new THREE.BoxGeometry(6.5, 7.5, 6), 0, 2.75, -15);
    put('slate', new THREE.ExtrudeGeometry(new THREE.Shape([new THREE.Vector2(-3.8, 0), new THREE.Vector2(3.8, 0), new THREE.Vector2(0, 3.8)]), { depth: 6.6, bevelEnabled: false }).translate(0, 6.5, -18.3), 0, 0, 0);
    // Bell tower and spire
    put('stone', new THREE.BoxGeometry(5.2, 22, 5.2), 0, 10, 9.5);
    put('slate', new THREE.ConeGeometry(4.0, 11, 4), 0, 26.5, 9.5, Math.PI / 4);
    put('detail', new THREE.BoxGeometry(2.2, 3.6, 0.3), 0, 0.8, 12.15);            // door
    put('detail', new THREE.CylinderGeometry(1.1, 1.1, 0.2, 16).rotateX(Math.PI / 2), 0, 16.5, 12.2); // clock
    [-1, 1].forEach(s => put('detail', new THREE.BoxGeometry(0.9, 2.2, 0.3), s * 0.01, 19.5, 12.15)); // belfry openings
    [-1, 1].forEach(s => { for (let k = 0; k < 3; k++) put('detail', new THREE.BoxGeometry(0.3, 3.4, 1.4), s * 4.6, 4.5, -8 + k * 6); }); // tall windows
    const church = new THREE.Group();
    Object.entries(parts).forEach(([key, geometries]) => {
        const mesh = new THREE.Mesh(mergeBufferGeometries(geometries), churchMaterials[key]);
        mesh.castShadow = mesh.receiveShadow = true;
        church.add(mesh);
    });
    church.scale.setScalar(scale);
    church.position.set(x, getGroundHeightAt(x, z) - 1, z);
    church.rotation.y = yaw;
    // Ground shading around the nave and choir (centred 5 m behind the origin)
    registerFootprint(x - 5 * Math.sin(yaw), z - 5 * Math.cos(yaw), 9.5, 26, yaw);
    scene.add(church);
    sceneryObjects.push({ mesh: church, radius: 14 * scale });
}

// Simplified buildings: one instanced mesh for the walls (window texture tiled by size), one per roof type
let facadeTexture = null, facadeNightTexture = null;
// Facade: 6 windows x 4 floors (each building shows part of it, with its own offset); night version: some windows lit
function drawFacade(lit) {
    const canvas = document.createElement('canvas');
    canvas.width = 256; canvas.height = 256;
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = lit ? '#000000' : '#ffffff';
    ctx.fillRect(0, 0, 256, 256);
    for (let row = 0; row < 4; row++) {
        for (let col = 0; col < 6; col++) {
            const x = 9 + col * 42.6, y = 14 + row * 64;
            if (lit) {
                if (textureRandom() < 0.45) {
                    const warm = 200 + Math.floor(textureRandom() * 55);
                    ctx.fillStyle = 'rgb(255,' + warm + ',' + Math.floor(warm * 0.55) + ')';
                    ctx.fillRect(x, y, 22, 32);
                }
                continue;
            }
            ctx.fillStyle = '#5b4a3c'; ctx.fillRect(x - 3, y - 3, 28, 38); // shutters / frame
            ctx.fillStyle = '#2c3a48'; ctx.fillRect(x, y, 22, 32);      // glass
            ctx.fillStyle = '#e8e2d6'; ctx.fillRect(x + 10, y, 2, 32);  // mullion
        }
        if (!lit) { ctx.fillStyle = '#d9d2c6'; ctx.fillRect(0, row * 64 + 60, 256, 4); } // floor band
    }
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
    texture.anisotropy = 4;
    return texture;
}
function getFacadeTexture() { return facadeTexture || (facadeTexture = drawFacade(false)); }
function getFacadeNightTexture() { return facadeNightTexture || (facadeNightTexture = drawFacade(true)); }
// Night lighting of the town (windows, lamps, pools of light on the road)
const nightLighting = { windows: null, lampHeads: null };
let trackNight = false;
export function setTrackNight(on) {
    trackNight = on;
    if (nightLighting.windows) nightLighting.windows.emissiveIntensity = on ? 1.4 : 0;
    if (nightLighting.lampHeads) nightLighting.lampHeads.emissiveIntensity = on ? 5 : 2.2;
    setLampStrength(on ? 1.9 : 0);
}

function buildFillerBuildings(spots) {
    if (!spots.length) return [];
    // Walls: the texture holds 3 windows x 2 floors; each building repeats it to its own size
    const wallGeometry = new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0);
    const wallMaterial = new THREE.MeshStandardMaterial({ map: getFacadeTexture(), roughness: 0.9,
        emissiveMap: getFacadeNightTexture(), emissive: 0xffffff, emissiveIntensity: 0 });
    nightLighting.windows = wallMaterial;
    wallMaterial.emissiveIntensity = trackNight ? 1.4 : 0;
    // Per building: (repeat x, repeat y, offset x, offset y) of the facade texture on the side walls
    wallMaterial.onBeforeCompile = shader => {
        shader.vertexShader = 'attribute vec4 uvTransform;\n' + shader.vertexShader.replace('#include <uv_vertex>',
            '#include <uv_vertex>\n\tbool sideWall = abs( normal.y ) < 0.5;\n#ifdef USE_MAP\n\tvMapUv = sideWall ? vMapUv * uvTransform.xy + uvTransform.zw : vec2( 0.0, 0.0 );\n#endif\n#ifdef USE_EMISSIVEMAP\n\tvEmissiveMapUv = sideWall ? vEmissiveMapUv * uvTransform.xy + uvTransform.zw : vec2( 0.0, 0.0 );\n#endif');
    };
    const geometry = wallGeometry.clone();
    const transforms = new Float32Array(spots.length * 4);
    const roofGroups = { gable: [], hip: [], flat: [] };
    spots.forEach((b, k) => {
        transforms[k * 4] = Math.max(1, Math.round(b.width / 3)) / 6;   // ~3 m per window, 6 windows per texture
        transforms[k * 4 + 1] = b.floors / 4;                           // 4 floors per texture
        transforms[k * 4 + 2] = Math.floor(Math.random() * 6) / 6;
        transforms[k * 4 + 3] = Math.floor(Math.random() * 4) / 4;
        roofGroups[b.kind === 'gable' || b.kind === 'hip' ? b.kind : 'flat'].push(b);
        // Some windows lit at night: light spilling on the street around the building (baked bounce light)
        registerLightEmitter(b.x, b.z, Math.max(b.width, b.depth) / 2 + 6, Math.min(1.6, 0.3 + 0.18 * b.floors));
        registerFootprint(b.x, b.z, b.width, b.depth, b.yaw); // ground shading at its foot
    });
    geometry.setAttribute('uvTransform', new THREE.InstancedBufferAttribute(transforms, 4));
    addBaseShade(wallMaterial, 0.5); // (each block stands 0.5 m into the ground)
    const walls = new THREE.InstancedMesh(geometry, wallMaterial, spots.length);

    const gableShape = new THREE.Shape([new THREE.Vector2(-0.5, 0), new THREE.Vector2(0.5, 0), new THREE.Vector2(0, 1)]);
    const roofGeometries = {
        gable: new THREE.ExtrudeGeometry(gableShape, { depth: 1, bevelEnabled: false }).translate(0, 0, -0.5).rotateY(Math.PI / 2),
        hip: new THREE.ConeGeometry(Math.SQRT1_2, 1, 4).rotateY(Math.PI / 4).translate(0, 0.5, 0),
        flat: new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0),
    };
    const roofMaterials = {
        gable: new THREE.MeshStandardMaterial({ roughness: 0.8, flatShading: true }),
        hip: new THREE.MeshStandardMaterial({ roughness: 0.8, flatShading: true }),
        flat: new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.9 }),
    };
    const plaster = [0xf1e6d2, 0xe9d7b8, 0xf6efe4, 0xe6c9a8, 0xd9c2b0, 0xf0dcc8, 0xcfd6dc, 0xc9c4bc];
    const tiles = [0xa4442f, 0x8f3b2a, 0x6d4c3d, 0x5c6670, 0xb0563c];
    const matrix = new THREE.Matrix4(), quaternion = new THREE.Quaternion(), position = new THREE.Vector3(), scale = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0), color = new THREE.Color();
    spots.forEach((b, k) => {
        quaternion.setFromAxisAngle(up, b.yaw);
        matrix.compose(position.set(b.x, b.ground - 0.5, b.z), quaternion, scale.set(b.width, b.height + 0.5, b.depth));
        walls.setMatrixAt(k, matrix);
        walls.setColorAt(k, color.setHex(b.kind === 'tower' ? 0xd6d9dc : plaster[Math.floor(Math.random() * plaster.length)]));
    });
    const meshes = [walls];
    Object.entries(roofGroups).forEach(([kind, group]) => {
        if (!group.length) return;
        const roofs = new THREE.InstancedMesh(roofGeometries[kind], roofMaterials[kind], group.length);
        group.forEach((b, k) => {
            quaternion.setFromAxisAngle(up, b.yaw);
            if (kind === 'flat') {
                matrix.compose(position.set(b.x, b.ground + b.height, b.z), quaternion, scale.set(b.width + 0.4, 0.6, b.depth + 0.4));
                roofs.setColorAt(k, color.setHex(0x8d8a86));
            } else {
                const roofHeight = Math.min(b.width, b.depth) * (kind === 'hip' ? 0.4 : 0.45);
                matrix.compose(position.set(b.x, b.ground + b.height, b.z), quaternion,
                    kind === 'hip' ? scale.set(b.width + 0.8, roofHeight, b.depth + 0.8) : scale.set(b.width + 0.6, roofHeight, b.depth + 0.6));
                roofs.setColorAt(k, color.setHex(tiles[Math.floor(Math.random() * tiles.length)]));
            }
            roofs.setMatrixAt(k, matrix);
        });
        meshes.push(roofs);
    });
    meshes.forEach(mesh => {
        mesh.castShadow = true;
        mesh.receiveShadow = true;
        mesh.computeBoundingSphere();
        decorGroup.add(mesh);
    });
    walls.name = 'TownBlocks';
    return spots.map(b => ({ x: b.x, z: b.z, radius: Math.max(b.width, b.depth) / 2 + 4 }));
}

let streetLamps = null;
export function getStreetLamps() { return streetLamps; }
// Street lamps: a post with an arm and a glowing head over the road edge (2 draw calls)
function buildStreetLamps(lamps) {
    if (!lamps.length) return;
    const post = new THREE.CylinderGeometry(0.09, 0.13, 6, 6).translate(0, 3, 0);
    const arm = new THREE.BoxGeometry(0.08, 0.08, 1.4).translate(0, 5.9, 0.65);
    const poleGeometry = mergeBufferGeometries([post.toNonIndexed(), arm.toNonIndexed()]);
    const headGeometry = new THREE.BoxGeometry(0.45, 0.14, 0.7).translate(0, 5.82, 1.25);
    const poleMaterial = new THREE.MeshStandardMaterial({ color: 0x33373d, metalness: 0.6, roughness: 0.45 });
    const headMaterial = new THREE.MeshStandardMaterial({ color: 0xfff2d6, emissive: 0xffd9a0, emissiveIntensity: 2.2 });
    const poles = new THREE.InstancedMesh(poleGeometry, poleMaterial, lamps.length);
    const heads = new THREE.InstancedMesh(headGeometry, headMaterial, lamps.length);
    const matrix = new THREE.Matrix4(), quaternion = new THREE.Quaternion(), position = new THREE.Vector3(), scale = new THREE.Vector3(1, 1, 1);
    lamps.forEach(([x, y, z, yaw], k) => {
        matrix.compose(position.set(x, y, z), quaternion.setFromAxisAngle(new THREE.Vector3(0, 1, 0), yaw), scale);
        poles.setMatrixAt(k, matrix);
        heads.setMatrixAt(k, matrix);
    });
    poles.castShadow = true;
    poles.name = 'StreetLamps';
    decorGroup.add(poles, heads);
    nightLighting.lampHeads = headMaterial;
    streetLamps = { lamps, heads, material: headMaterial }; // (one of them flickers at night: life.js)
    headMaterial.emissiveIntensity = trackNight ? 5 : 2.2;
    // Pool of light under each lamp head (night only), lit on the real ground by the surface shaders
    setLampPools(lamps.map(([x, , z, yaw]) => [x + Math.sin(yaw) * 1.3, z + Math.cos(yaw) * 1.3]));
    setLampStrength(trackNight ? 1.9 : 0);
}

// --- Baked ground occlusion (once per level, after all scenery is placed) ---
const OCCLUSION_BY_DECOR = {
    pine: { radius: 2.6, strength: 0.5 }, broadleaf: { radius: 2.9, strength: 0.5 }, birch: { radius: 1.9, strength: 0.35 },
    bush: { radius: 1.4, strength: 0.4 }, rock: { radius: 1.3, strength: 0.35 }, boulder: { radius: 3.3, strength: 0.45 },
    log: { radius: 2.2, strength: 0.3 }, stump: { radius: 1.0, strength: 0.3 },
};
function bakeLevelOcclusion() {
    if (!trackCurve || !groundGrid) return;
    const occluders = [];
    const matrix = new THREE.Matrix4();
    const position = new THREE.Vector3();
    decorGroup.traverse(object => {
        if (!object.isInstancedMesh) return;
        const kind = object.name.startsWith('decor-') ? OCCLUSION_BY_DECOR[object.name.slice(6)] : object.name === 'BridgePillars' ? { radius: 1.3, strength: 0.4 } : null;
        if (!kind) return;
        for (let i = 0; i < object.count; i++) {
            object.getMatrixAt(i, matrix);
            const scale = matrix.getMaxScaleOnAxis();
            if (scale < 0.01) continue; // cleared (around houses)
            position.setFromMatrixPosition(matrix);
            occluders.push({ x: position.x, z: position.z, radius: kind.radius * (object.name === 'BridgePillars' ? 1 : scale), strength: kind.strength });
        }
    });
    sceneryObjects.forEach(o => occluders.push({ x: o.mesh.position.x, z: o.mesh.position.z, radius: o.radius + 1.5, strength: 0.55 }));

    // Feet of the track's side walls (not under bridge decks, which have no walls down to the ground)
    const walls = [];
    for (let i = 0; i < TRACK_SAMPLES; i += 2) {
        const halfWidth = widthAt(i / TRACK_SAMPLES) / 2 + shoulderAt(i / TRACK_SAMPLES);
        if (bridgeFlags && bridgeFlags[i]) continue;
        const t = i / TRACK_SAMPLES;
        const p = trackSamples[i];
        const tangent = trackCurve.getTangentAt(t);
        const sx = tangent.z, sz = -tangent.x, length = Math.hypot(sx, sz) || 1;
        [-1, 1].forEach(s => {
            const nx = (sx / length) * s, nz = (sz / length) * s;
            const x = p.x + nx * halfWidth, z = p.z + nz * halfWidth;
            const height = p.y + trackLiftOffset - getGroundHeightAt(x + nx, z + nz);
            if (height > 0.5) walls.push({ x, z, nx, nz, height });
        });
    }
    bakeGroundOcclusion({ heightAt: getGroundHeightAt, occluders, walls });
    // Short, precise darkening of the ground (or road) right at the foot of every building
    const contactShade = buildGroundContactShade(surfaceHeightAt);
    if (contactShade) decorGroup.add(contactShade);
}

// --- Arche de départ ---
function createFinishArch(position, tangent) {
    const arch = new THREE.Group();
    const postMaterial = new THREE.MeshStandardMaterial({ color: 0xe8e8e8, metalness: 0.6, roughness: 0.35 });
    const postGeometry = new THREE.CylinderGeometry(0.28, 0.32, 7.5, 12);
    const postOffset = widthAt(0) / 2 + 0.9;
    [-1, 1].forEach(sideSign => {
        const post = new THREE.Mesh(postGeometry, postMaterial);
        post.position.set(sideSign * postOffset, 3.75 - trackLiftOffset, 0);
        post.castShadow = true;
        arch.add(post);
    });
    const bannerMaterial = new THREE.MeshStandardMaterial({ map: createBannerTexture('AI KART'), emissive: 0xffffff, emissiveIntensity: 0.25, roughness: 0.6 });
    bannerMaterial.emissiveMap = bannerMaterial.map;
    const banner = new THREE.Mesh(new THREE.BoxGeometry(postOffset * 2 + 0.8, 1.3, 0.25), [
        postMaterial, postMaterial, postMaterial, postMaterial, bannerMaterial, bannerMaterial
    ]);
    banner.position.set(0, 5.6, 0);
    banner.castShadow = true;
    arch.add(banner);

    arch.position.copy(position);
    arch.position.y += trackLiftOffset;
    arch.lookAt(arch.position.clone().add(new THREE.Vector3(tangent.x, 0, tangent.z)));
    return arch;
}

// --- Montagnes lointaines (créées une fois par niveau, dans decorGroup) ---
// Distant mountains get their own haze instead of the regular fog: it never hides them completely
// (the regular fog would turn them into flat cut-outs, lighter than a stormy sky) and its colour follows the sky
const mountainHaze = { color: { value: new THREE.Color(0xbcd3e6) }, amount: { value: 0.6 }, range: { value: new THREE.Vector2(1e5, 2e5) } };
/** color: haze colour (close to the sky at the horizon); amount: 0..1 how much the haze covers them */
export function setMountainHaze(color, amount, near = 1e5, far = 2e5) {
    mountainHaze.color.value.copy(color);
    mountainHaze.amount.value = amount;
    mountainHaze.range.value.set(near, far);
}
let mountainMaterial = null;
function getMountainMaterial() {
    if (mountainMaterial) return mountainMaterial;
    mountainMaterial = new THREE.MeshStandardMaterial({ vertexColors: true, flatShading: true, roughness: 1.0, fog: false });
    mountainMaterial.onBeforeCompile = shader => {
        shader.uniforms.hazeColor = mountainHaze.color;
        shader.uniforms.hazeAmount = mountainHaze.amount;
        shader.uniforms.hazeRange = mountainHaze.range;
        // The foot of each mountain melts into the haze like the far ground / sea (no floating base)
        shader.vertexShader = 'varying float vMountainY;\n' + shader.vertexShader.replace('#include <begin_vertex>',
            '#include <begin_vertex>\n\tvMountainY = ( modelMatrix * vec4( transformed, 1.0 ) ).y;');
        // Haze: at least hazeAmount, more with the distance (same range as the fog), most at the foot
        shader.fragmentShader = 'uniform vec3 hazeColor;\nuniform float hazeAmount;\nuniform vec2 hazeRange;\nvarying float vMountainY;\n' + shader.fragmentShader.replace('#include <fog_fragment>',
            '#include <fog_fragment>\n\tfloat foot = 1.0 - smoothstep( 0.0, 45.0, vMountainY );\n\tfloat far = 0.95 * smoothstep( hazeRange.x, hazeRange.y * 1.15, length( vViewPosition ) );\n\tgl_FragColor.rgb = mix( gl_FragColor.rgb, hazeColor, max( max( hazeAmount, far ), 0.9 * foot ) );');
    };
    return mountainMaterial;
}

// minRadius: distance of the ring (beyond the terrain); long routes see them as islands out at sea
function createDistantMountains(minRadius = 900, heightScale = 1) {
    const group = new THREE.Group();
    const material = getMountainMaterial();
    const count = 34;
    for (let i = 0; i < count; i++) {
        const angle = (i / count) * Math.PI * 2 + Math.random() * 0.1;
        const radius = minRadius + Math.random() * 350;
        const height = (120 + Math.random() * 230) * heightScale;
        const geometry = new THREE.ConeGeometry(height * (0.9 + Math.random() * 0.6), height, 7, 3);
        const pos = geometry.attributes.position;
        const colors = [];
        const rock = new THREE.Color(0x6d7a6a), snow = new THREE.Color(0xf4f7fb), grass = new THREE.Color(0x56804a);
        const c = new THREE.Color();
        for (let v = 0; v < pos.count; v++) {
            const y = pos.getY(v);
            if (y < height / 2 - 1) {
                pos.setX(v, pos.getX(v) * (0.85 + Math.random() * 0.3));
                pos.setZ(v, pos.getZ(v) * (0.85 + Math.random() * 0.3));
            }
            const h = (y + height / 2) / height;
            if (h > 0.7) c.copy(snow); else if (h > 0.25) c.copy(rock); else c.copy(grass);
            colors.push(c.r, c.g, c.b);
        }
        geometry.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
        geometry.computeVertexNormals();
        const mountain = new THREE.Mesh(geometry, material);
        mountain.position.set(Math.cos(angle) * radius, height / 2 - 10, Math.sin(angle) * radius);
        mountain.rotation.y = Math.random() * Math.PI;
        group.add(mountain);
    }
    return group;
}

// Rolling land from the edge of the terrain out to the horizon, in rings around the centre:
// irregular hills (no straight edge anywhere), meadows and dark woods, rising to a ridge under the distant
// mountains (mountainRadius) and falling away behind it, so the end of the land is never seen against the sky.
// innerRadiusAt(angle): where it starts (the terrain's border, or a far shore), at innerHeight.
let farLandMaterial = null;
function createFarLand(innerRadiusAt, innerHeight, outerRadius, mountainRadius) {
    const SECTORS = 160, RINGS = 34; // 160 sectors: a vertex on each corner of a square border
    const seed = Math.floor(Math.random() * 1000);
    const positions = [], colors = [], uvs = [], indices = [];
    const meadow = new THREE.Color(0x77a058), wood = new THREE.Color(0x3d6638), dry = new THREE.Color(0xa3a36c), rock = new THREE.Color(0x7d7f72);
    const sand = new THREE.Color(0xcdbb8c), color = new THREE.Color();
    const smooth = (a, b, x) => { const t = THREE.MathUtils.clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
    for (let s = 0; s <= SECTORS; s++) {
        const angle = (s / SECTORS) * Math.PI * 2, ca = Math.cos(angle), sa = Math.sin(angle);
        const r0 = innerRadiusAt(angle);
        for (let k = 0; k <= RINGS; k++) {
            const f = k / RINGS;
            const r = r0 + (outerRadius - r0) * f * f; // finer close to the playing area
            const x = ca * r, z = sa * r, d = r - r0;
            const hills = fbm(x / 420, z / 420, seed, 4) * 0.5 + 0.5;
            const ridge = Math.exp(-(((r - mountainRadius) / 420) ** 2)) * (0.6 + 0.8 * (fbm(x / 260, z / 260, seed + 5, 2) * 0.5 + 0.5));
            let h = innerHeight + smooth(0, 240, d) * (hills * hills * 75 + ridge * 70 + 4);
            h -= smooth(mountainRadius + 250, outerRadius, r) * 160; // behind the ridge: falls away out of sight
            positions.push(x, h, z);
            uvs.push(x / 6000 + 0.5, z / 6000 + 0.5);
            const woods = THREE.MathUtils.clamp((fbm(x / 150, z / 150, seed + 9, 3) + 0.05) * 2.2, 0, 1);
            color.copy(meadow).lerp(dry, THREE.MathUtils.clamp(fbm(x / 300, z / 300, seed + 13, 2) * 2, 0, 0.6)).lerp(wood, woods);
            color.lerp(rock, smooth(85, 140, h));
            if (innerHeight < WATER_LEVEL) color.lerp(sand, 1 - smooth(WATER_LEVEL + 0.5, WATER_LEVEL + 3, h));
            colors.push(color.r, color.g, color.b);
        }
    }
    const row = RINGS + 1;
    for (let s = 0; s < SECTORS; s++) {
        for (let k = 0; k < RINGS; k++) {
            const a = s * row + k, b = a + 1, c = a + row, d = c + 1;
            indices.push(a, c, b, b, c, d); // counter-clockwise seen from above
        }
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    geometry.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
    geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    if (!farLandMaterial) {
        farLandMaterial = new THREE.MeshStandardMaterial({ map: outerGrassMaterial.map, vertexColors: true, roughness: 1.0 });
        farLandMaterial.onBeforeCompile = outerGrassMaterial.onBeforeCompile;
    }
    const land = new THREE.Mesh(geometry, farLandMaterial);
    land.name = 'FarLand';
    land.receiveShadow = false;
    return land;
}

// A loop defined by a radius per angle (never crosses itself), with optional hairpin "fingers":
// two parallel legs 2*rho apart going inward (or outward) from the loop, joined by a 180° semicircle,
// and connected to the loop by rounded fillets. makePoint(x, z, r) builds the 3D point (height).
// Returns the points in driving order.
function radialLoopWithFingers(count, radiusAt, fingers, makePoint, jitter = null) {
    const angularDistance = (a, b) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
    const FILLET = 20;
    const entries = [];
    fingers.forEach(f => {
        f.r0 = radiusAt(f.at);
        f.depth = f.inward ? Math.min(f.depth, f.r0 - f.rho - 28) : Math.min(f.depth, 330 - f.r0 - f.rho);
        f.window = (f.rho + FILLET + 6) / f.r0;
    });
    const active = fingers.filter(f => f.depth > FILLET + 10);
    for (let i = 0; i < count; i++) {
        const a = (i / count) * Math.PI * 2 + (jitter === null ? (Math.random() - 0.5) * 0.25 / count * Math.PI * 2 : 0);
        if (active.some(f => angularDistance(a, f.at) < f.window)) continue;
        const r = radiusAt(a) * (jitter === null ? 0.9 + Math.random() * 0.2 : 1);
        entries.push({ key: a, point: makePoint(Math.cos(a) * r, Math.sin(a) * r, r) });
    }
    active.forEach(f => {
        const dir = { x: Math.cos(f.at), z: Math.sin(f.at) };   // outward radial direction
        const perp = { x: -Math.sin(f.at), z: Math.cos(f.at) };  // direction of travel along the loop
        const s = f.inward ? -1 : 1;                              // leg direction along dir
        const add = (p, v, k) => ({ x: p.x + v.x * k, z: p.z + v.z * k });
        // Both legs start at the same radius so they meet the U-turn exactly (the Bezier joins absorb the loop's wobble)
        const rIn = f.r0, rOut = f.r0;
        const cornerIn = add(add({ x: 0, z: 0 }, dir, rIn), perp, -f.rho);
        const cornerOut = add(add({ x: 0, z: 0 }, dir, rOut), perp, f.rho);
        const points = [];
        // Smooth joins (cubic Bezier) from a point ON the loop to the leg, matching both directions
        const loopPoint = angle => { const r = radiusAt(angle); return { x: Math.cos(angle) * r, z: Math.sin(angle) * r }; };
        const loopTangent = angle => { // true direction of the loop (its radius changes with the angle)
            const p0 = loopPoint(angle - 0.002), p1 = loopPoint(angle + 0.002);
            const length = Math.hypot(p1.x - p0.x, p1.z - p0.z);
            return { x: (p1.x - p0.x) / length, z: (p1.z - p0.z) / length };
        };
        const bezier = (p0, d0, p3, d3, steps, includeEnd) => {
            const p1 = add(p0, d0, FILLET * 0.6), p2 = add(p3, d3, -FILLET * 0.6);
            const out = [];
            for (let q = 0; q < steps + (includeEnd ? 1 : 0); q++) {
                const t = q / steps, u = 1 - t;
                out.push({
                    x: u * u * u * p0.x + 3 * u * u * t * p1.x + 3 * u * t * t * p2.x + t * t * t * p3.x,
                    z: u * u * u * p0.z + 3 * u * u * t * p1.z + 3 * u * t * t * p2.z + t * t * t * p3.z,
                });
            }
            return out;
        };
        const legDir = { x: dir.x * s, z: dir.z * s };
        const entryAngle = f.at - (f.rho + FILLET) / f.r0;
        bezier(loopPoint(entryAngle), loopTangent(entryAngle), add(cornerIn, dir, s * FILLET), legDir, 4, false).forEach(q => points.push(q));
        // Leg in
        const legStart = add(cornerIn, dir, s * FILLET);
        const tip = add(add({ x: 0, z: 0 }, dir, f.r0 + s * f.depth), perp, 0);
        const legLength = f.depth - FILLET;
        const legSteps = Math.max(1, Math.ceil(legLength / 10));
        for (let k = 0; k <= legSteps; k++) points.push(add(legStart, dir, s * legLength * k / legSteps));
        // U-turn around the tip
        for (let j = 1; j < 10; j++) {
            const phi = (j / 10) * Math.PI;
            points.push(add(add(tip, dir, s * f.rho * Math.sin(phi)), perp, -f.rho * Math.cos(phi)));
        }
        // Leg out
        const legEnd = add(cornerOut, dir, s * FILLET);
        const outLength = Math.abs((f.r0 + s * f.depth) - (rOut + s * FILLET));
        for (let k = legSteps; k >= 0; k--) points.push(add(legEnd, dir, s * outLength * k / legSteps));
        // Exit join back onto the loop
        const exitAngle = f.at + (f.rho + FILLET) / f.r0;
        const upLeg = { x: -legDir.x, z: -legDir.z };
        bezier(add(cornerOut, dir, s * FILLET), upLeg, loopPoint(exitAngle), loopTangent(exitAngle), 4, true).slice(1).forEach(q => points.push(q));
        points.forEach((q, idx) => {
            entries.push({ key: f.at - f.window * 0.95 + (idx / (points.length - 1)) * f.window * 1.9, point: makePoint(q.x, q.z, Math.hypot(q.x, q.z)) });
        });
    });
    const normalize = a => ((a % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2);
    entries.sort((a, b) => normalize(a.key) - normalize(b.key));
    return entries.map(e => e.point);
}

// --- Fonction createTrackAndPath ---
export async function createTrackAndPath(level = 1) {
    ensureMaterials();
    trackGroup = new THREE.Group();
    trackGroup.name = "TrackGroup"; // Nommer pour le raycasting
    scene.add(trackGroup);
    decorGroup = new THREE.Group();
    decorGroup.name = "DecorGroup";
    scene.add(decorGroup);

    const localPathPoints = [];
    terrainPeak = null;
    longRoute = null;
    setTerrainScale(isLongRoute ? LONG_TERRAIN_SIZE : 900, isLongRoute ? LONG_TERRAIN_SEGMENTS : 180);
    reseedRandom('track' + randomTrackAttempt);
    bridgeFlags = null;
    bridgeSegments = [];
    if (level <= lastPredefinedLevel) trackLayout = 'boucle';

    if (level <= lastPredefinedLevel) {
        if (isArena) { // Battle arena: a small, flat, wide oval with walls all round
            finishLineZPos = 0;
            for (let i = 0; i < 14; i++) {
                const angle = (i / 14) * Math.PI * 2;
                localPathPoints.push(new THREE.Vector3(Math.cos(angle) * 34, 0, Math.sin(angle) * 26));
            }
        } else if (level === 1) { // Rectangle Adouci avec une bosse
            finishLineZPos = -5.0;
            const l1 = 70, l2 = 50, corner = 20;
            localPathPoints.push(new THREE.Vector3(0, 0, 0));
            localPathPoints.push(new THREE.Vector3(0, 0, -l1 + corner));
            localPathPoints.push(new THREE.Vector3(corner, 0, -l1));
            localPathPoints.push(new THREE.Vector3(l2 - corner, 5, -l1));
            localPathPoints.push(new THREE.Vector3(l2, 5, -l1 + corner));
            localPathPoints.push(new THREE.Vector3(l2, 0, -corner));
            localPathPoints.push(new THREE.Vector3(l2 - corner, 0, 0));
            localPathPoints.push(new THREE.Vector3(corner, 0, 0));
        } else if (level === 2) { // Ovale avec relief
            finishLineZPos = 10.0;
            const radiusX = 50, radiusZ = 70;
            const hillHeight = 5;
            for (let i = 0; i < 16; i++) { // 16 points: the closed curve joins the last one to the first
                const angle = (i / 16) * Math.PI * 2;
                const y = Math.sin(angle * 2) * hillHeight;
                localPathPoints.push(new THREE.Vector3(Math.cos(angle) * radiusX, y, Math.sin(angle) * radiusZ));
            }
        } else if (level === 3) { // Boucle avec section surélevée
            finishLineZPos = 0.0;
            const scale = 50; const height = 6;
            localPathPoints.push(new THREE.Vector3(0, 0, 0));
            localPathPoints.push(new THREE.Vector3(scale * 0.8, height / 2, -scale * 0.5));
            localPathPoints.push(new THREE.Vector3(scale * 0.5, height, -scale * 1.2));
            localPathPoints.push(new THREE.Vector3(-scale * 0.5, height, -scale * 1.2));
            localPathPoints.push(new THREE.Vector3(-scale * 0.8, height / 2, -scale * 0.5));
            localPathPoints.push(new THREE.Vector3(-scale * 0.8, 0, scale * 0.5));
            localPathPoints.push(new THREE.Vector3(-scale * 0.5, 0, scale * 1.2));
            localPathPoints.push(new THREE.Vector3(scale * 0.5, 0, scale * 1.2));
            localPathPoints.push(new THREE.Vector3(scale * 0.8, 0, scale * 0.5));
        } else if (level === 4) {
            finishLineZPos = -10.0;
            const s = 60;
            localPathPoints.push(new THREE.Vector3(0, 0, 0));
            localPathPoints.push(new THREE.Vector3(0, 0, -s * 1.2));
            localPathPoints.push(new THREE.Vector3(-s * 0.8, 0, -s * 1.5));
            localPathPoints.push(new THREE.Vector3(-s * 1.5, 0, -s * 0.5));
            localPathPoints.push(new THREE.Vector3(-s * 1.2, 0, s * 0.5));
            localPathPoints.push(new THREE.Vector3(-s * 0.5, 0, s));
            localPathPoints.push(new THREE.Vector3(s * 0.5, 0, s));
            localPathPoints.push(new THREE.Vector3(s * 1.2, 0, s * 0.5));
            localPathPoints.push(new THREE.Vector3(s * 1.5, 0, -s * 0.5));
            localPathPoints.push(new THREE.Vector3(s * 0.8, 0, -s * 1.5));
        } else if (level === 5) {
            finishLineZPos = 10.0;
            const s = 55;
            localPathPoints.push(new THREE.Vector3(0, 0, 0));
            localPathPoints.push(new THREE.Vector3(-s * 0.5, 0, -s * 0.8));
            localPathPoints.push(new THREE.Vector3(-s, 0, -s * 0.5));
            localPathPoints.push(new THREE.Vector3(-s * 1.2, 0, s * 0.2));
            localPathPoints.push(new THREE.Vector3(-s * 0.6, 0, s * 0.9));
            localPathPoints.push(new THREE.Vector3(0, 0, s * 1.2));
            localPathPoints.push(new THREE.Vector3(s * 0.6, 0, s * 0.9));
            localPathPoints.push(new THREE.Vector3(s * 1.2, 0, s * 0.2));
            localPathPoints.push(new THREE.Vector3(s, 0, -s * 0.5));
            localPathPoints.push(new THREE.Vector3(s * 0.5, 0, -s * 0.8));
        } else if (level === 6) { // Col alpin: long climb to a pass, then a fast descent
            finishLineZPos = 0;
            const count = 20;
            for (let i = 0; i < count; i++) {
                const a = (i / count) * Math.PI * 2;
                const r = 62 + 14 * Math.sin(3 * a + 0.5);
                const y = Math.max(2, 3 + 32 * Math.pow(0.5 - 0.5 * Math.cos(a), 1.3) + 3 * Math.sin(4 * a));
                localPathPoints.push(new THREE.Vector3(Math.cos(a) * r * 1.15, y, Math.sin(a) * r));
            }
        } else if (level === 7) { // Montagnes russes: three deep valleys and three crests
            finishLineZPos = 0;
            const count = 24;
            for (let i = 0; i < count; i++) {
                const a = (i / count) * Math.PI * 2;
                const r = 58 + 10 * Math.sin(2 * a);
                const y = 17 - 15 * Math.cos(3 * a);
                localPathPoints.push(new THREE.Vector3(Math.cos(a) * r, y, Math.sin(a) * r * 1.2));
            }
        }
        if (level >= 6) {
            // Start on the first point
            const offset = localPathPoints[0].clone().setY(0);
            localPathPoints.forEach(p => p.sub(offset));
        }
        trackStyle = levelConfigs[level].style || 'plaine';
        // The original layouts are small for the kart speed: widen them (heights unchanged)
        localPathPoints.forEach(p => { p.x *= predefinedTrackScale; p.z *= predefinedTrackScale; });
    } else {
        // --- Niveaux Aléatoires: boucle déformée (ne se croise jamais) avec relief ---
        // Style: flat plains, rolling hills, or mountains with big climbs and valleys
        finishLineZPos = -5.0;
        if (isLongRoute) {
            longRoute = generateLongRoute(randomTrackAttempt);
            trackStyle = 'collines';
            trackLayout = 'traversee';
            longRoute.points.forEach(p => localPathPoints.push(p));
        }
        if (randomTrackAttempt === 0 && !isLongRoute) { // the style is chosen once per level; retries only reshape the track
            const roll = Math.random();
            trackStyle = levelOverrides.style || (roll < 0.3 ? 'plaine' : roll < 0.6 ? 'collines' : 'montagne');
        }
        const mountain = trackStyle === 'montagne';
        if (randomTrackAttempt === 0 && !isLongRoute) {
            const r = Math.random();
            trackLayout = mountain
                ? (r < 0.25 ? 'boucle' : r < 0.45 ? 'epingles' : r < 0.65 ? 'huit' : 'sommet')
                : (r < 0.4 ? 'boucle' : r < 0.7 ? 'epingles' : 'huit');
        }
        // Twistiness: radial "harmonics" carve chicanes and deep bays into the loop. A shape defined by a
        // positive radius per angle can never cross itself; tight spots are rejected by the checks below.
        const twist = Math.random() * Math.max(0.15, 1 - randomTrackAttempt / 25);
        const numPoints = Math.round((mountain ? 18 : 14) + twist * 14 + Math.random() * 5);
        const baseRadius = (mountain ? 90 : 78) + Math.random() * 40 + twist * 25;
        const stretch = 0.7 + Math.random() * 0.6;
        const harmonics = [];
        const harmonicCount = 1 + Math.round(twist * 2);
        for (let h = 0; h < harmonicCount; h++) {
            harmonics.push({ k: 2 + Math.floor(Math.random() * (2 + twist * 4)), amp: (0.08 + Math.random() * 0.2) * (0.4 + twist), phase: Math.random() * Math.PI * 2 });
        }
        if (trackLayout === 'boucle') {
            // Proper twisty loop: several strong, higher-frequency bends (not just a bent circle).
            // The radius is larger so the bends stay wide enough to drive; later attempts calm it down.
            const strength = Math.max(0.35, 1 - randomTrackAttempt / 28);
            harmonics.length = 0;
            const count = 2 + Math.floor(Math.random() * 2);
            for (let h = 0; h < count; h++) {
                harmonics.push({ k: 3 + Math.floor(Math.random() * 5), amp: (0.1 + Math.random() * 0.12) * strength, phase: Math.random() * Math.PI * 2 });
            }
        }
        const phase = Math.random() * Math.PI * 2;
        const phase2 = Math.random() * Math.PI * 2;
        const waves = 1 + Math.floor(Math.random() * 3);
        const height = Math.max(0.5, 1 - randomTrackAttempt / 30) * (trackStyle === 'plaine' ? 2 + Math.random() * 4 : trackStyle === 'collines' ? 6 + Math.random() * 7 : 22 + Math.random() * 14);
        const gentle = Math.max(0.5, 1 - randomTrackAttempt / 30);
        if (isLongRoute) {
            // (points already generated)
        } else if (trackLayout === 'huit') {
            // Figure eight: x = A sin t, z = B sin 2t crosses itself at the centre (t = 0 and t = PI).
            // Heights follow cos t, so the two passes are BRIDGE_CLEARANCE+ apart: one goes over the other.
            const count = 36;
            const A = (105 + Math.random() * 35) * stretch, B = 55 + Math.random() * 25;
            const H = (BRIDGE_CLEARANCE / 2 + 1 + Math.random() * (mountain ? 8 : 3)) ;
            const base = H + 1 + (mountain ? height * 0.4 : 0);
            for (let i = 0; i < count; i++) {
                const t = Math.PI / 2 + (i / count) * Math.PI * 2; // start at the tip of a lobe, far from the crossing
                let wobble = 1;
                harmonics.forEach(h => { wobble += h.amp * 0.25 * Math.sin(h.k * t + h.phase); });
                localPathPoints.push(new THREE.Vector3(Math.sin(t) * A * wobble, base + H * Math.cos(t), Math.sin(2 * t) * B * wobble));
            }
        } else if (trackLayout === 'sommet') {
            // A mountain in the middle: the loop runs far out (low), then swings in close to the summit (high)
            // and back down. (No hairpins here: on a mountainside they would run straight up the slope.)
            const R = 125 + Math.random() * 30;
            const sigma = R * 0.62;
            const peakHeight = (40 + Math.random() * 18) * gentle;
            terrainPeak = { x: 0, z: 0, height: peakHeight, sigma };
            const peakY = r => 2 + peakHeight * Math.exp(-(r * r) / (sigma * sigma));
            const radiusAt = a => {
                let r = R * (0.32 + 0.68 * (0.5 + 0.5 * Math.cos(a)));
                harmonics.forEach(h => { r *= 1 + h.amp * 0.15 * Math.sin(h.k * a + h.phase); });
                return r;
            };
            radialLoopWithFingers(34, radiusAt, [], (x, z, r) => new THREE.Vector3(x, peakY(r) - 0.3, z), 1).forEach(p => localPathPoints.push(p));
        } else {
            // Twisty loop; 'epingles' adds hairpin fingers: two parallel legs joined by a 180° U-turn
            const fingers = [];
            if (trackLayout === 'epingles') {
                const fingerCount = 2 + Math.floor(Math.random() * 2);
                for (let f = 0; f < fingerCount; f++) {
                    fingers.push({
                        at: (f + 0.35 + Math.random() * 0.3) / fingerCount * Math.PI * 2,
                        inward: Math.random() < 0.7,
                        rho: 15 + Math.random() * 3,
                        depth: (35 + Math.random() * 25) * gentle,
                    });
                }
            }
            const loopStretch = trackLayout === 'epingles' ? 1 : stretch; // keep U-turns round
            const jitter = trackLayout === 'epingles' ? 1 : null;
            const radiusAt = a => {
                let shape = 1;
                // Softer wobble on hairpin tracks so the loop stays smooth where the fingers join it
                const softness = trackLayout === 'epingles' ? 0.4 : 1;
                harmonics.forEach(h => { shape += h.amp * softness * Math.sin(h.k * a + h.phase); });
                return baseRadius * (trackLayout === 'boucle' ? 1.25 : 1) * Math.max(0.35, shape);
            };
            const elevation = a => {
                if (trackStyle === 'plaine') return Math.max(0, Math.sin(a * 2 + phase) * height);
                if (trackStyle === 'collines') return 2 + height * (0.5 + 0.5 * Math.sin(a * 2 + phase));
                return 2 + height * Math.pow(0.5 + 0.5 * Math.sin(a * waves + phase), 1.3) + 4 * (0.5 + 0.5 * Math.sin(a * 5 + phase2));
            };
            radialLoopWithFingers(trackLayout === 'epingles' ? 30 : trackLayout === 'boucle' ? 40 : numPoints, radiusAt, fingers, (x, z) => {
                const a = Math.atan2(z, x);
                return new THREE.Vector3(x * loopStretch, elevation(a), z);
            }, trackLayout === 'boucle' ? 1 : jitter).forEach(p => localPathPoints.push(p));
        }
        // Start at the first point: shift so it sits near the origin (long routes are already centred on it)
        const offset = isLongRoute ? new THREE.Vector3() : localPathPoints[0].clone().setY(0);
        localPathPoints.forEach(p => p.sub(offset));
        if (terrainPeak && trackLayout === 'sommet') { terrainPeak.x -= offset.x; terrainPeak.z -= offset.z; }
    }

    // Filtrer les points trop proches
    const filteredPathPoints = [localPathPoints[0]];
    for (let i = 1; i < localPathPoints.length; i++) {
        if (localPathPoints[i].distanceToSquared(filteredPathPoints[filteredPathPoints.length - 1]) > 0.0001) {
            filteredPathPoints.push(localPathPoints[i]);
        }
    }
    if (filteredPathPoints.length > 1 && filteredPathPoints[0].distanceToSquared(filteredPathPoints[filteredPathPoints.length - 1]) < 0.0001) {
         filteredPathPoints.pop();
    }
    if (filteredPathPoints.length < 4) {
        console.error("Not enough unique points to create a valid track curve after filtering!");
        trackCurve = null;
        return;
    }

    // Random layouts have unevenly spaced points (hairpins): the centripetal variant never overshoots or kinks
    trackCurve = new THREE.CatmullRomCurve3(filteredPathPoints, true, level > lastPredefinedLevel ? 'centripetal' : 'catmullrom', 0.6);
    trackCurve.arcLengthDivisions = 2000;
    if (isLongRoute) {
        trackCurve.arcLengthDivisions = Math.round(trackCurve.getLength() * 1.5);
        trackCurve.updateArcLengths();
    }
    const trackLength = trackCurve.getLength();
    TRACK_SAMPLES = isLongRoute ? Math.max(400, Math.round(trackLength / 2.5)) : 400;
    const numSegmentsTrack = isLongRoute ? Math.round(trackLength / 2) : 600;
    trackSamples = trackCurve.getSpacedPoints(TRACK_SAMPLES);
    buildSampleGrid();
    computeRoadWidths();

    // Random tracks: reject loops that pass too close to themselves
    const rejection = level > lastPredefinedLevel ? (trackSelfOverlaps() ? 'chevauchement' : trackTooTight() ? 'virage trop serré' : trackTooSteep() ? 'pente trop forte' : null) : null;
    if (rejection) {
        console.warn(`Piste aléatoire rejetée (${trackLayout}: ${rejection}), nouvelle génération.`);
        trackCurve = null;
        trackSamples = null;
        return;
    }

    await loadingPause(isLongRoute ? 'Ponts et tunnels…' : 'Construction de la piste…', 0.1);
    reseedRandom('bridges' + randomTrackAttempt);
    analyseBridges();
    const forcedTunnels = isLongRoute ? markLongRouteFeatures() : null;
    createTunnelSegmentsAndGeometry(trackCurve, forcedTunnels);
    createTrackMeshes(trackCurve, numSegmentsTrack).forEach(mesh => trackGroup.add(mesh));

    // Ligne d'arrivée + arche
    const finishPoint = trackCurve.getPointAt(0);
    const finishTangent = trackCurve.getTangentAt(0);
    const startWidth = widthAt(0);
    const finishLineMaterial = new THREE.MeshStandardMaterial({ map: createCheckerboardTexture(startWidth, 2, 8, 2), roughness: 0.7, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 });
    const finishLineGeo = new THREE.PlaneGeometry(startWidth, 2.0);
    finishLineGeo.rotateX(-Math.PI / 2);
    const finishLineMesh = new THREE.Mesh(finishLineGeo, finishLineMaterial);
    finishLineMesh.position.copy(finishPoint);
    finishLineMesh.position.y += trackLiftOffset + 0.01;
    finishLineMesh.lookAt(finishLineMesh.position.clone().add(new THREE.Vector3(finishTangent.x, 0, finishTangent.z)));
    finishLineMesh.receiveShadow = true;
    decorGroup.add(finishLineMesh);
    decorGroup.add(createFinishArch(finishPoint, finishTangent));
    decorGroup.add(isLongRoute ? createDistantMountains(TERRAIN_SIZE / 2 + 900, 0.9) : createDistantMountains());
    // Land out to the horizon: hills around the terrain (a far shore across the sea around the island)
    if (isLongRoute) {
        const shoreSeed = Math.floor(Math.random() * 100);
        decorGroup.add(createFarLand(a => TERRAIN_SIZE / 2 + 480 + fbm(Math.cos(a) * 2.2 + 9, Math.sin(a) * 2.2 + 9, shoreSeed, 3) * 230,
            WATER_LEVEL - 5, 4400, TERRAIN_SIZE / 2 + 1075));
    } else {
        const half = TERRAIN_SIZE / 2;
        decorGroup.add(createFarLand(a => half / Math.max(Math.abs(Math.cos(a)), Math.abs(Math.sin(a))), -0.6, 1750, 1075));
    }

    await loadingPause('Relief, lacs et rivières…', 0.2);
    reseedRandom('terrain' + randomTrackAttempt);
    // --- Terrain: relief, lakes, ground types (always below the road) ---
    const terrain = buildTerrain({
        samples: trackSamples, sampleCount: TRACK_SAMPLES, trackWidth, roadLift: trackLiftOffset, sunDirection,
        halfWidthAt: i => widthAt(i / TRACK_SAMPLES) / 2,
        edgeDropAt: i => Math.abs(bankAt(i / TRACK_SAMPLES)) * widthAt(i / TRACK_SAMPLES) / 2,
        closest: isLongRoute ? (x, z) => closestTrackPointXZ(x, z, 140) : closestTrackPointXZ,
        relief: trackLayout === 'sommet' ? 0.8 : trackStyle === 'montagne' ? 1.8 : trackStyle === 'collines' ? 1.25 : 1.0,
        peak: terrainPeak, baseHeight: roadBaseHeight,
        ...(isLongRoute ? {
            farHeight: longRoute.farHeight, edgeHeight: -16, rockLine: longRoute.rockLine, seaRing: true,
            roadHidden: i => roadHiddenFlags[i],
        } : {}),
    });
    setSnowLine(isLongRoute ? longRoute.snowLine : 1e5);
    groundMesh = terrain.mesh;
    groundGrid = terrain.grid;
    if (isLongRoute) addPortalHeadwalls(); // (needs the ground heights)
    scene.add(groundMesh);
    groundMesh.updateMatrixWorld(true);
    decorGroup.add(terrain.water);
    await loadingPause('Prairies et champs…', 0.5);
    reseedRandom('meadows' + randomTrackAttempt);
    decorGroup.add(buildVegetation({
        grid: terrain.grid, splat: terrain.splat, heightAt: getGroundHeightAt, trackWidth, widthAt,
        closest: isLongRoute ? (x, z) => closestTrackPointXZ(x, z, 60) : closestTrackPointXZ,
        around: isLongRoute ? trackSamples.slice(0, TRACK_SAMPLES) : null,
    }));
    await loadingPause('Forêts…', 0.6);
    reseedRandom('forests' + randomTrackAttempt);
    const splatAt = (x, z) => {
        const { size, segments } = terrain.grid;
        const cell = size / segments;
        const ix = THREE.MathUtils.clamp(Math.round((x + size / 2) / cell), 0, segments);
        const iz = THREE.MathUtils.clamp(Math.round((z + size / 2) / cell), 0, segments);
        const v = (iz * (segments + 1) + ix) * 4;
        return [terrain.splat[v], terrain.splat[v + 1], terrain.splat[v + 2], terrain.splat[v + 3]];
    };
    decorGroup.add(buildDenseDecor({
        heightAt: getGroundHeightAt, isTInTunnel, splatAt, trackWidth, widthAt,
        closest: isLongRoute ? (x, z) => closestTrackPointXZ(x, z, 60) : closestTrackPointXZ,
        ...(isLongRoute ? { around: trackSamples.slice(0, TRACK_SAMPLES), countScale: Math.min(3.5, trackLength / 1600), densityAt: longRoute.densityAt } : {}),
    }));
    applyDecorDensity(decorGroup, currentQuality().decor);
    if (isLongRoute) decorGroup.add(buildFields(longRoute.fields));
    buildShelterMap();
    decorGroup.add(buildBridgeStructures());
    setWeatherSurfaces({ surfaceHeightAt, roofHeightAt });

}

// Smallest turning radius along the track (circle through three samples a few metres apart)
function trackTooTight() {
    const n = TRACK_SAMPLES;
    const k = Math.max(2, Math.round(n * 4 / trackCurve.getLength())); // ~4 m between the three points
    for (let i = 0; i < n; i++) {
        const a = trackSamples[(i - k + n) % n], b = trackSamples[i], c = trackSamples[(i + k) % n];
        const ab = Math.hypot(b.x - a.x, b.z - a.z), bc = Math.hypot(c.x - b.x, c.z - b.z), ca = Math.hypot(a.x - c.x, a.z - c.z);
        const area2 = Math.abs((b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z));
        if (area2 < 1e-6) continue;
        if ((ab * bc * ca) / (2 * area2) < MIN_TURN_RADIUS) return true;
    }
    return false;
}

function trackTooSteep() {
    const n = TRACK_SAMPLES;
    for (let i = 0; i < n; i++) {
        const a = trackSamples[i], b = trackSamples[(i + 1) % n];
        const run = Math.hypot(b.x - a.x, b.z - a.z);
        if (run > 1e-3 && Math.abs(b.y - a.y) / run > MAX_GRADE) return true;
    }
    return false;
}

function trackSelfOverlaps() {
    const minGap = trackWidth * 2.4; // roads at least ~11 m apart edge to edge
    const n = TRACK_SAMPLES;
    const window = Math.ceil(n * 0.08);
    for (let i = 0; i < n; i += 2) {
        for (let j = i + window; j < n; j += 2) {
            if (n - (j - i) < window) continue;
            const a = trackSamples[i], b = trackSamples[j];
            const dx = a.x - b.x, dz = a.z - b.z;
            if (dx * dx + dz * dz < minGap * minGap && Math.abs(a.y - b.y) < BRIDGE_CLEARANCE) return true;
        }
    }
    return false;
}

// --- Définition des Checkpoints et de la Ligne d'arrivée ---
// Checkpoints are progress values along the curve: the player must pass them in order before the lap counts.
export function defineCheckpointsAndFinish(level = 1) {
    if (!trackCurve) {
        console.error("TrackCurve non définie, impossible de placer checkpoints/arrivée !");
        return;
    }
    checkpoints.length = 0;
    const halfTrackWidth = trackWidth / 2 + 1;

    (isLongRoute ? [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] : [0.25, 0.5, 0.75]).forEach(t => {
        const center = trackCurve.getPointAt(t);
        center.y += trackLiftOffset;
        checkpoints.push({ t, center, passed: false });
    });

    const startPointFinish = trackCurve.getPointAt(0);
    startPointFinish.y += trackLiftOffset;
    const finishDepth = 3;
    finishLineArea = {
        minX: startPointFinish.x - halfTrackWidth, maxX: startPointFinish.x + halfTrackWidth,
        minZ: startPointFinish.z - finishDepth, maxZ: startPointFinish.z + finishDepth,
        center: startPointFinish.clone()
    };
}
