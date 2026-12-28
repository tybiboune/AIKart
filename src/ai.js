import { scene, lapCount, currentCheckpointIndex, camera, getAgents } from './game.js';
import { playerKartGroup, playerStartPosition, setPlayerKartGroup, setPreviousPlayerT, resetPlayerPhysics } from './player.js';
import { trackCurve, trackWidth, widthAt, trackLiftOffset, isTInTunnel, isTOnBridge } from './track.js';
import { createAdvancedKart, removeKart, updateKartShadow, shakeKart, updateWheelBlur, itemBoxes } from './scenery.js';
import { kartDimensions, kartColors } from './constants.js';
import { playSfx } from './audio.js';
import { emitSmokeParticles, emitWheelEffects, emitPickupParticles, emitDriftSparks, emitBoostParticles, emitGrassBits } from './particles.js';
import { worldYAxis, setLastKnownPlayerT, lastKnownPlayerT } from './utils.js';
import { kartCollisionRadius, itemBoxCollisionRadius, itemBoxRespawnTime, acceleration, maxSteerVelocity } from './physics.js';
import { weather } from './weather.js';
import { updateKartSkid } from './skidmarks.js';
import { aiSkill } from './difficulty.js';
import { createKartState, stepKart, animateKart, placeKartOnTrack } from './kartphysics.js';
import { rollItem, positionShare, aiConsiderItem } from './items.js';
import { modeRules } from './modes.js';
import { VEHICLES, vehicleSpec, playerVehicleKey, pickDriverNames, playerColor, rivalBoost } from './profile.js';
import { COIN_SPEED_BONUS } from './trackfx.js';

import * as THREE from 'three';

// AI Parameters
export const aiKarts = [];
export const numAiKarts = 7;
export const aiStartPositions = [];
export const aiBaseSpeed = 20;
export const aiLookAheadFactor = 0.01;
export const aiCurveSpeedFactor = 1.3;
export const aiMinSpeedFactor = 0.6;
export const aiAvoidanceRadius = 4.0;
export const aiAvoidanceStrength = 0.8;
export const aiInitialProgress = 0.0;
export const aiBoostChancePerSecond = 0.05;
export const aiBoostDuration = 2.0;
export const aiBoostSpeedAddition = 8.0;
export const aiBoostCooldownMin = 10.0;
export const aiBoostCooldownMax = 25.0;

// Start grid data: { position, progress, offset } per AI kart
const aiStartData = [];

// Helpers for AI movement
const aiPosition = new THREE.Vector3();
const aiTangent = new THREE.Vector3();
const aiTangentAhead = new THREE.Vector3();
const vectorToOther = new THREE.Vector3();
const aiSide = new THREE.Vector3();
const aimPoint = new THREE.Vector3();
const aimSide = new THREE.Vector3();
const kartForward = new THREE.Vector3();
const kartLeft = new THREE.Vector3();

// Personalities: how a driver races, on top of the field's skill level
// aggression: leans on the player alongside and blocks from just ahead; caution: brakes earlier, more so on a
// slippery road; mistakes: how often it runs wide or gets out of shape
const personalities = [
    { name: 'bagarreur', aggression: 0.9, caution: 0.1, mistakes: 0.6 },
    { name: 'prudent', aggression: 0.1, caution: 0.9, mistakes: 0.2 },
    { name: 'régulier', aggression: 0.35, caution: 0.45, mistakes: 0.25 },
    { name: 'fougueux', aggression: 0.6, caution: 0.2, mistakes: 0.9 },
    { name: 'bloqueur', aggression: 0.75, caution: 0.5, mistakes: 0.35 },
    { name: 'débutant', aggression: 0.2, caution: 0.6, mistakes: 1.0 },
    { name: 'pilote', aggression: 0.45, caution: 0.3, mistakes: 0.1 },
];

