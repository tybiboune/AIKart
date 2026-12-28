// Track features: jump ramps, boost pads and coins along the racing line.
// - ramps raise the road surface (kartphysics.js reads rampAt), the kart takes off at their end
// - boost pads give a strong mini-turbo to whoever drives over them
// - coins: each one raises its holder's top speed a little (10 at most); a hit or a hard knock makes it drop some.
//   They come in rows of five: the whole row in one go gives a coin rush, a strong boost for a few seconds
import * as THREE from 'three';
import { scene } from './game.js';
import { trackCurve, widthAt, trackLiftOffset, bankAt, isTInTunnel, isTOnBridge, isArena } from './track.js';
import { worldYAxis } from './utils.js';
import { playSfx } from './audio.js';

export const MAX_COINS = 10;
export const COIN_SPEED_BONUS = 0.012; // top speed +1.2 % per coin
const ROW_LENGTH = 5;                  // coins in a row: taking all of them in one go gives a coin rush
export const COIN_RUSH_TIME = 3;       // seconds of coin rush (kartphysics.js: much higher top speed, extra push)
let coinRushListener = null;
/** listener(driver) when a driver takes a whole row of coins (the player's badge) */
export function setCoinRushListener(listener) { coinRushListener = listener; }

let group = null;
let ramps = [];   // { t, lateral, width, length, height, startT, lengthT }
let pads = [];    // { t, lateral, width, length, mesh }
let coins = [];   // { position, mesh index, timer }
let coinMesh = null, padMaterial = null;
const RAMP = { width: 3.8, length: 6, height: 0.65 };
const PAD = { width: 3.2, length: 4.5 };

// --- Placement: straight stretches, away from the start, tunnels, bridges and each other ---
function straightAt(t, length) {
    const a = trackCurve.getTangentAt(((t - 10 / length) % 1 + 1) % 1).setY(0).normalize();
    const b = trackCurve.getTangentAt((t + 18 / length) % 1).setY(0).normalize();
    return a.angleTo(b) < 0.3;
}
// taken: other features (minGap metres away); boxes: item box rows (only 22 m away: there are many of them)
function findSpots(count, minGap, taken, length, boxes = []) {
    const spots = [];
    const gap = (a, b) => Math.min(Math.abs(a - b), 1 - Math.abs(a - b)) * length;
    for (let attempt = 0; attempt < 600 && spots.length < count; attempt++) {
        const t = 0.05 + Math.random() * 0.9;
        if (isTInTunnel(t) || isTOnBridge(t) || isTInTunnel(t + 15 / length) || isTOnBridge(t + 15 / length)) continue;
        if (!straightAt(t, length)) continue;
        if ([...taken, ...spots].some(other => gap(other, t) < minGap) || boxes.some(box => gap(box, t) < 22)) continue;
        spots.push(t);
    }
    return spots;
}

/** Builds the features of the level (after the track and the item boxes); itemBoxTs: where the item boxes are */
export function buildTrackFeatures({ itemBoxTs = [], coinsOnly = false, withCoins = true } = {}) {
    clearTrackFeatures();
    if (!trackCurve) return;
    group = new THREE.Group();
    group.name = 'TrackFeatures';
    scene.add(group);
    const length = trackCurve.getLength();
    const taken = [];

    if (!coinsOnly && !isArena) {
        // Ramps: one per 450 m or so (1 to 3), on one side of the road
        const rampSpots = findSpots(Math.max(1, Math.min(3, Math.round(length / 450))), 70, taken, length, itemBoxTs);
        rampSpots.forEach(t => {
            const lateral = (Math.random() < 0.5 ? -1 : 1) * Math.max(0, widthAt(t) / 2 - RAMP.width / 2 - 1.3);
            ramps.push({ t, lateral, ...RAMP, lengthT: RAMP.length / length });
            taken.push(t);
        });
        // Boost pads: two to four, on the other lane of a straight
        const padSpots = findSpots(Math.max(2, Math.min(4, Math.round(length / 300))), 45, taken, length, itemBoxTs);
        padSpots.forEach(t => {
            const lateral = (Math.random() < 0.5 ? -1 : 1) * (widthAt(t) / 2 - PAD.width / 2 - 0.5);
            pads.push({ t, lateral, ...PAD, lengthT: PAD.length / length });
            taken.push(t);
        });
        buildRampMeshes();
        buildPadMeshes();
    }
    if (withCoins) buildCoins(length, taken.concat(itemBoxTs));
}

