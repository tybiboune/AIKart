import { scene } from './game.js';
import { createCheckerboardTexture, worldYAxis } from './utils.js';
import { wheelWidth, itemBoxSize, itemBoxCollisionRadius, itemBoxRespawnTime, itemBoxGeometry, itemBoxMaterial } from './physics.js';
import { isPositionOnTrack, trackCurve, trackWidth, trackLiftOffset, isTInTunnel, trackGroup, tunnelGroup, groundMesh } from './track.js';
import { kartDimensions, wheelRadius } from './constants.js';

import * as THREE from 'three';

// Shared Materials
export const sceneryObjects = [];
export const itemBoxes = [];
export const clouds = [];
export const airplanes = [];
export const birds = [];
export const cloudShadows = [];
export const wheelMaterial = new THREE.MeshStandardMaterial({ color: 0x222222, roughness: 0.8 });
export const seatMaterial = new THREE.MeshStandardMaterial({ color: 0x444444, roughness: 0.6 });
export const steeringWheelMaterial = new THREE.MeshStandardMaterial({ color: 0x111111, roughness: 0.5 });
export const driverMaterial = new THREE.MeshStandardMaterial({ color: 0xeeeeee, roughness: 0.9 });
export const spoilerMaterial = new THREE.MeshStandardMaterial({ color: 0x333333, roughness: 0.5, metalness: 0.2 });
export const exhaustMaterial = new THREE.MeshStandardMaterial({ color: 0x666666, roughness: 0.3, metalness: 0.5 });

export const treeTrunkMaterial = new THREE.MeshStandardMaterial({ color: 0x8B4513, roughness: 0.9 });
export const leavesMaterialCone = new THREE.MeshStandardMaterial({ color: 0x228B22, roughness: 0.8 });
export const leavesMaterialSphere = new THREE.MeshStandardMaterial({ color: 0x3CB371, roughness: 0.8 });
export const houseWallMaterial = new THREE.MeshStandardMaterial({ color: 0xD2B48C, roughness: 0.8 });
export const houseRoofMaterial = new THREE.MeshStandardMaterial({ color: 0xA52A2A, roughness: 0.7 });
export const rockMaterial = new THREE.MeshStandardMaterial({ color: 0x808080, roughness: 0.9 });

// Scenery Parameters
export const numTreesIndividual = 30;
export const numHousesIndividual = 5;
export const numRocksIndividual = 40;
export const numClusters = 8;
export const sceneryPlacementMargin = 5.0;
export const sceneryRandomSpread = 25.0;

// Sky and Environment Parameters
export const numClouds = 25;
export const cloudBaseY = 40;
export const skySpread = 300;
export const cloudDriftSpeed = 2.0;
export const numAirplanes = 2;
export const airplaneBaseY = 60;
export const airplaneSpeed = 30.0;
export const numBirds = 15;
export const birdAltitude = 50;
export const birdSpread = 250;
export const birdFlockRadius = 20;
export const birdFlapSpeed = 15;
export const flapAmplitude = 0.15;
export const birdFlockSpeed = 15;
export let birdGeometry = null;
export let flockCurrentCornerIndex = 0;
export let flockTargetCornerIndex = 0;
export let flockProgress = 0.0;
export const flockSpawnCorners = [];
export const numCloudShadows = 15;
export const cloudShadowSize = 25;
export const cloudShadowAltitude = 0.02;
export const cloudShadowBounds = 350;
export const cloudShadowDriftSpeed = 2.5;
export const cloudShadowOpacity = 0.35;
export let fakeShadowGeometry = null;
export let fakeShadowMaterial = null;

export function initializeSceneryGlobals() {
    const shadowRadius = Math.max(kartDimensions.width, kartDimensions.depth) * 0.7;
    fakeShadowGeometry = new THREE.CircleGeometry(shadowRadius, 32);

    const textureLoader = new THREE.TextureLoader();
    const shadowTexture = textureLoader.load('src/shadow.png'); // URL of a blurry circle image

    fakeShadowMaterial = new THREE.MeshBasicMaterial({
        map: shadowTexture,
        transparent: true,
        blending: THREE.NormalBlending,
        depthWrite: false,
    });
}
export const fakeShadowYOffset = 0.01;

// Boost parameters (from game.js)
export const boostDuration = 3.0;
export const maxBoostSpeed = 40.0;
export const boostSpeedAddition = 15.0;