// --- Create All Karts ---
export function createAllKarts() {
    aiKarts.forEach(ai => removeKart(ai.mesh));
    aiKarts.length = 0;
    if (playerKartGroup) {
        removeKart(playerKartGroup);
        setPlayerKartGroup(null);
    }

    defineStartPositionsFromFinishLine();

    // Player: the vehicle and colour chosen in the menu
    const player = createAdvancedKart(playerColor(), true, playerVehicleKey());
    setPlayerKartGroup(player);
    player.position.copy(playerStartPosition);
    if (trackCurve) {
        const startTangent = trackCurve.getTangentAt(0).setY(0);
        player.lookAt(player.position.clone().add(startTangent));
    }
    scene.add(player);
    updateKartShadow(player);
    const playerStartT = trackCurve ? (1 - 2.0 / trackCurve.getLength()) % 1 : 0;
    setLastKnownPlayerT(playerStartT);
    setPreviousPlayerT(playerStartT);
    resetPlayerPhysics(playerStartT);

    // AI: named drivers (the player's rival among them), each with a personality and a vehicle
    const order = personalities.map((p, i) => i).sort(() => Math.random() - 0.5);
    const { names, rivalIndex } = pickDriverNames(numAiKarts);
    const colors = kartColors.filter(c => c !== playerColor());
    const vehicleKeys = pickFieldVehicles(numAiKarts);
    for (let i = 0; i < numAiKarts; i++) {
        const color = colors[i % colors.length];
        const start = aiStartData[i];
        const aiKartGroup = createAdvancedKart(color, false, vehicleKeys[i]);
        const isRival = i === rivalIndex;
        aiKartGroup.add(createNameTag(names[i], isRival, aiKartGroup.userData.tagHeight));
        scene.add(aiKartGroup);
        const state = createKartState();
        state.vehicle = vehicleSpec(vehicleKeys[i]);
        state.mass = state.vehicle.mass;
        if (trackCurve) placeKartOnTrack(aiKartGroup, state, start.progress, start.offset);
        else aiKartGroup.position.copy(start.position);
        updateKartShadow(aiKartGroup);

        aiKarts.push({
            mesh: aiKartGroup,
            color,
            state,
            name: names[i],
            isRival,
            // The rival is aggressive towards the player, and a little faster each time the player beats them
            personality: isRival ? { ...personalities[order[i % order.length]], aggression: 0.9 } : personalities[order[i % order.length]],
            speedMult: (0.88 + Math.random() * 0.3) * (1 + (isRival ? rivalBoost() : 0)),
            item: null,
            out: false,
            offsetRange: trackWidth * 0.28 * (0.8 + Math.random() * 0.4),
            weavePhase: Math.random() * Math.PI * 2,
            progress: start.progress,
            currentOffset: start.offset,
            currentSpeed: 0,
            lap: -1, // Starts behind the line: crossing it begins lap 0
            isBoosting: false,
            heldBoost: false, // a boost picked up from an item box, not used yet
            holdTime: 0,
            boostTimer: 0,
            boostCooldown: Math.random() * aiBoostCooldownMax,
            mistake: null,    // { kind: 'wide' | 'wobble', timer, phase }
            drifting: false,
            respawnBlink: 0,
        });
    }
}

// Name over an opponent's kart (shown when close); the rival's in red
// The vehicles of the opponents: a mixed field, at least one of each, the rest mostly karts
function pickFieldVehicles(count) {
    const keys = Object.keys(VEHICLES);
    const field = keys.slice(0, count);
    while (field.length < count) field.push(Math.random() < 0.4 ? 'kart' : keys[Math.floor(Math.random() * keys.length)]);
    for (let i = field.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [field[i], field[j]] = [field[j], field[i]]; }
    return field;
}

function createNameTag(name, isRival, height = 2.5) {
    const canvas = document.createElement('canvas');
    canvas.width = 256; canvas.height = 64;
    const ctx = canvas.getContext('2d');
    ctx.font = '700 34px Poppins, sans-serif';
    const label = isRival ? `${name} · RIVAL` : name;
    const width = Math.min(250, ctx.measureText(label).width + 28);
    ctx.fillStyle = isRival ? 'rgba(200, 30, 40, 0.85)' : 'rgba(14, 12, 32, 0.7)';
    ctx.beginPath();
    ctx.roundRect((256 - width) / 2, 8, width, 48, 24);
    ctx.fill();
    ctx.fillStyle = '#ffffff';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(label, 128, 33);
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: texture, depthWrite: false, transparent: true }));
    sprite.scale.set(2.4, 0.6, 1);
    sprite.position.set(0, height, 0);
    sprite.name = 'NameTag';
    sprite.visible = false;
    return sprite;
}

