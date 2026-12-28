import { scene, lastPredefinedLevel, levelConfigs, updateSky, currentLevel, targetLaps, lapCount, currentCheckpointIndex, canCompleteLap, justCompletedLap, isCurrentlyInTunnel, itemDisplayElement, lapCounterElement, positionDisplayElement, updateRank, setCurrentLevel, setTargetLaps, setLapCount, setCurrentCheckpointIndex, setCanCompleteLap, setJustCompletedLap, setIsCurrentlyInTunnel } from './game.js';
import { playerKartGroup, playerStartPosition, playerHasItem, boostActive, boostTimer, playerIsRespawning, playerRespawnTimer, playerSlowdownTimer, setPlayerHasItem, setBoostActive, setBoostTimer, setPlayerIsRespawning, setPlayerRespawnTimer, setPlayerSlowdownTimer } from './player.js';
import { aiKarts, aiStartPositions, numAiKarts, createAllKarts } from './ai.js';
import { itemBoxes, sceneryObjects, createScenery, createItemBoxes, createCloudShadows, cloudShadows } from './scenery.js';
import { createCheckerboardTexture, getPlayerProgressT, worldYAxis } from './utils.js';
import { kartDimensions, wheelRadius } from './constants.js';


import * as THREE from 'three';

import { Line2 } from 'three/addons/lines/Line2.js';
import { LineMaterial } from 'three/addons/lines/LineMaterial.js';
import { LineGeometry } from 'three/addons/lines/LineGeometry.js';

// Track Parameters
export let trackGroup = null;
export let trackCurve = null;
export let groundMesh = null;
export const trackWidth = 8;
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
export let trackLineMaterial = null;

// Tunnel Parameters
export let tunnelGroup = null;
export let tunnelLights = [];
export let tunnelSegments = [];
export const tunnelRadius = trackWidth * 0.8;
export const tunnelHeightOffset = tunnelRadius * 0.9;
export const tunnelLightIntensity = 0.8;
export const tunnelMaterial = new THREE.MeshStandardMaterial({ color: 0x555555, side: THREE.BackSide, roughness: 0.8 });
export const tunnelCameraDistance = 10;
export const tunnelCameraHeight = 5;

// Track Extrusion and Lift
export const trackExtrusionDepth = 15.0;
export const trackLiftOffset = 3.0;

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

// *** Ajout fonction isPositionOnTrack (pour createScenery) ***
const tempCurvePointCheck = new THREE.Vector3();
export function isPositionOnTrack(position, curve, checkWidth, steps = 100) { // Augmentation steps
    if (!curve) return false;
    let minDistanceSq = Infinity;
    let closestT = -1; // Pour débogage éventuel

    for (let i = 0; i <= steps; i++) {
        const t = i / steps;
        // Ajout d'une vérification si getPointAt retourne undefined
        const curvePoint = curve.getPointAt(t, tempCurvePointCheck);
        if (!curvePoint) {
            // console.warn(`isPositionOnTrack: getPointAt(${t}) returned undefined.`);
            continue; // Sauter ce point
        }
        tempCurvePointCheck.y = 0; // Comparaison sur le plan XZ
        const posXZ = new THREE.Vector3(position.x, 0, position.z);
        const distanceSq = posXZ.distanceToSquared(tempCurvePointXZ);
        if (distanceSq < minDistanceSq) {
            minDistanceSq = distanceSq;
            closestT = t; // Stocker le t le plus proche
        }
    }
    // Vérifier si minDistanceSq est un nombre valide avant sqrt
    if (!isFinite(minDistanceSq)) {
       console.warn("isPositionOnTrack: minDistanceSq is not finite for position", position);
       return false; // Considérer hors piste par sécurité
    }

    return Math.sqrt(minDistanceSq) < checkWidth / 2;
}

