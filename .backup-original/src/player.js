import { scene, isCurrentlyInTunnel, savedCameraTargetDistance, itemDisplayElement, offRoadStatusElement, speedDisplayElement, lapCount, targetLaps, currentCheckpointIndex, canCompleteLap, justCompletedLap, setJustCompletedLap, showLevelResults, updateRank, clock, cameraTargetDistance, minCameraDistance, maxCameraDistance, keysPressed, setCanCompleteLap, setCurrentCheckpointIndex, setLapCount } from './game.js';
import { trackCurve, trackGroup, tunnelGroup, trackLiftOffset, tunnelCameraDistance, tunnelCameraHeight, finishLineArea, checkpoints, groundMesh, resetCheckpoints } from './track.js';
import { emitSmokeParticles, emitBoostParticles, emitDriftParticles, emitSparkParticles } from './particles.js';
import { getPlayerProgressT, lastKnownPlayerT, worldYAxis } from './utils.js';
import { wheelRadius, kartDimensions } from './constants.js';
import { acceleration, brakingForce, maxSpeed, maxReverseSpeed, drag, sidewaysDrag, angularDrag, steerAcceleration, maxSteerVelocity, inertiaFactor, offRoadDragFactor, offRoadSidewaysDragFactor, maxVisualSteerAngle, kartCollisionRadius } from './physics.js';

import * as THREE from 'three';

// Player Kart Parameters
export let playerKartGroup = null;
export function setPlayerKartGroup(kartGroup) { playerKartGroup = kartGroup; }
export const playerStartPosition = new THREE.Vector3(0, 0.5, -5); // Will be recalculated
export let playerVelocity = new THREE.Vector3();
export let playerAngularVelocity = 0;
export function setPlayerAngularVelocity(value) { playerAngularVelocity = value; }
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

// Respawn/Slowdown parameters (from game.js)
export const respawnTime = 1.0;
export const slowdownDuration = 3.0;
export const slowdownFactor = 0.3;

// Boost parameters (from game.js)
export const boostDuration = 3.0;
export const maxBoostSpeed = 40.0;
export const boostSpeedAddition = 15.0;

// Drift parameters (from game.js)
export const driftThresholdSideways = 2.5;
export const driftThresholdTurn = 0.5;

// Raycasting helpers
const raycaster = new THREE.Raycaster();
const downDirection = new THREE.Vector3(0, -1, 0); // From game.js
let playerRayOrigin = new THREE.Vector3();
const playerRayHitPoint = new THREE.Vector3();
const respawnPosition = new THREE.Vector3();
const respawnLookAt = new THREE.Vector3();
let groundNormal = new THREE.Vector3();
const projectedForward = new THREE.Vector3();

// --- Activation du Boost ---
export function activateBoost() {
    if (playerHasItem === 'boost' && !boostActive) {
        console.log("Boost activé !");
        boostActive = true;
        boostTimer = boostDuration;
        playerHasItem = null;
        itemDisplayElement.innerText = "Objet: Aucun";
    }
}