// --- Create Advanced Kart ---
export function createAdvancedKart(color) {
    const kartGroup = new THREE.Group();
    const kartColorMaterial = new THREE.MeshStandardMaterial({
        color: color,
        roughness: 0.5,
        metalness: 0.1
    });

    // --- Corps du Kart (identique) ---
    const chassisWidth = kartDimensions.width;
    const chassisHeight = kartDimensions.height;
    const chassisDepth = 1.8;
    const noseLength = (kartDimensions.depth - chassisDepth) / 2 + 0.1;
    const engineLength = (kartDimensions.depth - chassisDepth) / 2 - 0.1;

    const chassisGeo = new THREE.BoxGeometry(chassisWidth, chassisHeight, chassisDepth);
    const chassisMesh = new THREE.Mesh(chassisGeo, kartColorMaterial);
    chassisMesh.position.set(0, chassisHeight / 2, 0);
    chassisMesh.castShadow = true;
    kartGroup.add(chassisMesh);

    const noseHeight = chassisHeight * 0.5;
    const noseWidth = chassisWidth * 0.9;
    const noseGeo = new THREE.BoxGeometry(noseWidth, noseHeight, noseLength);
    const noseMesh = new THREE.Mesh(noseGeo, kartColorMaterial);
    noseMesh.position.set(0, noseHeight / 2, chassisDepth / 2 + noseLength / 2);
    noseMesh.castShadow = true;
    kartGroup.add(noseMesh);

    const engineHeight = chassisHeight * 1.5;
    const engineWidth = chassisWidth * 0.8;
    const engineGeo = new THREE.BoxGeometry(engineWidth, engineHeight, engineLength);
    const engineMesh = new THREE.Mesh(engineGeo, kartColorMaterial);
    engineMesh.position.set(0, engineHeight / 2, -chassisDepth / 2 - engineLength / 2);
    engineMesh.castShadow = true;
    kartGroup.add(engineMesh);

     // --- Roues (identique) ---
     const wheelGeometry = new THREE.CylinderGeometry(wheelRadius, wheelRadius, wheelWidth, 24);
     wheelGeometry.rotateZ(Math.PI / 2);
     const wheelOffsetZ_Front = noseMesh.position.z - noseLength/2 + wheelRadius*0.8;
     const wheelOffsetZ_Rear = engineMesh.position.z + engineLength/2 - wheelRadius*0.8;
     const wheelOffsetX = chassisWidth / 2 + wheelWidth / 2 + 0.1;

     const wheelFL = new THREE.Mesh(wheelGeometry, wheelMaterial);
     wheelFL.position.set(-wheelOffsetX, wheelRadius, wheelOffsetZ_Front);
     wheelFL.castShadow = true;
     kartGroup.add(wheelFL);
     const wheelFR = new THREE.Mesh(wheelGeometry, wheelMaterial);
     wheelFR.position.set(wheelOffsetX, wheelRadius, wheelOffsetZ_Front);
     wheelFR.castShadow = true;
     kartGroup.add(wheelFR);
     const wheelRL = new THREE.Mesh(wheelGeometry, wheelMaterial);
     wheelRL.position.set(-wheelOffsetX, wheelRadius, wheelOffsetZ_Rear);
     wheelRL.castShadow = true;
     kartGroup.add(wheelRL);
     const wheelRR = new THREE.Mesh(wheelGeometry, wheelMaterial);
     wheelRR.position.set(wheelOffsetX, wheelRadius, wheelOffsetZ_Rear);
     wheelRR.castShadow = true;
     kartGroup.add(wheelRR);

     // Stocker références roues avant dans userData
     kartGroup.userData.wheelFL = wheelFL;
     kartGroup.userData.wheelFR = wheelFR;

    // --- Siège, Volant, Pilote, Spoiler, Echappements (identique) ---
    const seatWidth = chassisWidth * 0.5;
    const seatHeight = chassisHeight * 1.2;
    const seatDepth = chassisDepth * 0.3;
    const seatGeo = new THREE.BoxGeometry(seatWidth, seatHeight, seatDepth);
    const seatMesh = new THREE.Mesh(seatGeo, seatMaterial);
    seatMesh.position.set(0, chassisHeight + seatHeight / 2, 0 - chassisDepth * 0.1);
    seatMesh.castShadow = true;
    kartGroup.add(seatMesh);

    const steeringColumnRadius = 0.05;
    const steeringColumnHeight = chassisHeight * 1.5;
    const steeringWheelRadius = 0.25;
    const steeringWheelTubeRadius = 0.04;
    const columnGeometry = new THREE.CylinderGeometry(steeringColumnRadius, steeringColumnRadius, steeringColumnHeight, 8);
    const columnMesh = new THREE.Mesh(columnGeometry, steeringWheelMaterial);
    const steeringColumnAngle = -Math.PI / 6;
    columnMesh.position.set(0, chassisHeight + steeringColumnHeight * 0.3, 0 + chassisDepth * 0.25);
    columnMesh.rotation.x = steeringColumnAngle;
    columnMesh.castShadow = true;
    kartGroup.add(columnMesh);
    const wheelRingGeometry = new THREE.TorusGeometry(steeringWheelRadius, steeringWheelTubeRadius, 8, 24);
    const wheelRingMesh = new THREE.Mesh(wheelRingGeometry, steeringWheelMaterial);
    wheelRingMesh.position.set( columnMesh.position.x, columnMesh.position.y + (steeringColumnHeight / 2) * Math.cos(steeringColumnAngle), columnMesh.position.z + (steeringColumnHeight / 2) * Math.sin(steeringColumnAngle) );
    wheelRingMesh.rotation.x = steeringColumnAngle + Math.PI / 2;
    wheelRingMesh.castShadow = true;
    kartGroup.add(wheelRingMesh);

     const driverRadius = seatWidth * 0.3;
     const driverHeight = chassisHeight * 2.5;
     const driverGeo = new THREE.CapsuleGeometry(driverRadius, driverHeight - 2 * driverRadius, 4, 8);
     const driverMesh = new THREE.Mesh(driverGeo, driverMaterial);
     driverMesh.position.set(0, chassisHeight + (driverHeight / 2) * 0.8 , seatMesh.position.z + seatDepth * 0.1);
     driverMesh.castShadow = true;
     kartGroup.add(driverMesh);

     const spoilerPlaneHeight = chassisHeight * 0.1;
     const spoilerWidth = chassisWidth * 1.1;
     const spoilerDepth = 0.15;
     const supportHeight = engineHeight * 0.7;
     const supportRadius = 0.05;

     const spoilerGeo = new THREE.BoxGeometry(spoilerWidth, spoilerPlaneHeight, spoilerDepth);
     const spoilerMesh = new THREE.Mesh(spoilerGeo, spoilerMaterial);
     spoilerMesh.position.set(0, engineMesh.position.y + engineHeight / 2 + supportHeight - spoilerPlaneHeight / 2, engineMesh.position.z - engineLength * 0.3);
     spoilerMesh.rotation.x = 0;
     spoilerMesh.castShadow = true;
     kartGroup.add(spoilerMesh);

     const supportGeo = new THREE.CylinderGeometry(supportRadius, supportRadius, supportHeight, 8);
     const supportLeft = new THREE.Mesh(supportGeo, spoilerMaterial);
     supportLeft.position.set(-spoilerWidth * 0.3, engineMesh.position.y + engineHeight / 2 + supportHeight / 2, spoilerMesh.position.z);
     supportLeft.castShadow = true;
     kartGroup.add(supportLeft);
     const supportRight = new THREE.Mesh(supportGeo, spoilerMaterial);
     supportRight.position.set(spoilerWidth * 0.3, engineMesh.position.y + engineHeight / 2 + supportHeight / 2, spoilerMesh.position.z);
     supportRight.castShadow = true;
     kartGroup.add(supportRight);

     const exhaustRadius = 0.1;
     const exhaustLength = 0.6;
     const exhaustGeo = new THREE.CylinderGeometry(exhaustRadius, exhaustRadius * 0.9, exhaustLength, 8);
     exhaustGeo.rotateX(Math.PI / 2);

     const exhaustY = engineMesh.position.y + engineHeight * 0.2;
     const exhaustZ = engineMesh.position.z - engineLength / 2 - exhaustLength / 2 + 0.1;

     const exhaustLeft = new THREE.Mesh(exhaustGeo, exhaustMaterial);
     exhaustLeft.position.set(-engineWidth * 0.3, exhaustY, exhaustZ);
     exhaustLeft.castShadow = true;
     kartGroup.add(exhaustLeft);

     const exhaustRight = new THREE.Mesh(exhaustGeo, exhaustMaterial);
     exhaustRight.position.set(engineWidth * 0.3, exhaustY, exhaustZ);
     exhaustRight.castShadow = true;
     kartGroup.add(exhaustRight);

    // --- Lumières (identique) ---
    const headlightIntensity = 167;
    const headlightDistance = 50;
    const headlightAngle = Math.PI / 6;
    const headlightPenumbra = 0.4;
    const headlightY = chassisHeight * 0.8;
    const headlightZ = noseMesh.position.z + noseLength / 2 + 0.1;
    const headlightX = chassisWidth * 0.3;

    const headlightL = new THREE.SpotLight(0xffffe0, 0, headlightDistance, headlightAngle, headlightPenumbra, 1.5);
    headlightL.position.set(-headlightX, headlightY, headlightZ);
    headlightL.castShadow = false;
    kartGroup.add(headlightL);
    kartGroup.add(headlightL.target);
    headlightL.target.position.set(-headlightX, headlightY, headlightZ + 10);

    const headlightR = new THREE.SpotLight(0xffffe0, 0, headlightDistance, headlightAngle, headlightPenumbra, 1.5);
    headlightR.position.set(headlightX, headlightY, headlightZ);
    headlightR.castShadow = false;
    kartGroup.add(headlightR);
    kartGroup.add(headlightR.target);
    headlightR.target.position.set(headlightX, headlightY, headlightZ + 10);

    const taillightIntensity = 20;
    const taillightDistance = 5;
    const taillightY = chassisHeight * 0.7;
    const taillightZ = -chassisDepth / 2 - 0.1;
    const taillightX = chassisWidth * 0.3;

    const taillightL = new THREE.PointLight(0xff0000, 0, taillightDistance, 2);
    taillightL.position.set(-taillightX, taillightY, taillightZ);
    kartGroup.add(taillightL);

    const taillightR = new THREE.PointLight(0xff0000, 0, taillightDistance, 2);
    taillightR.position.set(taillightX, taillightY, taillightZ);
    kartGroup.add(taillightR);

    kartGroup.userData.headlights = [headlightL, headlightR];
    kartGroup.userData.taillights = [taillightL, taillightR];
    kartGroup.userData.headlightIntensity = headlightIntensity;
    kartGroup.userData.taillightIntensity = taillightIntensity;

    // --- Fausse Ombre (Mesh avec Vertex Colors) ---
    // *** MODIFICATION: Utiliser le Mesh avec vertex colors ***
    if (!fakeShadowGeometry) { // Initialize fakeShadowGeometry and Material once
        const shadowRadius = Math.max(kartDimensions.width, kartDimensions.depth) * 0.7;
        fakeShadowGeometry = new THREE.CircleGeometry(shadowRadius, 32); // Garder CircleGeometry

        // Définir l'alpha pour le dégradé (0.5 au centre, 0 au bord)
        // setCircleVertexColors(fakeShadowGeometry, 0.5, 0.0); // <<< Utiliser la fonction modifiée

        // Créer le matériau en utilisant les vertex colors pour l'alpha
        fakeShadowMaterial = new THREE.MeshBasicMaterial({
             color: 0x000000, // <<< Couleur de base noire
             transparent: true,
             blending: THREE.NormalBlending,
             depthWrite: false,
             // depthTest: false // Optionnel: peut aider si z-fighting
        });
    }

    if (fakeShadowGeometry && fakeShadowMaterial) { // Utiliser la géométrie et le matériau globaux
        const fakeShadowMesh = new THREE.Mesh(fakeShadowGeometry, fakeShadowMaterial);
        fakeShadowMesh.rotation.x = -Math.PI / 2; // <<< Rotation pour aplatir le disque
        fakeShadowMesh.position.y = fakeShadowYOffset;
        fakeShadowMesh.renderOrder = -1; // Essayer de rendre avant le sol
        scene.add(fakeShadowMesh); // Ajouter directement à la scène
        kartGroup.userData.fakeShadow = fakeShadowMesh; // Stocker la référence au mesh
    } else {
        console.warn("LOG: fakeShadowGeometry ou fakeShadowMaterial non prêt lors de la création du kart.");
    }
    // *** FIN MODIFICATION ***

    // *** AJOUT: AxesHelper pour le débogage de l'orientation ***
    const axesHelper = new THREE.AxesHelper(5); // Taille des axes (ajuster si besoin)
    axesHelper.position.y = chassisHeight; // Positionner un peu au-dessus du châssis
    // *** MODIFICATION: Rendre les axes toujours visibles ***
    axesHelper.material.depthTest = false; // Désactiver le test de profondeur
    axesHelper.renderOrder = 999; // Assurer qu'il est rendu en dernier (par-dessus tout)
    // *** FIN MODIFICATION ***
    kartGroup.add(axesHelper);
    // *** FIN AJOUT ***

    return kartGroup;
}