// --- Grille de départ (derrière la ligne, sur la courbe) ---
export function defineStartPositionsFromFinishLine() {
    aiStartPositions.length = 0;
    aiStartData.length = 0;
    if (!trackCurve) {
        playerStartPosition.set(0, trackLiftOffset, -5);
        return;
    }
    const curveLength = trackCurve.getLength();
    const kartsPerRow = 2;
    const rowSeparation = kartDimensions.depth * 1.8;
    const colSeparation = widthAt(0) / (kartsPerRow + 1);
    const startOffsetBehindLine = 2.0;

    const gridPoint = (behind, sideOffset) => {
        const progress = ((1 - behind / curveLength) % 1 + 1) % 1;
        const point = trackCurve.getPointAt(progress);
        const tangent = trackCurve.getTangentAt(progress);
        aiSide.crossVectors(worldYAxis, tangent).setY(0).normalize();
        point.addScaledVector(aiSide, sideOffset);
        point.y += trackLiftOffset;
        return { position: point, progress, offset: sideOffset };
    };

    playerStartPosition.copy(gridPoint(startOffsetBehindLine, -colSeparation / 2).position);

    for (let i = 0; i < numAiKarts; i++) {
        const gridIndex = i + 1;
        const row = Math.floor(gridIndex / kartsPerRow);
        const col = gridIndex % kartsPerRow;
        const sideOffset = col === 0 ? -colSeparation / 2 : colSeparation / 2;
        const data = gridPoint(startOffsetBehindLine + row * rowSeparation, sideOffset);
        aiStartData.push(data);
        aiStartPositions.push(data.position);
    }
}

// Back on the road after a fall: where it went off, standing still, blinking for a moment
function respawnAiKart(kart) {
    placeKartOnTrack(kart.mesh, kart.state, kart.state.t, 0);
    kart.respawnBlink = 1.0;
    kart.drifting = false;
    kart.mistake = null;
    emitSmokeParticles(kart.mesh, 20);
}

const fallingInput = { throttle: 0, brake: 0, steer: 0, drift: false };

