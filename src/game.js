import * as THREE from 'three';
import { Sky } from 'three/addons/objects/Sky.js';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { UnrealBloomPass } from 'three/addons/postprocessing/UnrealBloomPass.js';
import { OutputPass } from 'three/addons/postprocessing/OutputPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';
import { LensShader, initLensPass, updateLens } from './lens.js';
import { createNightSky, updateNightSky, nightEnvironmentScene } from './night.js';
import { KartReflectionPass } from './kartreflections.js';
import { createCloudLayer, updateCloudLayer } from './skylayer.js';
import { setKartHeadlights } from './nightlights.js';
import { addGlobalIllumination, bakeGlobalIllumination, setGlobalIlluminationScale } from './gi.js';
import { LONG_TERRAIN_SIZE } from './longroute.js';

import * as PlayerModule from './player.js';
import { updatePlayerKartMovement, activateBoost, playerForwardSpeed, boostActive } from './player.js';
import { setLevelOverrides, setTrackNight, widthAt, setMountainHaze, requestLongRoute, isLongRoute, trackCurve, checkpoints, isTInTunnel, loadLevel, tunnelLights, tunnelLightIntensity, tunnelCameraDistance, tunnelCameraHeight, getGroundHeightAt, decorGroup, trackLiftOffset, trackStyle, setRoadWetness, trackWidth, tunnelHeightOffset, tunnelRadius, trackGroup, trackSamples, groundMesh, roofHeightAt, trackLayout, setShoulderSnow } from './track.js';
import { aiKarts, numAiKarts, updateAiKarts } from './ai.js';
import { aiSkill, recordRaceResult, setChallengeBonus } from './difficulty.js';
import { handleCollisions, itemBoxMaterial } from './physics.js';
import { setHouseNightLights, sceneryObjects, skySpread, airplaneSpeed, airplaneBaseY, cloudShadowDriftSpeed, cloudShadowBounds, createSkyObjects, initializeFlockState, createBirds, updateBirds, initializeSceneryGlobals, itemBoxes, airplanes, cloudShadows, shakeKart, setKartLights, setHeadlightAtmosphere, setKartDetail, kartHeadlight } from './scenery.js';
import { createParticleSystems, updateParticles, setWheelEffectsDensity, setParticlePixelRatio } from './particles.js';
import { getPlayerProgressT, getProgressT, lastKnownPlayerT } from './utils.js';
import { initHUD, drawTrackOnMap, updateMap, setItemHUD, setLapHUD, setPositionHUD, setSpeedHUD, setTimeHUD, setStatusMessage, showCountdown, flashBanner, formatTime, setWeatherHUD } from './hud.js';
import { setMaxAnisotropy } from './textures.js';
import { updateWater, setWaterQuality, setTerrainSnow, TERRAIN_SIZE } from './terrain.js';
import { ensureAudio, toggleMute, updateAudio } from './audio.js';
import { updateLife, launchFireworks } from './life.js';
import { updateItems, clearItems, setHitListener } from './items.js';
import { updateTrackFeatures, setCoinRushListener } from './trackfx.js';
import { MODES, MODE_RULES, getMode, setMode, modeRules, dailySeed, beginMode, endMode, updateMode, onPlayerLap, onHit, livesOf, modeResults, modeHUD } from './modes.js';
import { openShowroom, initShowroom, showroomOpen } from './showroom.js';
import { VEHICLES, KART_COLORS, setPlayerVehicle, playerVehicleKey, unlockedColorCount, playerColor, setPlayerColor, recordRivalry, rival } from './profile.js';
import { weather, initWeather, pickWeather, startWeather, resetWeather, updateWeather, setPrecipitationDensity, setWeatherOverride } from './weather.js';
import { ROUNDS, newChampionship, getChampionship, currentRound, isChampionshipWon, recordRound, describeRound, useSeededRandom, reseedRandom, restoreRandom } from './championship.js';
import { applyDecorDensity, setDecorSnow, updateDecorLOD } from './decor.js';
import { initSkidMarks, clearSkidMarks } from './skidmarks.js';
import { initLightning, strikeLightning, updateLightning } from './lightning.js';
let lastStrike = 0;
import { qualityLevels, qualityIndex, setQualityIndex, currentQuality } from './quality.js';

// --- Global Variables ---
export let scene, camera, renderer, controls, clock, composer;
export let sky, sunSphere, hemiLight, ambientLight, directionalLight;
export let raycaster = new THREE.Raycaster();
export const downDirection = new THREE.Vector3(0, -1, 0);
export let gameTime = 0; // Seconds since start, advanced by the game loop
export const sunDirection = new THREE.Vector3(0, 1, 0);
let pmremGenerator = null;
let environmentTarget = null;
let bloomPass = null;
let renderPass = null;
let roadReflectionPass = null;
let lensPass = null;
let introAngle = 0;

// Game States: 'level_select' | 'countdown' | 'playing' | 'level_complete'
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
export let savedCameraTargetDistance = 11;
export function setSavedCameraTargetDistance(value) { savedCameraTargetDistance = value; }

let countdownTimer = 0;
let goTimer = 0;
let raceTime = 0;
let lapStartTime = 0;
let bestLapTime = Infinity;

