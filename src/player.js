import { offRoadStatusElement, lapCount, targetLaps, currentCheckpointIndex, justCompletedLap, setJustCompletedLap, showLevelResults, keysPressed, setCanCompleteLap, setCurrentCheckpointIndex, setLapCount, onLapCompleted } from './game.js';
import { trackCurve, checkpoints, resetCheckpoints } from './track.js';
import { emitSmokeParticles, emitBoostParticles, emitDriftParticles, emitDriftSparks, emitWheelEffects, emitGrassBits } from './particles.js';
import { getPlayerProgressT, lastKnownPlayerT } from './utils.js';
import { maxSpeed, acceleration } from './physics.js';
import { updateKartShadow, shakeKart, updateWheelBlur } from './scenery.js';
import { updateKartSkid } from './skidmarks.js';
import { setItemHUD, setLapHUD, setSpeedHUD, setStatusMessage } from './hud.js';
import { createKartState, resetKartState, stepKart, animateKart, placeKartOnTrack } from './kartphysics.js';
import { getAgents, getPlayerAgent } from './game.js';
import { useItem } from './items.js';
import { modeRules } from './modes.js';
import { vehicleSpec, playerVehicleKey } from './profile.js';
import { COIN_SPEED_BONUS } from './trackfx.js';

import * as THREE from 'three';

// Player Kart Parameters
export let playerKartGroup = null;
export function setPlayerKartGroup(kartGroup) { playerKartGroup = kartGroup; }
export const playerStartPosition = new THREE.Vector3(0, 0.5, -5); // Recalculated from the finish line
// Physics state (shared model, see kartphysics.js); playerVelocity is its velocity vector
export const playerState = createKartState();
export const playerVelocity = playerState.velocity;
export let playerIsRespawning = false;
export function setPlayerIsRespawning(value) { playerIsRespawning = value; }
export let playerRespawnTimer = 0;
export function setPlayerRespawnTimer(value) { playerRespawnTimer = value; }
export let playerSlowdownTimer = 0;
export function setPlayerSlowdownTimer(value) { playerSlowdownTimer = value; }
export let boostActive = false;
export function setBoostActive(value) { boostActive = value; }
export let boostTimer = 0;
export function setBoostTimer(value) { boostTimer = value; }
export let playerHasItem = null;
export function setPlayerHasItem(item) { playerHasItem = item; }
export let playerForwardSpeed = 0;
let previousPlayerT = 0;
export function setPreviousPlayerT(value) { previousPlayerT = value; }

// Respawn/Slowdown parameters
export const respawnTime = 1.0;
export const slowdownDuration = 1.5;
export const slowdownFactor = 0.5;

// Boost parameters
export const boostDuration = 2.5;
export const maxBoostSpeed = 40.0;
export const boostSpeedAddition = 22.0;

// Drift parameters
export const driftThresholdSideways = 2.0;

let smokeFrame = 0;
const input = { throttle: 0, brake: 0, steer: 0, drift: false, maxSpeed, acceleration, boost: 0 };

// --- Using the item held (Space) ---
export function activateBoost() {
    if (!playerHasItem || playerIsRespawning || playerState.falling) return;
    const item = playerHasItem;
    if (item === 'boost') {
        if (boostActive) return;
        boostActive = true;
        boostTimer = boostDuration;
    } else {
        const agents = getAgents();
        useItem(getPlayerAgent(), item, agents, { battle: modeRules().battle });
    }
    playerHasItem = null;
    setItemHUD(null);
}

// New race: the kart stands still on the grid
export function resetPlayerPhysics(t) {
    resetKartState(playerState, t);
    playerState.coins = 0;
    playerState.shield = 0;
    playerState.extraSlip = 0;
    playerState.magnet = 0;
    playerState.vehicle = vehicleSpec(playerVehicleKey()); // (the vehicle chosen in the menu)
    clearWrongWay();
    playerState.mass = playerState.vehicle.mass;
}