// --- Création Décor (Arbres, Maisons, Rochers) ---
export function createConeTree(position) { const treeGroup = new THREE.Group(); const trunkHeight = 1.5 + Math.random() * 1.5; const trunkRadius = 0.2 + Math.random() * 0.15; const leavesHeight = 2.0 + Math.random() * 2.0; const leavesRadius = 0.8 + Math.random() * 0.6; const trunkGeometry = new THREE.CylinderGeometry(trunkRadius * 0.7, trunkRadius, trunkHeight, 8); const trunkMesh = new THREE.Mesh(trunkGeometry, treeTrunkMaterial); trunkMesh.position.y = trunkHeight / 2; trunkMesh.castShadow = true; treeGroup.add(trunkMesh); const leavesGeometry = new THREE.ConeGeometry(leavesRadius, leavesHeight, 8); const leavesMesh = new THREE.Mesh(leavesGeometry, leavesMaterialCone); leavesMesh.position.y = trunkHeight + leavesHeight / 2; leavesMesh.castShadow = true; treeGroup.add(leavesMesh); treeGroup.position.copy(position); scene.add(treeGroup); sceneryObjects.push({ mesh: treeGroup, radius: leavesRadius }); }
export function createSphereTree(position) { const treeGroup = new THREE.Group(); const trunkHeight = 1.2 + Math.random() * 1.2; const trunkRadius = 0.25 + Math.random() * 0.15; const leavesRadius = 1.0 + Math.random() * 0.8; const trunkGeometry = new THREE.CylinderGeometry(trunkRadius * 0.8, trunkRadius, trunkHeight, 8); const trunkMesh = new THREE.Mesh(trunkGeometry, treeTrunkMaterial); trunkMesh.position.y = trunkHeight / 2; trunkMesh.castShadow = true; treeGroup.add(trunkMesh); const leavesGeometry = new THREE.SphereGeometry(leavesRadius, 16, 12); const leavesMesh = new THREE.Mesh(leavesGeometry, leavesMaterialSphere); leavesMesh.position.y = trunkHeight + leavesRadius * 0.8; leavesMesh.castShadow = true; treeGroup.add(leavesMesh); treeGroup.position.copy(position); scene.add(treeGroup); sceneryObjects.push({ mesh: treeGroup, radius: leavesRadius }); }
export function createHouse(position) { const houseGroup = new THREE.Group(); const width = 2.5 + Math.random() * 3; const height = 1.8 + Math.random() * 1.2; const depth = 2.5 + Math.random() * 3; const wallGeometry = new THREE.BoxGeometry(width, height, depth); const wallMesh = new THREE.Mesh(wallGeometry, houseWallMaterial); wallMesh.position.y = height / 2; wallMesh.castShadow = true; houseGroup.add(wallMesh); const roofHeight = height * (0.5 + Math.random() * 0.3); const roofGeometry = new THREE.ConeGeometry(Math.max(width, depth) * 0.7, roofHeight, 4); const roofMesh = new THREE.Mesh(roofGeometry, houseRoofMaterial); roofMesh.position.y = height + roofHeight / 2; roofMesh.rotation.y = Math.random() * Math.PI; roofMesh.castShadow = true; houseGroup.add(roofMesh); houseGroup.position.copy(position); scene.add(houseGroup); const radius = Math.max(width, depth) / 2 * 1.1; sceneryObjects.push({ mesh: houseGroup, radius: radius }); }
export function createRock(position) { const rockRadius = 0.8 + Math.random() * 1.2; const detail = Math.random() < 0.5 ? 0 : 1; const rockGeometry = new THREE.IcosahedronGeometry(rockRadius, detail); const posAttr = rockGeometry.attributes.position; for (let i = 0; i < posAttr.count; i++) { const vertex = new THREE.Vector3().fromBufferAttribute(posAttr, i); vertex.multiplyScalar(1.0 + (Math.random() - 0.5) * 0.3); posAttr.setXYZ(i, vertex.x, vertex.y, vertex.z); } rockGeometry.computeVertexNormals(); const rockMesh = new THREE.Mesh(rockGeometry, rockMaterial); rockMesh.position.copy(position); rockMesh.position.y += rockRadius * 0.5; rockMesh.rotation.set(Math.random() * Math.PI, Math.random() * Math.PI, Math.random() * Math.PI); rockMesh.castShadow = true; scene.add(rockMesh); sceneryObjects.push({ mesh: rockMesh, radius: rockRadius }); }

