import { scene, frameCounter } from './game.js';
import { playerKartGroup, playerStartPosition, setPlayerKartGroup } from './player.js';
import { trackCurve, trackWidth, trackLiftOffset, isTInTunnel, finishLineArea, trackGroup, tunnelGroup, tunnelLights, groundMesh } from './track.js';
import { createAdvancedKart } from './scenery.js';
import { wheelRadius, kartDimensions } from './constants.js';

import { emitSmokeParticles } from './particles.js';
import { worldYAxis } from './utils.js';

import * as THREE from 'three';
import { checkOnTrack, maxVisualSteerAngle } from './physics.js';

// AI Parameters
export const aiKarts = [];
export const numAiKarts = 7;
export const aiStartPositions = [];
export const aiBaseSpeed = 18;
export const aiLookAheadFactor = 0.01;
export const aiCurveSpeedFactor = 2.0;
export const aiMinSpeedFactor = 0.4;
export const aiAvoidanceRadius = 4.0;
export const aiAvoidanceStrength = 0.8;
export const aiSteeringFactor = 4.0;
export const aiInitialProgress = 0.0;
export const aiOffRoadSpeedFactor = 0.3;
export const aiBoostChancePerSecond = 0.05;
export const aiBoostDuration = 2.0;
export const aiBoostSpeedAddition = 8.0;
export const aiBoostCooldownMin = 10.0;
export const aiBoostCooldownMax = 25.0;

// Helpers for AI movement
const aiRayOrigin = new THREE.Vector3();
const aiPosition = new THREE.Vector3();
const aiTangent = new THREE.Vector3();
const aiTangentAhead = new THREE.Vector3();
const aiUp = new THREE.Vector3(0, 1, 0);
const aiOffset = new THREE.Vector3();
const aiLookAtTarget = new THREE.Vector3();
const vectorToOther = new THREE.Vector3();
const localVectorToOther = new THREE.Vector3();
const crossProduct = new THREE.Vector3();
const aiRaycastFrequency = 3;
const aiTargetUp = new THREE.Vector3(0, 1, 0);
const aiTargetQuaternion = new THREE.Quaternion();
const aiCurrentQuaternion = new THREE.Quaternion();
const aiTargetForward = new THREE.Vector3();
const aiTargetRight = new THREE.Vector3();
const aiProjectedForward = new THREE.Vector3();
const aiTiltQuaternion = new THREE.Quaternion();
const aiCurrentUp = new THREE.Vector3(0, 1, 0);
const groundNormal = new THREE.Vector3(); // From player.js, but needed here too

