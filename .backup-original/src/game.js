import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { Sky } from 'three/addons/objects/Sky.js';
import { Line2 } from 'three/addons/lines/Line2.js';
import { LineMaterial } from 'three/addons/lines/LineMaterial.js';
import { LineGeometry } from 'three/addons/lines/LineGeometry.js';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { SSAOPass } from 'three/addons/postprocessing/SSAOPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';
import { GammaCorrectionShader } from 'three/addons/shaders/GammaCorrectionShader.js';
import { RGBELoader } from 'three/addons/loaders/RGBELoader.js';


// Import from other modules
import * as PlayerModule from './player.js';
import { updatePlayerKartMovement, activateBoost } from './player.js';
import { trackCurve, trackWidth, trackThickness, finishLineZPos, finishLineArea, checkpoints, trackLineMaterial, tunnelRadius, tunnelHeightOffset, tunnelLightIntensity, tunnelMaterial, trackExtrusionDepth, trackLiftOffset, isTInTunnel, loadLevel, clearLevelGeometry, createTrackAndPath, defineCheckpointsAndFinish, trackGroup, tunnelGroup, tunnelLights, tunnelSegments, groundMesh, tunnelCameraDistance, tunnelCameraHeight } from './track.js';
import { aiKarts, numAiKarts, aiStartPositions, aiBaseSpeed, aiLookAheadFactor, aiCurveSpeedFactor, aiMinSpeedFactor, aiAvoidanceRadius, aiAvoidanceStrength, aiSteeringFactor, aiInitialProgress, aiOffRoadSpeedFactor, aiBoostChancePerSecond, aiBoostDuration, aiBoostSpeedAddition, aiBoostCooldownMin, aiBoostCooldownMax, createAllKarts, defineStartPositionsFromFinishLine, updateAiKarts } from './ai.js';
import { acceleration, brakingForce, maxSpeed, maxReverseSpeed, drag, sidewaysDrag, angularDrag, steerAcceleration, maxSteerVelocity, inertiaFactor, offRoadDragFactor, offRoadSidewaysDragFactor, maxVisualSteerAngle, kartCollisionRadius, itemBoxSize, itemBoxCollisionRadius, itemBoxRespawnTime, checkOnTrack, handleCollisions, itemBoxGeometry, itemBoxMaterial } from './physics.js';
import { wheelMaterial, seatMaterial, steeringWheelMaterial, driverMaterial, spoilerMaterial, exhaustMaterial, treeTrunkMaterial, leavesMaterialCone, leavesMaterialSphere, houseWallMaterial, houseRoofMaterial, rockMaterial, numTreesIndividual, numHousesIndividual, numRocksIndividual, numClusters, sceneryPlacementMargin, sceneryRandomSpread, numClouds, cloudBaseY, skySpread, cloudDriftSpeed, numAirplanes, airplaneBaseY, airplaneSpeed, numBirds, birdAltitude, birdSpread, birdFlockRadius, birdFlapSpeed, flapAmplitude, birdFlockSpeed, birdGeometry, flockCurrentCornerIndex, flockTargetCornerIndex, flockProgress, flockSpawnCorners, numCloudShadows, cloudShadowSize, cloudShadowAltitude, cloudShadowBounds, cloudShadowDriftSpeed, cloudShadowOpacity, fakeShadowGeometry, fakeShadowMaterial, fakeShadowYOffset, createAdvancedKart, createConeTree, createSphereTree, createHouse, createRock, createSceneryCluster, createScenery, createItemBoxes, createCloud, createAirplane, createSkyObjects, createBirdGeometry, initializeFlockState, createBirds, createCloudShadows, updateBirds, sceneryObjects, itemBoxes, clouds, airplanes, birds, cloudShadows, initializeSceneryGlobals } from './scenery.js';
import { particlePoolSize, boostParticles, driftParticles, sparkParticles, smokeParticles, boostParticleGeometry, driftParticleGeometry, sparkParticleGeometry, smokeParticleGeometry, boostParticleMaterial, driftParticleMaterial, sparkParticleMaterial, smokeShaderMaterial, currentBoostParticleIndex, currentDriftParticleIndex, currentSparkParticleIndex, currentSmokeParticleIndex, boostParticleLifetime, driftParticleLifetime, sparkParticleLifetime, sparkSpeed, smokeParticleLifetime, initialSmokeSpeed, smokeDamping, smokeRise, smokeSpread, smokeUpwardBias, smokeTurbulenceScale, smokeStartSize, smokeEndSize, smokeStartOpacity, smokeEndOpacity, smokeStartColor, smokeEndColor, fallSmokeCount, fallSmokeStartSize, fallSmokeLifetime, initialFallSmokeSpeed, fallSmokeSpread, smokeVertexShader, smokeFragmentShader, createParticleSystems, updateParticles, emitSmokeParticles, emitBoostParticles, emitDriftParticles, emitSparkParticles } from './particles.js';
import { wheelRadius, kartDimensions } from './constants.js';
import { getPlayerProgressT, setLastKnownPlayerT, setCurvePointsCache, setCurveLengthsCache } from './utils.js';
import { initHUD, drawTrackOnMap, updateMap } from './hud.js';