export function createSceneryCluster(clusterType, centerPosition, count, radius) {
    console.log(`LOG: Création cluster ${clusterType} à ${centerPosition.x.toFixed(1)},${centerPosition.z.toFixed(1)}`);
    const clusterCheckWidth = trackWidth + 2.0; // Petite marge pour les éléments du cluster

    for (let i = 0; i < count; i++) {
        const angle = Math.random() * Math.PI * 2;
        const dist = Math.random() * radius;
        const offsetX = Math.cos(angle) * dist;
        const offsetZ = Math.sin(angle) * dist;
        const itemPos = centerPosition.clone().add(new THREE.Vector3(offsetX, 0, offsetZ));

        // *** Vérifier si l'élément individuel n'est pas sur la piste OU DANS UN TUNNEL ***
        let t = 0; // Approximation T
        if (trackCurve) {
           try {
               const pointDist = itemPos.distanceTo(trackCurve.getPoint(0));
               const totalLen = trackCurve.getLength();
               if (trackCurve.cacheArcLengths && trackCurve.cacheArcLengths.length > 0 && totalLen > 0) {
                    t = trackCurve.getUtoTmapping(pointDist / totalLen);
               }
           } catch(e) { console.warn("Erreur getUtoTmapping dans createSceneryCluster"); }
        }

        if (!isPositionOnTrack(itemPos, trackCurve, clusterCheckWidth) && !isTInTunnel(t)) {
            // *** AJOUT: Ajuster la hauteur Y du décor ***
            const groundHeight = trackCurve ? trackCurve.getPointAt(t).y : 0;
            itemPos.y = groundHeight + trackLiftOffset; // Placer au niveau de la piste SURÉLEVÉE

            if (clusterType === 'trees' || (clusterType === 'mixed' && Math.random() < 0.7)) {
                if (Math.random() < 0.6) createConeTree(itemPos);
                else createSphereTree(itemPos);
            } else if (clusterType === 'rocks' || clusterType === 'mixed') {
                createRock(itemPos);
            }
        }
    }
}


