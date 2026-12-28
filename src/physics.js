import { playerKartGroup, playerVelocity, playerState, playerHasItem, setPlayerHasItem } from './player.js';
import { emitSparkParticles, emitPickupParticles, emitScrapeSparks } from './particles.js';
import { playSfx } from './audio.js';
import { isTInTunnel, isTOnBridge, trackCurve, trackWidth, widthAt, trackGroup, groundMesh } from './track.js';
import { lastKnownPlayerT } from './utils.js';
import { aiKarts } from './ai.js';
import { rollItem, positionShare } from './items.js';
import { loseCoins } from './trackfx.js';
import { getAgents, getPlayerAgent } from './game.js';
import { modeRules } from './modes.js';
import { sceneryObjects, itemBoxes } from './scenery.js';
import { setItemHUD } from './hud.js';
import { createItemBoxTexture } from './textures.js';

import * as THREE from 'three';

// Physics Parameters
export const acceleration = 16.0;
export const brakingForce = 30.0;
export const maxSpeed = 26.0;
export const maxReverseSpeed = 8.0;
export const drag = 0.45;
export const sidewaysDrag = 7.0;
export const angularDrag = 3.0;
export const steerAcceleration = 9.0;
export const maxSteerVelocity = 1.9;
export const inertiaFactor = 0.25;
export const offRoadDragFactor = 5.0;
export const offRoadSidewaysDragFactor = 2.0;
export const maxVisualSteerAngle = Math.PI / 6;

export const wheelWidth = 0.25;
export const kartCollisionRadius = 1.0;

// Item Box Parameters
export const itemBoxSize = 1.2;
export const itemBoxCollisionRadius = 0.9;
export const itemBoxRespawnTime = 6.0;
export const itemBoxGeometry = new THREE.BoxGeometry(itemBoxSize, itemBoxSize, itemBoxSize);
const itemBoxTexture = createItemBoxTexture();
export const itemBoxMaterial = new THREE.MeshStandardMaterial({
    map: itemBoxTexture, emissiveMap: itemBoxTexture, emissive: 0xffffff, emissiveIntensity: 0.55,
    roughness: 0.2, metalness: 0.1, transparent: true, opacity: 0.88
});

const raycaster = new THREE.Raycaster();
const downDirection = new THREE.Vector3(0, -1, 0);

// --- Check if on track (Raycasting) ---
export function checkOnTrack(kartPosition) {
    if (!trackGroup || !groundMesh) return false;
    const rayMaxDist = 5.0;
    const origin = kartPosition.clone().add(new THREE.Vector3(0, 1.5, 0));
    raycaster.set(origin, downDirection);
    raycaster.far = rayMaxDist;
    const intersects = raycaster.intersectObject(trackGroup, true);
    raycaster.far = Infinity;
    return intersects.length > 0;
}

// --- Handle Collisions ---
const collisionCheckVector = new THREE.Vector3();
const collisionNormal = new THREE.Vector3();
const sparkPoint = new THREE.Vector3();
const kartPosXZ = new THREE.Vector3();
const sceneryPosXZ = new THREE.Vector3();
const relative = new THREE.Vector3();
const impulse = new THREE.Vector3();

// A hit away from the kart's centre spins it (yaw from the lever arm of the impulse)
function spinFromHit(group, state, contact, hit) {
    const rx = contact.x - group.position.x, rz = contact.z - group.position.z;
    state.spin = THREE.MathUtils.clamp(state.spin + (rz * hit.x - rx * hit.z) * 0.22, -3.5, 3.5);
}