export function clearTrackFeatures() {
    if (group) {
        scene.remove(group);
        group.traverse(object => {
            if (object.geometry) object.geometry.dispose();
            if (object.material && object.material !== padMaterial) object.material.dispose();
        });
    }
    group = null;
    ramps = []; pads = []; coins = [];
    coinMesh = null;
}

// Road frame at t: centre point, tangent, left side
const framePoint = new THREE.Vector3(), frameTangent = new THREE.Vector3(), frameSide = new THREE.Vector3();
function frameAt(t) {
    trackCurve.getPointAt(((t % 1) + 1) % 1, framePoint);
    trackCurve.getTangentAt(((t % 1) + 1) % 1, frameTangent).setY(0).normalize();
    frameSide.crossVectors(worldYAxis, frameTangent).normalize();
}
function roadY(t, lateral) {
    frameAt(t);
    return framePoint.y + trackLiftOffset + bankAt(t) * lateral;
}

function buildRampMeshes() {
    if (!ramps.length) return;
    const material = new THREE.MeshStandardMaterial({ color: 0xffffff, map: getRampTexture(), roughness: 0.6, side: THREE.DoubleSide });
    ramps.forEach(ramp => {
        // A wedge following the road: rises from 0 to the full height over its length, sheer face at the end
        const steps = 6;
        const positions = [], indices = [];
        for (let k = 0; k <= steps; k++) {
            const f = k / steps;
            const t = ramp.t + f * ramp.lengthT;
            frameAt(t);
            const h = ramp.height * f;
            [-1, 1].forEach(s => {
                const lateral = ramp.lateral + s * ramp.width / 2;
                const y = roadY(t, lateral);
                positions.push(framePoint.x + frameSide.x * lateral, y + h + 0.02, framePoint.z + frameSide.z * lateral);
            });
        }
        // Top slope
        for (let k = 0; k < steps; k++) { const a = k * 2; indices.push(a, a + 2, a + 1, a + 1, a + 2, a + 3); }
        // Sides and back face down to the road
        const top = positions.length / 3;
        for (let k = 0; k <= steps; k++) {
            [0, 1].forEach(side => {
                const i = (k * 2 + side) * 3;
                const t = ramp.t + (k / steps) * ramp.lengthT;
                positions.push(positions[i], roadY(t, ramp.lateral) - 0.02, positions[i + 2]);
            });
        }
        for (let k = 0; k < steps; k++) {
            const a = k * 2, b = top + k * 2;
            indices.push(a, b, a + 2, a + 2, b, b + 2);              // one side
            indices.push(a + 1, a + 3, b + 1, a + 3, b + 3, b + 1);  // other side
        }
        const endTop = steps * 2, endBottom = top + steps * 2;
        indices.push(endTop, endBottom, endTop + 1, endTop + 1, endBottom, endBottom + 1); // sheer end
        const geometry = new THREE.BufferGeometry();
        geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
        const uvs = [];
        for (let i = 0; i < positions.length / 3; i++) uvs.push(i % 2, Math.floor(i / 2) / steps);
        geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
        geometry.setIndex(indices);
        geometry.computeVertexNormals();
        const mesh = new THREE.Mesh(geometry, material);
        mesh.castShadow = mesh.receiveShadow = true;
        group.add(mesh);
    });
}
let rampTexture = null;
function getRampTexture() {
    if (rampTexture) return rampTexture;
    const canvas = document.createElement('canvas');
    canvas.width = 64; canvas.height = 128;
    const ctx = canvas.getContext('2d');
    for (let i = 0; i < 8; i++) { ctx.fillStyle = i % 2 ? '#f2c230' : '#1f1f1f'; ctx.fillRect(0, i * 16, 64, 16); }
    rampTexture = new THREE.CanvasTexture(canvas);
    rampTexture.colorSpace = THREE.SRGBColorSpace;
    return rampTexture;
}