function respawnOnTrack() {
    playerIsRespawning = true;
    playerRespawnTimer = respawnTime;
    playerForwardSpeed = 0;
    if (trackCurve) {
        placeKartOnTrack(playerKartGroup, playerState, lastKnownPlayerT, 0);
    } else {
        resetKartState(playerState);
        playerKartGroup.position.copy(playerStartPosition);
        playerKartGroup.rotation.set(0, Math.PI, 0);
    }
    emitSmokeParticles(playerKartGroup, 30);
    setStatusMessage('RESPAWN...', 'warn');
}

// --- Mise à jour Mouvement Joueur ---
// Driving the wrong way round: after a moment going against the track, a warning flashes until the kart turns back
// (not in the battle arena, which has no direction)
let wrongWayTime = 0;
const trackDirection = new THREE.Vector3();
function updateWrongWay(deltaTime, state) {
    let wrong = false;
    if (trackCurve && !state.falling && !modeRules().battle) {
        const speed = Math.hypot(state.velocity.x, state.velocity.z);
        trackCurve.getTangentAt(state.t, trackDirection);
        const along = (state.velocity.x * trackDirection.x + state.velocity.z * trackDirection.z) / Math.max(Math.hypot(trackDirection.x, trackDirection.z), 1e-3);
        wrong = speed > 3 && along < -0.5 * speed;
    }
    wrongWayTime = wrong ? wrongWayTime + deltaTime : Math.max(0, wrongWayTime - deltaTime * 3);
    showWrongWay(wrongWayTime > 0.8);
}
function showWrongWay(on) {
    const element = document.getElementById('wrong-way');
    if (element && element.classList.contains('show') !== on) element.classList.toggle('show', on);
}
export function clearWrongWay() { wrongWayTime = 0; showWrongWay(false); }