// --- Global Variables ---
export let scene, camera, renderer, controls, clock, composer;
export let sky, sunSphere, hemiLight, ambientLight, directionalLight;
export let raycaster = new THREE.Raycaster();
export const downDirection = new THREE.Vector3(0, -1, 0);
// Removed: worldYAxis; (now imported from utils.js)

// Game States
export let gameStatus = 'level_select';
export function setGameStatus(status) { gameStatus = status; }
export let currentLevel = 0;
export function setCurrentLevel(level) { currentLevel = level; }
export let targetLaps = 3;
export function setTargetLaps(laps) { targetLaps = laps; }
export let lapCount = 0;
export function setLapCount(count) { lapCount = count; }
export let currentCheckpointIndex = 0;
export function setCurrentCheckpointIndex(index) { currentCheckpointIndex = index; }
export let canCompleteLap = false;
export function setCanCompleteLap(value) { canCompleteLap = value; }
export let justCompletedLap = false;
export function setJustCompletedLap(value) { justCompletedLap = value; }
export let isCurrentlyInTunnel = false;
export function setIsCurrentlyInTunnel(value) { isCurrentlyInTunnel = value; }
export let savedCameraTargetDistance = 15;
export function setSavedCameraTargetDistance(value) { savedCameraTargetDistance = value; }

// Parameters (now imported from other files)
// Removed: respawnTime, slowdownDuration, slowdownFactor;
export const lastPredefinedLevel = 5;
export const levelConfigs = {
    1: { targetLaps: 3, skyParams: { turbidity: 10, rayleigh: 2, elevation: 6, azimuth: 180 } },
    2: { targetLaps: 3, skyParams: { turbidity: 8, rayleigh: 1.5, elevation: 10, azimuth: 150 } },
    3: { targetLaps: 4, skyParams: { turbidity: 6, rayleigh: 1, elevation: 15, azimuth: 90 } },
    4: { targetLaps: 4, skyParams: { turbidity: 12, rayleigh: 2.5, elevation: 5, azimuth: 220 } },
    5: { targetLaps: 5, skyParams: { turbidity: 9, rayleigh: 1.8, elevation: 20, azimuth: 45 } },
};

// DOM References
export const infoOverlay = document.getElementById('info-overlay');
export const hud = document.getElementById('hud');
export const itemDisplayElement = document.getElementById('item-display');
export const lapCounterElement = document.getElementById('lap-counter');
export const positionDisplayElement = document.getElementById('position-display');
export const speedDisplayElement = document.getElementById('speed-display');
export const offRoadStatusElement = document.getElementById('offroad-status');
export const levelSelectOverlay = document.getElementById('level-select-overlay');
export const levelResultsOverlay = document.getElementById('level-results-overlay');
export const resultMessageElement = document.getElementById('result-message');
export const nextLevelButton = document.getElementById('next-level-button');

// --- Functions ---
export function updateSky(params) {
    if (!sky || !sunSphere || !directionalLight) return;
    const uniforms = sky.material.uniforms;
    uniforms['turbidity'].value = params.turbidity;
    uniforms['rayleigh'].value = params.rayleigh;
    uniforms['mieCoefficient'].value = 0.005;
    uniforms['mieDirectionalG'].value = 0.8;

    const phi = THREE.MathUtils.degToRad(90 - params.elevation);
    const theta = THREE.MathUtils.degToRad(params.azimuth);

    sunSphere.position.setFromSphericalCoords(1, phi, theta);
    uniforms['sunPosition'].value.copy(sunSphere.position);

    directionalLight.position.copy(sunSphere.position).multiplyScalar(100);
    directionalLight.target.position.set(0, 0, 0);
}