// --- Mise à jour Mouvement Joueur ---
export function updatePlayerKartMovement(deltaTime) {
    if (!playerKartGroup) return;

    let targetUp = new THREE.Vector3(0, 1, 0);

    // --- Gestion Respawn ---
    if (playerIsRespawning) {
        playerRespawnTimer -= deltaTime;
        if (playerRespawnTimer <= 0) {
            playerIsRespawning = false;
            playerSlowdownTimer = slowdownDuration;
            console.log("Respawn terminé, ralentissement activé.");
            playerKartGroup.visible = true;
            if (playerKartGroup.userData.fakeShadow) {
                playerKartGroup.userData.fakeShadow.position.x = playerKartGroup.position.x;
                playerKartGroup.userData.fakeShadow.position.z = playerKartGroup.position.z;
                playerKartGroup.userData.fakeShadow.position.y = playerKartGroup.position.y - wheelRadius + 0.01; // fakeShadowYOffset
                playerKartGroup.userData.fakeShadow.rotation.x = -Math.PI / 2;
            }
        } else {
            return;
        }
    }

    // --- Détection Chute et Lancement Respawn ---
    const rayMaxDist = 5.0; // From game.js
    playerRayOrigin.copy(playerKartGroup.position).y += 1.0;
    raycaster.set(playerRayOrigin, downDirection);
    const objectsToIntersect = [trackGroup];
    if (tunnelGroup) objectsToIntersect.push(tunnelGroup);
    if (groundMesh) objectsToIntersect.push(groundMesh); // groundMesh from game.js

    const intersects = raycaster.intersectObjects(objectsToIntersect, true);
    let isOnValidSurface = false;
    let groundY = playerKartGroup.position.y - wheelRadius;

    if (intersects.length > 0) {
        const intersection = intersects[0];
        groundY = intersection.point.y;

        let hitObject = intersection.object;
        while(hitObject) {
            if (hitObject === trackGroup || (tunnelGroup && hitObject === tunnelGroup)) {
                isOnValidSurface = true;
                break;
            }
            hitObject = hitObject.parent;
        }

        if (isOnValidSurface) {
            if (intersection.face) {
                groundNormal.copy(intersection.face.normal);
                groundNormal.transformDirection(intersection.object.matrixWorld);
                targetUp.copy(groundNormal).normalize();
            }
        } else {
            isOnValidSurface = false;
        }

        if (intersection.distance > rayMaxDist * 0.8) {
            isOnValidSurface = false;
        }

    } else {
        isOnValidSurface = false;
    }

    if (!isOnValidSurface && !playerIsRespawning) {
        console.log("Chute détectée ! Lancement du respawn...");
        emitSmokeParticles(playerKartGroup, 30); // fallSmokeCount

        playerIsRespawning = true;
        playerRespawnTimer = respawnTime;
        playerVelocity.set(0, 0, 0);
        playerAngularVelocity = 0;

        if (trackCurve) {
            trackCurve.getPointAt(lastKnownPlayerT, respawnPosition);
            respawnPosition.y += trackLiftOffset + wheelRadius;
            playerKartGroup.position.copy(respawnPosition);

            const respawnTangent = trackCurve.getTangentAt(lastKnownPlayerT);
            if (respawnTangent) {
                respawnLookAt.copy(respawnPosition).add(respawnTangent);
                respawnLookAt.y = respawnPosition.y;
                playerKartGroup.lookAt(respawnLookAt);
                playerKartGroup.updateMatrixWorld();
            }
        } else {
            playerKartGroup.position.copy(playerStartPosition);
            playerKartGroup.rotation.set(0,Math.PI,0);
        }

        if (playerKartGroup.userData.fakeShadow) {
            playerKartGroup.userData.fakeShadow.visible = false;
        }
        offRoadStatusElement.innerText = "RESPAWN...";
        return; // Stopper la mise à jour physique pour cette frame
    } else if (isOnValidSurface && playerKartGroup.userData.fakeShadow) {
        playerKartGroup.userData.fakeShadow.visible = true;
    }


    // --- Physique Normale ---
    offRoadStatusElement.innerText = isOnValidSurface ? "" : "Hors Piste !";
    let currentMaxSpeed = maxSpeed;
    let currentAcceleration = acceleration;

    // Appliquer le ralentissement après respawn
    if (playerSlowdownTimer > 0) {
        playerSlowdownTimer -= deltaTime;
        currentMaxSpeed *= slowdownFactor;
        currentAcceleration *= slowdownFactor;
        offRoadStatusElement.innerText = "RALENTI !";
        if (playerSlowdownTimer <= 0) {
            console.log("Ralentissement terminé.");
            offRoadStatusElement.innerText = "";
        }
    } else {
        // Effacer le message si on n'est plus ralenti et pas hors piste
        if (isOnValidSurface) offRoadStatusElement.innerText = "";
    }


    // Boost
    if (boostActive) {
        boostTimer -= deltaTime;
        if (boostTimer <= 0) { boostActive = false; console.log("Boost terminé"); }
        else {
            currentMaxSpeed = maxBoostSpeed; // Le boost ignore le ralentissement
            currentAcceleration = acceleration; // Le boost ignore le ralentissement
            const boostForceDirection = new THREE.Vector3(0, 0, 1).applyQuaternion(playerKartGroup.quaternion);
            playerVelocity.addScaledVector(boostForceDirection, boostSpeedAddition * deltaTime);
            emitBoostParticles();
        }
    }

    // Friction
    const currentDrag = isOnValidSurface ? drag : drag * offRoadDragFactor;
    const currentSidewaysDrag = isOnValidSurface ? sidewaysDrag : sidewaysDrag * offRoadSidewaysDragFactor;

    // Input & Vitesse Angulaire
    const turningLeft = keysPressed['q'] || keysPressed['arrowleft']; // keysPressed from game.js
    const turningRight = keysPressed['d'] || keysPressed['arrowright'];
    let steerInput = 0;
    if (turningLeft) steerInput = 1;
    if (turningRight) steerInput = -1;
    playerAngularVelocity += steerInput * steerAcceleration * deltaTime * (playerSlowdownTimer > 0 ? slowdownFactor : 1.0); // Ralentir aussi la direction
    playerAngularVelocity *= (1 - angularDrag * deltaTime);
    playerAngularVelocity = THREE.MathUtils.clamp(playerAngularVelocity, -maxSteerVelocity, maxSteerVelocity);

    // Input & Vitesse Linéaire
    const accelerating = keysPressed['z'] || keysPressed['arrowup'];
    const braking = keysPressed['s'] || keysPressed['arrowdown'];
    let localAcceleration = 0;
    if (accelerating) localAcceleration += currentAcceleration * deltaTime; // Utiliser accélération potentiellement réduite
    if (braking) localAcceleration -= (playerVelocity.length() > 0.1 ? brakingForce : currentAcceleration * 0.7) * deltaTime;

    // Appliquer l'accélération locale à la vélocité monde
    const forwardDirection = new THREE.Vector3(0, 0, 1).applyQuaternion(playerKartGroup.quaternion);
    playerVelocity.addScaledVector(forwardDirection, localAcceleration);

    // Appliquer friction/drag
    const velocityMagnitude = playerVelocity.length();
    if (velocityMagnitude > 0.01) {
        const dragForce = playerVelocity.clone().normalize().multiplyScalar(-currentDrag * velocityMagnitude * deltaTime);
         playerVelocity.add(dragForce);
    } else {
         playerVelocity.set(0,0,0);
    }

    // Vitesse Latérale (Drift)
    if (Math.abs(playerAngularVelocity) > 0.05 && velocityMagnitude > 1.0) {
        const localSidewaysVelocity = -playerAngularVelocity * velocityMagnitude * inertiaFactor * deltaTime * (isOnValidSurface ? 1.0 : 0.5);
        const sidewaysDirection = new THREE.Vector3(1, 0, 0).applyQuaternion(playerKartGroup.quaternion);
        playerVelocity.addScaledVector(sidewaysDirection, localSidewaysVelocity);
    }
    // Friction latérale
    const rightDirection = new THREE.Vector3(1, 0, 0).applyQuaternion(playerKartGroup.quaternion);
    const sidewaysVelocityComponent = playerVelocity.dot(rightDirection);
    playerVelocity.addScaledVector(rightDirection, -sidewaysVelocityComponent * currentSidewaysDrag * deltaTime);

    // Clamp Vitesse Maximale
    playerVelocity.clampLength(0, currentMaxSpeed); // Utilise vitesse max potentiellement réduite
    if (forwardDirection.dot(playerVelocity) < 0) {
         playerVelocity.clampLength(0, maxReverseSpeed * (playerSlowdownTimer > 0 ? slowdownFactor : 1.0)); // Ralentir marche arrière aussi
    }

    // Application Mouvements XZ (avant calcul orientation)
    playerKartGroup.position.addScaledVector(playerVelocity, deltaTime);

    // *** AJOUT: Suivi du relief Y ***
    const targetY = groundY + wheelRadius;
    if (playerKartGroup.position.y < targetY - 0.1) {
         playerKartGroup.position.y = targetY;
    } else {
         playerKartGroup.position.y = THREE.MathUtils.lerp(playerKartGroup.position.y, targetY, 0.5);
    }

    // *** MODIFICATION: Orientation simplifiée (Rotation Y + Inclinaison Slerp) ***
    // 1. Appliquer la rotation Y (direction)
    playerKartGroup.rotateY(playerAngularVelocity * deltaTime);

    // 2. Calculer la rotation pour l'inclinaison
    // (targetUp contient déjà la normale du sol)
    // currentUp.set(0, 1, 0).applyQuaternion(playerKartGroup.quaternion); // Obtenir le "haut" actuel APRES rotation Y
    // tiltQuaternion.setFromUnitVectors(currentUp, targetUp); // Rotation pour aligner le haut actuel avec la normale du sol

    // 3. Appliquer l'inclinaison par dessus la rotation Y, avec lissage
    // targetQuaternion.copy(playerKartGroup.quaternion).premultiply(tiltQuaternion); // Cible = Rotation Y * Inclinaison
    // playerKartGroup.quaternion.slerp(targetQuaternion, kartTiltLerpFactor); // Lisser vers la cible
    // --- Simplification : on applique juste la rotation Y pour l'instant ---
    // (La partie inclinaison est commentée pour isoler le problème)
    // *** FIN MODIFICATION Orientation Kart ***


    // Rotation des roues avant du joueur (basée sur angularVelocity)
    if (playerKartGroup.userData.wheelFL && playerKartGroup.userData.wheelFR) {
        const targetWheelAngle = THREE.MathUtils.mapLinear(
            playerAngularVelocity, -maxSteerVelocity, maxSteerVelocity,
            -maxVisualSteerAngle, maxVisualSteerAngle
        );
        playerKartGroup.userData.wheelFL.rotation.y = targetWheelAngle;
        playerKartGroup.userData.wheelFR.rotation.y = targetWheelAngle;
    }

    // *** MODIFICATION: Mise à jour ombre Mesh (sans rotation Y) ***
    if (playerKartGroup.userData.fakeShadow) {
        const shadow = playerKartGroup.userData.fakeShadow;
        shadow.position.x = playerKartGroup.position.x;
        shadow.position.z = playerKartGroup.position.z;
        shadow.position.y = playerKartGroup.position.y - wheelRadius + 0.01; // fakeShadowYOffset
        // L'ombre reste plate, pas besoin de la tourner avec le kart
        shadow.rotation.x = -Math.PI / 2;
        shadow.rotation.y = 0;
        shadow.rotation.z = 0;
    }
    // *** FIN MODIFICATION ***

    // Affichage Vitesse
    if (speedDisplayElement) {
         const forwardVel = playerVelocity.dot(forwardDirection);
         speedDisplayElement.innerText = `Vitesse: ${Math.abs(forwardVel).toFixed(1)}`;
    }

    // Suivi de Tour Joueur
    const pos = playerKartGroup.position;
    if (currentCheckpointIndex < checkpoints.length) {
        const cp = checkpoints[currentCheckpointIndex];
        // Comparaison XZ uniquement pour les checkpoints
        if (cp && !cp.passed && pos.x >= cp.minX && pos.x <= cp.maxX && pos.z >= cp.minZ && pos.z <= cp.maxZ) {
            console.log(`Joueur Checkpoint ${currentCheckpointIndex}`); cp.passed = true; setCurrentCheckpointIndex(currentCheckpointIndex + 1);
            if (currentCheckpointIndex === checkpoints.length) { setCanCompleteLap(true); console.log("Prêt à finir le tour !"); }
        }
    }
     // Comparaison XZ uniquement pour la ligne d'arrivée
     const isInFinishArea = finishLineArea && pos.x >= finishLineArea.minX && pos.x <= finishLineArea.maxX && pos.z >= finishLineArea.minZ && pos.z <= finishLineArea.maxZ;
     if (isInFinishArea) {
         if (canCompleteLap && !justCompletedLap) {
             setLapCount(lapCount + 1); console.log(`--- LAP ${lapCount} COMPLETED --- Updating display`); lapCounterElement.innerText = `Tour: ${lapCount}/${targetLaps}`; setJustCompletedLap(true); setCanCompleteLap(false); setCurrentCheckpointIndex(0); resetCheckpoints();
             if (lapCount >= targetLaps) { showLevelResults(); }
         }
     } else { setJustCompletedLap(false); }

     // Détection Dérapage pour particules
     if (Math.abs(sidewaysVelocityComponent) > driftThresholdSideways && Math.abs(playerAngularVelocity) > driftThresholdTurn) {
         emitDriftParticles();
     }

     // Émission continue de fumée
     if (velocityMagnitude > 0.1 || accelerating || braking) {
         emitSmokeParticles(playerKartGroup);
     }
}