// --- Create All Karts ---
export function createAllKarts() {
    console.log("DEBUG: createAllKarts - Start");
    aiStartPositions.length = 0; // Vide les positions précédentes

    // Supprime les anciens meshs IA et leurs ombres/lumières
    aiKarts.forEach(ai => {
        if (ai.mesh) {
            if (ai.mesh.userData.fakeShadow) {
                scene.remove(ai.mesh.userData.fakeShadow);
                // Pas besoin de disposer la géométrie/matériau car partagés
            }
            // Nettoyer les lumières attachées au kart IA
            const lightsToRemove = [];
            ai.mesh.traverse(child => {
                if (child.isLight) {
                    lightsToRemove.push(child);
                }
                // Nettoyer aussi les cibles des SpotLights
                if (child.isObject3D && child.type === 'Object3D' && child.parent?.isSpotLight) {
                    lightsToRemove.push(child);
                }
            });
            lightsToRemove.forEach(light => ai.mesh.remove(light)); // Retirer de l'ancien kart d'abord

            // Nettoyer la géométrie/matériaux du kart lui-même (sauf partagés)
            if (ai.mesh.traverse) {
                ai.mesh.traverse(child => {
                    if (child.isMesh) {
                        // Vérifier si la géométrie n'est pas une des géométries partagées
                        const isSharedGeometry = [
                            // wheelGeometry, fakeShadowGeometry // These will be imported from scenery.js
                            // Note: Les géométries créées DANS createAdvancedKart (chassisGeo, noseGeo, etc.)
                            // sont spécifiques à ce kart et DOIVENT être disposées.
                        ].includes(child.geometry);

                        if(child.geometry && !isSharedGeometry) {
                            // console.log("Disposing AI kart child geometry:", child.name || 'unnamed');
                            child.geometry.dispose();
                        }
                        // Les matériaux sont largement partagés, ne pas les disposer ici
                    }
                });
            }
            scene.remove(ai.mesh); // Retirer le kart de la scène
        }
    });
    aiKarts.length = 0;

    // Supprime l'ancienne ombre et les lumières du joueur
    if (playerKartGroup) {
        if (playerKartGroup.userData.fakeShadow){
            scene.remove(playerKartGroup.userData.fakeShadow);
            playerKartGroup.userData.fakeShadow = null;
        }
        // Nettoyer les lumières attachées au kart joueur
        const playerLightsToRemove = [];
        playerKartGroup.traverse(child => {
            if (child.isLight) {
                playerLightsToRemove.push(child);
            }
            if (child.isObject3D && child.type === 'Object3D' && child.parent?.isSpotLight) {
                playerLightsToRemove.push(child);
            }
        });
        playerLightsToRemove.forEach(light => playerKartGroup.remove(light));

        // Nettoyer géométrie joueur (sauf partagés)
        if (playerKartGroup.traverse) {
            playerKartGroup.traverse(child => {
                 if (child.isMesh) {
                    const isSharedGeometry = [
                        // wheelGeometry, fakeShadowGeometry // Ajoutez ici d'autres géométries partagées
                    ].includes(child.geometry);
                    if(child.geometry && !isSharedGeometry) {
                        // console.log("Disposing Player kart child geometry:", child.name || 'unnamed');
                        child.geometry.dispose();
                    }
                 }
            });
        }

        scene.remove(playerKartGroup); // Retirer l'ancien kart joueur
        playerKartGroup = null;
    }


    // Vérifier que la ligne d'arrivée existe pour positionner
    if (!finishLineArea?.center || !trackCurve) { // Ajout check trackCurve
        console.error("LOG: Impossible de créer les karts, finishLineArea ou trackCurve non définie !");
        finishLineArea = { center: new THREE.Vector3(0, 0, -5.0) }; // Fallback simple
        playerStartPosition.set(0, wheelRadius, -5.0 - 2.0); // Fallback simple
        console.warn("LOG: Utilisation d'une position de ligne d'arrivée/départ par défaut.");
    } else {
       // Définir les positions de départ en grille (basé sur finishLineArea ET trackCurve)
       defineStartPositionsFromFinishLine(); // Appelée seulement si tout est OK
    }


    // Créer/Positionner le kart joueur (même si fallback)
    setPlayerKartGroup(createAdvancedKart(0xff0000)); // Crée le kart ET sa fausse ombre ET ses lumières
    playerKartGroup.position.copy(playerStartPosition);
    // Orienter le kart selon la tangente de départ
    if(trackCurve) {
        // *** MODIFICATION: Regarder un point légèrement en avant ***
        const lookAtT = 0.01; // Regarder 1% en avant sur la courbe
        const lookAtPos = trackCurve.getPointAt(lookAtT);
        if (lookAtPos) {
            lookAtPos.y = playerStartPosition.y; // Garder la hauteur initiale
            playerKartGroup.lookAt(lookAtPos);
        } else {
            console.warn("Impossible d'obtenir le point lookAt sur la courbe, fallback orientation.");
            playerKartGroup.rotation.set(0, Math.PI, 0); // Fallback orientation
        }
        // *** FIN MODIFICATION ***
    } else {
         playerKartGroup.rotation.set(0, Math.PI, 0); // Fallback orientation
    }
    scene.add(playerKartGroup);
    // Positionner l'ombre initiale du joueur (sera ajustée dans resetKartPositions/animate)
    if (playerKartGroup.userData.fakeShadow) {
         const shadow = playerKartGroup.userData.fakeShadow;
         shadow.position.x = playerStartPosition.x;
         shadow.position.z = playerStartPosition.z;
         shadow.position.y = playerStartPosition.y - wheelRadius + 0.01; // fakeShadowYOffset
         // La rotation sera gérée dans animate
    }


    // Créer/Positionner les karts IA
    const aiColors = [0x0000ff, 0x00ff00, 0xffff00, 0xff00ff, 0x00ffff, 0xffa500, 0x808080];
    for (let i = 0; i < numAiKarts; i++) {
        const color = aiColors[i % aiColors.length];
        let startPos = aiStartPositions[i]; // Utiliser let pour pouvoir réassigner
        if (!startPos) {
            console.warn(`Position de départ manquante pour AI ${i}, utilisation fallback.`);
            // Fallback plus intelligent : derrière le joueur
            startPos = playerStartPosition.clone();
            if(trackCurve) {
                const startTangent = trackCurve.getTangentAt(0.001);
                if(startTangent) {
                    const backDir = startTangent.clone().negate();
                    const sideDir = new THREE.Vector3().crossVectors(worldYAxis, startTangent).normalize();
                    const row = Math.floor((i+1)/2);
                    const side = (i+1)%2 === 0 ? 1 : -1;
                    startPos.addScaledVector(backDir, row * 3.6); // rowSeparation
                    startPos.addScaledVector(sideDir, side * (trackWidth / (2 + 1)) / 2); // colSeparation / 2
                }
            } else {
                startPos.add(new THREE.Vector3(i+1,0,-(i+1))); // Fallback simple
            }
            aiStartPositions[i] = startPos; // Stocker la position fallback
        }

        const aiKartGroup = createAdvancedKart(color); // Crée le kart ET sa fausse ombre ET ses lumières
        aiKartGroup.position.copy(startPos);
        // Orienter l'IA comme le joueur
        if(trackCurve) {
           // *** MODIFICATION: Regarder un point légèrement en avant ***
           const lookAtT = 0.01;
           const lookAtPos = trackCurve.getPointAt(lookAtT);
           if (lookAtPos) {
               lookAtPos.y = startPos.y; // Garder la hauteur initiale
               aiKartGroup.lookAt(lookAtPos);
           } else {
                console.warn("Impossible d'obtenir le point lookAt sur la courbe pour IA, fallback orientation.");
                aiKartGroup.rotation.set(0, Math.PI, 0);
           }
           // *** FIN MODIFICATION ***
        } else {
            aiKartGroup.rotation.set(0, Math.PI, 0);
        }
        scene.add(aiKartGroup);
        // Positionner l'ombre initiale de l'IA (sera ajustée dans updateAiKarts/animate)
        if (aiKartGroup.userData.fakeShadow) {
            const shadow = aiKartGroup.userData.fakeShadow;
            shadow.position.x = startPos.x;
            shadow.position.z = startPos.z;
            shadow.position.y = startPos.y - wheelRadius + 0.01; // fakeShadowYOffset
            // La rotation sera gérée dans animate
        }


        aiKarts.push({
            mesh: aiKartGroup,
            speedMult: 0.9 + Math.random() * 0.3, // Variation vitesse IA
            offsetRange: trackWidth * 0.3 * (0.8 + Math.random() * 0.4), // Variation décalage latéral
            progress: aiInitialProgress + Math.random()*0.01, // Progression initiale légère
            currentOffset: 0,
            lap: 0,
            isBoosting: false,
            boostTimer: 0,
            boostCooldown: Math.random() * aiBoostCooldownMax,
            lastRaycastY: startPos.y // Initialiser la hauteur Y connue
        });
    }
    console.log("LOG: Karts créés et positionnés.");
     // *** DEBUG LOG ***
     console.log("DEBUG: createAllKarts - End");
}