export function onWindowResize() {
    camera.aspect = window.innerWidth / window.innerHeight;
    camera.updateProjectionMatrix();
    renderer.setSize(window.innerWidth, window.innerHeight);
    composer.setSize(window.innerWidth, window.innerHeight);
    if (trackLineMaterial) { // trackLineMaterial imported from track.js
        trackLineMaterial.resolution.set(window.innerWidth, window.innerHeight);
    }
}

export const keysPressed = {};
export function handleKeyDown(event) { keysPressed[event.key.toLowerCase()] = true; if (event.key === ' ') { event.preventDefault(); activateBoost(); } }
export function handleKeyUp(event) { keysPressed[event.key.toLowerCase()] = false; }

export let cameraTargetDistance = 15;
export function setCameraTargetDistance(value) { cameraTargetDistance = value; }
export const minCameraDistance = 8;
export const maxCameraDistance = 35;
export const zoomSensitivity = 0.5;
export function handleMouseWheel(event) {
    if (gameStatus !== 'playing') return;
    event.preventDefault();
    setCameraTargetDistance(cameraTargetDistance + event.deltaY * zoomSensitivity * 0.1);
    setCameraTargetDistance(THREE.MathUtils.clamp(cameraTargetDistance, minCameraDistance, maxCameraDistance));
    if (!isCurrentlyInTunnel) {
        setSavedCameraTargetDistance(cameraTargetDistance);
    }
}

export function setupPostProcessing() {
    composer = new EffectComposer(renderer);
    const renderPass = new RenderPass(scene, camera);
    composer.addPass(renderPass);

    const ssaoPass = new SSAOPass(scene, camera, window.innerWidth, window.innerHeight);
    ssaoPass.kernelRadius = 16;
    ssaoPass.minDistance = 0.005;
    ssaoPass.maxDistance = 0.1;
    composer.addPass(ssaoPass);

    const gammaCorrectionPass = new ShaderPass(GammaCorrectionShader);
    composer.addPass(gammaCorrectionPass);
}

export function startGame(levelNumber) {
    console.log(`DEBUG: startGame called for level: ${levelNumber}`);
    if (levelSelectOverlay) {
        levelSelectOverlay.style.display = 'none';
    }

    loadLevel(levelNumber); // From track.js
    resetRaceState(); // From game.js
    initHUD(); // Initialize HUD after track is loaded

    if (trackCurve) { // From track.js
        setGameStatus('playing');
        setCurvePointsCache(null); // From utils.js
        setCurveLengthsCache(null); // From utils.js
        setLastKnownPlayerT(0.0); // From utils.js
        drawTrackOnMap();
        if (frameCounter === 0) {
            console.log("DEBUG: Starting animate loop from startGame...");
            animate();
        }
    } else {
        console.error("Impossible de démarrer le jeu car le niveau n'a pas pu être chargé correctement.");
    }
}

export function startNextLevel() {
    console.log("Préparation du niveau suivant...");
    if (!levelResultsOverlay ) {
        console.error("Impossible de démarrer: éléments manquants");
        return;
    }

    levelResultsOverlay.style.display = 'none';

    currentLevel++;
    console.log(`Passage au niveau ${currentLevel}`);
    loadLevel(currentLevel); // From track.js
    initHUD(); // Initialize HUD after track is loaded

    if (trackCurve) { // From track.js
        resetRaceState(); // From game.js
        setGameStatus('playing');
        setCurvePointsCache(null); // From utils.js
        setCurveLengthsCache(null); // From utils.js
        setLastKnownPlayerT(0.0); // From utils.js
        drawTrackOnMap();
    } else {
        console.error("Impossible de démarrer le niveau suivant car il n'a pas pu être chargé correctement.");
        setGameStatus('level_select');
        if (levelSelectOverlay) levelSelectOverlay.style.display = 'flex';
    }
}