// Boost pads: glowing chevrons on the road that scroll forward
function buildPadMeshes() {
    if (!pads.length) return;
    if (!padMaterial) {
        const canvas = document.createElement('canvas');
        canvas.width = 64; canvas.height = 64;
        const ctx = canvas.getContext('2d');
        ctx.fillStyle = '#0a2a4a'; ctx.fillRect(0, 0, 64, 64);
        ctx.strokeStyle = '#5ad1ff'; ctx.lineWidth = 9; ctx.lineCap = 'round';
        ctx.beginPath(); ctx.moveTo(10, 44); ctx.lineTo(32, 20); ctx.lineTo(54, 44); ctx.stroke();
        const texture = new THREE.CanvasTexture(canvas);
        texture.wrapT = THREE.RepeatWrapping;
        texture.repeat.set(1, 3);
        texture.colorSpace = THREE.SRGBColorSpace;
        padMaterial = new THREE.MeshStandardMaterial({ map: texture, emissiveMap: texture, emissive: 0xffffff, emissiveIntensity: 1.6, roughness: 0.3, polygonOffset: true, polygonOffsetFactor: -3 });
    }
    pads.forEach(pad => {
        const positions = [], uvs = [], indices = [];
        const steps = 4;
        for (let k = 0; k <= steps; k++) {
            const t = pad.t + (k / steps) * pad.lengthT;
            frameAt(t);
            [-1, 1].forEach(s => {
                const lateral = pad.lateral + s * pad.width / 2;
                positions.push(framePoint.x + frameSide.x * lateral, roadY(t, lateral) + 0.03, framePoint.z + frameSide.z * lateral);
                uvs.push(s < 0 ? 0 : 1, k / steps);
            });
        }
        for (let k = 0; k < steps; k++) { const a = k * 2; indices.push(a, a + 2, a + 1, a + 1, a + 2, a + 3); }
        const geometry = new THREE.BufferGeometry();
        geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
        geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
        geometry.setIndex(indices);
        geometry.computeVertexNormals();
        const mesh = new THREE.Mesh(geometry, padMaterial);
        mesh.receiveShadow = true;
        group.add(mesh);
    });
}

// Coins: short rows along the road, spinning
function buildCoins(length, taken) {
    const rows = Math.max(3, Math.round(length / (isArena ? 40 : 110)));
    const coinGeometry = new THREE.CylinderGeometry(0.42, 0.42, 0.08, 16).rotateX(Math.PI / 2);
    const material = new THREE.MeshStandardMaterial({ color: 0xffc928, metalness: 0.9, roughness: 0.25, emissive: 0x6a4a00, emissiveIntensity: 0.6 });
    const list = [];
    for (let r = 0; r < rows; r++) {
        let t = (r + 0.5) / rows + (Math.random() - 0.5) * 0.02;
        if (taken.some(other => Math.min(Math.abs(other - t), 1 - Math.abs(other - t)) * length < 18)) t += 25 / length;
        const lateral = (Math.random() - 0.5) * widthAt(t) * 0.5;
        for (let k = 0; k < ROW_LENGTH; k++) {
            const tk = (t + k * 2.2 / length) % 1;
            frameAt(tk);
            const y = roadY(tk, lateral) + 0.9;
            list.push({ position: new THREE.Vector3(framePoint.x + frameSide.x * lateral, y, framePoint.z + frameSide.z * lateral), timer: 0, phase: k * 0.5, row: r });
        }
    }
    coins = list;
    coinMesh = new THREE.InstancedMesh(coinGeometry, material, Math.max(1, coins.length));
    coinMesh.count = coins.length;
    coinMesh.castShadow = true;
    coinMesh.frustumCulled = false;
    group.add(coinMesh);
}