export function createScenery(level = 1) {
    console.log(`LOG: Création du décor (Niveau ${level})...`);
    if (!trackCurve || !groundMesh) { console.warn("LOG: trackCurve ou groundMesh non prêt pour créer le décor."); return; }
    // const groundY = 0; // <<< SUPPRIMÉ: La hauteur dépendra de la piste
    let difficultyFactor = 1.0;
    if (level > 5) { // lastPredefinedLevel
        difficultyFactor = 1.0 + (level - (5 + 1)) * 0.05;
    }
    // *** Utilisation des constantes pour éléments individuels ***
    const treeCount = Math.round(numTreesIndividual * difficultyFactor);
    const houseCount = Math.round(numHousesIndividual * difficultyFactor);
    const rockCount = Math.round(numRocksIndividual * difficultyFactor);

    const tempPos = new THREE.Vector3();
    const tempTangent = new THREE.Vector3();
    const tempOffset = new THREE.Vector3();
    const maxPlacementRetries = 15;

    // Placer Arbres Individuels
    let placedTrees = 0;
    for (let i = 0; i < treeCount; i++) {
        let positionFound = false;
        for(let retry = 0; retry < maxPlacementRetries; retry++) {
            const t = Math.random(); // Choisir un t aléatoire

            // *** VERIFIER SI t EST DANS UN TUNNEL AVANT DE CONTINUER ***
            if (isTInTunnel(t)) {
                continue; // Essayer un autre t
            }

            trackCurve.getPointAt(t, tempPos);
            trackCurve.getTangentAt(t, tempTangent);

            // Vérifier validité avant d'utiliser
            if (!tempPos || !tempTangent) {
                // console.warn(`Point/tangente invalide à t=${t} lors du placement d'arbre ind.`);
                continue; // Essayer un autre t
            }
            const groundY = tempPos.y + trackLiftOffset; // *** Récupérer la hauteur Y de la piste SURÉLEVÉE ***

            const side = Math.random() < 0.5 ? -1 : 1;
            const distance = trackWidth / 2 + sceneryPlacementMargin + Math.random() * sceneryRandomSpread;
            tempOffset.copy(worldYAxis).cross(tempTangent).normalize().multiplyScalar(distance * side);
            tempPos.add(tempOffset);
            tempPos.y = groundY; // *** Mettre au niveau de la piste SURÉLEVÉE ***

            // Vérifier si la position finale n'est pas sur la piste (redondant si on a déjà vérifié t?)
            // La vérification isPositionOnTrack reste utile si l'offset ramène sur la piste
            if (!isPositionOnTrack(tempPos, trackCurve, trackWidth + sceneryPlacementMargin * 1.5)) {
                if (Math.random() < 0.6) { createConeTree(tempPos); }
                else { createSphereTree(tempPos); }
                positionFound = true;
                placedTrees++;
                break; // Sortir de la boucle retry
            }
        }
        // if (!positionFound) console.warn(`LOG: Impossible de placer un arbre ind. ${i+1}/${treeCount} après ${maxPlacementRetries} essais.`);
    }

    // Placer Maisons Individuelles (logique similaire)
    let placedHouses = 0;
     for (let i = 0; i < houseCount; i++) {
        let positionFound = false;
        for(let retry = 0; retry < maxPlacementRetries; retry++) {
            const t = Math.random();
            if (isTInTunnel(t)) continue; // Éviter tunnels

            trackCurve.getPointAt(t, tempPos);
            trackCurve.getTangentAt(t, tempTangent);

            if (!tempPos || !tempTangent) continue;
            const groundY = tempPos.y + trackLiftOffset; // *** Récupérer la hauteur Y de la piste SURÉLEVÉE ***

            const side = Math.random() < 0.5 ? -1 : 1;
            const distance = trackWidth / 2 + sceneryPlacementMargin + 5 + Math.random() * sceneryRandomSpread;
            tempOffset.copy(worldYAxis).cross(tempTangent).normalize().multiplyScalar(distance * side);
            tempPos.add(tempOffset);
            tempPos.y = groundY; // *** Mettre au niveau de la piste SURÉLEVÉE ***
            if (!isPositionOnTrack(tempPos, trackCurve, trackWidth + sceneryPlacementMargin * 1.5)) {
                createHouse(tempPos);
                positionFound = true;
                placedHouses++;
                break;
            }
        }
        // if (!positionFound) console.warn(`LOG: Impossible de placer une maison ind. ${i+1}/${houseCount} après ${maxPlacementRetries} essais.`);
    }

    // Placer Rochers Individuels (logique similaire)
    let placedRocks = 0;
     for (let i = 0; i < rockCount; i++) {
        let positionFound = false;
        for(let retry = 0; retry < maxPlacementRetries; retry++) {
            const t = Math.random();
            if (isTInTunnel(t)) continue; // Éviter tunnels

            trackCurve.getPointAt(t, tempPos);
            trackCurve.getTangentAt(t, tempTangent);

             if (!tempPos || !tempTangent) continue;
             const groundY = tempPos.y + trackLiftOffset; // *** Récupérer la hauteur Y de la piste SURÉLEVÉE ***

            const side = Math.random() < 0.5 ? -1 : 1;
            const distance = trackWidth / 2 + sceneryPlacementMargin * 0.5 + Math.random() * sceneryRandomSpread * 0.8;
            tempOffset.copy(worldYAxis).cross(tempTangent).normalize().multiplyScalar(distance * side);
            tempPos.add(tempOffset);
            tempPos.y = groundY; // *** Mettre au niveau de la piste SURÉLEVÉE ***
            if (!isPositionOnTrack(tempPos, trackCurve, trackWidth + sceneryPlacementMargin * 1.5)) {
                createRock(tempPos);
                positionFound = true;
                placedRocks++;
                break;
            }
        }
        // if (!positionFound) console.warn(`LOG: Impossible de placer un rocher ind. ${i+1}/${rockCount} après ${maxPlacementRetries} essais.`);
    }

    // *** Ajout des Clusters (logique similaire pour le centre) ***
    const clusterCheckMargin = 20; // Marge large pour le centre du cluster
    const clusterCheckWidth = trackWidth + clusterCheckMargin * 2;
    let placedClusters = 0;
    for (let i = 0; i < numClusters; i++) {
        let clusterCenterFound = false;
        for (let retry = 0; retry < maxPlacementRetries; retry++) {
            const t = Math.random();
            // *** VERIFIER SI t EST DANS UN TUNNEL POUR LE CENTRE DU CLUSTER ***
            if (isTInTunnel(t)) {
                continue; // Essayer un autre t pour le centre
            }

            trackCurve.getPointAt(t, tempPos);
            trackCurve.getTangentAt(t, tempTangent);

             if (!tempPos || !tempTangent) continue;
             const groundY = tempPos.y + trackLiftOffset; // *** Récupérer la hauteur Y de la piste SURÉLEVÉE ***

            const side = Math.random() < 0.5 ? -1 : 1;
            const distance = trackWidth / 2 + sceneryPlacementMargin * 2 + Math.random() * sceneryRandomSpread * 1.5;
            tempOffset.copy(worldYAxis).cross(tempTangent).normalize().multiplyScalar(distance * side);
            tempPos.add(tempOffset); // tempPos est maintenant le centre potentiel du cluster
            tempPos.y = groundY; // *** Mettre au niveau de la piste SURÉLEVÉE ***

            // Vérifier si le CENTRE du cluster est bien hors piste ET hors tunnel
            if (!isPositionOnTrack(tempPos, trackCurve, clusterCheckWidth) /* && !isTInTunnel(t) déjà vérifié */) {
                const clusterType = Math.random() < 0.5 ? 'trees' : (Math.random() < 0.8 ? 'rocks' : 'mixed');
                const clusterCount = 5 + Math.floor(Math.random() * 10); // 5-14 éléments
                const clusterRadius = 8 + Math.random() * 12; // Rayon 8-20
                createSceneryCluster(clusterType, tempPos, clusterCount, clusterRadius); // Place les éléments du cluster (qui vérifient aussi tunnel/piste)
                clusterCenterFound = true;
                placedClusters++;
                break;
            }
        }
         // if (!clusterCenterFound) console.warn(`LOG: Impossible de placer un centre de cluster ${i+1}/${numClusters} après ${maxPlacementRetries} essais.`);
    }


    console.log(`LOG: Décor créé (${placedTrees} arbres ind., ${placedHouses} maisons ind., ${placedRocks} rochers ind., ${placedClusters} clusters). ${sceneryObjects.length} objets stockés.`);
}