export function resetRaceState() {
    console.log("Réinitialisation de l'état de la course...");
    lapCount = 0;
    currentCheckpointIndex = 0;
    if (Array.isArray(checkpoints)) { // From track.js
        checkpoints.forEach(cp => { if(cp) cp.passed = false; });
    }
    else {
        console.warn("LOG: `checkpoints` n'est pas un tableau lors de resetRaceState.");
    }
    canCompleteLap = false;
    justCompletedLap = false;
    itemDisplayElement.innerText = "Objet: Aucun";
    lapCounterElement.innerText = `Tour: ${lapCount}/${targetLaps}`;

    setIsCurrentlyInTunnel(false);
    setSavedCameraTargetDistance(cameraTargetDistance);
    tunnelLights.forEach(light => light.intensity = 0); // From track.js

    PlayerModule.setPlayerIsRespawning(false);
    PlayerModule.setPlayerRespawnTimer(0);
    PlayerModule.setPlayerSlowdownTimer(0);
    setLastKnownPlayerT(0.0); // From utils.js

    updateRank(); // From game.js
    clock.start();
}

export function showLevelResults() {
    console.log("Affichage des résultats du niveau");
    setGameStatus('level_complete');
    const finalRankData = updateRank(true); // From game.js

    if (finalRankData) {
        resultMessageElement.innerText = `Niveau ${currentLevel} Terminé !\nPosition: ${finalRankData.rank}/${finalRankData.total}`;
    } else {
        resultMessageElement.innerText = `Niveau ${currentLevel} Terminé !`;
    }
    nextLevelButton.innerText = "Niveau Suivant";
    nextLevelButton.disabled = false;
    nextLevelButton.style.backgroundColor = '#4CAF50';
    nextLevelButton.style.cursor = 'pointer';
    levelResultsOverlay.style.display = 'flex';
}

export const nextGoalPos = new THREE.Vector3();
export function updateRank(forceUpdate = false) {
    if (gameStatus !== 'playing' && !forceUpdate) return null;
    if (!PlayerModule.playerKartGroup || !positionDisplayElement || !checkpoints.length || !finishLineArea?.center) return null;
    const allKartData = [];
    const numCheckpoints = checkpoints.length;

    let playerCheckpoint = currentCheckpointIndex;
    let playerDistToNext = Infinity;
    if (playerCheckpoint < numCheckpoints && checkpoints[playerCheckpoint]) {
        nextGoalPos.copy(checkpoints[playerCheckpoint].center);
        playerDistToNext = PlayerModule.playerKartGroup.position.distanceTo(nextGoalPos);
    } else {
        nextGoalPos.copy(finishLineArea.center);
        playerDistToNext = PlayerModule.playerKartGroup.position.distanceTo(nextGoalPos);
        playerCheckpoint = numCheckpoints;
    }
    allKartData.push({ name: 'Player', lap: lapCount, checkpoint: playerCheckpoint, dist: playerDistToNext });

    aiKarts.forEach((ai, index) => { // From ai.js
        if (ai.mesh) {
            let aiCheckpoint = Math.floor(ai.progress * numCheckpoints);
            aiCheckpoint = Math.min(aiCheckpoint, numCheckpoints);
            let aiDistToNext = Infinity;
            if (aiCheckpoint < numCheckpoints && checkpoints[aiCheckpoint]) {
                nextGoalPos.copy(checkpoints[aiCheckpoint].center);
                aiDistToNext = ai.mesh.position.distanceTo(nextGoalPos);
            } else {
                nextGoalPos.copy(finishLineArea.center);
                aiDistToNext = ai.mesh.position.distanceTo(nextGoalPos);
                aiCheckpoint = numCheckpoints;
            }
            allKartData.push({ name: `AI ${index + 1}`, lap: ai.lap, checkpoint: aiCheckpoint, dist: aiDistToNext });
        }
    });

    allKartData.sort((a, b) => {
        if (b.lap !== a.lap) { return b.lap - a.lap; }
        else if (b.checkpoint !== a.checkpoint) { return b.checkpoint - a.checkpoint; }
        else { return a.dist - b.dist; }
    });

    const rank = allKartData.findIndex(kart => kart.name === 'Player') + 1;
    const totalKarts = allKartData.length;

    if (rank > 0) { positionDisplayElement.innerText = `Position: ${rank}/${totalKarts}`; }
    else { positionDisplayElement.innerText = `Position: ?/${totalKarts}`; }

    if (forceUpdate) { return { rank, total: totalKarts }; }
    return null;
}

export let frameCounter = 0;
const cameraLerpFactor = 0.05;