// --- Définition Positions Départ (basé sur finishLineArea ET TANGENTE) ---
// *** MODIFIÉE pour utiliser la tangente ET la HAUTEUR de la courbe ***
export function defineStartPositionsFromFinishLine() {
    console.log("LOG: Définition des positions de départ depuis finishLineArea et tangente...");
    aiStartPositions.length = 0; // Vider les anciennes positions

    // Assurer que finishLineArea et trackCurve sont définis
    if (!finishLineArea?.center || !trackCurve) {
        console.error("LOG: Impossible de définir les positions de départ (finishLineArea ou trackCurve manquant)!");
        // Définir une position par défaut si nécessaire pour éviter les erreurs en aval
        playerStartPosition.set(0, wheelRadius, -5);
        return;
    }

    const kartsPerRow = 2;
    const rowSeparation = kartDimensions.depth * 1.8;
    const colSeparation = trackWidth / (kartsPerRow + 1);
    const startOffsetBehindLine = 2.0; // Distance derrière la ligne (valeur positive)

    // Obtenir le centre, la tangente ET LA HAUTEUR de la ligne d'arrivée (proche de t=0)
    const finishPoint = trackCurve.getPointAt(0.001); // Obtenir le point complet
    if (!finishPoint) {
         console.error("LOG: Impossible d'obtenir le point de départ sur la courbe !");
         playerStartPosition.set(0, wheelRadius, -5); // Fallback
         return;
    }
    const finishCenter = finishPoint.clone(); // Utiliser le point de la courbe comme centre
    const finishTangent = trackCurve.getTangentAt(0.001).normalize(); // Tangente normalisée
    const backDirection = finishTangent.clone().negate(); // Vecteur pointant vers l'arrière
    const sideDirection = new THREE.Vector3().crossVectors(worldYAxis, finishTangent).normalize(); // Vecteur latéral (droite)
    const startY = finishCenter.y; // *** Récupérer la hauteur Y de la courbe ***

    // Position joueur (première ligne, légèrement à gauche)
    const playerSideOffset = -colSeparation / 2;
    playerStartPosition.copy(finishCenter)
        .addScaledVector(backDirection, startOffsetBehindLine) // Reculer derrière la ligne
        .addScaledVector(sideDirection, playerSideOffset); // Décaler sur le côté
    // *** MODIFICATION: Ajuster hauteur Y pour piste surélevée ***
    playerStartPosition.y = startY + trackLiftOffset + wheelRadius;

    // Positions IA
    for (let i = 0; i < numAiKarts; i++) {
        const gridIndex = i + 1; // Index 1 pour la première IA
        const row = Math.floor(gridIndex / kartsPerRow);
        const col = gridIndex % kartsPerRow; // 0 ou 1

        // Alterne gauche/droite sur la ligne, puis passe à la ligne suivante
        const aiSideOffset = (col === 0 ? colSeparation / 2 : -colSeparation / 2);
        const aiBackOffset = startOffsetBehindLine + (row * rowSeparation);

        const startPos = finishCenter.clone()
            .addScaledVector(backDirection, aiBackOffset) // Reculer derrière la ligne + rangée
            .addScaledVector(sideDirection, aiSideOffset); // Décaler sur le côté
        // *** MODIFICATION: Ajuster hauteur Y pour piste surélevée ***
        startPos.y = startY + trackLiftOffset + wheelRadius;
        aiStartPositions.push(startPos);
    }
    console.log(`LOG: Positions départ définies (Joueur + ${aiStartPositions.length} IA) en utilisant la tangente et la hauteur Y.`);
}