// --- Création Boîtes Objets ---
export function createItemBoxes(level = 1) {
    console.log(`LOG: Création des boîtes à objets (Niveau ${level})...`);
    if (!trackCurve) { console.warn("LOG: trackCurve non prête pour créer les boîtes objets."); return; }

    itemBoxes.forEach(box => { if (box.mesh) scene.remove(box.mesh); }); // Nettoyer anciennes boîtes
    itemBoxes.length = 0;
    // itemBoxPositions.length = 0; // Vider aussi les positions

    const numBoxes = 10; // Nombre fixe pour l'instant
    const boxPlacementInterval = 1.0 / numBoxes;
    const tempTangent = new THREE.Vector3();
    const tempOffset = new THREE.Vector3();
    const tempPos = new THREE.Vector3();

    for (let i = 0; i < numBoxes; i++) {
        const t = (i * boxPlacementInterval + Math.random() * boxPlacementInterval * 0.5) % 1.0; // Répartir + aléa

        // *** Les boîtes PEUVENT apparaître dans les tunnels, donc pas de vérification isTInTunnel ici ***

        trackCurve.getPointAt(t, tempPos);
        trackCurve.getTangentAt(t, tempTangent);

        if (!tempPos || !tempTangent) {
            // console.warn(`Point/tangente invalide à t=${t} lors du placement de boîte objet.`);
            continue; // Sauter cette boîte
        }
        const groundY = tempPos.y + trackLiftOffset; // *** Récupérer la hauteur Y de la piste SURÉLEVÉE ***

        // Décalage latéral aléatoire sur la piste
        tempOffset.copy(worldYAxis).cross(tempTangent).normalize().multiplyScalar((Math.random() - 0.5) * trackWidth * 0.7);
        tempPos.add(tempOffset);
        // *** AJOUT: Ajuster Y pour la boîte sur piste extrudée ***
        tempPos.y = groundY + itemBoxSize * 0.5 + 0.1; // Placer par rapport à la SURFACE de la piste + offset

        // itemBoxPositions.push(tempPos.clone()); // Stocker la position calculée

        const itemBoxMesh = new THREE.Mesh(itemBoxGeometry, itemBoxMaterial); // Utilise géométrie/matériau globaux
        itemBoxMesh.position.copy(tempPos);
        itemBoxMesh.castShadow = true;
        scene.add(itemBoxMesh);
        itemBoxes.push({ mesh: itemBoxMesh, visible: true, respawnTimer: 0 });
    }
    console.log(`LOG: ${itemBoxes.length} boîtes créées.`);
}