export function handleCollisions() {
     if (!playerKartGroup || !aiKarts || aiKarts.length === 0) return;

     // Kart / Kart: all karts run the same physics, so a hit shares the closing speed between them by their
     // weight (kart class), with a little bounce; the player's hits land a little harder. A shield takes nothing:
     // the other kart bounces off it. A hard knock makes a kart drop a coin.
     const karts = [{ group: playerKartGroup, state: playerState, player: true }, ...aiKarts.filter(k => !k.out).map(k => ({ group: k.mesh, state: k.state, player: false }))];
     for (let i = 0; i < karts.length; i++) {
         for (let j = i + 1; j < karts.length; j++) {
             const a = karts[i], b = karts[j];
             if (!a.group || !b.group || !a.state || !b.state || a.state.falling || b.state.falling) continue;
             const dist = a.group.position.distanceTo(b.group.position);
             if (dist >= kartCollisionRadius * 2 || dist < 1e-4) continue;
             const overlap = (kartCollisionRadius * 2) - dist;
             collisionNormal.subVectors(b.group.position, a.group.position).setY(0).normalize();
             sparkPoint.copy(a.group.position).lerp(b.group.position, 0.5);
             a.group.position.addScaledVector(collisionNormal, -overlap * 0.5);
             b.group.position.addScaledVector(collisionNormal, overlap * 0.5);
             const closing = relative.subVectors(a.state.velocity, b.state.velocity).dot(collisionNormal); // > 0: running into each other
             if (closing <= 0) continue;
             const total = closing * 1.3;
             const massA = a.state.mass || 1, massB = b.state.mass || 1;
             let toB = total * massA / (massA + massB), toA = total * massB / (massA + massB);
             if (a.state.shield > 0) { toB += toA; toA = 0; }
             if (b.state.shield > 0) { toA += toB; toB = 0; }
             const share = Math.max(toA, toB);
             impulse.copy(collisionNormal).multiplyScalar(toB * (a.player ? 1.15 : 1));
             b.state.velocity.add(impulse);
             spinFromHit(b.group, b.state, sparkPoint, impulse);
             impulse.copy(collisionNormal).multiplyScalar(-toA * (b.player ? 1.15 : 1));
             a.state.velocity.add(impulse);
             spinFromHit(a.group, a.state, sparkPoint, impulse);
             if (toA > 5) loseCoins(a.state, 1, a.group.position);
             if (toB > 5) loseCoins(b.state, 1, b.group.position);
             a.state.impact = Math.max(a.state.impact, share);
             b.state.impact = Math.max(b.state.impact, share);
             if (share > 1.5) emitSparkParticles(sparkPoint.setY(a.group.position.y + 0.4), Math.min(24, 6 + Math.round(share * 2)));
         }
     }
     // Kart (joueur) / Décor
     const kart = playerKartGroup;
     for (let j = 0; j < sceneryObjects.length; j++) {
         const scenery = sceneryObjects[j];
         if (!scenery || !scenery.mesh) continue;
         // Scenery stands on the ground, below the raised road: only collide when at the same height
         if (Math.abs(scenery.mesh.position.y - kart.position.y) > 3) continue;
         kartPosXZ.set(kart.position.x, 0, kart.position.z);
         sceneryPosXZ.set(scenery.mesh.position.x, 0, scenery.mesh.position.z);
         const dist = kartPosXZ.distanceTo(sceneryPosXZ);
         const totalRadius = kartCollisionRadius + scenery.radius;
         if (dist < totalRadius) {
             const overlap = totalRadius - dist;
             collisionCheckVector.subVectors(kartPosXZ, sceneryPosXZ).normalize();
             kart.position.x += collisionCheckVector.x * overlap;
             kart.position.z += collisionCheckVector.z * overlap;
             const into = -playerVelocity.dot(collisionCheckVector);
             if (into > 0) {
                 impulse.copy(collisionCheckVector).multiplyScalar(into * 1.5);
                 playerVelocity.add(impulse);
                 sparkPoint.copy(kart.position).addScaledVector(collisionCheckVector, -kartCollisionRadius);
                 spinFromHit(kart, playerState, sparkPoint, impulse);
                 playerState.impact = Math.max(playerState.impact, into);
             }
             playerState.angularVelocity *= 0.8;
             // Sparks thrown back off the obstacle: a burst on a knock, a trickle while rubbing along it
             const speed = Math.hypot(playerVelocity.x, playerVelocity.z);
             if (into > 1 || (speed > 4 && Math.random() < 0.4)) {
                 sparkPoint.copy(kart.position).addScaledVector(collisionCheckVector, -kartCollisionRadius).setY(kart.position.y + 0.35);
                 emitScrapeSparks(sparkPoint, collisionCheckVector, playerVelocity, into > 1 ? into / 8 : 0.05);
             }
             playerState.scrape = Math.max(playerState.scrape || 0, Math.max(0, into) * 1.5, speed * 0.4);
         }
     }
     // Joueur / Boîte Objet
     itemBoxes.forEach(box => {
         if (box.visible && box.mesh) {
             const dist = playerKartGroup.position.distanceTo(box.mesh.position);
             if (dist < kartCollisionRadius + itemBoxCollisionRadius + 0.4) {
                 box.visible = false;
                 box.mesh.visible = false;
                 box.respawnTimer = itemBoxRespawnTime;
                 emitPickupParticles(box.mesh.position);
                 playSfx('itemBox', box.mesh.position);
                 if (!playerHasItem) {
                     // The further back, the stronger the item (battle: any)
                     const agent = getPlayerAgent();
                     const item = rollItem(agent ? positionShare(agent, getAgents()) : 0.5, modeRules().battle);
                     setPlayerHasItem(item);
                     setItemHUD(item);
                 }
             }
         }
     });
     // (Tunnel walls and bridge rails: handled for every kart in kartphysics.js)
}