export const lastPredefinedLevel = 7;
export const levelConfigs = {
    1: { targetLaps: 3, skyParams: { turbidity: 6, rayleigh: 1.2, elevation: 28, azimuth: 160 } },
    2: { targetLaps: 3, skyParams: { turbidity: 8, rayleigh: 1.6, elevation: 14, azimuth: 120 } },
    3: { targetLaps: 4, skyParams: { turbidity: 5, rayleigh: 1.0, elevation: 40, azimuth: 70 } },
    4: { targetLaps: 4, skyParams: { turbidity: 10, rayleigh: 2.5, elevation: 6, azimuth: 220 } },
    5: { targetLaps: 5, skyParams: { turbidity: 7, rayleigh: 1.4, elevation: 18, azimuth: 30 } },
    6: { targetLaps: 3, style: 'montagne', skyParams: { turbidity: 4, rayleigh: 0.9, elevation: 32, azimuth: 200 } },
    7: { targetLaps: 3, style: 'montagne', skyParams: { turbidity: 8, rayleigh: 1.8, elevation: 12, azimuth: 100 } },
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

// --- Ciel, soleil, brouillard et éclairage d'environnement ---
// The level sets the base sky (sun position, haze); the weather is applied on top every frame
let baseSky = { turbidity: 6, rayleigh: 1.2, elevation: 28, azimuth: 160 };
const BASE_EXPOSURE = 0.75;
let environmentCloud = -1;
let overviewFog = 1; // 1 while showing the whole track from high up
let nightLightsOn = false;
const lerp = THREE.MathUtils.lerp;
const tmpColor = new THREE.Color();
export function updateSky(params) {
    baseSky = { ...params };
    applyAtmosphere(true);
}

// --- Haze colour taken from the sky itself ---
// A tiny camera renders only the sky objects (sky, night dome, cloud layer) just above the horizon, in the direction
// the player looks. The fog and the distant mountains fade into that colour: far things melt into the sky behind them.
const SKY_LAYER = 5;
const sampledSkyColor = new THREE.Color();
let skySampled = false, skySampleTarget = null, skySampleCamera = null, skySamplePixels = null;
const skySampleDirection = new THREE.Vector3(), skySampleAim = new THREE.Vector3(), skySampleColor = new THREE.Color();
export function markSkyObject(object) {
    // (not the stars or the moon: a few pixels wide whatever the size, they would fill the tiny sample)
    object.traverse(child => { if (!child.isPoints && !child.isSprite) child.layers.enable(SKY_LAYER); });
}
function sampleSkyColor(immediate = false) {
    if (!skySampleTarget) {
        skySampleTarget = new THREE.WebGLRenderTarget(16, 4, { type: THREE.FloatType, depthBuffer: false });
        skySampleCamera = new THREE.PerspectiveCamera(12, 5, 1, 20000); // a wide strip, 0..12 degrees above the horizon
        skySampleCamera.layers.set(SKY_LAYER);
        skySamplePixels = new Float32Array(16 * 4 * 4);
    }
    camera.getWorldDirection(skySampleDirection).setY(0);
    if (skySampleDirection.lengthSq() < 1e-6) skySampleDirection.set(0, 0, -1);
    skySampleDirection.normalize();
    skySampleCamera.position.copy(camera.position);
    skySampleAim.copy(camera.position).add(skySampleDirection).y += Math.tan(THREE.MathUtils.degToRad(6));
    skySampleCamera.lookAt(skySampleAim);
    skySampleCamera.updateMatrixWorld();
    const previousTarget = renderer.getRenderTarget();
    renderer.setRenderTarget(skySampleTarget);
    renderer.render(scene, skySampleCamera);
    renderer.setRenderTarget(previousTarget);
    renderer.readRenderTargetPixels(skySampleTarget, 0, 0, 16, 4, skySamplePixels);
    // Bottom row (the horizon) counts most
    let r = 0, g = 0, b = 0, total = 0;
    for (let row = 0; row < 4; row++) {
        const weight = row === 0 ? 3 : row === 1 ? 1.5 : 0.5;
        for (let col = 0; col < 16; col++) {
            const k = (row * 16 + col) * 4;
            r += skySamplePixels[k] * weight; g += skySamplePixels[k + 1] * weight; b += skySamplePixels[k + 2] * weight;
            total += weight;
        }
    }
    if (!(total > 0) || !Number.isFinite(r + g + b)) return;
    skySampleColor.setRGB(r / total, g / total, b / total);
    if (immediate || !skySampled) sampledSkyColor.copy(skySampleColor);
    else sampledSkyColor.lerp(skySampleColor, 0.2);
    skySampled = true;
}

// Tames the brightest parts of the sky (the glow around the sun, the hazy horizon) without dimming the sun disc
function tameSky(skyObject) {
    skyObject.material.uniforms.skyKnee = { value: 0.42 };
    skyObject.material.uniforms.skyCompression = { value: 0.5 };
    skyObject.material.fragmentShader = 'uniform float skyKnee;\nuniform float skyCompression;\n' + skyObject.material.fragmentShader.replace(
        'gl_FragColor = vec4( retColor, 1.0 );',
        `vec3 skyOnly = pow( Lin * 0.04 + vec3( 0.0, 0.0003, 0.00075 ), vec3( 1.0 / ( 1.2 + ( 1.2 * vSunfade ) ) ) );
            vec3 sunPart = retColor - skyOnly;
            float skyLuma = dot( skyOnly, vec3( 0.2126, 0.7152, 0.0722 ) );
            skyOnly /= 1.0 + max( 0.0, skyLuma - skyKnee ) * skyCompression;
            retColor = skyOnly + sunPart;
            gl_FragColor = vec4( retColor, 1.0 );`);
}

function applyAtmosphere(forceEnvironment = false) {
    if (!sky || !directionalLight) return;
    const uniforms = sky.material.uniforms;
    const cloud = Math.min(1, weather.cloud);
    const rain = weather.rain;
    // Thin the fog for the high flyover / menu views, or they would only show a grey screen
    const overview = gameStatus === 'intro' || gameStatus === 'level_select' ? 1 : 0;
    overviewFog += (overview - overviewFog) * (forceEnvironment ? 1 : 0.03); // fog rolls back in during the countdown swoop
    const fogAmount = Math.max(weather.fog, rain * 0.5, weather.snow * 0.55) * (1 - 0.85 * overviewFog);

    // Overcast: hazy, greyer sky
    // Overcast: flatter, greyer sky with no bright glare around the hidden sun
    uniforms['turbidity'].value = lerp(baseSky.turbidity, 10, cloud);
    uniforms['rayleigh'].value = lerp(baseSky.rayleigh, 0.3, cloud);
    uniforms['mieCoefficient'].value = lerp(0.004, 0.0008, cloud);
    uniforms['mieDirectionalG'].value = lerp(0.8, 0.5, cloud);
    const phi = THREE.MathUtils.degToRad(90 - baseSky.elevation);
    const theta = THREE.MathUtils.degToRad(baseSky.azimuth);
    sunDirection.setFromSphericalCoords(1, phi, theta);
    uniforms['sunPosition'].value.copy(sunDirection);

    // Low sun: warm and dimmer; high sun: white and bright. Clouds hide the sun.
    const height = THREE.MathUtils.clamp((baseSky.elevation - 4) / 30, 0, 1);
    directionalLight.color.set(0xffa860).lerp(tmpColor.set(0xfff6e8), height).lerp(tmpColor.set(0x9aa6b4), cloud);
    directionalLight.intensity = (1.6 + height * 1.6) * (1 - 0.85 * cloud);
    hemiLight.color.set(0xffd9b0).lerp(tmpColor.set(0xcfe6ff), height).lerp(tmpColor.set(0xa9b4c0), cloud);
    hemiLight.intensity = (0.7 + height * 0.5) * (1 - 0.2 * cloud) + weather.flash * 1.6;

    scene.fog.color.set(0xe9b98e).lerp(tmpColor.set(0xbcd3e6), height)
        .lerp(tmpColor.set(0x9aa3ad), cloud).lerp(tmpColor.set(0x5f666e), rain * 0.7).lerp(tmpColor.set(0xd5dbe2), weather.snow * 0.8);
    // Night: moonlight (cold, dim) instead of the sun, dark blue haze, the night sky instead of the daytime one
    const night = !!baseSky.night;
    sky.visible = !night;
    if (night) {
        directionalLight.color.set(0x9fb4e0);
        directionalLight.intensity = 0.55 * (1 - 0.8 * cloud);
        hemiLight.color.set(0x34466e);
        hemiLight.groundColor.set(0x0e1218);
        hemiLight.intensity = 0.32 + weather.flash * 1.6;
        scene.fog.color.set(0x111a2c).lerp(tmpColor.set(0x1a1f26), cloud * 0.6).lerp(tmpColor.set(0x262b33), weather.snow * 0.5);
    } else {
        hemiLight.groundColor.set(0x4a6b33);
    }
    if (forceEnvironment || night !== nightLightsOn) {
        nightLightsOn = night;
        setTrackNight(night);
        setHouseNightLights(night);
    }
    // Haze = the sky's own colour near the horizon (falls back on the colours above until it has been sampled)
    if (skySampled) scene.fog.color.copy(sampledSkyColor);
    // The flyover over a long route's island needs to see much further
    const reach = 1 + (isLongRoute ? 1.8 * overviewFog : 0);
    scene.fog.near = lerp(160, 15, fogAmount) * reach;
    scene.fog.far = lerp(1300, 140, fogAmount) * reach;
    // Distant mountains: hazed into the sky colour by their distance, like everything else (never a cut-out)
    setMountainHaze(scene.fog.color, Math.min(0.95, 0.4 + 0.5 * fogAmount), scene.fog.near, scene.fog.far);
    renderer.toneMappingExposure = BASE_EXPOSURE * (1 - 0.38 * cloud - 0.22 * rain) + weather.flash * 0.3 * (1 - tunnelDarkness);
    hemiLight.intensity *= 1 - 0.85 * tunnelDarkness;
    directionalLight.intensity *= 1 - 0.9 * tunnelDarkness;
    if (giReferenceLight > 0) {
        const lightNow = directionalLight.intensity + hemiLight.intensity;
        setGlobalIlluminationScale(night ? 1 - 0.8 * tunnelDarkness : THREE.MathUtils.clamp(lightNow / giReferenceLight, 0.2, 1.5));
    }

    setRoadWetness(weather.wet);
    setTerrainSnow(weather.snowCover);
    setShoulderSnow(weather.snowCover);
    setDecorSnow(weather.treeSnow);

    // Environment map from the sky, for reflections on the karts (rebuilt only when the sky changed enough)
    if (pmremGenerator && night && (forceEnvironment || environmentCloud !== -1)) {
        environmentCloud = -1;
        if (environmentTarget) environmentTarget.dispose();
        environmentTarget = pmremGenerator.fromScene(nightEnvironmentScene());
        scene.environment = environmentTarget.texture;
    } else if (pmremGenerator && !night && (forceEnvironment || Math.abs(cloud - environmentCloud) > 0.08)) {
        environmentCloud = cloud;
        const envScene = new THREE.Scene();
        const skyClone = new Sky();
        skyClone.scale.setScalar(1000);
        tameSky(skyClone);
        Object.keys(uniforms).forEach(key => skyClone.material.uniforms[key].value = uniforms[key].value);
        envScene.add(skyClone);
        if (environmentTarget) environmentTarget.dispose();
        environmentTarget = pmremGenerator.fromScene(envScene);
        scene.environment = environmentTarget.texture;
        skyClone.geometry.dispose();
        skyClone.material.dispose();
    }
}

// Render resolution: the screen's pixel density, capped by the quality tier and by its pixel budget, so a bigger
// window or fullscreen costs no more than a mid-sized window (it is drawn at a lower pixel ratio, stretched to fit).
// ?renderHeight=720 locks the rendered height instead, whatever the window and the quality.
const lockedRenderHeight = parseInt(new URLSearchParams(location.search).get('renderHeight'), 10) || 0;
let renderPixelRatio = 1;
function applyRenderResolution() {
    const width = window.innerWidth, height = window.innerHeight;
    if (lockedRenderHeight > 0) {
        renderPixelRatio = lockedRenderHeight / height;
    } else {
        const q = effectiveQuality();
        const budgetRatio = Math.sqrt((q.pixelBudget * 1e6) / (width * height));
        renderPixelRatio = Math.max(0.35, Math.min(window.devicePixelRatio, q.maxPixelRatio, budgetRatio));
    }
    renderer.setPixelRatio(renderPixelRatio);
    renderer.setSize(width, height);
    if (composer) {
        composer.setPixelRatio(renderPixelRatio);
        composer.setSize(width, height);
    }
    setParticlePixelRatio(renderPixelRatio);
}

export function onWindowResize() {
    camera.aspect = window.innerWidth / window.innerHeight;
    camera.updateProjectionMatrix();
    applyRenderResolution(); // (fullscreen: same pixel budget, not more pixels)
    initHUD();
    drawTrackOnMap();
}

export const keysPressed = {};
const gameKeys = new Set(['arrowup', 'arrowdown', 'arrowleft', 'arrowright', ' ']);
export function handleKeyDown(event) {
    const key = event.key.toLowerCase();
    keysPressed[key] = true;
    ensureAudio(); // (browsers only allow sound after a key press)
    if (key === 'm' && !event.repeat && gameStatus !== 'level_select') flashBanner(toggleMute() ? 'SON COUPÉ (M)' : 'SON ACTIVÉ (M)');
    if (gameKeys.has(key) && gameStatus !== 'level_select') event.preventDefault();
    if (key === ' ' && gameStatus === 'playing') activateBoost();
    if (key === ' ' && gameStatus === 'intro' && !event.repeat) startCountdown();
    if ((key === 'escape' || key === 'p') && !event.repeat && raceUnderway()) openQuitPrompt(); // (P too: in full screen Échap leaves full screen)
}

// --- Quit the race (button or Échap): asks first, the race waits meanwhile ---
let quitPromptOpen = false;
const raceUnderway = () => gameStatus === 'intro' || gameStatus === 'countdown' || gameStatus === 'playing';
function openQuitPrompt() {
    if (quitPromptOpen || !raceUnderway()) return;
    quitPromptOpen = true;
    Object.keys(keysPressed).forEach(k => keysPressed[k] = false);
    updateRaceAudio(false);
    document.getElementById('quit-overlay').style.display = 'flex';
}
function closeQuitPrompt(quit) {
    if (!quitPromptOpen) return;
    quitPromptOpen = false;
    document.getElementById('quit-overlay').style.display = 'none';
    clock.getDelta(); // (no jump after the wait)
    if (quit) returnToMenu();
}
export function handleKeyUp(event) { keysPressed[event.key.toLowerCase()] = false; }

export let cameraTargetDistance = 11;
export function setCameraTargetDistance(value) { cameraTargetDistance = value; }
export const minCameraDistance = 6;
export const maxCameraDistance = 30;
export const zoomSensitivity = 0.5;
export function handleMouseWheel(event) {
    if (gameStatus !== 'playing' && gameStatus !== 'countdown') return;
    event.preventDefault();
    setSavedCameraTargetDistance(THREE.MathUtils.clamp(savedCameraTargetDistance + event.deltaY * zoomSensitivity * 0.02, minCameraDistance, maxCameraDistance));
}

export function setupPostProcessing() {
    const pixelRatio = renderer.getPixelRatio();
    const renderTarget = new THREE.WebGLRenderTarget(window.innerWidth * pixelRatio, window.innerHeight * pixelRatio, {
        type: THREE.HalfFloatType,
        samples: 4,
    });
    composer = new EffectComposer(renderer, renderTarget);
    composer.setPixelRatio(pixelRatio);
    composer.setSize(window.innerWidth, window.innerHeight);
    renderPass = new RenderPass(scene, camera);
    composer.addPass(renderPass);
    // Reflections of the karts on the wet road (mirrored karts, blurred, only where the road is visible)
    roadReflectionPass = new KartReflectionPass({
        scene, camera,
        getKarts: () => [PlayerModule.playerKartGroup, ...aiKarts.map(ai => ai.mesh)],
        getRoad: () => (trackGroup ? trackGroup.getObjectByName('TrackSurface') : null),
        maskHidden: () => [decorGroup, groundMesh],
        lights: [directionalLight, hemiLight, ambientLight],
    });
    roadReflectionPass.enabled = false;
    composer.addPass(roadReflectionPass);
    bloomPass = new UnrealBloomPass(new THREE.Vector2(window.innerWidth, window.innerHeight), 0.35, 0.5, 0.92);
    composer.addPass(bloomPass);
    // Light leaks + chromatic aberration (before tone mapping)
    lensPass = new ShaderPass(LensShader);
    initLensPass(lensPass);
    composer.addPass(lensPass);
    composer.addPass(new OutputPass());
}

function showHUD(visible) {
    document.body.classList.toggle('in-race', visible);
    if (!visible) document.body.classList.remove('hud-in');
}

// Loading screen: shown while a circuit is generated (the build yields between its steps to update it)
export let levelLoading = false;
export function setLoadingProgress(step, fraction) {
    const screen = document.getElementById('loading-screen');
    if (!screen) return;
    screen.querySelector('.loading-step').textContent = step;
    screen.querySelector('.loading-fill').style.width = `${Math.round(fraction * 100)}%`;
}
// The level build fills the bar up to 85 %, the shader warm-up the rest (absolute = true)
export function loadingPause(step, fraction, absolute = false) {
    setLoadingProgress(step, absolute ? fraction : fraction * 0.85);
    return new Promise(resolve => requestAnimationFrame(() => setTimeout(resolve, 0)));
}

export async function startGame(levelNumber, { seed = null } = {}) {
    if (levelLoading) return;
    // A focused menu button would be "clicked" again by the Space key (boost)
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    if (levelSelectOverlay) levelSelectOverlay.style.display = 'none';
    levelResultsOverlay.style.display = 'none';
    const screen = document.getElementById('loading-screen');
    document.body.classList.remove('hud-in');
    levelLoading = true;
    screen?.classList.add('visible');
    await loadingPause('Tracé du parcours…', 0.02);
    try {
        // A championship round: the same seed rebuilds the same track, sky and weather
        if (seed !== null) useSeededRandom(seed);
        try {
            await loadLevel(levelNumber);
            reseedRandom('race'); // (weather and opponents)
            if (trackCurve) beginRace();
        } finally {
            restoreRandom();
        }
        if (trackCurve) {
            await bakeLighting();
            await warmUpRendering();
        }
    } finally {
        levelLoading = false;
        screen?.classList.remove('visible');
    }
    // Everything is ready: the interface slides in (after a first frame of the circuit)
    if (trackCurve) requestAnimationFrame(() => setTimeout(() => document.body.classList.add('hud-in'), 120));
}

// Bounce light (global illumination), baked once the level and its lighting are in place: every lit surface
// receives the light reflected by the ground and the streets around it (see gi.js)
let giReferenceLight = 0;
async function bakeLighting() {
    await loadingPause('Lumière indirecte…', 0.86, true);
    const hide = [];
    scene.traverse(object => {
        if (object.isMesh || object.isInstancedMesh) {
            (Array.isArray(object.material) ? object.material : [object.material]).forEach(addGlobalIllumination);
        }
        if (object.isSky || object.isPoints || object.isSprite || object.name === 'CloudLayer' || object.name === 'NightSky') hide.push(object);
    });
    // The karts are not part of the scenery (they still receive the bounce light)
    [PlayerModule.playerKartGroup, ...aiKarts.map(ai => ai.mesh)].forEach(kart => {
        if (!kart) return;
        hide.push(kart);
        if (kart.userData.fakeShadow) hide.push(kart.userData.fakeShadow);
    });
    // Compile the changed shaders in parallel first (otherwise the view from above compiles them one by one)
    try {
        if (renderer.compileAsync) await renderer.compileAsync(scene, camera);
    } catch (error) {
        console.warn('Shader warm-up', error);
    }
    await loadingPause('Lumière indirecte…', 0.88, true);
    const night = !!baseSky.night;
    bakeGlobalIllumination({
        renderer, scene, hide, night,
        size: isLongRoute ? LONG_TERRAIN_SIZE : TERRAIN_SIZE,
        heightAt: getGroundHeightAt,
        strength: night ? 2.2 : 1.0,
    });
    giReferenceLight = directionalLight.intensity + hemiLight.intensity;
    setGlobalIlluminationScale(1);
}

// Before the race, while the loading screen is up: compile every shader (hidden objects included: night
// lights, weather effects...), then draw a few frames around the circuit so textures and buffers reach the GPU.
// No stutter when the race starts or when something appears for the first time.
async function warmUpRendering() {
    await loadingPause('Préparation des effets…', 0.9, true);
    const hidden = [];
    scene.traverse(object => {
        if (!object.visible && !object.isLight) { hidden.push(object); object.visible = true; }
    });
    try {
        if (renderer.compileAsync) await renderer.compileAsync(scene, camera);
        else renderer.compile(scene, camera);
    } catch (error) {
        console.warn('Shader warm-up', error);
    }
    // One frame with everything drawn (no culling, far chunks and hidden objects included): every buffer and
    // texture is uploaded now, not on the first frames of the flyover that shows the whole circuit
    await loadingPause('Préparation des effets…', 0.91, true);
    const culled = [];
    scene.traverse(object => {
        if (object.frustumCulled) { culled.push(object); object.frustumCulled = false; }
    });
    composer.render();
    culled.forEach(object => { object.frustumCulled = true; });
    hidden.forEach(object => { object.visible = false; });
    const position = camera.position.clone(), quaternion = camera.quaternion.clone();
    sampleSkyColor(true);
    applyAtmosphere();
    const length = trackCurve.getLength(), views = 6;
    for (let k = 0; k < views; k++) {
        const t = (k + 0.5) / views;
        const point = trackCurve.getPointAt(t), ahead = trackCurve.getPointAt((t + 25 / length) % 1);
        camera.position.set(point.x, point.y + trackLiftOffset + 3, point.z);
        camera.lookAt(ahead.x, ahead.y + trackLiftOffset + 1, ahead.z);
        camera.updateMatrixWorld();
        composer.render();
        await loadingPause('Préparation des effets…', 0.91 + 0.09 * (k + 1) / views, true);
    }
    camera.position.copy(position);
    camera.quaternion.copy(quaternion);
    camera.updateMatrixWorld();
}

export function startNextLevel() {
    if (activeRound) {
        // Championship: the next round (only once this one is won), or back to the menu after the final
        const next = currentRound();
        if (next) startChampionshipRound(next.index);
        else returnToMenu();
        return;
    }
    startGame(currentLevel + 1);
}

// --- Every kart of the race, for items, modes and track features ---
// (the same objects for the whole race: items keep references to them)
let raceAgents = [];
let playerAgent = null;
export function getAgents() { return raceAgents; }
export function getPlayerAgent() { return playerAgent; }
function buildAgents() {
    playerAgent = { group: PlayerModule.playerKartGroup, state: PlayerModule.playerState, isPlayer: true, ai: null, progress: 0, out: false, name: 'Toi' };
    raceAgents = [playerAgent, ...aiKarts.map(ai => { const agent = { group: ai.mesh, state: ai.state, isPlayer: false, ai, progress: 0, out: false, name: ai.name }; ai.agent = agent; return agent; })];
}
function refreshAgents() {
    if (!playerAgent) return;
    playerAgent.group = PlayerModule.playerKartGroup;
    playerAgent.progress = gameStatus === 'level_complete' ? Math.max(playerAgent.progress, lapCount) : playerRaceProgress();
    raceAgents.forEach(agent => { if (agent.ai) { agent.progress = agent.ai.lap + agent.ai.progress; agent.out = !!agent.ai.out; } });
}
// Records: which circuit this is (null: a random one, not kept between sessions)
function trackRecordKey() {
    if (getMode() === 'daily') return 'daily-' + dailySeed().key;
    if (getMode() === 'battle') return 'arena';
    return currentLevel <= lastPredefinedLevel ? 'level-' + currentLevel : null;
}

// --- Modes, battle, circuit of the day ---
let menuMode = getMode(); // (battle and the daily circuit are one-off: back to this mode in the menu)
function startBattle() {
    activeRound = null;
    setChallengeBonus(0);
    setMode('battle');
    setLevelOverrides({ arena: true, laps: 99 });
    setWeatherOverride('Ensoleillé');
    startGame(2);
}
function startDaily() {
    activeRound = null;
    setChallengeBonus(0);
    setMode('daily');
    const { seed } = dailySeed();
    setLevelOverrides({ long: false, laps: 3 });
    startGame(lastPredefinedLevel + 1, { seed });
}

// The player took a whole row of coins: the gold badge pops in (restarted if it was already showing)
function showCoinBadge() {
    const badge = document.getElementById('coin-badge');
    if (!badge) return;
    badge.classList.remove('show');
    void badge.offsetWidth; // (restart the animation)
    badge.classList.add('show');
    clearTimeout(showCoinBadge.timer);
    showCoinBadge.timer = setTimeout(() => badge.classList.remove('show'), 2500);
}

// The rules of a mode, shown from the menu before entering it (the championship goes straight in)
let pendingModeStart = null;
function showModeRules(modeKey, start) {
    const page = MODE_RULES[modeKey];
    const overlay = document.getElementById('mode-rules-overlay');
    if (!page || !overlay) { start(); return; }
    overlay.querySelector('.rules-icon').textContent = MODES[modeKey].icon;
    overlay.querySelector('.rules-title').textContent = MODES[modeKey].label;
    overlay.querySelector('.rules-tagline').textContent = page.tagline;
    overlay.querySelector('.rules-list').innerHTML = page.rules.map(([icon, text]) => `<li><span>${icon}</span><div>${text}</div></li>`).join('');
    pendingModeStart = start;
    overlay.style.display = 'flex';
}
function closeModeRules(go) {
    const start = pendingModeStart;
    pendingModeStart = null;
    document.getElementById('mode-rules-overlay').style.display = 'none';
    if (go && start) start();
}

// --- Championship ---
let activeRound = null; // { index, spec } while a championship round is being played
function startChampionshipRound(index) {
    const championship = getChampionship();
    if (!championship) return;
    const spec = championship.plan[index];
    activeRound = { index, spec };
    setMode('race'); // (championship rounds are ordinary races)
    setChallengeBonus(0.04 * index); // each round a little harder than the last (final: +28 %)
    setLevelOverrides({ long: spec.long, style: spec.style, laps: spec.laps, night: spec.night });
    setWeatherOverride(spec.weather);
    startGame(lastPredefinedLevel + 1 + index, { seed: spec.seed });
}
function startChampionship(restart = false) {
    if (restart || !getChampionship() || isChampionshipWon()) newChampionship();
    startChampionshipRound(currentRound().index);
}
function retryLevel() {
    if (activeRound) startChampionshipRound(activeRound.index);
    else if (getMode() === 'battle') startBattle();
    else if (getMode() === 'daily') startDaily();
    else startGame(currentLevel);
}
function refreshChampionshipMenu() {
    const button = document.querySelector('[data-championship]');
    if (!button) return;
    const championship = getChampionship();
    const round = currentRound();
    const inProgress = championship && round && (round.index > 0 || championship.results.some(r => r));
    button.querySelector('.lvl-laps').textContent = !championship || !round
        ? `${ROUNDS} manches · gagne chacune pour avancer`
        : `Manche ${round.index + 1}/${ROUNDS} · ${describeRound(round.spec)}`;
    button.querySelector('.lvl-name').textContent = inProgress ? 'Championnat · continuer' : isChampionshipWon() ? 'Nouveau championnat' : 'Championnat';
    const restart = document.getElementById('championship-restart');
    if (restart) restart.style.display = inProgress ? '' : 'none';
}
// Menu: selected mode, and the garage (vehicle, colours unlocked by the championship, the 3D showroom)
function refreshGarage() {
    document.querySelectorAll('.mode-button').forEach(button => button.classList.toggle('active', button.dataset.mode === menuMode));
    const garage = document.getElementById('garage');
    if (!garage) return;
    const unlocked = unlockedColorCount();
    const current = playerColor();
    const vehicle = playerVehicleKey();
    const css = hex => '#' + hex.toString(16).padStart(6, '0');
    garage.innerHTML = `
        <div class="garage-row"><span class="garage-label">Véhicule</span>${Object.entries(VEHICLES).map(([key, v]) =>
            `<button class="class-button${vehicle === key ? ' active' : ''}" data-vehicle="${key}" title="${v.blurb}">${v.icon} ${v.label}</button>`).join('')}
            <button class="class-button showroom-open" title="Voir les véhicules en 3D">👀 Voir en 3D</button></div>
        <div class="garage-blurb">${VEHICLES[vehicle].blurb}</div>
        <div class="garage-row"><span class="garage-label">Couleur</span>${KART_COLORS.map((color, i) => i < unlocked
            ? `<button class="color-swatch${color === current ? ' active' : ''}" data-color="${color}" style="background:${css(color)}" title="Couleur ${i + 1}"></button>`
            : `<span class="color-swatch locked" title="${i === KART_COLORS.length - 1 ? 'Gagne le championnat' : `Gagne la manche ${i - 3} du championnat`}">🔒</span>`).join('')}</div>`;
    garage.querySelectorAll('.class-button[data-vehicle]').forEach(button => button.addEventListener('click', () => { setPlayerVehicle(button.dataset.vehicle); refreshGarage(); }));
    garage.querySelector('.showroom-open')?.addEventListener('click', () => openShowroom(vehicle, key => { setPlayerVehicle(key); refreshGarage(); }));
    garage.querySelectorAll('.color-swatch[data-color]').forEach(button => button.addEventListener('click', () => { setPlayerColor(Number(button.dataset.color)); refreshGarage(); }));
}

// Progress of the championship as a row of 8 badges (won / to play / locked)
function championshipProgressHTML() {
    const championship = getChampionship();
    if (!championship) return '';
    return '<div class="champ-progress">' + championship.plan.map((spec, i) => {
        const state = i < championship.round ? 'won' : i === championship.round ? 'next' : 'locked';
        return `<span class="champ-round ${state}" title="${describeRound(spec)}">${state === 'won' ? '🏆' : state === 'locked' ? '🔒' : i + 1}</span>`;
    }).join('') + '</div>';
}

function returnToMenu() {
    document.getElementById('intro-prompt')?.classList.remove('visible');
    resetWeather();
    applyAtmosphere(true);
    levelResultsOverlay.style.display = 'none';
    levelSelectOverlay.style.display = 'flex';
    setGameStatus('level_select');
    PlayerModule.clearWrongWay();
    activeRound = null;
    endMode();
    clearItems();
    setMode(menuMode);
    refreshChampionshipMenu();
    refreshGarage();
    showHUD(false);
    showCountdown('');
}

function beginRace() {
    // Long routes: the island is ~2.7 km across, see all of it from the flyover (and the islands out at sea)
    camera.far = isLongRoute ? 4500 : 1700;
    camera.updateProjectionMatrix();
    clearSkidMarks();
    clearItems();
    // The mode: opponents or not, items or not, endless (elimination, battle) or timed (drift)
    const rules = modeRules();
    if (rules.endless || rules.timeLimit) setTargetLaps(99);
    resetRaceState();
    buildAgents();
    beginMode(trackRecordKey(), raceAgents, playerColor());
    setCoinRushListener(driver => { if (driver.isPlayer) showCoinBadge(); });
    setHitListener(agent => {
        const result = onHit(agent);
        if (!result) return;
        // Battle: say who lost a life, and who is out
        if (agent.isPlayer) flashBanner(result.out ? 'ÉLIMINÉ !' : `TOUCHÉ !  ·  ${result.lives} vie${result.lives > 1 ? 's' : ''}`);
        else if (result.out) flashBanner(`${agent.name || 'Un adversaire'} est éliminé !`);
    });
    itemBoxes.forEach(box => { box.disabled = !rules.items; if (box.mesh) box.mesh.visible = rules.items; if (!rules.items) box.visible = false; });
    setModeHUD('');
    const coinDisplay = document.getElementById('coin-display');
    if (coinDisplay) coinDisplay.style.display = rules.coins ? '' : 'none';
    initHUD();
    drawTrackOnMap();
    showHUD(true);
    countdownTimer = 3.0;
    goTimer = 0;
    // Random weather for this race (constant or evolving), timed on the expected race duration
    const expectedDuration = targetLaps * trackCurve.getLength() / 21;
    const scenario = startWeather(pickWeather(trackStyle), expectedDuration);
    applyAtmosphere(true);
    // Flyover of the whole track until the player presses Space
    introAngle = Math.random() * Math.PI * 2;
    showIntroPrompt(scenario);
    setGameStatus('intro');
    updateRank(true);
}

const levelNames = { 1: 'Prairie', 2: 'Ovale vallonné', 3: 'Les hauteurs', 4: 'Coucher de soleil', 5: 'Grand Prix', 6: 'Col alpin', 7: 'Montagnes russes' };
const styleNames = { plaine: 'plaine', collines: 'collines', montagne: 'montagne' };
function showIntroPrompt(scenario) {
    const prompt = document.getElementById('intro-prompt');
    if (!prompt) return;
    const layoutNames = { boucle: 'sinueux', epingles: 'épingles', huit: 'en huit avec pont', sommet: 'ascension du sommet' };
    const name = isLongRoute ? `Grande traversée · ${(trackCurve.getLength() / 1000).toFixed(1).replace('.', ',')} km`
        : levelNames[currentLevel] || `Circuit aléatoire · ${styleNames[trackStyle] || trackStyle} · ${layoutNames[trackLayout] || trackLayout}`;
    const mode = MODES[getMode()];
    const title = getMode() === 'battle' ? 'Arène de bataille' : name;
    prompt.querySelector('.intro-title').textContent = activeRound ? `🏆 Manche ${activeRound.index + 1}/${ROUNDS} · ${name}` : (getMode() !== 'race' ? `${mode.icon} ${mode.label} · ` : '') + title;
    const length = getMode() === 'drift' ? `${mode.timeLimit} s pour marquer` : getMode() === 'battle' ? '3 vies · le dernier debout gagne'
        : getMode() === 'elimination' ? 'le dernier de chaque tour est éliminé' : targetLaps > 1 ? `${targetLaps} tours` : '1 tour';
    const rivalNow = rival();
    const rivalLine = mode.opponents && rivalNow && aiKarts.some(ai => ai.isRival) ? `  ·  😤 Rival : ${rivalNow.name}` : '';
    prompt.querySelector('.intro-details').textContent = `${length}  ·  ${baseSky.night && scenario.name === 'Ensoleillé' ? '✨ Ciel étoilé' : `${scenario.icon} ${scenario.name}`}${baseSky.night ? '  ·  🌙 Nuit' : ''}${rivalLine}`;
    prompt.classList.add('visible');
}

// Sounds of the race: the player's kart, and the opponent closest to the camera
const raceAudio = { state: null, throttle: 0, boosting: false, wet: 0 };
function updateRaceAudio(active) {
    let rival = null, nearest = Infinity;
    aiKarts.forEach(ai => {
        const distance = ai.mesh ? ai.mesh.position.distanceToSquared(camera.position) : Infinity;
        if (distance < nearest) { nearest = distance; rival = ai; }
    });
    raceAudio.state = PlayerModule.playerState;
    raceAudio.throttle = gameStatus === 'playing' && (keysPressed['z'] || keysPressed['w'] || keysPressed['arrowup']) ? 1 : 0;
    raceAudio.boosting = boostActive;
    raceAudio.wet = weather.wet;
    updateAudio(raceAudio, rival, camera, active);
}

function idleKarts(deltaTime, time) {
    if (PlayerModule.playerKartGroup) shakeKart(PlayerModule.playerKartGroup, 0, deltaTime, time);
    aiKarts.forEach(ai => shakeKart(ai.mesh, 0, deltaTime, time));
}

function startCountdown() {
    document.getElementById('intro-prompt')?.classList.remove('visible');
    cameraRoadT = lastKnownPlayerT;
    countdownTimer = 3.0;
    setGameStatus('countdown');
}

// Camera circling high above the track, framing all of it
const introCenter = new THREE.Vector3();
function updateIntroCamera(deltaTime) {
    if (!trackSamples) return;
    let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity, sumY = 0;
    trackSamples.forEach(p => { minX = Math.min(minX, p.x); maxX = Math.max(maxX, p.x); minZ = Math.min(minZ, p.z); maxZ = Math.max(maxZ, p.z); sumY += p.y; });
    introCenter.set((minX + maxX) / 2, sumY / trackSamples.length, (minZ + maxZ) / 2);
    const extent = Math.max(maxX - minX, maxZ - minZ);
    const radius = extent * 0.75 + 40;
    introAngle += deltaTime * 0.12;
    camera.position.set(introCenter.x + Math.cos(introAngle) * radius, introCenter.y + 40 + radius * 0.45, introCenter.z + Math.sin(introAngle) * radius);
    camera.lookAt(introCenter);
    camera.fov = THREE.MathUtils.lerp(camera.fov, 55, 1 - Math.exp(-3 * deltaTime));
    baseFov = camera.fov; // the race camera picks up from here (no jump at the countdown)
    camera.updateProjectionMatrix();
}

// Kart reflections on the road: fade in as the asphalt gets wet
function updateRoadReflections() {
    if (!roadReflectionPass) return;
    const road = trackGroup ? trackGroup.getObjectByName('TrackSurface') : null;
    const strength = THREE.MathUtils.smoothstep(weather.wet, 0.3, 0.95);
    const active = !!road && strength > 0.02 && effectiveQuality().roadReflections && gameStatus !== 'level_select';
    roadReflectionPass.enabled = active;
    roadReflectionPass.strength = 0.85 * strength; // (scaled per pixel by the viewing angle: faint near, strong far)
}

export function resetRaceState() {
    lapCount = 0;
    currentCheckpointIndex = 0;
    checkpoints.forEach(cp => { if (cp) cp.passed = false; });
    canCompleteLap = false;
    justCompletedLap = false;
    raceTime = 0;
    lapStartTime = 0;
    bestLapTime = Infinity;
    setItemHUD(null);
    setLapHUD(lapCount, targetLaps);
    setPositionHUD(numAiKarts + 1, numAiKarts + 1);
    setSpeedHUD(0, false);
    setTimeHUD(0);
    setStatusMessage('');

    setIsCurrentlyInTunnel(false);
    tunnelLights.forEach(light => light.intensity = 0);

    PlayerModule.setPlayerIsRespawning(false);
    PlayerModule.setPlayerRespawnTimer(0);
    PlayerModule.setPlayerSlowdownTimer(0);
    PlayerModule.setBoostActive(false);
    PlayerModule.setPlayerHasItem(null);
    PlayerModule.playerVelocity.set(0, 0, 0);
    Object.keys(keysPressed).forEach(k => keysPressed[k] = false);
}

export function onLapCompleted(lap) {
    const lapTime = raceTime - lapStartTime;
    lapStartTime = raceTime;
    bestLapTime = Math.min(bestLapTime, lapTime);
    const record = onPlayerLap(lapTime); // (time trial: best lap and ghost)
    if (lap < targetLaps && !modeRules().battle) {
        flashBanner(record ? `NOUVEAU RECORD  ·  ${formatTime(lapTime)}` : lap === targetLaps - 1 ? 'DERNIER TOUR !' : `TOUR ${lap + 1}  ·  ${formatTime(lapTime)}`);
    }
}
export function currentLapTime() { return raceTime - lapStartTime; }

// Mode line in the HUD (score, lives, record...)
let lastModeText = null;
function setModeHUD(text) {
    if (text === lastModeText) return;
    lastModeText = text;
    const element = document.getElementById('mode-display');
    if (!element) return;
    element.textContent = text;
    element.classList.toggle('visible', !!text);
}
function setCoinHUD(coins) {
    const element = document.getElementById('coin-display');
    if (element) element.textContent = `🪙 ${coins}`;
}

let raceFinishedNormally = false;
export function showLevelResults(modeEnd = null) {
    if (gameStatus === 'level_complete') return;
    const finishedRace = !modeEnd; // (crossed the line on the last lap)
    raceFinishedNormally = finishedRace;
    PlayerModule.clearWrongWay();
    refreshAgents();
    setGameStatus('level_complete');
    const finalRankData = updateRank(true);
    const rules = modeRules();
    const total = rules.opponents ? raceAgents.length : 1;
    const rank = modeEnd && modeEnd.rank ? modeEnd.rank : rules.opponents ? (finalRankData ? finalRankData.rank : '?') : 1;
    const medal = !rules.opponents ? '⏱️' : rank === 1 ? '🏆' : rank === 2 ? '🥈' : rank === 3 ? '🥉' : '🏁';
    if (rank === 1) launchFireworks(camera); // fireworks for a win
    const modeInfo = modeResults({ player: playerAgent, raceTime, finished: finishedRace, agents: raceAgents });
    // Adaptive difficulty (ordinary races only): the player's pace against the best opponent
    let skillTrend = '';
    if (getMode() === 'race' || getMode() === 'daily') {
        const bestOpponent = Math.max(...aiKarts.map(kart => kart.lap + kart.progress));
        const paceRatio = bestOpponent > 0.05 ? targetLaps / bestOpponent : 1;
        const skillChange = recordRaceResult(rank, paceRatio);
        skillTrend = skillChange > 0.001 ? ' ▲' : skillChange < -0.001 ? ' ▼' : '';
    }
    // Rival: did the player finish ahead of them?
    let rivalLine = '';
    if (rules.opponents && !rules.battle) {
        const rivalKart = aiKarts.find(ai => ai.isRival);
        const playerProgress = finishedRace ? targetLaps : playerAgent.progress;
        const winner = aiKarts.filter(ai => !ai.out || getMode() !== 'elimination').reduce((best, ai) => (!best || ai.lap + ai.progress > best.lap + best.progress ? ai : best), null);
        const playerAhead = rivalKart ? (rivalKart.out && !playerAgent.out) || playerProgress > rivalKart.lap + rivalKart.progress : rank === 1;
        rivalLine = recordRivalry(playerAhead, rank > 1 && winner ? winner.name : null);
    }
    // Championship: only a win opens the next round
    let title = modeInfo && modeInfo.title ? modeInfo.title : `Niveau ${currentLevel > lastPredefinedLevel ? 'aléatoire' : currentLevel} terminé !`;
    let nextLabel = 'Niveau suivant', retryLabel = 'Rejouer', nextOpen = getMode() !== 'battle' && getMode() !== 'daily', progress = '';
    if (!nextOpen) nextLabel = '—';
    if (activeRound) {
        const won = recordRound(activeRound.index, rank, raceTime);
        const number = `Manche ${activeRound.index + 1}/${ROUNDS}`;
        if (won && isChampionshipWon()) {
            title = '🏆 Champion ! Tu as remporté le championnat !';
            nextLabel = 'Menu';
        } else if (won) {
            title = `${number} gagnée !`;
            nextLabel = 'Manche suivante';
        } else if (getChampionship().round > activeRound.index) {
            title = `${number} : déjà gagnée, la suivante reste ouverte`; // (a won round replayed)
            nextLabel = isChampionshipWon() ? 'Menu' : 'Manche suivante';
        } else {
            title = `${number} : gagne-la pour passer à la suivante`;
            nextLabel = 'Manche suivante 🔒';
            nextOpen = false;
        }
        retryLabel = 'Rejouer la manche';
        progress = championshipProgressHTML();
    }
    nextLevelButton.textContent = nextLabel;
    document.getElementById('retry-button').textContent = retryLabel;
    const stats = [['Temps total', formatTime(raceTime)], ['Meilleur tour', isFinite(bestLapTime) ? formatTime(bestLapTime) : '-']];
    if (rules.opponents) stats.push(['Niveau des adversaires', `${Math.round(aiSkill() * 100)} %${skillTrend}`]);
    if (getMode() === 'drift' || rules.battle) stats.length = 0;
    if (modeInfo) stats.push(...modeInfo.lines);
    resultMessageElement.innerHTML = `
        <div class="result-medal">${medal}</div>
        <div class="result-title">${title}</div>${progress}
        ${rules.opponents ? `<div class="result-rank">${rank}<sup>${rank === 1 ? 'er' : 'e'}</sup> <span>/ ${total}</span></div>` : ''}
        ${rivalLine ? `<div class="result-rival">${rivalLine}</div>` : ''}
        <div class="result-stats">${stats.map(([label, value]) => `<div><span>${label}</span><strong>${value}</strong></div>`).join('')}</div>`;
    nextLevelButton.disabled = !nextOpen;
    levelResultsOverlay.style.display = 'flex';
    setStatusMessage('');
}

// Race position = laps done + progress along the current lap
function playerRaceProgress() {
    let t = getPlayerProgressT(PlayerModule.playerKartGroup);
    if (currentCheckpointIndex === 0 && t > 0.5) t -= 1; // Still behind the start line
    return lapCount + t;
}

export function updateRank(forceUpdate = false) {
    if (gameStatus !== 'playing' && gameStatus !== 'countdown' && !forceUpdate) return null;
    if (!PlayerModule.playerKartGroup) return null;
    const playerProgress = gameStatus === 'level_complete' && raceFinishedNormally ? targetLaps : playerRaceProgress();
    let rank = 1, total = 1;
    if (modeRules().battle && playerAgent) {
        // Battle: ranked by lives left (the track position means nothing in the arena)
        const field = raceAgents.filter(a => !a.isPlayer && !a.out);
        const mine = playerAgent.out ? 0 : livesOf(playerAgent) ?? 0;
        total = field.length + 1;
        rank = playerAgent.out ? total : 1 + field.filter(a => (livesOf(a) ?? 0) > mine).length;
        setPositionHUD(rank, total);
        return forceUpdate ? { rank, total } : null;
    }
    aiKarts.forEach(ai => {
        if (ai.out) return; // (eliminated, or not racing in this mode)
        total++;
        if (ai.lap + ai.progress > playerProgress) rank++;
    });
    setPositionHUD(rank, total);
    if (forceUpdate) return { rank, total };
    return null;
}

export let frameCounter = 0;
const cameraTargetPosition = new THREE.Vector3();
const lensForward = new THREE.Vector3();
const cameraLookTarget = new THREE.Vector3();
const smoothedLookTarget = new THREE.Vector3();
const cameraOffset = new THREE.Vector3();
const kartForward = new THREE.Vector3();
let cloudShadowIndex = 0;

function computeCameraTarget(distance, height) {
    const kart = PlayerModule.playerKartGroup;
    cameraOffset.set(0, height, -distance).applyQuaternion(kart.quaternion);
    cameraTargetPosition.copy(kart.position).add(cameraOffset);
    kartForward.set(0, 0, 1).applyQuaternion(kart.quaternion);
    const tallness = Math.max(0, (PlayerModule.playerState.vehicle?.height ?? 1.85) - 1.85); // (aims over a tall vehicle's roof)
    cameraLookTarget.copy(kart.position).addScaledVector(kartForward, 4);
    cameraLookTarget.y += 1.4 + tallness * 0.7;
}

// Keeps a camera position over the road: between the road edges and above the surface
// (and under the roof inside tunnels), whatever the kart is doing.
const roadPoint = new THREE.Vector3();
const roadTangent = new THREE.Vector3();
const BRIDGE_DECK_UNDERSIDE = 2.2; // keep the camera this far under a bridge's road surface
const roadSide = new THREE.Vector3();
let cameraRoadT = 0;
function constrainOverRoad(position, minHeight, maxHeight) {
    if (!trackCurve) return;
    cameraRoadT = getProgressT(position, cameraRoadT);
    trackCurve.getPointAt(cameraRoadT, roadPoint);
    trackCurve.getTangentAt(cameraRoadT, roadTangent);
    roadSide.set(roadTangent.z, 0, -roadTangent.x).normalize();
    const lateral = (position.x - roadPoint.x) * roadSide.x + (position.z - roadPoint.z) * roadSide.z;
    const limit = widthAt(cameraRoadT) / 2 - 0.6;
    if (Math.abs(lateral) > limit) position.addScaledVector(roadSide, Math.sign(lateral) * limit - lateral);
    const roadY = roadPoint.y + trackLiftOffset;
    // Under a bridge deck: stay below it
    const roof = roofHeightAt(position.x, position.z);
    const underDeck = roof > roadY + 3 && roof < roadY + 20 && !isTInTunnel(cameraRoadT) ? roof - BRIDGE_DECK_UNDERSIDE : Infinity;
    position.y = THREE.MathUtils.clamp(position.y, roadY + minHeight, Math.max(roadY + minHeight, Math.min(roadY + maxHeight, underDeck)));
}

function snapCamera() {
    if (!PlayerModule.playerKartGroup) return;
    cameraRoadT = lastKnownPlayerT;
    cameraTargetDistance = savedCameraTargetDistance;
    // Start high and swoop down during the countdown
    computeCameraTarget(cameraTargetDistance + 14, 14);
    constrainOverRoad(cameraTargetPosition, 1.5, Infinity);
    camera.position.copy(cameraTargetPosition);
    smoothedLookTarget.copy(cameraLookTarget);
    camera.lookAt(smoothedLookTarget);
}

// Boost: a "dolly zoom". The field of view widens a lot (much stronger perspective: the road and scenery
// stretch away) while the camera moves in by exactly what keeps the kart the same size on screen;
// everything eases back once the boost is over.
let boostView = 0;
let baseFov = 62; // field of view without the boost (speed only), smoothed
let usualCameraDistance = 11; // the camera's real distance to the kart without the boost (bends, kerbs... included)
const BOOST_FOV = 30;
function updateCamera(deltaTime) {
    const kart = PlayerModule.playerKartGroup;
    if (!kart) return;
    const boosting = boostActive && gameStatus === 'playing' && !PlayerModule.playerIsRespawning;
    boostView += ((boosting ? 1 : 0) - boostView) * (1 - Math.exp(-(boosting ? 5 : 2.2) * deltaTime));
    const boostEase = boostView * boostView * (3 - 2 * boostView);
    // Field of view: speed feel, plus the boost's wide angle
    const speedRatio = THREE.MathUtils.clamp(Math.abs(playerForwardSpeed) / 26, 0, 1.6);
    baseFov = THREE.MathUtils.lerp(baseFov, 62 + speedRatio * 8, 1 - Math.exp(-6 * deltaTime));
    const boostFov = baseFov + BOOST_FOV * boostEase;
    // Size on screen ~ 1 / (distance x tan(fov / 2)): the distance that keeps the kart's size at this wider angle
    const toRadians = THREE.MathUtils.degToRad, halfTan = fov => Math.tan(toRadians(fov) / 2);
    const dolly = halfTan(baseFov) / halfTan(boostFov);
    // Tunnels: zoom in close behind the kart, starting just before the entrance
    const lapLength = trackCurve ? trackCurve.getLength() : 1;
    const tunnelView = isCurrentlyInTunnel || isTInTunnel(lastKnownPlayerT + 18 / lapLength) || isTInTunnel(cameraRoadT);
    // (a tall vehicle, the buggy or the truck, would fill the screen from that close: a little further and higher,
    // so the road shows over its roof)
    const vehicleHeight = PlayerModule.playerState.vehicle?.height ?? 1.85;
    const tallness = Math.max(0, vehicleHeight - 1.85);
    const targetDist = tunnelView ? Math.min(tunnelCameraDistance + tallness * 2.4, savedCameraTargetDistance) : savedCameraTargetDistance;
    cameraTargetDistance = THREE.MathUtils.lerp(cameraTargetDistance, targetDist, Math.min(1, 4 * deltaTime));
    const openHeight = THREE.MathUtils.mapLinear(cameraTargetDistance, minCameraDistance, maxCameraDistance, 3.2, 11) + tallness;
    const targetHeight = tunnelView ? Math.min(tunnelCameraHeight + tallness * 1.6, openHeight) : openHeight;
    computeCameraTarget(cameraTargetDistance * dolly, targetHeight * dolly);

    // Always over the road: above its surface, between its edges, under the tunnel roof
    const maxHeight = tunnelView ? tunnelHeightOffset + tunnelRadius - 1.5 : Infinity;
    constrainOverRoad(cameraTargetPosition, 1.5, maxHeight);
    // Tighter follow in tunnels, so speed doesn't pull the camera back from the kart
    const followRate = gameStatus === 'countdown' ? 2.2 : tunnelView ? 16 : THREE.MathUtils.lerp(7, 18, boostEase); // (at boost speed the lag would shrink the kart)
    const follow = 1 - Math.exp(-followRate * deltaTime);
    // Far off (respawn, teleport): jump straight behind the kart instead of crawling along the road
    if (gameStatus !== 'countdown' && camera.position.distanceTo(cameraTargetPosition) > 30) {
        camera.position.copy(cameraTargetPosition);
        cameraRoadT = lastKnownPlayerT;
    }
    camera.position.lerp(cameraTargetPosition, follow);
    if (gameStatus !== 'countdown') constrainOverRoad(camera.position, 1.3, maxHeight);
    smoothedLookTarget.lerp(cameraLookTarget, 1 - Math.exp(-12 * deltaTime));
    camera.lookAt(smoothedLookTarget);

    // The angle matching where the camera really is (it trails its target, more so at boost speed):
    // the kart keeps exactly its size while the camera closes in and the perspective opens up
    const actual = Math.max(0.5, camera.position.distanceTo(kart.position));
    let fov = baseFov;
    if (boostEase > 0.01) {
        const matched = 2 * THREE.MathUtils.radToDeg(Math.atan(halfTan(baseFov) * usualCameraDistance / actual));
        // (a little narrower than usual while the camera catches up with the accelerating kart)
        fov = THREE.MathUtils.lerp(baseFov, THREE.MathUtils.clamp(matched, baseFov - 10, boostFov + 6), Math.min(1, boostEase * 4)); // (no snap at the very end)
    } else {
        usualCameraDistance += (actual - usualCameraDistance) * (1 - Math.exp(-3 * deltaTime));
    }
    camera.fov = fov;
    camera.updateProjectionMatrix();
}

// The sun's shadow camera follows the player so shadows are sharp wherever the race is.
// It moves in whole shadow-map texels (in the light's own axes), so shadow edges don't shimmer as it follows.
const shadowSide = new THREE.Vector3(), shadowUp = new THREE.Vector3(), shadowCenter = new THREE.Vector3();
function updateSunShadow() {
    const kart = PlayerModule.playerKartGroup;
    shadowCenter.copy(kart ? kart.position : new THREE.Vector3());
    const cam = directionalLight.shadow.camera;
    const texel = (cam.right - cam.left) / directionalLight.shadow.mapSize.x;
    shadowSide.set(0, 1, 0).cross(sunDirection);
    if (shadowSide.lengthSq() < 1e-6) shadowSide.set(1, 0, 0);
    shadowSide.normalize();
    shadowUp.crossVectors(sunDirection, shadowSide).normalize();
    const along = shadowCenter.dot(sunDirection);
    const x = Math.round(shadowCenter.dot(shadowSide) / texel) * texel;
    const y = Math.round(shadowCenter.dot(shadowUp) / texel) * texel;
    const center = shadowCenter.set(0, 0, 0).addScaledVector(shadowSide, x).addScaledVector(shadowUp, y).addScaledVector(sunDirection, along);
    directionalLight.target.position.copy(center);
    directionalLight.position.copy(center).addScaledVector(sunDirection, 150);
    directionalLight.target.updateMatrixWorld();
}

function updateAmbient(deltaTime, time) {
    airplanes.forEach(airplane => { airplane.position.x += airplaneSpeed * deltaTime; if (airplane.position.x > skySpread * 1.2) { airplane.position.x = -skySpread * 1.2; airplane.position.z = (Math.random() - 0.5) * skySpread; airplane.position.y = airplaneBaseY + Math.random() * 6; } });
    cloudShadows.forEach(shadow => { shadow.position.x += cloudShadowDriftSpeed * deltaTime; if (shadow.position.x > cloudShadowBounds) { shadow.position.x = -cloudShadowBounds; shadow.position.z = (Math.random() - 0.5) * cloudShadowBounds * 2; } });
    if (cloudShadows.length) {
        // Re-seat one cloud shadow per frame on the terrain
        const shadow = cloudShadows[cloudShadowIndex++ % cloudShadows.length];
        shadow.position.y = getGroundHeightAt(shadow.position.x, shadow.position.z) + 0.3;
    }
    updateBirds(deltaTime, time);
    updateLife(deltaTime, time, camera, !!baseSky.night, [PlayerModule.playerKartGroup, ...aiKarts.map(ai => ai.mesh)]);

    // Item boxes: spin, bob, shimmer, respawn with a grow animation
    itemBoxMaterial.emissive.setHSL((time * 0.15) % 1, 0.6, 0.55);
    itemBoxes.forEach(box => {
        if (box.disabled) return; // (modes without items)
        if (!box.mesh) return;
        if (box.visible) {
            box.mesh.rotation.y += 1.2 * deltaTime;
            box.mesh.rotation.x += 0.6 * deltaTime;
            box.mesh.position.y = box.baseY + Math.sin(time * 2.5 + box.phase) * 0.18;
            if (box.mesh.scale.x < 1) box.mesh.scale.setScalar(Math.min(1, box.mesh.scale.x + deltaTime * 3));
        } else {
            box.respawnTimer -= deltaTime;
            if (box.respawnTimer <= 0) {
                box.visible = true;
                box.mesh.visible = true;
                box.mesh.scale.setScalar(0.05);
            }
        }
    });
}

function updateTunnelState() {
    const kart = PlayerModule.playerKartGroup;
    if (!kart) return;
    const isInTunnel = isTInTunnel(getPlayerProgressT(kart));
    if (isInTunnel !== isCurrentlyInTunnel) {
        setIsCurrentlyInTunnel(isInTunnel);
        tunnelLights.forEach(light => light.intensity = isInTunnel ? tunnelLightIntensity : 0);
    }
}

// --- Headlights: on automatically in dark weather (or at dusk) and inside tunnels ---
let weatherLightsOn = false;
let weatherLightLevel = 0;
let tunnelDarkness = 0;
function weatherDarkness() {
    const lowSun = baseSky.night ? 1 : baseSky.elevation < 8 ? 0.3 : 0;
    return weather.cloud * 0.5 + weather.rain * 0.3 + weather.storm * 0.2 + weather.fog * 0.35 + weather.snow * 0.15 + lowSun;
}
const headlightSlots = Array.from({ length: 8 }, () => ({ position: new THREE.Vector3(), direction: new THREE.Vector3(), level: 0 }));
const litKarts = [];
function updateKartLights(deltaTime) {
    const darkness = weatherDarkness();
    if (!weatherLightsOn && darkness > 0.55) weatherLightsOn = true;
    if (weatherLightsOn && darkness < 0.45) weatherLightsOn = false;
    weatherLightLevel = THREE.MathUtils.clamp(weatherLightLevel + (weatherLightsOn ? 1 : -1) * deltaTime * 1.5, 0, 1);
    const tunnelLevel = 1;
    const kart = PlayerModule.playerKartGroup;
    if (kart) setKartLights(kart, isCurrentlyInTunnel ? tunnelLevel : weatherLightLevel);
    aiKarts.forEach(ai => setKartLights(ai.mesh, isTInTunnel(ai.progress) ? tunnelLevel : weatherLightLevel));
    setHeadlightAtmosphere(Math.max(weather.fog, weather.rain, weather.snow * 0.7, tunnelDarkness * 0.6), Math.min(1, Math.max(darkness, tunnelDarkness)));
    // Their light on the road and the ground (computed by the surface shaders)
    litKarts.length = 0;
    [kart, ...aiKarts.map(ai => ai.mesh)].forEach((mesh, i) => {
        if (mesh && i < headlightSlots.length) litKarts.push(kartHeadlight(mesh, headlightSlots[i]));
    });
    setKartHeadlights(litKarts);
    const insideTarget = (gameStatus === 'playing' || gameStatus === 'level_complete') && isCurrentlyInTunnel ? 1 : 0;
    tunnelDarkness += (insideTarget - tunnelDarkness) * Math.min(1, deltaTime * 4);
}

// --- Adaptive quality: step down while the framerate is too low (target: never below 30 fps) ---
let fpsFrames = 0, fpsTime = 0, lastQualityChange = -10;
// Tunnels reset the quality: entering one restores the top quality, which is kept after the exit
// (it is only lowered again if the framerate then stays under 30 fps for a few seconds)
let wasInTunnel = false;
function effectiveQuality() {
    return currentQuality();
}
function updateTunnelQuality() {
    const inTunnel = isCurrentlyInTunnel && gameStatus === 'playing';
    if (inTunnel && !wasInTunnel && qualityIndex > 0) {
        setQualityIndex(0);
        lowFpsSeconds = 0;
        applyQuality();
        console.info('Qualité graphique restaurée au maximum (tunnel)');
    }
    wasInTunnel = inTunnel;
}

function applyQuality() {
    const q = effectiveQuality();
    applyRenderResolution();
    applyDecorDensity(decorGroup, q.decor);
    setPrecipitationDensity(q.decor);
    setWheelEffectsDensity(q.name === 'minimal' ? 0 : Math.min(1, 0.4 + q.decor));
    if (decorGroup) setWaterQuality(decorGroup, q.reflection > 0);
    directionalLight.castShadow = q.shadows;
    if (bloomPass) bloomPass.enabled = q.bloom;
}
// Only lowers the 3D complexity when the framerate STAYS under 30 fps (3 one-second checks in a row)
const LOW_FPS = 30;
const LOW_FPS_SECONDS = 3;
let lowFpsSeconds = 0;
// Discreet frame-rate counter (bottom right corner), refreshed twice a second
let fpsCounterFrames = 0, fpsCounterTime = 0;
const fpsCounterElement = document.getElementById('fps-counter');
function updateFpsCounter(rawDelta) {
    if (!fpsCounterElement) return;
    fpsCounterFrames++;
    fpsCounterTime += rawDelta;
    if (fpsCounterTime < 0.5) return;
    const fps = Math.round(fpsCounterFrames / fpsCounterTime);
    fpsCounterFrames = 0; fpsCounterTime = 0;
    fpsCounterElement.textContent = `${fps} fps · ${effectiveQuality().name} · ${renderer.domElement.width}×${renderer.domElement.height}`;
    fpsCounterElement.classList.toggle('low', fps < 30);
}

function monitorFramerate(rawDelta) {
    const racing = gameStatus === 'playing' || gameStatus === 'countdown' || gameStatus === 'intro';
    if (!racing || isCurrentlyInTunnel || rawDelta > 0.25 || document.hidden) { fpsFrames = 0; fpsTime = 0; lowFpsSeconds = 0; return; } // ignore loads and tab switches
    fpsFrames++;
    fpsTime += rawDelta;
    if (fpsTime < 1.0) return;
    const fps = fpsFrames / fpsTime;
    fpsFrames = 0; fpsTime = 0;
    lowFpsSeconds = fps < LOW_FPS ? lowFpsSeconds + 1 : 0;
    if (lowFpsSeconds >= LOW_FPS_SECONDS && qualityIndex < qualityLevels.length - 1) {
        setQualityIndex(qualityIndex + 1);
        lowFpsSeconds = 0;
        lastQualityChange = gameTime;
        applyQuality();
        console.info(`Qualité graphique abaissée à "${currentQuality().name}" (${fps.toFixed(0)} fps pendant ${LOW_FPS_SECONDS} s)`);
    }
}

export function animate() {
    requestAnimationFrame(animate);
    if (levelLoading) { clock.getDelta(); return; } // the level is being built: nothing to update or draw
    if (quitPromptOpen) { clock.getDelta(); return; } // "quit the race?": the race waits (the last frame stays on screen)
    if (showroomOpen()) { clock.getDelta(); return; } // (the showroom has its own little scene: the menu behind it waits)
    const rawDelta = clock.getDelta();
    const deltaTime = Math.min(rawDelta, 0.05);
    gameTime += deltaTime;
    monitorFramerate(rawDelta);
    updateWater(deltaTime);
    const weatherMessage = updateWeather(deltaTime, gameTime, raceTime, camera, gameStatus === 'playing');
    if (weather.strikes !== lastStrike) { lastStrike = weather.strikes; strikeLightning(camera, getGroundHeightAt); }
    updateLightning(deltaTime);
    if (weatherMessage) flashBanner(weatherMessage);
    updateKartLights(deltaTime);
    applyAtmosphere();
    setWeatherHUD(weather, !!baseSky.night);
    const time = gameTime;

    if (gameStatus === 'intro') {
        updateAmbient(deltaTime, time);
        updateParticles(deltaTime);
        updateMap();
        updateIntroCamera(deltaTime);
        idleKarts(deltaTime, time);
        updateSunShadow();
    } else if (gameStatus !== 'level_select') {
        updateAmbient(deltaTime, time);

        if (gameStatus === 'countdown') {
            countdownTimer -= deltaTime;
            if (countdownTimer > 0) {
                showCountdown(String(Math.ceil(countdownTimer)));
            } else {
                setGameStatus('playing');
                goTimer = 0.9;
                showCountdown('GO !');
            }
            updateRank();
            idleKarts(deltaTime, time);
        } else if (gameStatus === 'playing') {
            if (goTimer > 0) { goTimer -= deltaTime; if (goTimer <= 0) showCountdown(''); }
            raceTime += deltaTime;
            setTimeHUD(raceTime);
            updatePlayerKartMovement(deltaTime);
            updateAiKarts(deltaTime);
            handleCollisions();
            refreshAgents();
            updateItems(deltaTime, gameTime, raceAgents);
            updateTrackFeatures(deltaTime, gameTime, raceAgents);
            const ended = updateMode(deltaTime, raceAgents, { player: playerAgent, playerState: PlayerModule.playerState, raceTime, lapTime: raceTime - lapStartTime, agents: raceAgents });
            updateTunnelState();
            if (frameCounter % 6 === 0) {
                updateRank();
                setModeHUD(modeHUD({ raceTime, player: playerAgent, agents: raceAgents }));
                setCoinHUD(PlayerModule.playerState.coins || 0);
            }
            if (ended) showLevelResults(ended);
        } else if (gameStatus === 'level_complete') {
            // Karts keep cruising behind the results screen
            updateAiKarts(deltaTime);
            refreshAgents();
            updateItems(deltaTime, gameTime, raceAgents);
            updateTrackFeatures(deltaTime, gameTime, raceAgents);
        }
        updateParticles(deltaTime);
        updateMap();
        updateCamera(deltaTime);
        updateSunShadow();
        updateRaceAudio(gameStatus === 'countdown' || gameStatus === 'playing');
    } else {
        updateAudio(null, null, camera, false);
        // Menu: slow orbit over whatever is loaded (or just the sky)
        const angle = time * 0.05;
        camera.position.set(Math.cos(angle) * 160, 70, Math.sin(angle) * 160);
        camera.lookAt(0, 0, 0);
        updateAmbient(deltaTime, time);
        updateSunShadow();
    }

    updateTunnelQuality();
    // Level of detail: simpler models with distance (simpler sooner during the high flyover)
    updateDecorLOD(decorGroup, camera.position, gameStatus === 'intro' || gameStatus === 'level_select' ? 0.6 : 1, scene.fog.far * 1.05);
    // Houses lost in the fog are not drawn either (long routes have many of them)
    sceneryObjects.forEach(o => { o.mesh.visible = o.mesh.position.distanceToSquared(camera.position) < (scene.fog.far + 30) ** 2; });
    updateCloudLayer(deltaTime, {
        camera, weather, sunDirection, sunColor: directionalLight.color, night: !!baseSky.night,
        octaves: effectiveQuality().cloudDetail, hidden: false,
    });
    aiKarts.forEach(ai => setKartDetail(ai.mesh, ai.mesh.position.distanceToSquared(camera.position) < 60 * 60));
    updateFpsCounter(rawDelta);
    updateRoadReflections();
    // Bloom: only very bright things glow in open daylight (otherwise the whole sky blooms into a white haze);
    // in tunnels and rain the threshold drops so lamps, headlights and lightning glow
    if (bloomPass) bloomPass.threshold = THREE.MathUtils.lerp(0.92, 3.5, (1 - tunnelDarkness) * (1 - weather.rain) * (baseSky.night ? 0 : 1));
    updateNightSky(!!baseSky.night, camera, sunDirection, Math.min(1, weather.cloud));
    if (lensPass) {
        camera.getWorldDirection(lensForward);
        const sunny = baseSky.night ? 0 : (1 - Math.min(1, weather.cloud)) * (1 - weather.fog) * (1 - tunnelDarkness);
        updateLens(lensPass, deltaTime, {
            camera, sunDirection, sunny,
            sunFacing: Math.max(0, lensForward.dot(sunDirection)),
            speedRatio: THREE.MathUtils.clamp(Math.abs(playerForwardSpeed) / 26, 0, 1.6),
            boosting: boostActive && gameStatus === 'playing',
            weather, sunElevation: baseSky.elevation,
            inTunnel: isCurrentlyInTunnel,
        });
    }
    if (frameCounter % 6 === 0) sampleSkyColor();
    try {
        composer.render();
        frameCounter++;
    } catch (error) {
        console.error("LOG: ERREUR dans la boucle animate/render:", error);
        if (!document.getElementById('animErrorDiv')) {
            const errorDiv = document.createElement('div');
            errorDiv.id = 'animErrorDiv';
            errorDiv.className = 'error-box';
            errorDiv.innerText = `Erreur d'animation/rendu: ${error.message}\n Voir console (F12).`;
            document.body.appendChild(errorDiv);
        }
    }
}

export function init() {
    scene = new THREE.Scene();
    scene.fog = new THREE.Fog(0xbcd3e6, 160, 1300);

    // Draw distance just beyond the mountain ring (fog hides the rest)
    camera = new THREE.PerspectiveCamera(62, window.innerWidth / window.innerHeight, 0.1, 1700);
    camera.layers.enable(1); // small details (grass, flowers) live on layer 1: seen by the player, skipped by reflections
    camera.position.set(0, 60, 160);

    renderer = new THREE.WebGLRenderer({ antialias: false, powerPreference: 'high-performance' });
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 0.75;
    document.body.appendChild(renderer.domElement);
    const forcedQuality = qualityLevels.findIndex(q => q.name === new URLSearchParams(location.search).get('quality'));
    if (forcedQuality >= 0) setQualityIndex(forcedQuality);
    applyRenderResolution();
    setMaxAnisotropy(Math.min(8, renderer.capabilities.getMaxAnisotropy()));
    pmremGenerator = new THREE.PMREMGenerator(renderer);

    clock = new THREE.Clock();

    sky = new Sky();
    sky.scale.setScalar(10000);
    markSkyObject(createNightSky(scene));
    tameSky(sky);
    scene.add(sky);
    markSkyObject(sky);
    markSkyObject(createCloudLayer(scene));
    sunSphere = { position: sunDirection };

    hemiLight = new THREE.HemisphereLight(0xcfe6ff, 0x4a6b33, 1.0);
    scene.add(hemiLight);
    ambientLight = new THREE.AmbientLight(0xffffff, 0.0);
    scene.add(ambientLight);

    directionalLight = new THREE.DirectionalLight(0xffffff, 3.0);
    directionalLight.castShadow = true;
    directionalLight.shadow.mapSize.set(2048, 2048);
    directionalLight.shadow.camera.near = 10;
    directionalLight.shadow.camera.far = 400;
    directionalLight.shadow.camera.left = -55;
    directionalLight.shadow.camera.right = 55;
    directionalLight.shadow.camera.top = 55;
    directionalLight.shadow.camera.bottom = -55;
    directionalLight.shadow.bias = -0.0004;
    directionalLight.shadow.normalBias = 0.04;
    scene.add(directionalLight);
    scene.add(directionalLight.target);

    updateSky(levelConfigs[1].skyParams);

    createParticleSystems();
    initWeather(scene);
    initSkidMarks(scene);
    initLightning(scene);
    initializeSceneryGlobals();
    initializeFlockState();
    createBirds();
    createSkyObjects();
    setupPostProcessing();
    applyQuality();

    window.addEventListener('resize', onWindowResize, false);
    window.addEventListener('keydown', handleKeyDown, false);
    window.addEventListener('keyup', handleKeyUp, false);
    window.addEventListener('blur', () => Object.keys(keysPressed).forEach(k => keysPressed[k] = false));
    window.addEventListener('wheel', handleMouseWheel, { passive: false });

    document.querySelectorAll('.level-button').forEach(button => {
        button.addEventListener('click', () => {
            if (button.hasAttribute('data-championship')) { startChampionship(); return; }
            if (button.hasAttribute('data-battle')) { showModeRules('battle', startBattle); return; }
            if (button.hasAttribute('data-daily')) { showModeRules('daily', startDaily); return; }
            const level = parseInt(button.getAttribute('data-level'));
            if (isNaN(level)) return;
            const long = button.hasAttribute('data-long');
            showModeRules(menuMode, () => {
                activeRound = null;
                setChallengeBonus(0);
                setMode(menuMode);
                requestLongRoute(long);
                startGame(level);
            });
        });
    });
    document.getElementById('quit-button')?.addEventListener('click', event => { event.currentTarget.blur(); openQuitPrompt(); });
    document.getElementById('quit-confirm')?.addEventListener('click', () => closeQuitPrompt(true));
    document.getElementById('quit-cancel')?.addEventListener('click', () => closeQuitPrompt(false));
    window.addEventListener('keydown', event => {
        if (!quitPromptOpen) return;
        if (event.key === 'Escape' || event.key === ' ' || event.key.toLowerCase() === 'p') closeQuitPrompt(false);
        else if (event.key === 'Enter') closeQuitPrompt(true);
        else return;
        event.preventDefault();
        event.stopImmediatePropagation();
    }, true);
    document.getElementById('rules-go')?.addEventListener('click', () => closeModeRules(true));
    document.getElementById('rules-back')?.addEventListener('click', () => closeModeRules(false));
    window.addEventListener('keydown', event => {
        if (!pendingModeStart) return;
        if (event.key === 'Enter' || event.key === ' ') closeModeRules(true);
        else if (event.key === 'Escape') closeModeRules(false);
        else return;
        event.preventDefault();
        event.stopImmediatePropagation();
    }, true);
    // Mode for the circuits above (race, time trial, elimination, drift)
    document.querySelectorAll('.mode-button').forEach(button => {
        button.addEventListener('click', () => {
            menuMode = button.dataset.mode;
            setMode(menuMode);
            refreshGarage();
        });
    });
    refreshGarage();
    initShowroom();
    nextLevelButton.addEventListener('click', startNextLevel);
    document.getElementById('retry-button')?.addEventListener('click', retryLevel);
    document.getElementById('championship-restart')?.addEventListener('click', event => { event.stopPropagation(); startChampionship(true); });
    refreshChampionshipMenu();
    document.getElementById('menu-button')?.addEventListener('click', returnToMenu);
    window.startNextLevel = startNextLevel;
    document.getElementById('intro-prompt')?.addEventListener('click', () => { if (gameStatus === 'intro') startCountdown(); });

    levelSelectOverlay.style.display = 'flex';
    setGameStatus('level_select');
    animate();
}

window.addEventListener('DOMContentLoaded', init);