// --- Réinitialisation des positions des karts ---
export function resetKartPositions() {
    console.log("Réinitialisation des positions des karts...");
    if (!playerKartGroup || !playerStartPosition) {
        console.warn("LOG: Impossible de réinitialiser la position du joueur (manque de données).");
    } else {
        // Joueur
        playerKartGroup.position.copy(playerStartPosition); // Position XZY correcte grâce à defineStartPositionsFromFinishLine
        // Orientation initiale basée sur la tangente (déjà faite dans createAllKarts)
        playerVelocity.set(0,0,0);
        playerAngularVelocity = 0;
        // Réinitialiser rotation roues joueur
        if (playerKartGroup.userData.wheelFL) playerKartGroup.userData.wheelFL.rotation.y = 0;
        if (playerKartGroup.userData.wheelFR) playerKartGroup.userData.wheelFR.rotation.y = 0;
        // Positionner l'ombre du joueur (sera ajustée dans resetKartPositions/animate)
        if (playerKartGroup.userData.fakeShadow) {
            const shadow = playerKartGroup.userData.fakeShadow;
            shadow.position.x = playerStartPosition.x;
            shadow.position.z = playerStartPosition.z;
            // *** MODIFICATION: Positionner l'ombre par rapport à la hauteur du kart ***
            shadow.position.y = playerStartPosition.y - wheelRadius + 0.01;
            // *** Rétablir la rotation initiale de l'ombre Mesh ***
            // Pas de rotation Y nécessaire pour l'ombre si elle suit le kart
            // shadow.quaternion.multiplyQuaternions(qY, qX); // Appliquer Y * X
            shadow.rotation.x = -Math.PI / 2; // Juste aplatir
        }
        // *** S'assurer que les lumières du joueur sont éteintes au reset ***
        if (playerKartGroup.userData.headlights) {
           playerKartGroup.userData.headlights.forEach(l => l.intensity = 0);
        }
        if (playerKartGroup.userData.taillights) {
           playerKartGroup.userData.taillights.forEach(l => l.intensity = 0);
        }
        // Réinitialiser état respawn/ralentissement
        playerIsRespawning = false;
        playerRespawnTimer = 0;
        playerSlowdownTimer = 0;
    }
    console.log("LOG: Positions des karts réinitialisées.");
}