// --- Chargement d'un niveau ---
export function loadLevel(levelNumber) {
    // *** DEBUG LOG ***
    console.log(`DEBUG: loadLevel - Start (Niveau ${levelNumber})`);
    setCurrentLevel(levelNumber);

    // Définit le nombre de tours et paramètres ciel
    if (levelNumber <= lastPredefinedLevel) {
         setTargetLaps(levelConfigs[levelNumber].targetLaps);
         updateSky(levelConfigs[levelNumber].skyParams);
    } else {
         setTargetLaps(1 + Math.floor((levelNumber - (lastPredefinedLevel + 1)) / 2));
         setTargetLaps(Math.max(1, targetLaps));
         console.log(`Niveau aléatoire ${levelNumber}, ${targetLaps} tours.`);
         const baseLevelIndex = (levelNumber - (lastPredefinedLevel + 1)) % lastPredefinedLevel;
         const baseParams = levelConfigs[baseLevelIndex + 1].skyParams;
         const randomSkyParams = {
             turbidity: Math.max(1, baseParams.turbidity + (Math.random() - 0.5) * 4),
             rayleigh: Math.max(0.1, baseParams.rayleigh + (Math.random() - 0.5) * 0.5),
             elevation: Math.max(2, Math.min(30, baseParams.elevation + (Math.random() - 0.5) * 2)),
             azimuth: (baseParams.azimuth + (Math.random() - 0.5) * 30) % 360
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
    // playerVelocity.set(0, 0, 0); // playerVelocity from player.js
    // playerAngularVelocity = 0; // playerAngularVelocity from player.js
    setIsCurrentlyInTunnel(false); // Réinitialiser état tunnel
    setPlayerIsRespawning(false); // État de respawn
    setPlayerRespawnTimer(0);
    setPlayerSlowdownTimer(0); // Timer pour le ralentissement

    clearLevelGeometry(); // Nettoie piste, décor, tunnels précédents

    // Générer la géométrie (piste ET tunnels)
    createTrackAndPath(levelNumber); // Crée trackCurve, piste, sol ET tunnels
     // *** DEBUG LOG ***
     console.log("DEBUG: loadLevel - trackCurve defined:", !!trackCurve);
    // Vérifier si trackCurve est valide avant de continuer
    if (trackCurve) {
        defineCheckpointsAndFinish(levelNumber); // Définit checkpoints basé sur trackCurve
         // *** DEBUG LOG ***
         console.log("DEBUG: loadLevel - finishLineArea defined:", !!finishLineArea);
        createScenery(levelNumber); // Place le décor (évite les tunnels)
        createItemBoxes(levelNumber); // Place les boîtes (pourrait être dans les tunnels)
        createCloudShadows(); // Dépend de groundMesh créé dans createTrackAndPath

        // Créer/Positionner les karts (appel déplacé ici pour s'assurer que tout est prêt)
        createAllKarts();

        // Mettre à jour HUD
        lapCounterElement.innerText = `Tour: ${lapCount}/${targetLaps}`;
        itemDisplayElement.innerText = "Objet: Aucun";
        positionDisplayElement.innerText = `Position: -/${numAiKarts + 1}`;

        console.log(`LOG: Niveau ${levelNumber} chargé. Objectif: ${targetLaps} tours.`);
    } else {
         console.error(`ERREUR CRITIQUE: Échec de la création de trackCurve pour le niveau ${levelNumber}. Chargement annulé.`);
         // Afficher un message d'erreur à l'utilisateur ? Revenir à la sélection ?
         setGameStatus('level_select'); // Revenir à la sélection par sécurité
         if (levelSelectOverlay) levelSelectOverlay.style.display = 'flex';
    }
     // *** DEBUG LOG ***
     console.log("DEBUG: loadLevel - End");
}

// --- Nettoyage de la géométrie du niveau ---
let trackCenterLine = null;
export function clearLevelGeometry() {
    console.log("LOG: Nettoyage de la géométrie du niveau précédent...");
    // Supprimer la piste
    if (trackGroup) {
        while (trackGroup.children.length > 0) {
            const child = trackGroup.children[0];
            trackGroup.remove(child);
            if (child.isMesh) {
                if (child.geometry) child.geometry.dispose();
                if (child.material) {
                    if (Array.isArray(child.material)) {
                        child.material.forEach(m => { if(m.map) m.map.dispose(); m.dispose(); }); // Dispose texture too
                    } else {
                        if(child.material.map) child.material.map.dispose(); // Dispose texture too
                        child.material.dispose();
                    }
                }
            }
        }
        scene.remove(trackGroup);
        trackGroup = null;
    }
    // Supprimer la ligne centrale (Line2)
    if (trackCenterLine) {
        scene.remove(trackCenterLine);
        if (trackCenterLine.geometry) trackCenterLine.geometry.dispose();
        // Ne pas disposer trackLineMaterial car il est partagé/réutilisé
        trackCenterLine = null;
    }
    // Supprimer le décor
    sceneryObjects.forEach(obj => {
        if (obj.mesh) {
             scene.remove(obj.mesh);
             if (obj.mesh.traverse) {
                 obj.mesh.traverse(child => {
                     if (child.isMesh) {
                         if(child.geometry) child.geometry.dispose();
                         // Ne pas disposer les matériaux partagés (treeTrunkMaterial, etc.)
                     }
                         });
                     }
                }
            });
            sceneryObjects.length = 0;
            // Supprimer les boîtes d'objets
            itemBoxes.forEach(box => {
                if (box.mesh) scene.remove(box.mesh);
                // Ne pas disposer itemBoxGeometry/Material car partagés
            });
            itemBoxes.length = 0;
            // Supprimer les ombres de nuages
            cloudShadows.forEach(shadow => {
                scene.remove(shadow);
                if (shadow.geometry) shadow.geometry.dispose();
                 // Le matériau est partagé (potentiellement avec texture)
                 if (shadow.material && shadow.material.map) {
                     // Ne pas disposer la texture ici si elle est partagée entre toutes les ombres
                 }
            });
            cloudShadows.length = 0;
            // Supprimer le sol précédent
            if (groundMesh) {
                 scene.remove(groundMesh);
                 if (groundMesh.geometry) groundMesh.geometry.dispose();
                 if (groundMesh.material) {
                     if(groundMesh.material.map) groundMesh.material.map.dispose();
                     groundMesh.material.dispose();
                 }
                 groundMesh = null;
            }
            // *** AJOUT: Nettoyage Tunnels ***
            if (tunnelGroup) {
                scene.remove(tunnelGroup);
                // Disposer géométrie et lumières des tunnels
                tunnelLights.forEach(light => {
                    // Pas de géométrie à disposer pour les lumières
                });
                tunnelGroup.traverse(child => {
                    if (child.isMesh && child.geometry) {
                        child.geometry.dispose();
                    }
                    // Ne pas disposer tunnelMaterial car partagé
                });
                tunnelGroup = null;
            }
            tunnelSegments.length = 0;
            tunnelLights.length = 0;
            // *** FIN AJOUT Nettoyage Tunnels ***

    // Réinitialiser les checkpoints et la courbe
    checkpoints.length = 0;
    finishLineArea = null;
    trackCurve = null; // Assurer que la courbe est bien nulle
    console.log("LOG: Nettoyage terminé.");
}

// --- Création de la géométrie de piste EXTRUDÉE ---
const tempVector = new THREE.Vector3();
const tempTangent = new THREE.Vector3();
function createTrackGeometry(curve, numSegments, width, material) {
    const points = curve.getSpacedPoints(numSegments);
    const vertices = [];
    const uvs = [];
    const indices = [];
    const halfWidth = width / 2;
    const normal = new THREE.Vector3();
    const tangent = new THREE.Vector3();
    const worldUp = new THREE.Vector3(0, 1, 0);

    for (let i = 0; i <= numSegments; i++) {
        const index = i % numSegments;
        const nextIndex = (i + 1) % numSegments;
        const point = points[index];
        const nextPoint = points[nextIndex];

        if (!point || !nextPoint) {
            console.warn(`Point undefined at index ${index} or ${nextIndex} in createTrackGeometry`);
            tangent.set(0,0,-1);
        } else {
            tangent.subVectors(nextPoint, point).normalize();
        }
        normal.set(-tangent.z, 0, tangent.x).normalize();

        const currentY = point ? point.y : 0;

        const vTopLeft = point ? point.clone().addScaledVector(normal, halfWidth) : new THREE.Vector3();
        const vTopRight = point ? point.clone().addScaledVector(normal, -halfWidth) : new THREE.Vector3();
        const vBottomLeft = vTopLeft.clone();
        const vBottomRight = vTopRight.clone();

        vTopLeft.y = currentY + trackLiftOffset;
        vTopRight.y = currentY + trackLiftOffset;
        vBottomLeft.y = currentY + trackLiftOffset - trackExtrusionDepth;
        vBottomRight.y = currentY + trackLiftOffset - trackExtrusionDepth;

        vertices.push(vTopLeft.x, vTopLeft.y, vTopLeft.z);
        vertices.push(vTopRight.x, vTopRight.y, vTopRight.z);
        vertices.push(vBottomLeft.x, vBottomLeft.y, vBottomLeft.z);
        vertices.push(vBottomRight.x, vBottomRight.y, vBottomRight.z);

        let segmentLength = 0;
        if (i > 0) {
            const p1 = points[index];
            const p0 = points[(index - 1 + points.length) % points.length];
            if (p1 && p0) segmentLength = p1.distanceTo(p0);
        }
        const prevUvIndex = (i - 1) * 4 + 1;
        const currentLength = (i > 0 && uvs.length > prevUvIndex) ? uvs[prevUvIndex] * width : 0;
        const vCoord = width > 0 ? (currentLength + segmentLength) / width : 0;

        uvs.push(0, vCoord);
        uvs.push(1, vCoord);
        uvs.push(0, 0);
        uvs.push(1, 0);
    }

    for (let i = 0; i < numSegments; i++) {
        const tl = i * 4;
        const tr = i * 4 + 1;
        const bl = i * 4 + 2;
        const br = i * 4 + 3;

        const next_tl = ((i + 1) % (numSegments + 1)) * 4;
        const next_tr = ((i + 1) % (numSegments + 1)) * 4 + 1;
        const next_bl = ((i + 1) % (numSegments + 1)) * 4 + 2;
        const next_br = ((i + 1) % (numSegments + 1)) * 4 + 3;

        indices.push(tl, tr, next_tl);
        indices.push(tr, next_tr, next_tl);

        indices.push(tl, bl, next_tl);
        indices.push(bl, next_bl, next_tl);

        indices.push(next_tr, br, tr);
        indices.push(next_tr, next_br, br);

        indices.push(br, bl, next_br);
        indices.push(bl, next_bl, next_br);
    }

    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(vertices, 3));
    geometry.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
    geometry.setIndex(indices);

    geometry.computeVertexNormals();
    geometry.computeBoundingBox();
    geometry.computeBoundingSphere();

    const mesh = new THREE.Mesh(geometry, material);
    mesh.receiveShadow = true;
    mesh.castShadow = true;
    return mesh;
}

// --- Création des tunnels ---
export function createTunnelSegmentsAndGeometry(curve) {
    console.log("LOG: Définition et création des segments de tunnel...");
    tunnelSegments.length = 0;
    if (!curve || !curve.points || curve.points.length < 4) {
        console.warn("Courbe invalide pour la création de tunnels.");
        return;
    }

    const totalLength = curve.getLength();
    const maxTunnelCount = 1;
    const minSegmentTLength = 1 / 5;
    const maxSegmentTLength = 1 / 3;
    let attempts = 0;
    const startLineSafeZone = 0.02;

    while (tunnelSegments.length < maxTunnelCount && attempts < 30) {
        attempts++;
        const segmentTLength = minSegmentTLength + Math.random() * (maxSegmentTLength - minSegmentTLength);
        const startT = Math.random();
        const endT = (startT + segmentTLength) % 1.0;

        let overlapsStartLine = false;
        if (startT > endT) { // Cas où le tunnel passe par 0/1
            if (startT >= (1.0 - startLineSafeZone) || endT <= startLineSafeZone) {
                overlapsStartLine = true;
            }
        } else { // Cas normal
            if (startT <= startLineSafeZone || endT >= (1.0 - startLineSafeZone)) {
                overlapsStartLine = true;
            }
        }
        if (overlapsStartLine) {
            console.log(`LOG: Tunnel candidate (${startT.toFixed(2)} -> ${endT.toFixed(2)}) rejected (overlaps start line).`);
            continue;
        }

        tunnelSegments.push({ startT, endT, length: segmentTLength * totalLength });
        console.log(`LOG: Tunnel ${tunnelSegments.length} défini: ${startT.toFixed(2)} -> ${endT.toFixed(2)} (Longueur T: ${segmentTLength.toFixed(2)})`);
        break;
    }

    tunnelGroup = new THREE.Group();
    tunnelGroup.name = "TunnelGroup";
    tunnelLights.length = 0;

    tunnelSegments.forEach(segment => {
        const numPointsInSegment = Math.max(10, Math.floor(segment.length / 2));
        const segmentPoints = [];
        let segmentActualLengthT = 0;
        if (segment.startT > segment.endT) {
            segmentActualLengthT = (1.0 - segment.startT) + segment.endT;
        } else {
            segmentActualLengthT = segment.endT - segment.startT;
        }

        for (let i = 0; i <= numPointsInSegment; i++) {
            let t = (segment.startT + (i / numPointsInSegment) * segmentActualLengthT) % 1.0;
            const point = curve.getPointAt(t);
            if (point) {
                point.y = point.y + trackLiftOffset + tunnelHeightOffset;
                segmentPoints.push(point);
            }
        }

        if (segmentPoints.length < 2) return;

        const segmentCurve = new THREE.CatmullRomCurve3(segmentPoints, false);
        const tubularSegments = Math.max(8, Math.floor(segment.length));
        const radialSegments = 12;
        const tubeGeometry = new THREE.TubeGeometry(segmentCurve, tubularSegments, tunnelRadius, radialSegments, false);

        const tunnelMesh = new THREE.Mesh(tubeGeometry, tunnelMaterial);
        tunnelMesh.receiveShadow = true;
        tunnelMesh.castShadow = true;
        tunnelGroup.add(tunnelMesh);

        const lightSpacing = 15;
        const numLights = Math.max(1, Math.floor(segment.length / lightSpacing));
        for (let i = 0; i <= numLights; i++) {
            const lightT = (i / numLights);
            const lightPos = segmentCurve.getPointAt(lightT);
            if (lightPos) {
                const pointLight = new THREE.PointLight(0xffccaa, 0, 15, 1.5);
                pointLight.position.copy(lightPos);
                pointLight.position.y += tunnelRadius * 0.9;
                pointLight.castShadow = false;
                tunnelGroup.add(pointLight);
                tunnelLights.push(pointLight);
            }
        }
    });

    scene.add(tunnelGroup);
    console.log(`LOG: ${tunnelSegments.length} tunnels créés avec ${tunnelLights.length} lumières.`);
}

// --- Fonction createTrackAndPath (Modifiée pour intégrer les tunnels et le relief) ---
const tempCurvePointXZ = new THREE.Vector3();
let curvePointsCache = null; // Cache pour les points de la courbe
export function createTrackAndPath(level = 1) {
    console.log(`LOG: createTrackAndPath - Start (Niveau ${level})`);
    trackGroup = new THREE.Group();
    trackGroup.name = "TrackGroup"; // Nommer pour le raycasting
    scene.add(trackGroup);
    // *** MODIFICATION: Retrait Polygon Offset ***
    const trackMaterial = new THREE.MeshStandardMaterial({
        color: 0xA0A0A0, roughness: 0.4, metalness: 0.1, side: THREE.DoubleSide
        // polygonOffset: true, // <<< SUPPRIMÉ
        // polygonOffsetFactor: -2.0, // <<< SUPPRIMÉ
        // polygonOffsetUnits: -2.0 // <<< SUPPRIMÉ
    });
    const localPathPoints = [];
    const numSegmentsTrack = 400;

    // --- Définition des points des circuits (AVEC RELIEF) ---
    if (level <= lastPredefinedLevel) {
        // --- Niveaux Prédéfinis (Tracés Adoucis) ---
        if (level === 1) { // Rectangle Adouci avec une bosse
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
        } else if (level === 2) { // Ovale simple avec relief
            finishLineZPos = 10.0;
            const radiusX = 50, radiusZ = 70;
            const hillHeight = 5; // Hauteur de la colline sur l'ovale
            for (let i = 0; i <= 16; i++) {
                const angle = (i / 16) * Math.PI * 2;
                // *** AJOUT: Hauteur Y basée sur l'angle (sinus * 2 pour deux bosses) ***
                const y = Math.sin(angle * 2) * hillHeight;
                localPathPoints.push(new THREE.Vector3(Math.cos(angle) * radiusX, y, Math.sin(angle) * radiusZ));
            }
        } else if (level === 3) { // Forme en 8 avec croisement surélevé
            finishLineZPos = 0.0;
            const scale = 50; const height = 6;
            localPathPoints.push(new THREE.Vector3(0, 0, 0));
            localPathPoints.push(new THREE.Vector3(scale * 0.8, height / 2, -scale * 0.5)); // Monte
            localPathPoints.push(new THREE.Vector3(scale * 0.5, height, -scale * 1.2)); // Point haut
            localPathPoints.push(new THREE.Vector3(-scale * 0.5, height, -scale * 1.2)); // Point haut
            localPathPoints.push(new THREE.Vector3(-scale * 0.8, height / 2, -scale * 0.5)); // Descend
            localPathPoints.push(new THREE.Vector3(-scale * 0.8, 0, scale * 0.5)); // Plat
            localPathPoints.push(new THREE.Vector3(-scale * 0.5, 0, scale * 1.2)); // Plat
            localPathPoints.push(new THREE.Vector3(scale * 0.5, 0, scale * 1.2)); // Plat
            localPathPoints.push(new THREE.Vector3(scale * 0.8, 0, scale * 0.5)); // Plat
        } else if (level === 4) { // Forme complexe (reste plat)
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
        } else if (level === 5) { // Autre forme complexe (reste plat)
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
        }
    } else {
        // --- Niveaux Aléatoires (AVEC RELIEF SINUSOIDAL) ---
        console.log("Génération de niveau aléatoire (méthode adoucie + relief)..");
        finishLineZPos = -5.0;
        localPathPoints.push(new THREE.Vector3(0, 0, 0));
        let currentPos = new THREE.Vector3(0, 0, 0);
        let currentDir = new THREE.Vector3(0, 0, -1);
        const numSegments = 12 + Math.floor(Math.random() * 8);
        const minSegmentLength = 45; // Increased min length
        const maxSegmentLength = 90; // Increased max length
        const maxTurnAngle = Math.PI / 6; // Reduced from PI/3.5
        const worldYAxis = new THREE.Vector3(0, 1, 0);
        const hillFrequency = Math.PI * 2; // Reduced frequency for gentler hills
        const hillHeight = 3 + Math.random() * 3;

        let cumulativeDistance = 0;

        for (let i = 0; i < numSegments; i++) {
            let newPos;
            let nextDir;
            let attempts = 0;
            let tooClose;

            do {
                const turnAngle = (Math.random() - 0.5) * 2 * maxTurnAngle;
                const segmentLength = minSegmentLength + Math.random() * (maxSegmentLength - minSegmentLength);
                nextDir = currentDir.clone().applyAxisAngle(worldYAxis, turnAngle).normalize();
                newPos = currentPos.clone().addScaledVector(nextDir, segmentLength);

                tooClose = false;
                // Check for self-intersection, but ignore the most recent points
                for (let j = 0; j < localPathPoints.length - 2; j++) {
                    if (newPos.distanceTo(localPathPoints[j]) < minSegmentLength) {
                        tooClose = true;
                        break;
                    }
                }
                attempts++;
            } while (tooClose && attempts < 20);

            if (tooClose) {
                console.warn("Could not find a non-intersecting path segment. Track may have issues.");
            }
            
            currentDir = nextDir;
            currentPos = newPos;
            
            cumulativeDistance += currentPos.distanceTo(localPathPoints[localPathPoints.length - 1]);
            
            const trackTotalApproxLength = numSegments * ((minSegmentLength + maxSegmentLength) / 2);
            const yVariation = Math.sin((cumulativeDistance / trackTotalApproxLength) * hillFrequency) * hillHeight;
            currentPos.y = yVariation;

            localPathPoints.push(currentPos.clone());
        }
        console.log(`LOG: Niveau aléatoire généré avec ${localPathPoints.length} points et relief (max ${hillHeight.toFixed(1)}m).`);
    }

    // *** AJOUT: Filtrer les points trop proches ***
    const filteredPathPoints = [localPathPoints[0]]; // Start with the first point
    const minDistanceSq = 0.01 * 0.01; // Minimum squared distance threshold
    for (let i = 1; i < localPathPoints.length; i++) {
        if (localPathPoints[i].distanceToSquared(filteredPathPoints[filteredPathPoints.length - 1]) > minDistanceSq) {
            filteredPathPoints.push(localPathPoints[i]);
        } else {
            console.warn(`Filtered out point ${i} due to proximity to previous point.`);
        }
    }
    // Vérifier si le dernier et le premier point sont trop proches (pour les courbes fermées)
    if (filteredPathPoints.length > 1 && localPathPoints[0].distanceToSquared(filteredPathPoints[filteredPathPoints.length - 1]) < minDistanceSq) {
         console.warn("Filtering out last point as it's too close to the first for a closed curve.");
         filteredPathPoints.pop(); // Remove last if too close to first
    }

    if (filteredPathPoints.length < 4) { // CatmullRomCurve3 needs at least 2 points, mais plus pour être utile
        console.error("Not enough unique points to create a valid track curve after filtering!");
        trackCurve = null; // Assurer que trackCurve est null si invalide
        return; // Stop track generation
    }
    // *** FIN AJOUT Filtrage ***


    // Création de la courbe principale et de la géométrie de piste (ruban)
    // *** MODIFICATION: Utiliser filteredPathPoints ***
    if (filteredPathPoints.length > 1) {
        trackCurve = new THREE.CatmullRomCurve3(filteredPathPoints, true, 'catmullrom', 0.6);
        // Prépare le cache pour getPlayerProgressT
        try {
           trackCurve.computeFrenetFrames(200, true); // Nécessaire pour getUtoTmapping
           trackCurve.cacheArcLengths = trackCurve.getLengths(200); // Cache les longueurs
        } catch (e) {
            console.error("Erreur lors du calcul des frames/longueurs de la courbe:", e);
            trackCurve = null; // Invalider la courbe en cas d'erreur
            return;
        }


        // *** APPEL POUR DEFINIR ET CREER LES TUNNELS (maintenant 1 seul max) ***
        createTunnelSegmentsAndGeometry(trackCurve);

        // *** MODIFICATION: Utiliser createTrackGeometry ***
        const trackMesh = createTrackGeometry(trackCurve, numSegmentsTrack, trackWidth, trackMaterial); // Extrusion depth est dans la fonction

        if (trackMesh) {
            trackGroup.add(trackMesh);

            // Ajout de la ligne centrale pointillée (Line2)
            const linePoints = trackCurve.getSpacedPoints(numSegmentsTrack * 2);
            const positions = [];
            // *** Filtrer les points dans les tunnels pour la ligne centrale ***
            for(let i=0; i<linePoints.length; ++i) {
                const p = linePoints[i];
                if (p) {
                    // Trouver le t approximatif pour ce point
                    let t = 0;
                    try {
                        // Utiliser getUtoTmapping si possible (plus précis)
                        if (trackCurve.cacheArcLengths && trackCurve.cacheArcLengths.length > 0) {
                            const pointDist = p.distanceTo(trackCurve.getPoint(0)); // Dist approx from start
                            const totalLen = trackCurve.getLength();
                            if (totalLen > 0) {
                               t = trackCurve.getUtoTmapping(pointDist / totalLen);
                            }
                        } else {
                            t = i / (linePoints.length -1); // Fallback simple
                        }
                    } catch (e) {
                        // console.warn("Erreur dans getUtoTmapping, fallback pour t:", e);
                        t = i / (linePoints.length -1);
                    }


                    if (!isTInTunnel(t)) {
                        // *** AJOUT: Offset Y pour la ligne centrale sur piste extrudée ***
                        positions.push(p.x, p.y + trackLiftOffset + 0.01, p.z); // Placer sur la surface supérieure + petit offset
                    } else {
                        // Si on entre/sort d'un tunnel, on pourrait ajouter le dernier point avant/après
                        // Pour l'instant, on saute juste le point
                    }
                }
            }

            if (positions.length >= 6) { // Besoin d'au moins 2 points pour une ligne
                const lineGeo = new LineGeometry();
                lineGeo.setPositions(positions);

                if (!trackLineMaterial) {
                    trackLineMaterial = new LineMaterial({
                        color: 0xffffff, linewidth: 3.0, dashed: true,
                        dashSize: 1.0, gapSize: 0.8,
                        resolution: new THREE.Vector2(window.innerWidth, window.innerHeight),
                        alphaToCoverage: true,
                    });
                } else {
                    trackLineMaterial.resolution.set(window.innerWidth, window.innerHeight);
                }

                trackCenterLine = new Line2(lineGeo, trackLineMaterial);
                trackCenterLine.computeLineDistances();
                // La ligne centrale doit aussi suivre le relief, pas d'offset Y fixe
                // trackCenterLine.position.y = trackThickness + 0.01; // <<< SUPPRIMÉ
                scene.add(trackCenterLine);
            } else {
                console.warn("Pas assez de positions valides pour créer la ligne centrale (hors tunnels).");
            }
        } else {
            console.error("Échec de la création du mesh de la piste.");
        }

    } else {
         console.error("Impossible de générer la piste, pas assez de points uniques !");
         trackCurve = null; // Assurer que trackCurve est null
    }


    // Création de la ligne d'arrivée (simple plan)
    const finishLineMaterial = new THREE.MeshBasicMaterial({ color: 0xffffff, side: THREE.DoubleSide, map: createCheckerboardTexture(trackWidth, 2, 8, 1) });
    const finishLineWidth = trackWidth;
    const finishLineDepth = 2.0;
    const finishLineGeo = new THREE.PlaneGeometry(finishLineWidth, finishLineDepth);
    finishLineGeo.rotateX(-Math.PI / 2); // Mettre la géométrie à plat sur XZ
    const finishLineMesh = new THREE.Mesh( finishLineGeo, finishLineMaterial );


    // Positionner et orienter la ligne d'arrivée (en utilisant la hauteur de la courbe)
    if (trackCurve) { // Seulement si la courbe est valide
        const finishPoint = trackCurve.getPointAt(0.001);
        const finishTangent = trackCurve.getTangentAt(0.001);
        // *** AJOUT: Offset Y pour la ligne d'arrivée sur piste extrudée ***
        const finishLineYOffset = 0.01; // Sur la surface supérieure + petit offset

        if(finishPoint && finishTangent) { // Vérifier si les points/tangentes sont valides
            finishLineMesh.position.copy(finishPoint);
            finishLineMesh.position.y += trackLiftOffset + finishLineYOffset; // Offset par rapport à la hauteur de la piste SURÉLEVÉE

            const lookAtPos = finishPoint.clone().add(finishTangent);
            lookAtPos.y = finishLineMesh.position.y; // Regarder horizontalement
            finishLineMesh.lookAt(lookAtPos);
        } else {
            console.warn("Impossible d'obtenir le point/tangente de départ de la courbe pour la ligne d'arrivée.");
            finishLineMesh.position.set(0, trackLiftOffset + finishLineYOffset, finishLineZPos); // Utiliser Y=0 + offset comme fallback
        }
        trackGroup.add(finishLineMesh); // Ajouter au groupe piste
    } else {
        // Ne pas ajouter la ligne d'arrivée si la piste n'a pas pu être générée
        console.error("Ligne d'arrivée non créée car trackCurve est invalide.");
    }


     // *** MODIFICATION: Création du sol AVEC RELIEF et MOINS de segments ***
     const groundSize = 600;
     const groundSegments = 30; // <<< RÉDUCTION des segments (était 100)
     const groundGeometry = new THREE.PlaneGeometry(groundSize, groundSize, groundSegments, groundSegments);
     groundGeometry.rotateX(-Math.PI / 2); // Orienter correctement AVANT la déformation

     // Déformer les vertices du sol
     if (trackCurve) {
         const groundPosAttr = groundGeometry.attributes.position;
         const tempGroundVertex = new THREE.Vector3();
         const tempClosestCurvePoint = new THREE.Vector3();
         const falloffDistance = trackWidth * 2; // Distance sur laquelle le relief s'estompe

         // Utiliser le cache de points si disponible
         const pointsToSearch = curvePointsCache || trackCurve.getPoints(100); // Fallback si cache non prêt
         for (let i = 0; i < groundPosAttr.count; i++) {
             tempGroundVertex.fromBufferAttribute(groundPosAttr, i);
             const groundVertexXZ = new THREE.Vector3(tempGroundVertex.x, 0, tempGroundVertex.z);

             // Trouver le point le plus proche sur la courbe (approximation)
             let minDistSq = Infinity;
             let closestT = 0;
             for (let j = 0; j < pointsToSearch.length; j++) {
                 if (!pointsToSearch[j]) continue;
                 tempCurvePointXZ.set(pointsToSearch[j].x, 0, pointsToSearch[j].z);
                 const distSq = groundVertexXZ.distanceToSquared(tempCurvePointXZ);
                 if (distSq < minDistSq) {
                     minDistSq = distSq;
                     // Estimer t basé sur l'index (plus simple que getUtoTmapping ici)
                     closestT = j / (pointsToSearch.length - 1);
                 }
             }

             // Obtenir la hauteur de la piste au point le plus proche
             const trackHeight = trackCurve.getPointAt(closestT, tempClosestCurvePoint).y;

             // Calculer le facteur de lissage (falloff)
             const distToTrack = Math.sqrt(minDistSq);
             let heightFactor = 1.0;
             if (distToTrack > trackWidth / 2) {
                 heightFactor = Math.max(0, 1.0 - (distToTrack - trackWidth / 2) / falloffDistance);
             }

             // Appliquer la hauteur déformée
             groundPosAttr.setY(i, trackHeight * heightFactor);
         }
         groundGeometry.attributes.position.needsUpdate = true;
         groundGeometry.computeVertexNormals(); // Recalculer les normales pour l'éclairage
     } else {
         console.warn("Impossible de déformer le sol car trackCurve est invalide.");
     }

     const groundMaterial = new THREE.MeshStandardMaterial({ color: 0x4CAF50, side: THREE.DoubleSide, roughness: 0.9 });
     groundMesh = new THREE.Mesh(groundGeometry, groundMaterial);
     // groundMesh.rotation.x = -Math.PI / 2; // Rotation déjà appliquée à la géométrie
     // *** MODIFICATION: Retrait de l'abaissement du sol ***
     groundMesh.position.y = 0; // Le sol suit le relief (avec lissage), la piste est surélevée
     groundMesh.receiveShadow = true;
     scene.add(groundMesh);
     // *** FIN MODIFICATION Sol ***

    console.log(`LOG: createTrackAndPath - End. Piste (Niveau ${level}) créée.`);
}

// --- Définition des Checkpoints et de la Ligne d'arrivée ---
export function defineCheckpointsAndFinish(level = 1) {
    console.log(`LOG: defineCheckpointsAndFinish - Start (Niveau ${level})`);
    if (!trackCurve) {
        console.error("TrackCurve non définie, impossible de placer checkpoints/arrivée !");
        return;
    }
    checkpoints.length = 0;
    const numCheckpoints = 4;
    const checkpointDepth = 5;
    const halfTrackWidth = trackWidth / 2 + 1;

    // Créer les checkpoints basés sur le pourcentage de la courbe
    const percentages = [0.20, 0.45, 0.70, 0.90];
    percentages.forEach(p => {
        // *** NE PAS PLACER DE CHECKPOINT DANS UN TUNNEL ***
        if (isTInTunnel(p)) {
            console.log(`LOG: Checkpoint à ${p*100}% sauté car dans un tunnel.`);
            return; // Ne pas créer ce checkpoint
        }

        let center = trackCurve.getPointAt(p);
        let tangent = trackCurve.getTangentAt(p);

        // Vérifier si center et tangent sont valides
        if (!center || !tangent) {
           console.warn(`Impossible d'obtenir point/tangente pour checkpoint à ${p*100}%`);
           return; // Ne pas créer ce checkpoint
        }

        let minX, maxX, minZ, maxZ;

        if (Math.abs(tangent.x) > Math.abs(tangent.z)) {
            minX = center.x - checkpointDepth / 2; maxX = center.x + checkpointDepth / 2;
            minZ = center.z - halfTrackWidth; maxZ = center.z + halfTrackWidth;
        } else {
            minX = center.x - halfTrackWidth; maxX = center.x + halfTrackWidth;
            minZ = center.z - checkpointDepth / 2; maxZ = center.z + checkpointDepth / 2;
        }
        // *** MODIFICATION: Ajuster hauteur Y du centre du checkpoint ***
        center.y += trackLiftOffset;
        checkpoints.push({ minX, maxX, minZ, maxZ, center: center.clone(), passed: false });
    });

    // Définir la zone de la ligne d'arrivée
    const startPointFinish = trackCurve.getPointAt(0.001);
    const startTangentFinish = trackCurve.getTangentAt(0.001);
    const finishDepth = 3;

    if (startPointFinish && startTangentFinish) { // Vérifier validité
       // *** MODIFICATION: Ajuster hauteur Y du centre de la ligne d'arrivée ***
       startPointFinish.y += trackLiftOffset;
        if (Math.abs(startTangentFinish.x) > Math.abs(startTangentFinish.z)) {
            finishLineArea = {
                minX: startPointFinish.x - finishDepth / 2, maxX: startPointFinish.x + finishDepth / 2,
                minZ: startPointFinish.z - halfTrackWidth, maxZ: startPointFinish.z + halfTrackWidth,
                center: startPointFinish.clone() // Stocker le point Y inclus
            };
        } else {
            finishLineArea = {
                minX: startPointFinish.x - halfTrackWidth, maxX: startPointFinish.x + halfTrackWidth,
                minZ: startPointFinish.z - finishDepth / 2, maxZ: startPointFinish.z + finishDepth / 2,
                center: startPointFinish.clone() // Stocker le point Y inclus
            };
        }
    } else {
        console.error("Impossible d'obtenir point/tangente pour la ligne d'arrivée ! Utilisation fallback.");
        // Fallback si la courbe a un problème au début
         finishLineArea = {
            minX: -halfTrackWidth, maxX: halfTrackWidth,
            minZ: finishLineZPos - finishDepth / 2, maxZ: finishLineZPos + finishDepth / 2,
            center: new THREE.Vector3(0, trackLiftOffset, finishLineZPos) // Y=0 + offset en fallback
        };
    }


    console.log(`LOG: defineCheckpointsAndFinish - End (Niveau ${level}). Définis ${checkpoints.length} checkpoints et zone d'arrivée.`);
}