export function updatePlayerKartMovement(deltaTime) {
    if (!playerKartGroup) return;
    const visual = playerKartGroup.userData.visual;

    // --- Respawn: blink in place for a moment ---
    if (playerIsRespawning) {
        playerRespawnTimer -= deltaTime;
        visual.visible = Math.floor(playerRespawnTimer * 12) % 2 === 0;
        if (playerRespawnTimer <= 0) {
            playerIsRespawning = false;
            playerSlowdownTimer = slowdownDuration;
            visual.visible = true;
            setStatusMessage('');
        }
        updateKartShadow(playerKartGroup);
        setSpeedHUD(0, false);
        return;
    }

    // --- Entrées ---
    const turningLeft = keysPressed['q'] || keysPressed['a'] || keysPressed['arrowleft'];
    const turningRight = keysPressed['d'] || keysPressed['arrowright'];
    const accelerating = keysPressed['z'] || keysPressed['w'] || keysPressed['arrowup'];
    const braking = keysPressed['s'] || keysPressed['arrowdown'];
    input.steer = (turningLeft ? 1 : 0) - (turningRight ? 1 : 0);
    input.throttle = accelerating ? 1 : 0;
    input.brake = braking ? 1 : 0;
    input.drift = !!keysPressed['shift'];

    // --- Limites de vitesse, boost ---
    // Vehicle, coins (a little more top speed each), magnet pull
    const vehicle = playerState.vehicle;
    input.maxSpeed = maxSpeed * vehicle.top * (1 + COIN_SPEED_BONUS * (playerState.coins || 0)) * (playerState.magnet > 0 ? 1.2 : 1);
    input.acceleration = acceleration * vehicle.accel;
    input.grip = vehicle.grip;
    input.boost = 0;
    if (playerSlowdownTimer > 0) {
        playerSlowdownTimer -= deltaTime;
        input.maxSpeed *= slowdownFactor;
        input.acceleration *= slowdownFactor;
    }
    if (boostActive) {
        boostTimer -= deltaTime;
        if (boostTimer <= 0) {
            boostActive = false;
        } else {
            input.maxSpeed = maxBoostSpeed;
            input.boost = boostSpeedAddition;
            emitBoostParticles(playerKartGroup);
        }
    }

    // --- Physique (modèle partagé avec les karts IA) ---
    const result = stepKart(playerKartGroup, playerState, input, deltaTime);
    if (result === 'fell') { respawnOnTrack(); return; }
    const state = playerState;
    playerForwardSpeed = state.forwardSpeed;
    updateWrongWay(deltaTime, state);
    if (state.falling) {
        updateKartShadow(playerKartGroup);
        setSpeedHUD(state.forwardSpeed, false);
        if (offRoadStatusElement && offRoadStatusElement.dataset.kind !== 'warn') setStatusMessage('HORS PISTE !', 'warn');
        return;
    }
    if (state.miniTurbo > 0 || state.coinRush > 0) emitBoostParticles(playerKartGroup);

    // --- Visuel ---
    animateKart(playerKartGroup, state, input.steer, deltaTime);
    const ud = playerKartGroup.userData;
    updateWheelBlur(playerKartGroup, state.forwardSpeed);
    shakeKart(playerKartGroup, state.forwardSpeed, deltaTime, performance.now() / 1000);
    ud.braking = braking; // back key held: braking or reversing
    if (ud.brakeMaterial) ud.brakeMaterial.emissiveIntensity = ud.braking ? 4.0 : (ud.tailGlow ?? 0.6);

    updateKartShadow(playerKartGroup, state.groundY);
    setSpeedHUD(state.forwardSpeed, boostActive || state.miniTurbo > 0 || state.coinRush > 0);

    // Tyre marks when sliding sideways, drifting or braking hard (none in the air)
    updateKartSkid(playerKartGroup, state.slide, state.groundY);
    emitWheelEffects(playerKartGroup, state.forwardSpeed, state.slide, state.lateralSpeed);
    if (state.offRoad) emitGrassBits(playerKartGroup, state.forwardSpeed);

    if (playerSlowdownTimer > 0) {
        setStatusMessage('RALENTI !', 'warn');
    } else if (offRoadStatusElement && offRoadStatusElement.dataset.kind === 'warn') {
        setStatusMessage('');
    }

    // --- Suivi de Tour (basé sur la progression le long de la piste) ---
    const t = getPlayerProgressT(playerKartGroup);
    if (currentCheckpointIndex < checkpoints.length) {
        const cp = checkpoints[currentCheckpointIndex];
        if (cp && t >= cp.t && t < cp.t + 0.15) {
            cp.passed = true;
            setCurrentCheckpointIndex(currentCheckpointIndex + 1);
            if (currentCheckpointIndex === checkpoints.length) setCanCompleteLap(true);
        }
    }
    const crossedLine = previousPlayerT > 0.85 && t < 0.15;
    if (crossedLine && currentCheckpointIndex >= checkpoints.length && !justCompletedLap) {
        setLapCount(lapCount + 1);
        setJustCompletedLap(true);
        setCanCompleteLap(false);
        setCurrentCheckpointIndex(0);
        resetCheckpoints();
        onLapCompleted(lapCount);
        if (lapCount >= targetLaps) {
            showLevelResults();
        } else {
            setLapHUD(lapCount, targetLaps);
        }
    } else if (t > 0.2 && t < 0.8) {
        setJustCompletedLap(false);
    }
    previousPlayerT = t;

    // --- Effets ---
    if (state.drift && !state.airborne) {
        emitDriftSparks(playerKartGroup, state.driftLevel, state.drift);
        if (smokeFrame % 2 === 0) emitDriftParticles(playerKartGroup);
    } else if (Math.abs(state.lateralSpeed) > driftThresholdSideways && Math.abs(state.forwardSpeed) > 8 && !state.airborne) {
        emitDriftParticles(playerKartGroup);
    }
    smokeFrame++;
    if ((Math.abs(state.forwardSpeed) > 0.1 || accelerating || braking) && smokeFrame % 3 === 0) {
        emitSmokeParticles(playerKartGroup);
    }
}

// --- Réinitialisation de la position du joueur ---
export function resetKartPositions() {
    if (!playerKartGroup) return;
    playerKartGroup.position.copy(playerStartPosition);
    resetKartState(playerState, lastKnownPlayerT);
    playerForwardSpeed = 0;
    if (playerKartGroup.userData.wheelFL) playerKartGroup.userData.wheelFL.rotation.y = 0;
    if (playerKartGroup.userData.wheelFR) playerKartGroup.userData.wheelFR.rotation.y = 0;
    updateKartShadow(playerKartGroup);
    playerKartGroup.userData.headlights.forEach(l => l.intensity = 0);
    playerIsRespawning = false;
    playerRespawnTimer = 0;
    playerSlowdownTimer = 0;
}
