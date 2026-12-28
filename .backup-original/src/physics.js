import { scene, itemDisplayElement } from './game.js';
import { playerKartGroup, playerVelocity, playerAngularVelocity, playerHasItem, setPlayerHasItem, setPlayerAngularVelocity } from './player.js';
import { emitSparkParticles } from './particles.js';
import { isTInTunnel, trackCurve, trackLiftOffset, tunnelHeightOffset, tunnelRadius, trackGroup, tunnelGroup, groundMesh } from './track.js';
import { getPlayerProgressT } from './utils.js';
import { aiKarts } from './ai.js';
import { sceneryObjects, itemBoxes } from './scenery.js';

import * as THREE from 'three';

import { wheelRadius, kartDimensions } from './constants.js';

// Physics Parameters
export const acceleration = 15.0;
export const brakingForce = 25.0;
export const maxSpeed = 25.0;
export const maxReverseSpeed = 8.0;
export const drag = 0.5;
export const sidewaysDrag = 5.0;
export const angularDrag = 3.0;
export const steerAcceleration = 4.0;
export const maxSteerVelocity = 1.5;
export const inertiaFactor = 0.3;
export const offRoadDragFactor = 5.0;
export const offRoadSidewaysDragFactor = 2.0;
export const maxVisualSteerAngle = Math.PI / 6;

// Kart Visual Parameters (used in physics for collision)

export const wheelWidth = 0.25;

export const kartCollisionRadius = 1.0;

// Item Box Parameters (used in physics for collision)
export const itemBoxSize = 1.0;
export const itemBoxCollisionRadius = 0.8;
export const itemBoxRespawnTime = 10.0;
export const itemBoxGeometry = new THREE.BoxGeometry(itemBoxSize, itemBoxSize, itemBoxSize);
export const itemBoxMaterial = new THREE.MeshStandardMaterial({ color: 0xffcc00, roughness: 0.3, metalness: 0.1, transparent: true, opacity: 0.9 });

// Raycasting helpers (from game.js, but needed here for checkOnTrack)
const raycaster = new THREE.Raycaster();
const downDirection = new THREE.Vector3(0, -1, 0);

// --- Check if on track (Raycasting) ---
export function checkOnTrack(kartPosition) {
    // Vérifier si les groupes nécessaires existent
    if (!trackGroup || !groundMesh) {
         // console.warn("checkOnTrack: trackGroup ou groundMesh manquant.");
         return false;
    }

    const rayMaxDist = 5.0; // From game.js
    // Partir légèrement plus haut pour être sûr d'être au-dessus de la géométrie
    const origin = kartPosition.clone().add(new THREE.Vector3(0, 1.5, 0));
    raycaster.set(origin, downDirection);
    raycaster.far = rayMaxDist; // Limiter la distance du rayon

    // Liste des objets considérés comme "piste"
    const trackObjects = [trackGroup];
    if (tunnelGroup) { // Ajouter le tunnel seulement s'il existe
        trackObjects.push(tunnelGroup);
    }
    // Ajouter le sol comme dernier recours pour savoir si on est "hors piste"
    const objectsToCheck = [...trackObjects, groundMesh];

    const intersects = raycaster.intersectObjects(objectsToCheck, true); // true pour vérifier les enfants des groupes

    if (intersects.length > 0) {
        // Vérifier si l'objet touché fait partie de trackGroup ou tunnelGroup
        let hitObject = intersects[0].object;
        let onValidSurface = false;
        while(hitObject) {
            // *** MODIFICATION ICI ***
            if (hitObject === trackGroup || (tunnelGroup && hitObject === tunnelGroup)) {
                onValidSurface = true;
                break;
            }
            // *** FIN MODIFICATION ***
            hitObject = hitObject.parent;
         }

         if (onValidSurface) {
             // Vérifier si la distance est raisonnable (évite de détecter le sol très loin en dessous)
             if (intersects[0].distance < rayMaxDist * 0.8) { // Ajuster le facteur si besoin
                return true; // On est sur la piste ou dans un tunnel à une distance raisonnable
             } else {
                 return false; // Probablement tombé, même si le rayon touche le sol loin en dessous
             }
         } else if (intersects[0].object === groundMesh) {
             return false; // On a touché le sol, donc hors piste/tunnel
         } else {
             // On a touché autre chose (décor? kart?), considérer hors piste par sécurité
             // console.log("Ray hit unknown object:", intersects[0].object.name);
             return false;
         }
    }
    // Si aucun contact vers le bas à proximité, considérer hors piste
    return false;
}