/** Ramp under a point of the road (t along the track, lateral offset): { height, slope } or null */
export function rampAt(t, lateral) {
    if (!ramps.length || !trackCurve) return null;
    for (const ramp of ramps) {
        let dt = t - ramp.t;
        dt -= Math.round(dt);
        if (dt < 0 || dt > ramp.lengthT) continue;
        if (Math.abs(lateral - ramp.lateral) > ramp.width / 2) continue;
        const f = dt / ramp.lengthT;
        return { height: ramp.height * f, slope: ramp.height / ramp.length };
    }
    return null;
}

const matrix = new THREE.Matrix4(), quaternion = new THREE.Quaternion(), euler = new THREE.Euler(), scaleVector = new THREE.Vector3();
/**
 * Each frame. drivers: [{ group, state }] (state.coins is kept here). onCoin(driver) when one is collected.
 */
export function updateTrackFeatures(deltaTime, elapsed, drivers, onCoin = null) {
    if (!group) return;
    if (padMaterial && padMaterial.map) padMaterial.map.offset.y = -(elapsed * 2.5) % 1;
    for (const driver of drivers) {
        const { group: kart, state } = driver;
        if (!kart || !state || state.falling || driver.out) continue;
        // Boost pads
        for (const pad of pads) {
            let dt = state.t - pad.t;
            dt -= Math.round(dt);
            if (dt < 0 || dt > pad.lengthT || Math.abs(state.lateral - pad.lateral) > pad.width / 2 + 0.4 || state.airborne) continue;
            if (state.miniTurbo < 0.9) { state.miniTurbo = 1.0; state.miniTurboLevel = 3; driver.padHit = true; playSfx('pad', kart.position, { level: driver.isPlayer ? 1 : 0.6 }); }
        }
        // Coins
        for (const coin of coins) {
            if (coin.timer > 0) continue;
            if (kart.position.distanceToSquared(coin.position) < 1.6 * 1.6) {
                coin.timer = 10;
                state.coins = Math.min(MAX_COINS, (state.coins || 0) + 1);
                playSfx('coin', coin.position, { count: state.coins, level: driver.isPlayer ? 1 : 0.5 });
                if (onCoin) onCoin(driver);
                // The whole row in one go: a coin rush (a strong boost for a few seconds)
                const series = driver.coinSeries;
                if (series && series.row === coin.row && elapsed - series.time < 2) series.count++;
                else driver.coinSeries = { row: coin.row, count: 1, time: elapsed };
                driver.coinSeries.time = elapsed;
                if (driver.coinSeries.count === ROW_LENGTH) {
                    driver.coinSeries = null;
                    state.coinRush = COIN_RUSH_TIME;
                    playSfx('coinRush', kart.position, { level: driver.isPlayer ? 1 : 0.5 });
                    if (coinRushListener) coinRushListener(driver);
                }
            }
        }
    }
    if (coinMesh) {
        coins.forEach((coin, i) => {
            if (coin.timer > 0) coin.timer -= deltaTime;
            const shown = coin.timer <= 0 ? 1 : 0.0001;
            euler.set(0, elapsed * 3 + coin.phase, 0);
            matrix.compose(coin.position, quaternion.setFromEuler(euler), scaleVector.setScalar(shown));
            matrix.elements[13] += Math.sin(elapsed * 2.5 + coin.phase) * 0.12;
            coinMesh.setMatrixAt(i, matrix);
        });
        coinMesh.instanceMatrix.needsUpdate = true;
    }
}

/** A hit makes the kart drop some of its coins */
export function loseCoins(state, count = 2, position = null) {
    if ((state.coins || 0) > 0) playSfx('coinLoss', position);
    state.coins = Math.max(0, (state.coins || 0) - count);
}