export function animate() {
    requestAnimationFrame(animate);

    if (gameStatus === 'playing') {
        const deltaTime = clock.getDelta();
        const time = clock.getElapsedTime();

        const playerT = getPlayerProgressT(PlayerModule.playerKartGroup); // From utils.js
        const isInTunnel = isTInTunnel(playerT); // From track.js

        if (isInTunnel && !isCurrentlyInTunnel) {
            console.log("Entering tunnel");
            setIsCurrentlyInTunnel(true);
            setSavedCameraTargetDistance(cameraTargetDistance);
            tunnelLights.forEach(light => light.intensity = tunnelLightIntensity); // From track.js
        } else if (!isInTunnel && isCurrentlyInTunnel) {
            console.log("Exiting tunnel");
            isCurrentlyInTunnel = false;
            tunnelLights.forEach(light => light.intensity = 0); // From track.js
        }

        if (PlayerModule.playerKartGroup && PlayerModule.playerKartGroup.userData.headlights && PlayerModule.playerKartGroup.userData.taillights) {
            const targetHeadlightIntensity = isInTunnel ? PlayerModule.playerKartGroup.userData.headlightIntensity : 0;
            const targetTaillightIntensity = isInTunnel ? PlayerModule.playerKartGroup.userData.taillightIntensity : 0;
            PlayerModule.playerKartGroup.userData.headlights.forEach(l => l.intensity = targetHeadlightIntensity);
            PlayerModule.playerKartGroup.userData.taillights.forEach(l => l.intensity = targetTaillightIntensity);
        }

        clouds.forEach(cloud => { cloud.position.x += cloudDriftSpeed * deltaTime; if (cloud.position.x > skySpread) { cloud.position.x = -skySpread; cloud.position.z = (Math.random() - 0.5) * skySpread * 2; } }); // From scenery.js
        airplanes.forEach(airplane => { if (airplane) { airplane.position.x += airplaneSpeed * deltaTime; if (airplane.position.x > skySpread * 1.2) { airplane.position.x = -skySpread * 1.2; airplane.position.z = (Math.random() - 0.5) * skySpread; airplane.position.y = airplaneBaseY + Math.random() * 6; } } }); // From scenery.js
        cloudShadows.forEach(shadow => { shadow.position.x += cloudShadowDriftSpeed * deltaTime; if (shadow.position.x > cloudShadowBounds) { shadow.position.x = -cloudShadowBounds; shadow.position.z = (Math.random() - 0.5) * cloudShadowBounds * 2; } }); // From scenery.js
        updateBirds(deltaTime, time); // From scenery.js
        itemBoxes.forEach(box => { if (box.mesh && box.visible) { box.mesh.rotation.y += 1.0 * deltaTime; box.mesh.rotation.x += 0.5 * deltaTime; } else if (box.mesh && !box.visible) { box.respawnTimer -= deltaTime; if (box.respawnTimer <= 0) { box.visible = true; box.mesh.visible = true; box.mesh.scale.set(1, 1, 1); console.log("Boîte réapparue !"); } } }); // From scenery.js
        updatePlayerKartMovement(deltaTime); // From player.js
        updateAiKarts(deltaTime); // From ai.js
        handleCollisions(); // From physics.js
        updateParticles(deltaTime); // From particles.js
        updateRank();
        updateMap();

        if (PlayerModule.playerKartGroup) {
            const targetDist = isCurrentlyInTunnel ? tunnelCameraDistance : savedCameraTargetDistance; // tunnelCameraDistance from track.js
            const targetHeight = isCurrentlyInTunnel ? tunnelCameraHeight : THREE.MathUtils.mapLinear( // tunnelCameraHeight from track.js
                cameraTargetDistance,
                maxCameraDistance, minCameraDistance,
                12,
                4
            );

            setCameraTargetDistance(THREE.MathUtils.lerp(cameraTargetDistance, targetDist, cameraLerpFactor));

            const offset = new THREE.Vector3(0, targetHeight, -cameraTargetDistance);
            const cameraTargetPosition = new THREE.Vector3();
            const rotatedOffset = offset.clone().applyQuaternion(PlayerModule.playerKartGroup.quaternion);
            cameraTargetPosition.addVectors(PlayerModule.playerKartGroup.position, rotatedOffset);

            camera.position.lerp(cameraTargetPosition, cameraLerpFactor);
            camera.lookAt(PlayerModule.playerKartGroup.position);
        }
    }

    try {
        if (composer) { composer.render(); } 
        else { renderer.render(scene, camera); }
        frameCounter++;
    } catch(error) {
        console.error("LOG: ERREUR dans la boucle animate/render:", error);
        const existingError = document.getElementById('animErrorDiv');
        if (!existingError) {
            const errorDiv = document.createElement('div');
            errorDiv.id = 'animErrorDiv';
            errorDiv.style.position = 'absolute'; errorDiv.style.top = '50%'; errorDiv.style.left = '10px'; errorDiv.style.padding = '10px'; errorDiv.style.backgroundColor = 'red'; errorDiv.style.color = 'white'; errorDiv.style.zIndex = '200';
            errorDiv.innerText = `Erreur d'animation/rendu: ${error.message}\n Voir console (F12).`;
            document.body.appendChild(errorDiv);
        }
    }
}