// --- Logique IA ---
const raycaster = new THREE.Raycaster(); // From game.js
const downDirection = new THREE.Vector3(0, -1, 0); // From game.js

export function updateAiKarts(deltaTime) {
     // *** SAFETY CHECK ADDED ***
     if (!trackCurve || !trackCurve.points || trackCurve.points.length < 2 || !playerKartGroup || !aiKarts || aiKarts.length !== numAiKarts) {
         // console.warn("updateAiKarts: Prerequisite data not ready. Skipping.");
         return;
     }
     // *** END SAFETY CHECK ***

     const curveLength = trackCurve.getLength();
     const allKartMeshes = [playerKartGroup, ...aiKarts.map(k => k.mesh)]; // Definition is here

     aiKarts.forEach((kartA, indexA) => {
         const kartMeshA = kartA.mesh; if (!kartMeshA) return;
         const oldProgress = kartA.progress;

         // Boost IA
         if (kartA.boostCooldown > 0) { kartA.boostCooldown -= deltaTime; }
         if (kartA.isBoosting) { kartA.boostTimer -= deltaTime; if (kartA.boostTimer <= 0) { kartA.isBoosting = false; } }
         else if (kartA.boostCooldown <= 0 && Math.random() < aiBoostChancePerSecond * deltaTime) { kartA.isBoosting = true; kartA.boostTimer = aiBoostDuration; kartA.boostCooldown = aiBoostCooldownMin + Math.random() * (aiBoostCooldownMax - aiBoostCooldownMin); /*console.log(`AI ${indexA + 1} activated boost!`);*/ }

         // Suivi de courbe et vitesse
         const isAiOnTrack = checkOnTrack(kartMeshA.position); // Utilise la fonction modifiée
         const lookAheadProgress = (kartA.progress + aiLookAheadFactor) % 1.0;
         trackCurve.getPointAt(kartA.progress, aiPosition); // Position cible sur la courbe
         trackCurve.getTangentAt(kartA.progress, aiTangent); // Tangente à la position cible
         trackCurve.getTangentAt(lookAheadProgress, aiTangentAhead); // Tangente un peu plus loin
         aiTangent.normalize(); aiTangentAhead.normalize();
         const angle = aiTangent.angleTo(aiTangentAhead);
         const speedReductionFactor = Math.max(aiMinSpeedFactor, 1.0 - angle * aiCurveSpeedFactor);
         let currentSpeed = aiBaseSpeed * kartA.speedMult * speedReductionFactor;
         if (kartA.isBoosting) { currentSpeed += aiBoostSpeedAddition * kartA.speedMult; }
         if (!isAiOnTrack) { currentSpeed *= aiOffRoadSpeedFactor; }
         const distance = currentSpeed * deltaTime;
         const progressIncrement = distance / curveLength;
         kartA.progress = (kartA.progress + progressIncrement) % 1.0;

         // Détection tour IA
         if (oldProgress > 0.9 && kartA.progress < 0.1) { kartA.lap++; console.log(`AI ${indexA + 1} completed lap ${kartA.lap}`); }

         // Positionnement et évitement
         const baseOffset = Math.sin(kartA.progress * Math.PI * 10 + kartMeshA.id * 0.1) * kartA.offsetRange; // Ajout ID pour varier
         let avoidanceOffset = 0;
         const currentAiPos = kartMeshA.position.clone(); // Position actuelle du mesh
         for (let i = 0; i < allKartMeshes.length; i++) { // Uses allKartMeshes
             const kartMeshB = allKartMeshes[i];
             if (!kartMeshB || kartMeshA === kartMeshB) continue;
                     const dist = currentAiPos.distanceTo(kartMeshB.position);
                     if (dist < aiAvoidanceRadius) {
                         vectorToOther.subVectors(kartMeshB.position, currentAiPos);
                         if (aiTangent.dot(vectorToOther.normalize()) > -0.2) {
                             kartMeshA.updateMatrixWorld();
                             localVectorToOther.copy(vectorToOther).applyQuaternion(kartMeshA.quaternion.clone().invert());
                             const pushFactor = (1.0 - (dist / aiAvoidanceRadius)) * aiAvoidanceStrength;
                             avoidanceOffset -= Math.sign(localVectorToOther.x) * pushFactor * deltaTime * 50;
                         }
                     }
                 }
                 avoidanceOffset = THREE.MathUtils.clamp(avoidanceOffset, -trackWidth * 0.4, trackWidth * 0.4);
                 kartA.currentOffset = baseOffset + avoidanceOffset;
                 kartA.currentOffset = THREE.MathUtils.clamp(kartA.currentOffset, -trackWidth * 0.4, trackWidth * 0.4);

                 aiOffset.copy(aiUp).cross(aiTangent).normalize().multiplyScalar(kartA.currentOffset);
                 kartMeshA.position.copy(aiPosition).add(aiOffset); // Appliquer la position XZY cible + décalage latéral
                 kartMeshA.position.y += trackLiftOffset; // *** AJOUT: Appliquer le soulèvement de la piste ***

                 // *** MODIFICATION: Suivi du relief Y et de la normale pour IA (Optimisé) ***
                 aiTargetUp.set(0, 1, 0); // Réinitialiser la normale cible
                 if (frameCounter % aiRaycastFrequency === (indexA % aiRaycastFrequency)) { // Distribuer les raycasts
                     aiRayOrigin.copy(kartMeshA.position).y += 1.0; // Partir d'au-dessus
                     raycaster.set(aiRayOrigin, downDirection);
                     const objectsToIntersect = [trackGroup];
                     if (tunnelGroup) objectsToIntersect.push(tunnelGroup);
                     if (groundMesh) objectsToIntersect.push(groundMesh); // Fallback
                     const intersects = raycaster.intersectObjects(objectsToIntersect, true);
                     if (intersects.length > 0) {
                         const intersection = intersects[0];
                         const groundY = intersection.point.y;
                         kartA.lastRaycastY = groundY + wheelRadius; // Stocker la hauteur trouvée

                         // Obtenir la normale du sol si possible
                         if (intersection.face) {
                             groundNormal.copy(intersection.face.normal);
                             groundNormal.transformDirection(intersection.object.matrixWorld);
                             aiTargetUp.copy(groundNormal).normalize(); // Stocker la normale trouvée et normaliser
                         }
                     } else {
                         // Fallback si le rayon ne touche rien
                         const curvePoint = trackCurve.getPointAt(kartA.progress);
                         if (curvePoint) {
                            kartA.lastRaycastY = curvePoint.y + trackLiftOffset + wheelRadius; // Utiliser hauteur courbe + offset
                         }
                         // Garder l'ancienne valeur de lastRaycastY et la normale (0,1,0)
                     }
                 }
                 // Appliquer la hauteur (toujours, mais basée sur la dernière valeur stockée)
                 const targetY = kartA.lastRaycastY;
                 if (kartMeshA.position.y < targetY - 0.1) {
                     kartMeshA.position.y = targetY;
                 } else {
                     kartMeshA.position.y = THREE.MathUtils.lerp(kartMeshA.position.y, targetY, 0.5);
                 }
                 // *** FIN MODIFICATION Suivi Relief et Normale IA ***

                 // *** MODIFICATION: Orientation simplifiée IA (LookAt + Inclinaison) ***
                 // 1. Orientation de base vers la tangente
                 aiLookAtTarget.copy(kartMeshA.position).add(aiTangent);
                 kartMeshA.lookAt(aiLookAtTarget); // Appliquer la rotation Y de base

                 // 2. Calculer la rotation d'inclinaison
                 // aiCurrentUp.set(0, 1, 0).applyQuaternion(kartMeshA.quaternion);
                 // aiTiltQuaternion.setFromUnitVectors(aiCurrentUp, aiTargetUp);

                 // 3. Appliquer l'inclinaison et lisser
                 // aiTargetQuaternion.copy(kartMeshA.quaternion).premultiply(aiTiltQuaternion); // Cible = Rotation Y * Inclinaison
                 // kartMeshA.quaternion.slerp(aiTargetQuaternion, kartTiltLerpFactor); // Lisser vers la cible
                 // --- Simplification : on applique juste lookAt pour l'instant ---
                 // *** FIN MODIFICATION Orientation IA ***


                 // Rotation des roues avant de l'IA
                 if (kartMeshA.userData.wheelFL && kartMeshA.userData.wheelFR) {
                     crossProduct.crossVectors(aiTangent, aiTangentAhead); // Utiliser tangentes pour direction virage
                     const turnDirection = Math.sign(crossProduct.y); // Direction basée sur produit vectoriel
                     let targetWheelAngle = turnDirection * angle * aiSteeringFactor; // Angle basé sur courbure * facteur
                     targetWheelAngle = THREE.MathUtils.clamp(targetWheelAngle, -maxVisualSteerAngle, maxVisualSteerAngle);
                     // Lissage de l'angle des roues
                     const lerpFactor = 0.1;
                     kartMeshA.userData.wheelFL.rotation.y = THREE.MathUtils.lerp(kartMeshA.userData.wheelFL.rotation.y, targetWheelAngle, lerpFactor);
                     kartMeshA.userData.wheelFR.rotation.y = THREE.MathUtils.lerp(kartMeshA.userData.wheelFR.rotation.y, targetWheelAngle, lerpFactor);
                 }

                 // *** MODIFICATION: Mise à jour ombre Mesh IA (sans rotation Y) ***
                 if (kartMeshA.userData.fakeShadow) {
                     const shadow = kartMeshA.userData.fakeShadow;
                     shadow.position.x = kartMeshA.position.x;
                     shadow.position.z = kartMeshA.position.z;
                     shadow.position.y = kartMeshA.position.y - wheelRadius + 0.01; // fakeShadowYOffset
                     // L'ombre reste plate
                     shadow.rotation.x = -Math.PI / 2;
                     shadow.rotation.y = 0;
                     shadow.rotation.z = 0;
                 }
                 // *** FIN MODIFICATION ***

                 // Contrôle lumières IA
                 const aiIsInTunnel = isTInTunnel(kartA.progress);
                 if (kartMeshA.userData.headlights && kartMeshA.userData.taillights) {
                     const targetHeadlightIntensity = aiIsInTunnel ? kartMeshA.userData.headlightIntensity : 0;
                     const targetTaillightIntensity = aiIsInTunnel ? kartMeshA.userData.taillightIntensity : 0;
                     kartMeshA.userData.headlights.forEach(l => l.intensity = targetHeadlightIntensity);
                     kartMeshA.userData.taillights.forEach(l => l.intensity = targetTaillightIntensity);
                 }

                 // Émission de fumée pour l'IA
                 if (currentSpeed > 1.0) {
                     emitSmokeParticles(kartMeshA);
                 }
             });
         }