// --- Handle Collisions ---
const collisionCheckVector = new THREE.Vector3();
const tunnelCollisionPoint = new THREE.Vector3();
export function handleCollisions() {
     // *** SAFETY CHECK ADDED ***
     if (!playerKartGroup || !aiKarts || aiKarts.length === 0) { // aiKarts.length !== numAiKarts
         // console.warn("handleCollisions: Prerequisite data not ready. Skipping.");
         return;
     }
     // *** END SAFETY CHECK ***

     const allKarts = [playerKartGroup, ...aiKarts.map(k => k.mesh)]; // Definition is here
     // Kart / Kart
     for (let i = 0; i < allKarts.length; i++) {
         for (let j = i + 1; j < allKarts.length; j++) {
             const kartA = allKarts[i];
             const kartB = allKarts[j];
             if (!kartA || !kartB) continue;
             const dist = kartA.position.distanceTo(kartB.position);
             if (dist < kartCollisionRadius * 2) {
                 const overlap = (kartCollisionRadius * 2) - dist;
                 let collisionNormal = new THREE.Vector3().subVectors(kartB.position, kartA.position).normalize();
                 kartA.position.addScaledVector(collisionNormal, -overlap * 0.5);
                 kartB.position.addScaledVector(collisionNormal, overlap * 0.5);
                 if (i === 0) {
                     playerVelocity.addScaledVector(new THREE.Vector3().copy(collisionNormal), -0.5);
                 }
                 emitSparkParticles(kartA.position.clone().lerp(kartB.position, 0.5));
             }
         }
     }
     // Kart / Décor
     for (let i = 0; i < allKarts.length; i++) {
         const kart = allKarts[i];
         if (!kart) continue;
         for (let j = 0; j < sceneryObjects.length; j++) {
             const scenery = sceneryObjects[j];
             if (!scenery || !scenery.mesh) continue;
             const kartPosXZ = new THREE.Vector3(kart.position.x, 0, kart.position.z);
             const sceneryPosXZ = new THREE.Vector3(scenery.mesh.position.x, 0, scenery.mesh.position.z);
             const dist = kartPosXZ.distanceTo(sceneryPosXZ);
             const totalRadius = kartCollisionRadius + scenery.radius;
             if (dist < totalRadius) {
                 const overlap = totalRadius - dist;
                 collisionCheckVector.subVectors(kartPosXZ, sceneryPosXZ).normalize();
                 kart.position.x += collisionCheckVector.x * overlap;
                 kart.position.z += collisionCheckVector.z * overlap;
                 if (i === 0) {
                     const pushBackFactor = -playerVelocity.dot(collisionCheckVector) * 1.5;
                     playerVelocity.addScaledVector(collisionCheckVector, Math.max(0.5, pushBackFactor));
                     playerVelocity.clampLength(0, maxSpeed * 0.8);
                     setPlayerAngularVelocity(playerAngularVelocity * 0.8);
                 }
                 emitSparkParticles(kart.position.clone().addScaledVector(collisionCheckVector, -kartCollisionRadius));
             }
         }
     }
     // Joueur / Boîte Objet
     if (playerKartGroup) {
         itemBoxes.forEach(box => {
             if (box.visible && box.mesh) {
                 const dist = playerKartGroup.position.distanceTo(box.mesh.position);
                 if (dist < kartCollisionRadius + itemBoxCollisionRadius) {
                     console.log("LOG: Item Box Collision Detected!");
                     if (!playerHasItem) {
                         console.log("LOG: Player has no item, assigning boost...");
                         setPlayerHasItem('boost');
                         itemDisplayElement.innerText = "Objet: BOOST";
                         box.visible = false;
                         box.mesh.visible = false;
                         box.respawnTimer = itemBoxRespawnTime;
                     } else {
                         console.log("LOG: Player already has an item.");
                     }
                 }
             }
         });
     }

     // *** AJOUT: Kart / Tunnel ***
     if (trackCurve && tunnelGroup) {
         const tempCurveCenter = new THREE.Vector3();
         for (let i = 0; i < allKarts.length; i++) {
             const kart = allKarts[i];
             if (!kart) continue;

             let kartT = 0;
             if (i === 0) { // Player
                 kartT = getPlayerProgressT(kart);
             } else { // AI
                 const aiData = aiKarts[i-1];
                 if(aiData) kartT = aiData.progress;
             }

             if (isTInTunnel(kartT)) {
                 // Obtenir le point central de la courbe à la position T du kart
                 trackCurve.getPointAt(kartT, tempCurveCenter);
                 tempCurveCenter.y += trackLiftOffset + tunnelHeightOffset; // Ajuster à la hauteur du centre du tunnel SURÉLEVÉ

                 // Calculer la distance entre le kart et le centre du tunnel (sur le plan XZ pour la collision latérale)
                 const kartPosXZ = new THREE.Vector3(kart.position.x, 0, kart.position.z);
                 const centerPosXZ = new THREE.Vector3(tempCurveCenter.x, 0, tempCurveCenter.z);
                 const distToCenter = kartPosXZ.distanceTo(centerPosXZ); // Distance latérale approx.

                 if (distToCenter > tunnelRadius - kartCollisionRadius) {
                     const overlap = distToCenter - (tunnelRadius - kartCollisionRadius);
                     // Vecteur du centre vers le kart (sur le plan XZ)
                     collisionCheckVector.subVectors(kartPosXZ, centerPosXZ).normalize();
                     // Repousser le kart vers le centre sur XZ
                     kart.position.x -= collisionCheckVector.x * overlap;
                     kart.position.z -= collisionCheckVector.z * overlap;
                     // kart.position.y = wheelRadius; // Y géré par raycast

                     // Appliquer une pénalité de vélocité (pour le joueur)
                     if (i === 0) {
                         // Calculer la composante de la vélocité opposée à la normale de collision
                         const pushBackFactor = -playerVelocity.dot(collisionCheckVector) * 1.2; // Force de rebond
                         playerVelocity.addScaledVector(collisionCheckVector, Math.max(0.1, pushBackFactor)); // Repousser
                         playerVelocity.multiplyScalar(0.95); // Légère perte de vitesse générale
                         setPlayerAngularVelocity(playerAngularVelocity * 0.9); // Réduire rotation
                     } else {
                        // Pour l'IA, on pourrait juste réduire sa vitesse ou la forcer à recentrer
                        const aiData = aiKarts[i-1];
                        if (aiData) {
                            // Forcer un léger décalage vers le centre pour la prochaine frame
                            aiData.currentOffset -= Math.sign(aiData.currentOffset || 0.1) * 0.5 * overlap;
                        }
                     }
                     // Point de collision approximatif sur la paroi
                     tunnelCollisionPoint.copy(tempCurveCenter).addScaledVector(collisionCheckVector, tunnelRadius);
                     emitSparkParticles(tunnelCollisionPoint);
                 }
             }
         }
     }
     // *** FIN AJOUT: Kart / Tunnel ***
}