export function init() {
    console.log("LOG: Initialisation de la scène...");
    scene = new THREE.Scene();
    scene.fog = new THREE.Fog(0xcccccc, 100, 500);

    camera = new THREE.PerspectiveCamera(75, window.innerWidth / window.innerHeight, 0.1, 1000);
    camera.position.set(0, 15, 25);

    renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setSize(window.innerWidth, window.innerHeight);
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.shadowMap.radius = 2; // Add this line for softer shadows
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.6;
    document.body.appendChild(renderer.domElement);

    clock = new THREE.Clock();

    // Load sky texture for global illumination
    new RGBELoader()
        .setPath( 'https://threejs.org/examples/textures/equirectangular/' )
        .load( 'royal_esplanade_1k.hdr', function ( texture ) {

            texture.mapping = THREE.EquirectangularReflectionMapping;

            scene.background = texture;
            scene.environment = texture;

        } );

    // Remove existing sky setup
    // sky = new Sky();
    // sky.scale.setScalar(450000);
    // scene.add(sky);
    // sunSphere = new THREE.Mesh(
    //     new THREE.SphereGeometry(20000, 16, 8),
    //     new THREE.MeshBasicMaterial({ color: 0xffffff })
    // );
    // sunSphere.visible = false;
    // scene.add(sunSphere);
    // updateSky({ turbidity: 10, rayleigh: 2, elevation: 6, azimuth: 180 });

    hemiLight = new THREE.HemisphereLight(0xffffff, 0x444444, 0.3);
    hemiLight.position.set(0, 20, 0);
    scene.add(hemiLight);

    ambientLight = new THREE.AmbientLight(0xffffff, 0.2);
    scene.add(ambientLight);

    directionalLight = new THREE.DirectionalLight(0xffffff, 1.5);
    directionalLight.position.set(50, 50, 30);
    directionalLight.castShadow = true;
    directionalLight.shadow.mapSize.width = 4096;
    directionalLight.shadow.mapSize.height = 4096;
    directionalLight.shadow.camera.near = 0.5;
    directionalLight.shadow.camera.far = 500;
    directionalLight.shadow.camera.left = -50;
    directionalLight.shadow.camera.right = 50;
    directionalLight.shadow.camera.top = 50;
    directionalLight.shadow.camera.bottom = -50;
    directionalLight.shadow.bias = -0.0005;
    directionalLight.shadow.normalBias = 0.05;
    scene.add(directionalLight);
    scene.add(directionalLight.target);

    createParticleSystems(); // From particles.js

    initializeSceneryGlobals(); // From scenery.js
    initializeFlockState(); // From scenery.js
    createBirds(); // From scenery.js
    createSkyObjects(); // From scenery.js

    setupPostProcessing();

    window.addEventListener('resize', onWindowResize, false);
    window.addEventListener('keydown', handleKeyDown, false);
    window.addEventListener('keyup', handleKeyUp, false);
    window.addEventListener('wheel', handleMouseWheel, { passive: false });

    document.querySelectorAll('.level-button').forEach(button => {
        button.addEventListener('click', () => {
            const level = parseInt(button.getAttribute('data-level'));
            if (!isNaN(level)) {
                startGame(level);
            }
        });
    });

    window.startNextLevel = startNextLevel;

    levelSelectOverlay.style.display = 'flex';
    setGameStatus('level_select');

    console.log("LOG: Initialisation terminée.");
}

window.addEventListener('DOMContentLoaded', init);