// --- Logique IA ---
// Each AI kart drives with the same physics as the player (kartphysics.js): this driver only works out where
// to be on the road and how fast, then steers at a point ahead on that line and works the throttle and brake.
let aiFrame = 0;
export function updateAiKarts(deltaTime) {
     if (!trackCurve || !playerKartGroup || aiKarts.length !== numAiKarts) return;

     aiFrame++;
     const curveLength = trackCurve.getLength();
     const playerProgress = lapCount + (currentCheckpointIndex === 0 && lastKnownPlayerT > 0.5 ? lastKnownPlayerT - 1 : lastKnownPlayerT);
     // Adaptive difficulty (skill 1 = normal). A skilled field:
     // - carries much more speed through the bends, a little more on the straights (top speed stays near the player's),
     // - takes the inside of the bends instead of weaving, drifts and saves its boosts for the straights,
     // - races as a pack (the slower karts catch up with the fastest), leaders ease off less, fewer mistakes.
     const skill = aiSkill();
     const expert = THREE.MathUtils.clamp((skill - 1) / 0.8, 0, 1);
     const straightFactor = Math.min(1.12, 1 + (skill - 1) * 0.5);
     const curveFactor = aiCurveSpeedFactor / Math.pow(skill, 1.6);
     const minSpeedFactor = aiMinSpeedFactor * (1 + 0.25 * expert);
     const racingLine = THREE.MathUtils.clamp((skill - 0.85) / 0.5, 0, 1);
     const roadSlip = 0.85 * weather.wet + weather.snow;

     aiKarts.forEach((kartA, indexA) => {
         const kartMeshA = kartA.mesh; if (!kartMeshA) return;
         if (kartA.out) return; // (eliminated, or not racing in this mode)
         const state = kartA.state;
         const vehicle = state.vehicle;
         // (the truck: more careful in the rain; the drift car's light grip: a little careful everywhere)
         const slippery = Math.min(1, roadSlip * vehicle.wetSlip + Math.max(0, 1 - vehicle.grip) * 0.6);
         // Name tag: shown when the camera is close
         const tag = kartMeshA.getObjectByName('NameTag');
         if (tag && camera) tag.visible = kartMeshA.position.distanceToSquared(camera.position) < 32 * 32;

         // Flying off the embankment: no driving until it is put back on the road
         if (state.falling) {
             if (stepKart(kartMeshA, state, fallingInput, deltaTime) === 'fell') respawnAiKart(kartA);
             else updateKartShadow(kartMeshA);
             return;
         }
         if (kartA.respawnBlink > 0) {
             kartA.respawnBlink -= deltaTime;
             if (kartMeshA.userData.visual) kartMeshA.userData.visual.visible = kartA.respawnBlink <= 0 || Math.floor(kartA.respawnBlink * 12) % 2 === 0;
         }

         // --- Where the road goes ---
         const progress = state.t;
         const lookAheadProgress = (progress + aiLookAheadFactor) % 1.0;
         trackCurve.getPointAt(progress, aiPosition);
         trackCurve.getTangentAt(progress, aiTangent);
         trackCurve.getTangentAt(lookAheadProgress, aiTangentAhead);
         const angle = aiTangent.angleTo(aiTangentAhead);
         // Further ahead too: on a slippery road the kart must start braking much earlier
         const brakingLook = (8 + Math.abs(state.forwardSpeed) * (0.6 + 1.2 * slippery)) / curveLength;
         trackCurve.getTangentAt((progress + brakingLook) % 1, aimSide);
         const angleFar = aiTangentAhead.angleTo(aimSide) * (aiLookAheadFactor * curveLength) / Math.max(brakingLook * curveLength - aiLookAheadFactor * curveLength, 1);
         const bendAngle = Math.max(angle, angleFar * 0.9);
         const speed = state.forwardSpeed;

         // Boost IA: at random for a weak field; a skilled one fires it on the straights
         const straight = angle < 0.06;
         const playerGap = (playerProgress - (kartA.lap + progress)) * curveLength; // metres, > 0: the player is ahead
         if (kartA.boostCooldown > 0) { kartA.boostCooldown -= deltaTime; }
         if (kartA.isBoosting) { kartA.boostTimer -= deltaTime; if (kartA.boostTimer <= 0) { kartA.isBoosting = false; } }
         if (kartA.item && kartA.agent) {
             // The item from a box: used by personality and situation (a skilled driver keeps a boost for a
             // straight, or to pass the player just ahead / pull away from the player right behind)
             const duel = kartA.item === 'boost' && racingLine > 0.3 && Math.abs(playerGap) < 14;
             aiConsiderItem(kartA, kartA.agent, getAgents(), deltaTime, { battle: modeRules().battle, straight: straight || duel });
         }
         else if (!kartA.isBoosting && kartA.boostCooldown <= 0) {
             const chance = aiBoostChancePerSecond * Math.min(skill, 1) * (1 - expert) + aiBoostChancePerSecond * expert * (straight ? 4 : 0.1);
             if (Math.random() < chance * deltaTime) { kartA.isBoosting = true; kartA.boostTimer = aiBoostDuration; kartA.boostCooldown = aiBoostCooldownMin + Math.random() * (aiBoostCooldownMax - aiBoostCooldownMin); }
         }

         // --- Mistakes: now and then a driver runs wide into a bend or gets out of shape (more on a slippery road) ---
         const personality = kartA.personality;
         if (kartA.mistake) {
             kartA.mistake.timer -= deltaTime;
             if (kartA.mistake.timer <= 0) kartA.mistake = null;
         } else if (Math.random() < personality.mistakes * (0.025 + 0.12 * slippery) * (1 - 0.75 * racingLine) * deltaTime) {
             kartA.mistake = Math.random() < 0.55
                 ? { kind: 'wide', timer: 1.4 }
                 : { kind: 'wobble', timer: 0.9, phase: Math.random() * 6 };
         }

         // --- How fast: slows for the bends ---
         // Bends cost far more speed on a slippery road (less grip to hold the kart on its line)
         const speedReductionFactor = Math.max(minSpeedFactor * (1 - 0.3 * slippery), 1.0 - bendAngle * curveFactor * (1 + 1.3 * slippery));
         const packMult = THREE.MathUtils.lerp(kartA.speedMult, Math.max(kartA.speedMult, 1.1), expert * 0.7);
         let targetSpeed = aiBaseSpeed * packMult * speedReductionFactor * straightFactor;
         targetSpeed *= THREE.MathUtils.clamp(1 - aiTangent.y * 1.2, 0.7, 1.35); // slower uphill, faster downhill
         targetSpeed *= 1 - (0.15 + 0.12 * personality.caution) * slippery; // careful on a slippery road
         if (kartA.mistake && kartA.mistake.kind === 'wide' && !straight) targetSpeed *= 1.18; // too fast into the bend
         if (kartA.isBoosting) targetSpeed += aiBoostSpeedAddition * packMult;
         // Catch-up: karts far behind the player push harder, karts far ahead ease off (less so in a skilled field)
         const gap = playerProgress - (kartA.lap + progress);
         targetSpeed *= 1 + THREE.MathUtils.clamp(gap * 0.5, -0.08 * (1 - 0.75 * expert), 0.18 + 0.08 * expert);
         if (kartA.respawnBlink > 0) targetSpeed *= 0.6;

         // --- Where on the road: weave or racing line, item boxes, other karts ---
         const inTunnel = isTInTunnel(progress) || isTOnBridge(progress);
         const roadWidth = widthAt(progress);
         // (between walls: room for the vehicle's own width, the buggy's wide wheels need more)
         const maxOffset = inTunnel ? Math.min(roadWidth * 0.32, roadWidth / 2 - vehicle.halfWidth - 0.5) : roadWidth * 0.36;
         aiSide.crossVectors(worldYAxis, aiTangent).setY(0).normalize();
         const insideSign = Math.sign(aiTangentAhead.dot(aiSide)) || 1;
         const apexOffset = insideSign * THREE.MathUtils.smoothstep(angle, 0.04, 0.25) * maxOffset * 0.85;
         const weave = Math.sin(progress * Math.PI * 8 + kartA.weavePhase) * kartA.offsetRange;
         let baseOffset = weave * (1 - 0.6 * racingLine) + apexOffset * racingLine;
         // Item boxes: a kart without a boost steers for the next box on the road ahead (a skilled one more surely)
         if (!kartA.item && !kartA.isBoosting && modeRules().items) {
             let boxLateral = 0, boxAhead = Infinity;
             for (const box of itemBoxes) {
                 if (!box.visible || !box.mesh) continue;
                 vectorToOther.subVectors(box.mesh.position, aiPosition);
                 const ahead = aiTangent.dot(vectorToOther);
                 if (ahead < 2 || ahead > 30 || ahead >= boxAhead) continue;
                 const lateral = vectorToOther.dot(aiSide);
                 if (Math.abs(lateral) > maxOffset + 0.5) continue;
                 boxAhead = ahead;
                 boxLateral = lateral;
             }
             if (boxAhead < Infinity) {
                 const aim = (0.35 + 0.65 * racingLine) * (1 - THREE.MathUtils.smoothstep(boxAhead, 12, 30));
                 baseOffset = THREE.MathUtils.lerp(baseOffset, boxLateral, aim);
             }
         }
         let avoidanceOffset = 0;
         const others = [playerKartGroup, ...aiKarts.map(k => k.mesh)];
         for (let i = 0; i < others.length; i++) {
             const kartMeshB = others[i];
             if (!kartMeshB || kartMeshA === kartMeshB) continue;
             vectorToOther.subVectors(kartMeshB.position, kartMeshA.position);
             const dist = vectorToOther.length();
             if (dist >= aiAvoidanceRadius * 2.5) continue;
             const along = aiTangent.dot(vectorToOther);
             const lateralGap = vectorToOther.dot(aiSide);
             if (i === 0 && personality.aggression > 0.3) {
                 // The player: an aggressive driver leans on them alongside, and moves across to block from just ahead
                 if (Math.abs(along) < 2.5 && Math.abs(lateralGap) < 3.5) { baseOffset = THREE.MathUtils.lerp(baseOffset, state.lateral + lateralGap, 0.45 * personality.aggression); continue; }
                 if (along < -1 && along > -10) { baseOffset = THREE.MathUtils.lerp(baseOffset, state.lateral + lateralGap, 0.55 * personality.aggression); continue; }
             }
             if (dist < aiAvoidanceRadius && along > -0.5) {
                 const sideSign = Math.sign(lateralGap) || 1;
                 avoidanceOffset -= sideSign * (1.0 - dist / aiAvoidanceRadius) * aiAvoidanceStrength * 4;
             }
         }
         // Keeps further from the edges on a slippery road; sliding towards an edge, it aims back in and lifts off
         const edgeRoom = maxOffset * (1 - 0.35 * slippery);
         let targetOffset = THREE.MathUtils.clamp(baseOffset + avoidanceOffset, -edgeRoom, edgeRoom);
         const outward = state.velocity.dot(aiSide) * Math.sign(state.lateral); // m/s towards the nearer edge
         const edgeDanger = THREE.MathUtils.clamp((Math.abs(state.lateral) - (roadWidth / 2 - 2.2)) / 2, 0, 1) * THREE.MathUtils.clamp(outward / 3, 0, 1);
         if (edgeDanger > 0) {
             targetOffset = THREE.MathUtils.lerp(targetOffset, -Math.sign(state.lateral) * edgeRoom * 0.5, edgeDanger);
             targetSpeed *= 1 - 0.4 * edgeDanger;
         }

         // --- Steering: aims at a point ahead on its line (further ahead at speed) ---
         const lookDistance = 5 + 0.32 * Math.abs(speed);
         const aimT = (progress + lookDistance / curveLength) % 1;
         trackCurve.getPointAt(aimT, aimPoint);
         trackCurve.getTangentAt(aimT, aimSide).setY(0).normalize();
         aimSide.crossVectors(worldYAxis, aimSide).normalize();
         aimPoint.addScaledVector(aimSide, targetOffset);
         // Aimed from the way the kart is actually going (its nose may point elsewhere when it slides)
         if (Math.hypot(state.velocity.x, state.velocity.z) > 3 && state.forwardSpeed > 0) kartForward.set(state.velocity.x, 0, state.velocity.z).normalize();
         else kartForward.set(0, 0, 1).applyQuaternion(kartMeshA.quaternion).setY(0).normalize();
         kartLeft.crossVectors(worldYAxis, kartForward).normalize();
         const toX = aimPoint.x - kartMeshA.position.x, toZ = aimPoint.z - kartMeshA.position.z;
         const aimAngle = Math.atan2(toX * kartLeft.x + toZ * kartLeft.z, toX * kartForward.x + toZ * kartForward.z);
         // Pure pursuit: the turn rate that arcs onto the aim point, as a share of what the kart can turn
         const wantedYaw = 2 * Math.sin(aimAngle) * Math.max(Math.abs(speed), 4) / lookDistance;
         const canYaw = maxSteerVelocity * (1 - Math.min(Math.abs(speed) / 80, 0.3)) * THREE.MathUtils.clamp(Math.abs(speed) / 7, 0.3, 1);
         let steer = THREE.MathUtils.clamp(wantedYaw / canYaw, -1, 1);
         if (kartA.mistake && kartA.mistake.kind === 'wobble') steer = THREE.MathUtils.clamp(steer + Math.sin(kartA.mistake.timer * 9 + kartA.mistake.phase) * 0.7, -1, 1);

         // --- Throttle and brake ---
         let throttle = 0, brake = 0;
         if (speed < targetSpeed - 0.3) throttle = 1;
         else if (speed > targetSpeed + 1.0) brake = THREE.MathUtils.clamp((speed - targetSpeed) / 6, 0.2, 1);
         else throttle = 0.35;

         // --- Drift: a skilled driver drifts through the sharp bends for the mini-turbo ---
         // (a drift car's driver drifts more readily: that's what it's built for)
         const driftMinded = vehicle.driftRate > 1 ? 0.25 : 0;
         const sharpAhead = angle > (driftMinded ? 0.12 : 0.16) && Math.abs(speed) > 14 && !inTunnel && slippery < 0.6;
         if (!kartA.drifting && sharpAhead && racingLine + driftMinded > 0.35 && Math.abs(steer) > 0.35 && Math.random() < (racingLine + driftMinded) * 4 * deltaTime) kartA.drifting = true;
         if (kartA.drifting && (angle < 0.07 || (state.drift && steer * state.drift < -0.5) || state.surface !== 'road')) kartA.drifting = false;

         // Knocked hard by another kart: the driver is caught out for a moment (steering half-hearted, off the throttle)
         if (state.impact > 3) kartA.stunned = Math.min(0.7, 0.25 + state.impact * 0.04);
         if (kartA.stunned > 0) {
             kartA.stunned -= deltaTime;
             steer *= 0.25;
             throttle = 0;
             brake = 0;
         }

         const input = kartA.input || (kartA.input = {});
         input.throttle = throttle;
         input.brake = brake;
         input.steer = steer;
         input.drift = kartA.drifting;
         // Coins (a little more top speed each), magnet pull, vehicle
         const coinBonus = 1 + COIN_SPEED_BONUS * (state.coins || 0);
         input.maxSpeed = (Math.max(targetSpeed, 6) + 0.5) * coinBonus * (state.magnet > 0 ? 1.2 : 1) * vehicle.top;
         input.acceleration = acceleration * (0.75 + 0.15 * Math.min(skill, 1.4)) * vehicle.accel;
         input.boost = kartA.isBoosting ? 14 : 0;
         input.grip = (1 + 0.12 * racingLine) * vehicle.grip; // a skilled driver is smoother on the tyres

         if (stepKart(kartMeshA, state, input, deltaTime) === 'fell') { respawnAiKart(kartA); return; }
         if (state.falling) return;

         // Progress, laps (forwards over the line counts, backwards over it takes it back)
         const oldProgress = kartA.progress;
         kartA.progress = state.t;
         if (oldProgress > 0.9 && kartA.progress < 0.1) kartA.lap++;
         else if (oldProgress < 0.1 && kartA.progress > 0.9) kartA.lap--;
         kartA.currentOffset = state.lateral;
         kartA.currentSpeed = state.forwardSpeed;

         // Driving through an item box: the kart takes it (it respawns later, like for the player)
         for (const box of itemBoxes) {
             if (!box.visible || !box.mesh) continue;
             if (kartMeshA.position.distanceTo(box.mesh.position) < kartCollisionRadius + itemBoxCollisionRadius + 0.4) {
                 box.visible = false;
                 box.mesh.visible = false;
                 box.respawnTimer = itemBoxRespawnTime;
                 emitPickupParticles(box.mesh.position);
                 playSfx('itemBox', box.mesh.position, { level: 0.6 });
                 if (!kartA.item && kartA.agent) { kartA.item = rollItem(positionShare(kartA.agent, getAgents()), modeRules().battle); kartA.holdTime = 0; }
             }
         }

         // --- Visuals ---
         animateKart(kartMeshA, state, steer, deltaTime);
         updateWheelBlur(kartMeshA, state.forwardSpeed);
         shakeKart(kartMeshA, state.forwardSpeed, deltaTime, performance.now() / 1000);
         const ud = kartMeshA.userData;
         ud.braking = brake > 0.3;
         if (ud.brakeMaterial) ud.brakeMaterial.emissiveIntensity = ud.braking ? 4.0 : (ud.tailGlow ?? 0.6);
         updateKartShadow(kartMeshA, state.groundY);
         updateKartSkid(kartMeshA, state.slide, state.groundY);
         if ((aiFrame + indexA) % 2 === 0) {
             emitWheelEffects(kartMeshA, state.forwardSpeed, state.slide, state.lateralSpeed);
             if (state.offRoad) emitGrassBits(kartMeshA, state.forwardSpeed);
             if (state.drift && !state.airborne) emitDriftSparks(kartMeshA, state.driftLevel, state.drift);
             if (state.miniTurbo > 0 || state.coinRush > 0 || kartA.isBoosting) emitBoostParticles(kartMeshA);
         }
         // Fumée (une frame sur trois pour garder le pool de particules disponible)
         if (state.forwardSpeed > 1.0 && (aiFrame + indexA) % 3 === 0) {
             emitSmokeParticles(kartMeshA);
         }
     });
 }