// --- Fonctions pour créer le ciel ---
const cloudMaterial = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.9, transparent: true, opacity: 0.85 });
export function createCloud() { const cloudGroup = new THREE.Group(); const numPuffs = 4 + Math.floor(Math.random() * 5); for (let i = 0; i < numPuffs; i++) { const puffRadius = 5 + Math.random() * 6; const puffGeometry = new THREE.SphereGeometry(puffRadius, 8, 6); const puffMesh = new THREE.Mesh(puffGeometry, cloudMaterial); puffMesh.position.set( (Math.random() - 0.5) * puffRadius * 1.8, (Math.random() - 0.5) * puffRadius * 0.6, (Math.random() - 0.5) * puffRadius * 1.5 ); puffMesh.rotation.set(Math.random() * Math.PI, Math.random() * Math.PI, Math.random() * Math.PI); puffMesh.scale.setScalar(1.0 + Math.random() * 0.5); puffMesh.castShadow = false; puffMesh.receiveShadow = false; cloudGroup.add(puffMesh); } return cloudGroup; }
export function createAirplane() { const airplaneGroup = new THREE.Group(); const bodyMaterial = new THREE.MeshStandardMaterial({ color: 0xcccccc, roughness: 0.4, metalness: 0.2 }); const wingMaterial = new THREE.MeshStandardMaterial({ color: 0xaaaaaa, roughness: 0.5, metalness: 0.1 }); const bodyLength = 12; const bodyRadius = 1; const bodyGeom = new THREE.CylinderGeometry(bodyRadius*0.8, bodyRadius, bodyLength, 8); bodyGeom.rotateX(Math.PI / 2); const bodyMesh = new THREE.Mesh(bodyGeom, bodyMaterial); airplaneGroup.add(bodyMesh); const wingLength = 14; const wingWidth = 2.5; const wingThickness = 0.3; const wingGeom = new THREE.BoxGeometry(wingWidth, wingThickness, wingLength); const wingLeft = new THREE.Mesh(wingGeom, wingMaterial); wingLeft.position.set(-(wingWidth/2 + bodyRadius*0.5), 0, 0); airplaneGroup.add(wingLeft); const wingRight = new THREE.Mesh(wingGeom, wingMaterial); wingRight.position.set( (wingWidth/2 + bodyRadius*0.5), 0, 0); airplaneGroup.add(wingRight); const tailHeight = 2.5; const tailLength = 2; const tailThickness = 0.2; const tailGeom = new THREE.BoxGeometry(tailThickness, tailHeight, tailLength); const tailMesh = new THREE.Mesh(tailGeom, wingMaterial); tailMesh.position.set(0, tailHeight/2, -bodyLength/2 + tailLength/2); airplaneGroup.add(tailMesh); airplaneGroup.traverse(child => { if (child.isMesh) { child.castShadow = false; child.receiveShadow = false; } }); return airplaneGroup; }
export function createSkyObjects() { console.log("LOG: Création des objets du ciel (plus bas)..."); for (let i = 0; i < numClouds; i++) { const cloud = createCloud(); cloud.position.set( (Math.random() - 0.5) * skySpread * 2, cloudBaseY + (Math.random() - 0.5) * 8, (Math.random() - 0.5) * skySpread * 2 ); scene.add(cloud); clouds.push(cloud); } for (let i = 0; i < numAirplanes; i++) { const airplane = createAirplane(); airplane.position.set( -skySpread - (i * skySpread / numAirplanes * 0.6), airplaneBaseY + Math.random() * 6, (Math.random() - 0.5) * skySpread ); airplane.rotation.y = Math.PI / 2; scene.add(airplane); airplanes.push(airplane); } console.log(`LOG: Ciel créé (${clouds.length} nuages, ${airplanes.length} avions).`); }

export function createBirdGeometry() { const geometry = new THREE.BufferGeometry(); const birdScaleFactor = 2.0; const vertices = new Float32Array([ 0.0, 0.0, -0.3*birdScaleFactor, -0.5*birdScaleFactor, 0.0, 0.0, 0.0, 0.0, 0.3*birdScaleFactor, 0.5*birdScaleFactor, 0.0, 0.0 ]); const indices = [ 0, 1, 2, 0, 2, 3 ]; geometry.setIndex(indices); geometry.setAttribute('position', new THREE.BufferAttribute(vertices, 3)); geometry.computeVertexNormals(); geometry.userData.initialPositions = vertices.slice(); return geometry; }
export function initializeFlockState() { console.log("LOG: Initialisation de l'état de la volée..."); flockSpawnCorners.length = 0; flockSpawnCorners.push(new THREE.Vector3(-birdSpread, birdAltitude, -birdSpread)); flockSpawnCorners.push(new THREE.Vector3( birdSpread, birdAltitude, -birdSpread)); flockSpawnCorners.push(new THREE.Vector3( birdSpread, birdAltitude,  birdSpread)); flockSpawnCorners.push(new THREE.Vector3(-birdSpread, birdAltitude,  birdSpread)); flockCurrentCornerIndex = Math.floor(Math.random() * 4); flockTargetCornerIndex = (flockCurrentCornerIndex + 2) % 4; flockProgress = 0.0; console.log(`LOG: Volée démarre au coin ${flockCurrentCornerIndex}, cible ${flockTargetCornerIndex}`); }
export function createBirds() { console.log("LOG: Création des oiseaux (individuels)..."); birdGeometry = createBirdGeometry(); const birdMaterial = new THREE.MeshStandardMaterial({ color: 0x333333, side: THREE.DoubleSide }); if(flockSpawnCorners.length < 4) { console.error("LOG: flockSpawnCorners non initialisé avant createBirds!"); return; } const startCornerPos = flockSpawnCorners[flockCurrentCornerIndex]; const targetCornerPos = flockSpawnCorners[flockTargetCornerIndex]; birds.length = 0; for (let i = 0; i < numBirds; i++) { const birdMesh = new THREE.Mesh(birdGeometry.clone(), birdMaterial); birdMesh.castShadow = false; birdMesh.receiveShadow = false; const initialOffset = new THREE.Vector3( (Math.random() - 0.5) * birdFlockRadius, (Math.random() - 0.5) * birdFlockRadius * 0.5, (Math.random() - 0.5) * birdFlockRadius ); birdMesh.position.copy(startCornerPos).add(initialOffset); birdMesh.lookAt(targetCornerPos); scene.add(birdMesh); birds.push({ mesh: birdMesh, initialOffset: initialOffset, flapPhase: Math.random() * Math.PI * 2 }); } console.log(`LOG: Oiseaux créés (${birds.length}).`); }

export function createCloudShadows() {
    if (!groundMesh) { console.warn("LOG: Ground mesh non prêt pour créer les ombres nuages."); return; }
    console.log("LOG: Création des ombres de nuages simulées...");

    // Supprimer les anciennes ombres
     cloudShadows.forEach(shadow => {
         scene.remove(shadow);
         if (shadow.geometry) shadow.geometry.dispose();
          // Le matériau est partagé, ne pas le disposer ici
     });
     cloudShadows.length = 0;

    const shadowGeometry = new THREE.PlaneGeometry(cloudShadowSize, cloudShadowSize);
    const textureLoader = new THREE.TextureLoader();
    const shadowTextureURL = 'src/shadow.png'; // Placeholder rond
    const shadowTexture = textureLoader.load(shadowTextureURL, undefined, undefined, (err) => {
        console.error('Erreur chargement texture ombre nuage:', err);
        // Fallback: utiliser une couleur simple si la texture échoue
        const fallbackMaterial = new THREE.MeshBasicMaterial({ color: 0x000000, transparent: true, opacity: cloudShadowOpacity * 0.5, depthWrite: false });
        cloudShadows.forEach(shadow => {
            if(shadow.material !== fallbackMaterial) { // Eviter boucle infinie
                 shadow.material = fallbackMaterial;
            }
        });
    });
    const shadowMaterial = new THREE.MeshBasicMaterial({ map: shadowTexture, color: 0xffffff, transparent: true, opacity: cloudShadowOpacity, depthWrite: false });
    const groundY = groundMesh.position.y + cloudShadowAltitude; // Positionner légèrement au-dessus du sol

    for (let i = 0; i < numCloudShadows; i++) {
        const shadowMesh = new THREE.Mesh(shadowGeometry, shadowMaterial);
        shadowMesh.position.set(
            (Math.random() - 0.5) * cloudShadowBounds * 2,
            groundY,
            (Math.random() - 0.5) * cloudShadowBounds * 2
        );
        shadowMesh.rotation.x = -Math.PI / 2; // Mettre à plat
        shadowMesh.renderOrder = 1; // Essayer de rendre après le sol
        scene.add(shadowMesh);
        cloudShadows.push(shadowMesh);
    }
    console.log(`LOG: ${cloudShadows.length} ombres de nuages créées.`);
}

// --- Mise à jour des oiseaux ---
const birdPosition = new THREE.Vector3(); const birdLookTarget = new THREE.Vector3(); const flockStartPos = new THREE.Vector3(); const flockTargetPos = new THREE.Vector3(); const flockPathVector = new THREE.Vector3(); const flockCurrentCenter = new THREE.Vector3();
export function updateBirds(deltaTime, time) {
    if (!birds.length || flockSpawnCorners.length < 4) return;
    flockStartPos.copy(flockSpawnCorners[flockCurrentCornerIndex]); flockTargetPos.copy(flockSpawnCorners[flockTargetCornerIndex]); flockPathVector.subVectors(flockTargetPos, flockStartPos); const pathLength = flockPathVector.length();
    if (pathLength > 0.1) { flockProgress += (birdFlockSpeed / pathLength) * deltaTime; } else { flockProgress = 1.0; }
    if (flockProgress >= 1.0) { const lastTargetIndex = flockTargetCornerIndex; let newStartIndex; do { newStartIndex = Math.floor(Math.random() * 4); } while (newStartIndex === lastTargetIndex); flockCurrentCornerIndex = newStartIndex; flockTargetCornerIndex = (flockCurrentCornerIndex + 2) % 4; flockProgress = 0.0; flockStartPos.copy(flockSpawnCorners[flockCurrentCornerIndex]); flockTargetPos.copy(flockSpawnCorners[flockTargetCornerIndex]); birds.forEach(birdData => { const birdMesh = birdData.mesh; birdPosition.copy(flockStartPos).add(birdData.initialOffset); birdMesh.position.copy(birdPosition); birdMesh.lookAt(flockTargetPos); }); return; }
    flockCurrentCenter.lerpVectors(flockStartPos, flockTargetPos, flockProgress); const worldUp = new THREE.Vector3(0, 1, 0);
    birds.forEach(birdData => { const birdMesh = birdData.mesh; const data = birdData; const positionAttribute = birdMesh.geometry.attributes.position; if (positionAttribute && birdMesh.geometry.userData.initialPositions && birdMesh.geometry.userData.initialPositions.length >= 12) { const initialPositions = birdMesh.geometry.userData.initialPositions; const flap = Math.sin(time * birdFlapSpeed + data.flapPhase) * flapAmplitude; positionAttribute.setY(1, initialPositions[1*3 + 1] + flap); positionAttribute.setY(3, initialPositions[3*3 + 1] + flap); positionAttribute.needsUpdate = true; } birdPosition.copy(flockCurrentCenter).add(data.initialOffset); birdMesh.position.copy(birdPosition); birdMesh.lookAt(flockTargetPos); });
}