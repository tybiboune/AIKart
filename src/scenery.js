import { scene } from './game.js';
import { worldYAxis } from './utils.js';
import { itemBoxSize, itemBoxGeometry, itemBoxMaterial } from './physics.js';
import { isPositionOnTrack, closestTrackPointXZ, getGroundHeightAt, trackCurve, trackWidth, widthAt, trackLiftOffset, isTInTunnel, groundMesh } from './track.js';
import { kartDimensions, wheelRadius } from './constants.js';
import { registerLightEmitter } from './gi.js';
import { addBaseShade, registerFootprint } from './contactshade.js';
import { createSoftParticleTexture, createPlasterTexture, createRoofTileTexture, createStoneTexture } from './textures.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { WATER_LEVEL } from './terrain.js';
import { VEHICLE_BUILDERS } from './vehiclemodels.js';

import * as THREE from 'three';

// Shared collections
export const sceneryObjects = [];
export const itemBoxes = [];
export const airplanes = [];
export const birds = [];
export const cloudShadows = [];

// Shared kart materials
export const wheelMaterial = new THREE.MeshStandardMaterial({ color: 0x1b1b1b, roughness: 0.92 });
export const rimMaterial = new THREE.MeshStandardMaterial({ color: 0xc9cdd3, roughness: 0.35, metalness: 0.55 });
export const seatMaterial = new THREE.MeshStandardMaterial({ color: 0x222226, roughness: 0.7 });
export const steeringWheelMaterial = new THREE.MeshStandardMaterial({ color: 0x111111, roughness: 0.5 });
export const driverMaterial = new THREE.MeshStandardMaterial({ color: 0xf2f2f2, roughness: 0.75 });
export const spoilerMaterial = new THREE.MeshStandardMaterial({ color: 0x2a2a2e, roughness: 0.45, metalness: 0.3 });
export const exhaustMaterial = new THREE.MeshStandardMaterial({ color: 0xb8bcc2, roughness: 0.2, metalness: 1.0 });
const frameMaterial = new THREE.MeshStandardMaterial({ color: 0x26262b, roughness: 0.6, metalness: 0.4 });
const visorMaterial = new THREE.MeshPhysicalMaterial({ color: 0x0a0a12, roughness: 0.05, metalness: 0.6, clearcoat: 1.0 });
const headlightMaterial = new THREE.MeshStandardMaterial({ color: 0xffffff, emissive: 0xfff4d6, emissiveIntensity: 1.5 });

// Shared scenery materials (a few variants for colour diversity)
export const treeTrunkMaterial = new THREE.MeshStandardMaterial({ color: 0x6b4423, roughness: 0.95, flatShading: true });
const pineMaterials = [0x2f6b2f, 0x3a7d34, 0x285c2b, 0x46883a].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.85, flatShading: true }));
const leafMaterials = [0x4f9a3a, 0x6bae3e, 0x3f8a3c, 0x8fbf3f, 0xd08a2c].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.85, flatShading: true }));
export const leavesMaterialCone = pineMaterials[0];
export const leavesMaterialSphere = leafMaterials[0];
const roofMaterials = [0xa63a2a, 0x7c4a2d, 0x3e5c7a, 0x8a2f3b].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.75, flatShading: true }));
export const houseRoofMaterial = roofMaterials[0];
const doorMaterial = new THREE.MeshStandardMaterial({ color: 0x5a3820, roughness: 0.8 });
export const rockMaterial = new THREE.MeshStandardMaterial({ color: 0x8a8782, roughness: 0.95, flatShading: true });
const bushMaterial = new THREE.MeshStandardMaterial({ color: 0x3f7f2f, roughness: 0.9, flatShading: true });
const flowerMaterials = [0xff5d8f, 0xffd23f, 0xffffff, 0xb07bff].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.7, emissive: c, emissiveIntensity: 0.15 }));

// Scenery Parameters
export const numTreesIndividual = 45;
export const numHousesIndividual = 14;
export const numRocksIndividual = 30;
export const numClusters = 10;
export const sceneryPlacementMargin = 5.0;
export const sceneryRandomSpread = 30.0;

// Sky and Environment Parameters
export const skySpread = 400;
export const numAirplanes = 1;
export const airplaneBaseY = 90;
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
export const cloudShadowSize = 40;
export const cloudShadowAltitude = 0.02;
export const cloudShadowBounds = 350;
export const cloudShadowDriftSpeed = 2.0;
export const cloudShadowOpacity = 0.22;
export let fakeShadowGeometry = null;
export let fakeShadowMaterial = null;
export const fakeShadowYOffset = 0.03;

function createRadialShadowTexture() {
    const size = 128;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const ctx = canvas.getContext('2d');
    const gradient = ctx.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    gradient.addColorStop(0, 'rgba(0,0,0,0.75)');
    gradient.addColorStop(0.5, 'rgba(0,0,0,0.45)');
    gradient.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);
    return new THREE.CanvasTexture(canvas);
}
let radialShadowTexture = null;

export function initializeSceneryGlobals() {
    radialShadowTexture = createRadialShadowTexture();
    fakeShadowGeometry = new THREE.PlaneGeometry(kartDimensions.width * 1.5, kartDimensions.depth * 1.35);
    fakeShadowMaterial = new THREE.MeshBasicMaterial({
        map: radialShadowTexture,
        transparent: true,
        depthWrite: false,
        polygonOffset: true,
        polygonOffsetFactor: -4,
        polygonOffsetUnits: -4,
    });
}

// --- Livery: race number roundels and stripes (one small canvas texture per kart) ---
let nextKartNumber = 1;
function createLiveryTexture(number, color) {
    const canvas = document.createElement('canvas');
    canvas.width = 256; canvas.height = 64;
    const ctx = canvas.getContext('2d');
    const accent = new THREE.Color(color).getHSL({});
    const stripe = `hsl(${Math.round(((accent.h + 0.5) % 1) * 360)}, 75%, 55%)`; // contrasting stripe colour
    ctx.fillStyle = 'rgba(255,255,255,0.95)';
    ctx.fillRect(0, 10, 256, 7);
    ctx.fillStyle = stripe;
    ctx.fillRect(0, 22, 256, 9);
    ctx.fillStyle = 'rgba(255,255,255,0.95)';
    ctx.fillRect(0, 36, 256, 4);
    // Roundel with the number
    ctx.beginPath();
    ctx.arc(128, 32, 29, 0, Math.PI * 2);
    ctx.fillStyle = '#ffffff';
    ctx.fill();
    ctx.lineWidth = 4;
    ctx.strokeStyle = '#111111';
    ctx.stroke();
    ctx.fillStyle = '#111111';
    ctx.font = 'bold 38px Arial, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(String(number), 128, 34);
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.anisotropy = 4;
    return texture;
}

let tailGlowTexture = null;
function getTailGlowTexture() {
    if (!tailGlowTexture) tailGlowTexture = createSoftParticleTexture();
    return tailGlowTexture;
}

// --- Wheel motion blur: a soft spinning disc over each wheel, fading in with speed ---
let wheelBlurTexture = null, wheelBlurGeometry = null;
function createWheelBlurTexture() {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext('2d');
    const gradient = ctx.createRadialGradient(64, 64, 8, 64, 64, 64);
    gradient.addColorStop(0, 'rgba(120,120,125,0.9)');   // hub
    gradient.addColorStop(0.5, 'rgba(70,72,78,0.75)');   // blurred rim spokes
    gradient.addColorStop(0.56, 'rgba(25,25,28,0.95)');  // tyre
    gradient.addColorStop(0.93, 'rgba(20,20,22,0.9)');
    gradient.addColorStop(1, 'rgba(20,20,22,0)');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, 128, 128);
    // Faint concentric streaks
    ctx.strokeStyle = 'rgba(200,200,210,0.12)';
    for (let r = 12; r < 34; r += 5) { ctx.beginPath(); ctx.arc(64, 64, r, 0, Math.PI * 2); ctx.stroke(); }
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    return texture;
}
function addWheelBlur(kartGroup, pivots, wheels) {
    if (!wheelBlurTexture) {
        wheelBlurTexture = createWheelBlurTexture();
        wheelBlurGeometry = new THREE.CircleGeometry(wheelRadius * 1.02, 20);
    }
    const material = new THREE.MeshBasicMaterial({ map: wheelBlurTexture, transparent: true, opacity: 0, depthWrite: false, side: THREE.DoubleSide });
    const discs = [];
    pivots.forEach((pivot, i) => {
        const wheel = wheels[i];
        const scale = (wheel.radius || wheelRadius) / wheelRadius * (wheel.size || 1);
        const halfWidth = 0.17 * scale * (wheel.width || 1) + 0.005; // (outer face of the tyre)
        const disc = new THREE.Mesh(wheelBlurGeometry, material);
        disc.scale.setScalar(scale);
        disc.position.x = Math.sign(pivot.position.x) * (halfWidth + 0.01);
        disc.rotation.y = Math.PI / 2;
        disc.visible = false;
        pivot.add(disc);
        discs.push(disc);
    });
    kartGroup.userData.wheelBlur = { material, discs };
    kartGroup.userData.ownMaterials.push(material);
}
/** Fades the wheel blur discs in with speed (m/s) */
export function updateWheelBlur(kartGroup, speed) {
    const blur = kartGroup.userData.wheelBlur;
    if (!blur) return;
    const opacity = THREE.MathUtils.clamp((Math.abs(speed) - 7) / 18, 0, 0.85);
    blur.material.opacity = opacity;
    const visible = opacity > 0.02;
    if (blur.discs[0].visible !== visible) blur.discs.forEach(disc => { disc.visible = visible; });
}

function addLivery(kartGroup, pods, nose, color) {
    const number = nextKartNumber++;
    kartGroup.userData.raceNumber = number;
    const material = new THREE.MeshStandardMaterial({
        map: createLiveryTexture(number, color), transparent: true, roughness: 0.3, depthWrite: false,
        polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
    });
    kartGroup.userData.ownMaterials.push(material);
    // Side pods: along the outer face
    pods.forEach((pod, i) => {
        const side = i === 0 ? -1 : 1;
        const decal = new THREE.Mesh(new THREE.PlaneGeometry(1.1, 0.275), material);
        decal.position.x = side * 0.162;
        decal.rotation.y = side * Math.PI / 2;
        pod.add(decal);
    });
    // Nose: along the sloping top, number facing the driver
    const noseGeometry = new THREE.PlaneGeometry(0.42, 0.98);
    const uv = noseGeometry.attributes.uv; // turned 90°: stripes run front to back
    for (let k = 0; k < uv.count; k++) uv.setXY(k, uv.getY(k), 1 - uv.getX(k));
    const noseDecal = new THREE.Mesh(noseGeometry, material);
    noseDecal.position.set(0, 0.062, 0);
    noseDecal.rotation.x = -Math.PI / 2 + Math.atan2(0.22, 0.95);
    nose.add(noseDecal);
}

// Kart parts shared by every kart (built once)
let kartParts = null;
function getKartParts() {
    if (kartParts) return kartParts;
    // Tyre: rounded shoulders (lathe profile), open in the middle where the rim sits
    const w = 0.17, r = wheelRadius;
    const profile = [[0.24, -w], [0.33, -w], [0.375, -w + 0.02], [r, -w + 0.06], [r, w - 0.06], [0.375, w - 0.02], [0.33, w], [0.24, w]]
        .map(([x, y]) => new THREE.Vector2(x, y));
    const tyre = new THREE.LatheGeometry(profile, 20);
    tyre.rotateZ(Math.PI / 2);
    // Rim: recessed silver wheel with a hub
    const rimBarrel = new THREE.CylinderGeometry(0.245, 0.245, 0.26, 14);
    const hub = new THREE.CylinderGeometry(0.06, 0.07, 0.31, 8);
    const rim = mergeGeometries([rimBarrel, hub].map(g => g.toNonIndexed()));
    rim.rotateZ(Math.PI / 2);
    // Five dark spokes on each face (they also show the wheels turning)
    const spokes = [];
    for (const side of [-1, 1]) {
        for (let i = 0; i < 5; i++) {
            const spoke = new THREE.BoxGeometry(0.02, 0.05, 0.19);
            spoke.translate(side * 0.132, 0, 0.12);
            spoke.rotateX(i * Math.PI * 2 / 5);
            spokes.push(spoke.toNonIndexed());
        }
    }
    kartParts = {
        tyre, rim, spokes: mergeGeometries(spokes),
        tub: new RoundedBoxGeometry(1.15, 0.36, 1.5, 2, 0.08),
        pod: new RoundedBoxGeometry(0.32, 0.26, 1.2, 2, 0.07),
        engine: new RoundedBoxGeometry(0.85, 0.42, 0.6, 2, 0.06),
        wing: new RoundedBoxGeometry(1.5, 0.06, 0.38, 2, 0.025),
        bumper: new THREE.CylinderGeometry(0.05, 0.05, 1, 8).rotateZ(Math.PI / 2),
        fin: new THREE.BoxGeometry(0.55, 0.025, 0.42),
        filter: new THREE.CylinderGeometry(0.11, 0.11, 0.22, 10).rotateZ(Math.PI / 2),
        glove: new THREE.SphereGeometry(0.07, 8, 6),
        arm: new THREE.CapsuleGeometry(0.07, 1, 3, 8),
    };
    return kartParts;
}

// --- Create Advanced Kart ---
// kartGroup: position on the ground, yaw only (used by physics)
//   visual: body tilt / roll / bounce, offset so the wheels touch the ground
// type: the vehicle ('kart', or 'buggy' / 'truck' / 'drift', built in vehiclemodels.js); each builder makes the
// suspended body and returns its layout (wheels, lamps), the wheels, lights and shadow are common to all
export function createAdvancedKart(color, isPlayer = false, type = 'kart') {
    if (isPlayer) nextKartNumber = 1; // the player's kart is created first for each race
    const kartGroup = new THREE.Group();
    const visual = new THREE.Group();
    kartGroup.add(visual);
    kartGroup.userData.visual = visual;
    kartGroup.userData.color = color;
    kartGroup.userData.vehicle = type;

    const bodyMaterial = new THREE.MeshPhysicalMaterial({
        color: color, roughness: 0.32, metalness: 0.25, clearcoat: 1.0, clearcoatRoughness: 0.08
    });
    const suitMaterial = new THREE.MeshStandardMaterial({ color: new THREE.Color(color).multiplyScalar(0.35), roughness: 0.8 });
    const brakeMaterial = new THREE.MeshStandardMaterial({ color: 0x550000, emissive: 0xff1a1a, emissiveIntensity: 0.6 });
    kartGroup.userData.brakeMaterial = brakeMaterial;
    kartGroup.userData.ownMaterials = [bodyMaterial, suitMaterial];

    // Suspended body: everything except the wheels, so it can shake over road bumps while the wheels stay down
    const body = new THREE.Group();
    visual.add(body);
    kartGroup.userData.body = body;
    const addTo = (parent, geometry, material, x, y, z, castShadow = true) => {
        const mesh = new THREE.Mesh(geometry, material);
        mesh.position.set(x, y, z);
        mesh.castShadow = castShadow;
        parent.add(mesh);
        return mesh;
    };
    const add = (geometry, material, x, y, z, castShadow = true) => addTo(body, geometry, material, x, y, z, castShadow);
    const ctx = { kartGroup, visual, body, add, addTo, bodyMaterial, suitMaterial, brakeMaterial, color };
    const layout = type === 'kart' || !VEHICLE_BUILDERS[type] ? buildKartBody(ctx) : VEHICLE_BUILDERS[type](ctx);
    return finishVehicle(ctx, layout, isPlayer);
}

/** Materials and parts shared with the other vehicles' builders (vehiclemodels.js) */
export function vehicleKit() {
    return { parts: getKartParts(), frameMaterial, visorMaterial, headlightMaterial, seatMaterial, steeringWheelMaterial, driverMaterial, spoilerMaterial, exhaustMaterial, wheelMaterial, rimMaterial, liveryMaterial, addCockpit };
}
/** The livery (stripes and race number) of a kart, as a material for decals */
function liveryMaterial(kartGroup, color) {
    const number = nextKartNumber++;
    kartGroup.userData.raceNumber = number;
    const material = new THREE.MeshStandardMaterial({
        map: createLiveryTexture(number, color), transparent: true, roughness: 0.3, depthWrite: false,
        polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
    });
    kartGroup.userData.ownMaterials.push(material);
    return material;
}

// Seat, steering column and wheel, and the driver (torso, arms on the wheel, helmeted head that looks into
// the bends), built into parent: the kart's body, or a group placed (and scaled) in another vehicle's cabin
function addCockpit(ctx, parent) {
    const { kartGroup, addTo, bodyMaterial, suitMaterial } = ctx;
    const parts = getKartParts();
    const add = (geometry, material, x, y, z, castShadow = true) => addTo(parent, geometry, material, x, y, z, castShadow);
    add(new THREE.BoxGeometry(0.6, 0.12, 0.55), seatMaterial, 0, 0.66, -0.35);
    const seatBack = add(new THREE.BoxGeometry(0.6, 0.6, 0.12), seatMaterial, 0, 0.92, -0.62);
    seatBack.rotation.x = -0.25;

    // Steering column + wheel
    // (the wheel is square to its column: its axis is the column's axis)
    const columnTilt = 0.9;
    const column = add(new THREE.CylinderGeometry(0.035, 0.035, 0.6, 8), steeringWheelMaterial, 0, 0.82, 0.3);
    column.rotation.x = -columnTilt;
    const columnTop = new THREE.Vector3(0, 0.3, 0).applyEuler(column.rotation).add(column.position);
    const steeringWheel = add(new THREE.TorusGeometry(0.2, 0.035, 8, 20), steeringWheelMaterial, columnTop.x, columnTop.y, columnTop.z);
    steeringWheel.rotation.x = Math.PI / 2 - columnTilt;
    kartGroup.userData.steeringWheel = steeringWheel;

    // Driver: torso, arms, helmet with visor
    const torso = add(new THREE.CapsuleGeometry(0.24, 0.42, 4, 10), suitMaterial, 0, 1.08, -0.38);
    torso.rotation.x = -0.25;
    // Hands on the steering wheel (they turn with it), arms from the shoulders to the wheel rim
    steeringWheel.updateMatrix();
    [-1, 1].forEach(s => {
        const glove = new THREE.Mesh(parts.glove, driverMaterial);
        glove.position.set(s * 0.19, 0.03, 0.02);
        steeringWheel.add(glove);
        const shoulder = new THREE.Vector3(s * 0.22, 1.27, -0.3);
        const hand = glove.position.clone().applyMatrix4(steeringWheel.matrix);
        const arm = add(parts.arm, suitMaterial, (shoulder.x + hand.x) / 2, (shoulder.y + hand.y) / 2, (shoulder.z + hand.z) / 2);
        const length = shoulder.distanceTo(hand);
        arm.scale.set(1, Math.max(0.05, length - 0.14), 1);
        arm.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), hand.clone().sub(shoulder).normalize());
    });
    // Head: helmet, visor facing the road (+z), stripe; it turns to look into the bends
    const head = new THREE.Group();
    head.position.set(0, 1.55, -0.32);
    parent.add(head);
    kartGroup.userData.head = head;
    const helmet = new THREE.Mesh(new THREE.SphereGeometry(0.27, 20, 16), bodyMaterial);
    helmet.castShadow = true;
    const visor = new THREE.Mesh(new THREE.SphereGeometry(0.275, 20, 12, Math.PI * 0.5 - Math.PI * 0.32, Math.PI * 0.64, Math.PI * 0.36, Math.PI * 0.26), visorMaterial);
    const stripe = new THREE.Mesh(new THREE.BoxGeometry(0.06, 0.08, 0.5), driverMaterial);
    stripe.position.y = 0.25;
    head.add(helmet, visor, stripe);
}

// The kart: tub, wedge nose, side pods, engine at the back, spoiler, exhausts
function buildKartBody(ctx) {
    const { kartGroup, body, add, bodyMaterial, brakeMaterial, color } = ctx;
    const halfDepth = kartDimensions.depth / 2;
    const parts = getKartParts();

    // Frame / floor pan
    add(new THREE.BoxGeometry(1.25, 0.1, 2.7), frameMaterial, 0, 0.22, -0.05);

    // Main tub
    add(parts.tub, bodyMaterial, 0, 0.45, -0.1);

    // Nose: a wedge (front top edge lowered)
    const noseGeometry = new THREE.BoxGeometry(1.2, 0.34, 0.95);
    const nosePos = noseGeometry.attributes.position;
    for (let i = 0; i < nosePos.count; i++) {
        if (nosePos.getZ(i) > 0 && nosePos.getY(i) > 0) nosePos.setY(i, nosePos.getY(i) - 0.22);
        if (nosePos.getZ(i) > 0) nosePos.setX(i, nosePos.getX(i) * 0.8);
    }
    noseGeometry.computeVertexNormals();
    const nose = add(noseGeometry, bodyMaterial, 0, 0.4, 1.1);

    // Tubular front bumper and side pods
    add(parts.bumper, frameMaterial, 0, 0.3, halfDepth - 0.05).scale.set(1.75, 1, 1);
    const pods = [-1, 1].map(s => {
        const pod = add(parts.pod, bodyMaterial, s * 0.78, 0.36, -0.05);
        pod.rotation.z = s * 0.12;
        return pod;
    });
    addLivery(kartGroup, pods, nose, color);
    add(parts.bumper, frameMaterial, 0, 0.32, -halfDepth + 0.08).scale.set(1.7, 1.4, 1.4); // rear bumper

    // Engine: block, cooling fins on top, round air filter on the side
    add(parts.engine, spoilerMaterial, 0, 0.55, -1.0);
    for (let i = 0; i < 3; i++) add(parts.fin, exhaustMaterial, 0, 0.79 + i * 0.05, -1.0, false);
    add(parts.filter, exhaustMaterial, 0.5, 0.6, -0.95, false);

    // Seat, steering wheel and driver
    addCockpit(ctx, body);

    // Spoiler
    const spoilerY = 1.12;
    add(parts.wing, bodyMaterial, 0, spoilerY, -1.32);
    [-1, 1].forEach(s => {
        add(new THREE.BoxGeometry(0.05, 0.45, 0.3), spoilerMaterial, s * 0.74, spoilerY - 0.05, -1.32); // end plates
        add(new THREE.BoxGeometry(0.06, 0.4, 0.06), spoilerMaterial, s * 0.32, spoilerY - 0.24, -1.25); // struts
    });

    // Exhausts
    const exhaustGeometry = new THREE.CylinderGeometry(0.075, 0.09, 0.5, 10);
    exhaustGeometry.rotateX(Math.PI / 2);
    const exhaustTips = [];
    [-1, 1].forEach(s => {
        const exhaust = add(exhaustGeometry, exhaustMaterial, s * 0.26, 0.62, -1.42);
        exhaust.rotation.x = -0.25;
        exhaustTips.push(new THREE.Vector3(s * 0.26, 0.69, -1.68));
    });
    kartGroup.userData.exhaustTips = exhaustTips;

    // Lights
    const headlightGeometry = new THREE.BoxGeometry(0.22, 0.09, 0.04);
    [-1, 1].forEach(s => {
        add(headlightGeometry, headlightMaterial, s * 0.35, 0.36, halfDepth - 0.18, false);
        add(new THREE.BoxGeometry(0.24, 0.1, 0.05), brakeMaterial, s * 0.55, 0.42, -halfDepth + 0.02, false);
    });
    // Wheels (the rear ones a bit wider), lamps: x, y, z in the body
    const wheelX = 0.86;
    return {
        halfDepth,
        wheels: [
            { x: wheelX, z: 0.95, front: true }, { x: -wheelX, z: 0.95, front: true },
            { x: wheelX, z: -0.95, width: 1.25, size: 1.05 }, { x: -wheelX, z: -0.95, width: 1.25, size: 1.05 },
        ],
        beams: [[-0.35, 0.36, halfDepth - 0.1], [0.35, 0.36, halfDepth - 0.1]],
        tailGlows: [[-0.55, 0.42, -halfDepth - 0.04], [0.55, 0.42, -halfDepth - 0.04]],
    };
}

/**
 * What every vehicle has, from its layout: { halfDepth, wheels: [{ x, z, front, radius, width, size, camber }],
 * beams: [[x, y, z]] (headlamps), tailGlows: [[x, y, z]], tyre (geometry, optional), tagHeight (optional) }.
 * Front wheels steer and come first.
 */
function finishVehicle(ctx, layout, isPlayer) {
    const { kartGroup, visual, body, brakeMaterial } = ctx;
    const parts = getKartParts();
    const halfDepth = layout.halfDepth;

    // Soft red glow around the tail lights, following how bright they are (lights on, braking)
    const glowMaterial = new THREE.SpriteMaterial({ map: getTailGlowTexture(), color: new THREE.Color(2.6, 0.32, 0.16), transparent: true, opacity: 0, depthWrite: false, blending: THREE.AdditiveBlending });
    kartGroup.userData.ownMaterials.push(glowMaterial);
    layout.tailGlows.forEach(([x, y, z]) => {
        const glow = new THREE.Sprite(glowMaterial);
        glow.position.set(x, y, z);
        glow.scale.setScalar(0.42); // tight around the lamp
        glow.onBeforeRender = () => {
            glowMaterial.opacity = THREE.MathUtils.clamp((brakeMaterial.emissiveIntensity - 0.7) / 3.3, 0, 1);
        };
        body.add(glow);
    });

    // Wheels: steer pivot (front) -> spin group -> tyre + rim + spokes. radius: of this wheel (the tyre is scaled
    // from the kart's), width: tyre width factor, size: a little bigger without changing the axle height
    const spinners = [];
    const pivots = [];
    const tyreGeometry = layout.tyre || parts.tyre;
    layout.wheels.forEach(wheel => {
        const radius = wheel.radius || wheelRadius;
        const pivot = new THREE.Group();
        pivot.position.set(wheel.x, radius, wheel.z);
        const camber = new THREE.Group(); // (tilted wheels: the drift car's stance)
        camber.rotation.z = (wheel.camber || 0) * Math.sign(wheel.x);
        const spin = new THREE.Group();
        const tyre = new THREE.Mesh(tyreGeometry, wheelMaterial);
        tyre.castShadow = true;
        const rim = new THREE.Mesh(parts.rim, rimMaterial);
        const spokes = new THREE.Mesh(parts.spokes, spoilerMaterial);
        spin.add(tyre, rim, spokes);
        const scale = radius / wheelRadius * (wheel.size || 1);
        spin.scale.set(scale * (wheel.width || 1), scale, scale);
        camber.add(spin);
        pivot.add(camber);
        visual.add(pivot);
        spinners.push(spin);
        pivots.push(pivot);
        pivot.userData.rest = radius; // (the buggy's wheels move up and down from there)
    });
    kartGroup.userData.wheelFL = pivots[0];
    kartGroup.userData.wheelFR = pivots[1];
    kartGroup.userData.spinners = spinners;
    kartGroup.userData.wheelPivots = pivots;
    kartGroup.userData.wheelRadius = layout.wheels[0].radius || wheelRadius;
    addWheelBlur(kartGroup, pivots, layout.wheels);
    kartGroup.userData.tagHeight = layout.tagHeight || 2.5;

    // The kart origin sits on the ground
    visual.position.y = 0;

    // Headlights. Every kart gets cheap fake lights (two beams + a pool of light on the road);
    // only the player also has a real spotlight, to keep the number of lights low.
    kartGroup.userData.headlights = [];
    kartGroup.userData.taillights = [];
    kartGroup.userData.headlightIntensity = 90;
    kartGroup.userData.taillightIntensity = 0;
    kartGroup.userData.tailGlow = 0.6;
    const { beamGeometry } = getLightRigGeometry();
    const beams = layout.beams.map(([x, y, z]) => {
        const beam = new THREE.Mesh(beamGeometry, beamMaterial);
        beam.position.set(x, y, z);
        beam.rotation.x = 0.07; // aimed slightly down at the road
        beam.renderOrder = 2;
        beam.visible = false;
        body.add(beam);
        return beam;
    });
    kartGroup.userData.lightRig = beams; // (their light on the road: see nightlights.js)
    kartGroup.userData.lampFront = halfDepth;
    if (isPlayer) {
        const headlight = new THREE.SpotLight(0xfff2d8, 0, 55, Math.PI / 5, 0.5, 1.2);
        headlight.position.set(0, Math.max(0.6, layout.beams[0][1]), halfDepth);
        headlight.target.position.set(0, 0, halfDepth + 12);
        kartGroup.add(headlight);
        kartGroup.add(headlight.target);
        kartGroup.userData.headlights.push(headlight);
    }

    // Fake contact shadow (soft blob under the kart)
    if (fakeShadowGeometry && fakeShadowMaterial) {
        const fakeShadowMesh = new THREE.Mesh(fakeShadowGeometry, fakeShadowMaterial);
        fakeShadowMesh.rotation.x = -Math.PI / 2;
        fakeShadowMesh.renderOrder = 1;
        scene.add(fakeShadowMesh);
        kartGroup.userData.fakeShadow = fakeShadowMesh;
    }

    // Small parts (arms, steering wheel, exhausts, lights, rims...) are dropped when the kart is far away
    const details = [];
    visual.traverse(child => {
        if (!child.isMesh || child === body) return;
        if (!child.geometry.boundingSphere) child.geometry.computeBoundingSphere();
        if (child.geometry.boundingSphere.radius < 0.33 && child.material !== wheelMaterial) details.push(child);
    });
    kartGroup.userData.details = details;
    kartGroup.userData.detailed = true;

    return kartGroup;
}

// Places the fake shadow under a kart, following its yaw and the ground tilt
const shadowFlatQuat = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
// Subtle vibration of the kart body, as if the asphalt weren't perfectly smooth.
// Driven by the distance travelled (bumps are "in the road"), stronger with speed,
// with an occasional small jolt, and a faint engine tremor when standing still.
function bumpNoise(d, seed) {
    const i = Math.floor(d), f = d - i;
    const h = n => { const x = Math.sin(n * 127.1 + seed * 311.7) * 43758.5453; return x - Math.floor(x); };
    const u = f * f * (3 - 2 * f);
    return (h(i) * (1 - u) + h(i + 1) * u) * 2 - 1;
}
export function shakeKart(kartGroup, speed, deltaTime, time) {
    const body = kartGroup.userData.body;
    if (!body) return;
    const ud = kartGroup.userData;
    if (ud.shakeSeed === undefined) ud.shakeSeed = Math.random() * 100;
    ud.odometer = (ud.odometer || 0) + Math.abs(speed) * deltaTime;
    const d = ud.odometer, seed = ud.shakeSeed;
    const speedFactor = Math.min(1, Math.abs(speed) / 26);
    // Fine road texture + slower undulation + rare jolts
    const fine = Math.sin(d * 9.3 + seed) * 0.5 + Math.sin(d * 15.7 + seed * 2) * 0.3;
    const slow = bumpNoise(d * 0.35, seed);
    const jolt = Math.pow(Math.max(0, bumpNoise(d * 0.12, seed + 7)), 6) * Math.sin(d * 6.0);
    const amplitude = (0.008 + 0.022 * speedFactor) * (ud.bumps || 1); // (the buggy's soft springs: more)
    const idle = Math.sin(time * 38 + seed) * 0.0035 * (1 - speedFactor); // engine tremor at standstill
    // Plus the sprung body from the kart physics: squat / dive, roll, landing
    const susp = ud.susp;
    body.position.y = (fine * 0.5 + slow * 0.6) * amplitude + jolt * 0.06 * speedFactor + idle + (susp ? susp.heave : 0);
    body.rotation.x = (bumpNoise(d * 0.9, seed + 3) * 0.6 + fine * 0.2) * 0.012 * speedFactor + jolt * 0.02 * speedFactor + (susp ? susp.pitch : 0);
    body.rotation.z = bumpNoise(d * 0.8, seed + 5) * 0.012 * speedFactor + idle * 0.6 + (susp ? susp.roll : 0);
    // Moving parts of a vehicle that follow the body (the buggy's springs, arms, wheels and antenna)
    if (ud.animateParts) ud.animateParts(kartGroup, speedFactor, deltaTime, time, bumpNoise);
}

// --- Headlights ---
let beamMaterial = null, lightRigGeometry = null;
function createBeamTexture() {
    // Bright near the lamp, fading along the beam and towards its edges
    const canvas = document.createElement('canvas');
    canvas.width = 64; canvas.height = 128;
    const ctx = canvas.getContext('2d');
    const along = ctx.createLinearGradient(0, 0, 0, 128);
    along.addColorStop(0, 'rgba(255,255,255,1)');
    along.addColorStop(0.35, 'rgba(255,255,255,0.45)');
    along.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = along;
    ctx.fillRect(0, 0, 64, 128);
    return new THREE.CanvasTexture(canvas);
}
function getLightRigGeometry() {
    if (lightRigGeometry) return lightRigGeometry;
    beamMaterial = new THREE.MeshBasicMaterial({ color: 0xfff1d0, alphaMap: createBeamTexture(), transparent: true, opacity: 0.1, blending: THREE.AdditiveBlending, depthWrite: false, side: THREE.DoubleSide, fog: true });
    // Fade beams that pass right in front of the camera (otherwise a neighbour's beam fills the screen),
    // and fade a kart's beams in progressively as its lamps move out in front of the camera (no pop when it overtakes)
    beamMaterial.onBeforeCompile = shader => {
        shader.vertexShader = 'varying float vBeamDepth;\nvarying float vLampDepth;\n' + shader.vertexShader.replace('#include <project_vertex>',
            '#include <project_vertex>\n vBeamDepth = -mvPosition.z;\n vLampDepth = -(modelViewMatrix * vec4(0.0, 0.0, 0.0, 1.0)).z;');
        shader.fragmentShader = 'varying float vBeamDepth;\nvarying float vLampDepth;\n' + shader.fragmentShader.replace('#include <opaque_fragment>',
            '#include <opaque_fragment>\n gl_FragColor.a *= smoothstep(3.0, 9.0, vBeamDepth) * smoothstep(0.0, 8.0, vLampDepth);');
    };
    // Open cone, apex at the lamp, opening forwards (+Z); uv.v = 1 at the apex
    const length = 9;
    const beamGeometry = new THREE.ConeGeometry(1.5, length, 18, 1, true);
    beamGeometry.rotateX(-Math.PI / 2);
    beamGeometry.translate(0, 0, length / 2);
    // Flip v so the alpha map (opaque at canvas top) is strongest at the apex
    const uv = beamGeometry.attributes.uv;
    for (let i = 0; i < uv.count; i++) uv.setY(i, 1 - uv.getY(i));
    lightRigGeometry = { beamGeometry };
    return lightRigGeometry;
}

// level: 0 = off, 1 = fully on
// (beams of karts beside or behind the camera are faded out in the beam shader)
export function setKartLights(kartGroup, level) {
    const ud = kartGroup.userData;
    const on = level > 0.02;
    if (ud.lightRig) ud.lightRig.forEach(mesh => { mesh.visible = on; });
    ud.headlights.forEach(light => { light.intensity = ud.headlightIntensity * level; });
    ud.tailGlow = 0.6 + 1.6 * level;
    ud.lightLevel = level;
    if (ud.brakeMaterial && !ud.braking) ud.brakeMaterial.emissiveIntensity = ud.tailGlow;
}

// Beams show more in rain and fog (light scattering); their light on the road shows more in the dark
export function setHeadlightAtmosphere(scattering, darkness) {
    if (!beamMaterial) return;
    beamMaterial.opacity = 0.03 + 0.1 * scattering;
    headlightGround = 0.5 + 1.4 * darkness;
}
let headlightGround = 1;
const lampPosition = new THREE.Vector3();
/** Headlight cone of a kart for the surface shaders: { position, direction, level } */
export function kartHeadlight(kartGroup, out) {
    const ud = kartGroup.userData;
    out.level = (ud.lightLevel || 0) * headlightGround;
    if (out.level <= 0) return out;
    kartGroup.updateMatrixWorld();
    out.position.copy(lampPosition.set(0, 0.45, (ud.lampFront || 1) - 0.1)).applyMatrix4(kartGroup.matrixWorld);
    kartGroup.getWorldDirection(out.direction);
    // aimed slightly down at the road
    out.direction.y -= 0.03;
    out.direction.normalize();
    return out;
}

// Full detail near the camera, simplified kart further away
export function setKartDetail(kartGroup, detailed) {
    const ud = kartGroup.userData;
    if (!ud.details || ud.detailed === detailed) return;
    ud.detailed = detailed;
    ud.details.forEach(mesh => { mesh.visible = detailed; });
}

export function updateKartShadow(kartGroup, groundY = null) {
    const shadow = kartGroup.userData.fakeShadow;
    if (!shadow) return;
    shadow.position.set(kartGroup.position.x, (groundY ?? kartGroup.position.y) + fakeShadowYOffset, kartGroup.position.z);
    shadow.quaternion.copy(kartGroup.quaternion);
    if (kartGroup.userData.visual) shadow.quaternion.multiply(kartGroup.userData.visual.quaternion);
    shadow.quaternion.multiply(shadowFlatQuat);
}

export function removeKart(kartGroup) {
    if (!kartGroup) return;
    if (kartGroup.userData.fakeShadow) scene.remove(kartGroup.userData.fakeShadow);
    scene.remove(kartGroup);
    kartGroup.traverse(child => {
        if (child.isMesh && child.geometry !== fakeShadowGeometry) child.geometry.dispose();
    });
    if (kartGroup.userData.brakeMaterial) kartGroup.userData.brakeMaterial.dispose();
    if (kartGroup.userData.ownMaterials) kartGroup.userData.ownMaterials.forEach(m => m.dispose());
}

// --- Création Décor (Arbres, Maisons, Rochers) ---
const pick = list => list[Math.floor(Math.random() * list.length)];

function finishSceneryObject(group, position, radius, yaw = null) {
    group.position.set(position.x, getGroundHeightAt(position.x, position.z), position.z);
    group.rotation.y = yaw ?? Math.random() * Math.PI * 2;
    scene.add(group);
    sceneryObjects.push({ mesh: group, radius });
}

export function createConeTree(position) {
    const treeGroup = new THREE.Group();
    const scale = 0.8 + Math.random() * 0.9;
    const trunkHeight = 1.4 * scale;
    const trunk = new THREE.Mesh(new THREE.CylinderGeometry(0.18 * scale, 0.28 * scale, trunkHeight, 6), treeTrunkMaterial);
    trunk.position.y = trunkHeight / 2;
    trunk.castShadow = true;
    treeGroup.add(trunk);
    const material = pick(pineMaterials);
    const layers = 3;
    let radius = 1.7 * scale;
    let y = trunkHeight * 0.7;
    for (let i = 0; i < layers; i++) {
        const height = 2.2 * scale * (1 - i * 0.15);
        const cone = new THREE.Mesh(new THREE.ConeGeometry(radius, height, 7), material);
        cone.position.y = y + height / 2;
        cone.rotation.y = Math.random() * Math.PI;
        cone.castShadow = true;
        treeGroup.add(cone);
        y += height * 0.55;
        radius *= 0.72;
    }
    finishSceneryObject(treeGroup, position, 1.2 * scale);
}

export function createSphereTree(position) {
    const treeGroup = new THREE.Group();
    const scale = 0.8 + Math.random() * 0.8;
    const trunkHeight = 1.8 * scale;
    const trunk = new THREE.Mesh(new THREE.CylinderGeometry(0.2 * scale, 0.3 * scale, trunkHeight, 6), treeTrunkMaterial);
    trunk.position.y = trunkHeight / 2;
    trunk.castShadow = true;
    treeGroup.add(trunk);
    const material = pick(leafMaterials);
    const blobs = 3 + Math.floor(Math.random() * 3);
    for (let i = 0; i < blobs; i++) {
        const r = (0.9 + Math.random() * 0.6) * scale;
        const blob = new THREE.Mesh(new THREE.IcosahedronGeometry(r, 1), material);
        blob.position.set((Math.random() - 0.5) * 1.4 * scale, trunkHeight + r * 0.6 + Math.random() * 0.8 * scale, (Math.random() - 0.5) * 1.4 * scale);
        blob.castShadow = true;
        treeGroup.add(blob);
    }
    treeGroup.userData.leafy = { canopy: trunkHeight + 1.2 * scale, spread: 1.6 * scale }; // leaves fall from it (life.js)
    finishSceneryObject(treeGroup, position, 1.4 * scale);
}

// --- Houses: plaster walls, stone base, tiled roof with overhang, windows with shutters,
// door with canopy, chimney, flower boxes and sometimes a garden fence.
// Parts are merged per material, so a house costs only a handful of draw calls.
let houseMaterials = null;
function getHouseMaterials() {
    if (houseMaterials) return houseMaterials;
    const roofTexture = createRoofTileTexture();
    roofTexture.repeat.set(3, 2);
    const stoneTexture = createStoneTexture();
    houseMaterials = {
        walls: ['#efe6d2', '#f3d9b1', '#e9e2dc', '#dfe9e1', '#f2e0d8'].map(c => new THREE.MeshStandardMaterial({ map: createPlasterTexture(c), color: 0xd9d9d9, roughness: 0.95 })), // slightly dimmed: sunlit white walls bloom
        roofs: [0xb4523a, 0x8b5a3c, 0x55606e, 0x9c3e3e, 0x6e4b3a].map(c => new THREE.MeshStandardMaterial({ map: roofTexture, color: c, roughness: 0.8 })),
        shutters: [0x3f6e4a, 0x3b5c8a, 0x8a3b3b, 0x6b5a3a, 0x4a7f86].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.7 })),
        stone: new THREE.MeshStandardMaterial({ map: stoneTexture, roughness: 0.95 }),
        frame: new THREE.MeshStandardMaterial({ color: 0xf4f1ea, roughness: 0.6 }),
        glass: new THREE.MeshStandardMaterial({ color: 0x2a3c4e, roughness: 0.08, metalness: 0.6, emissive: 0x1a2430, emissiveIntensity: 0.4 }),
        // Same glass, lit from inside at night (most houses use it, so not every window lights up)
        glassLit: new THREE.MeshStandardMaterial({ color: 0x2a3c4e, roughness: 0.08, metalness: 0.6, emissive: 0x1a2430, emissiveIntensity: 0.4 }),
        wood: new THREE.MeshStandardMaterial({ color: 0x6b4428, roughness: 0.75 }),
        flowers: new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.6 }),
    };
    // The foot of the walls (and fences, doors...) darkens a little where it meets the ground
    Object.values(houseMaterials).flat().forEach(material => addBaseShade(material));
    return houseMaterials;
}

// options: { floors, yaw (front facing direction, radians), wide (bigger town building) }
export function createHouse(position, options = {}) {
    const m = getHouseMaterials();
    const parts = new Map(); // material -> geometries
    const put = (material, geometry, x, y, z, rx = 0, ry = 0, rz = 0) => {
        const g = geometry.index ? geometry.toNonIndexed() : geometry;
        g.applyMatrix4(new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz)), new THREE.Vector3(1, 1, 1)));
        if (!parts.has(material)) parts.set(material, []);
        parts.get(material).push(g);
    };
    const box = (w, h, d) => new THREE.BoxGeometry(w, h, d);

    const wallMaterial = pick(m.walls), roofMaterial = pick(m.roofs), shutterMaterial = pick(m.shutters);
    const glassMaterial = Math.random() < 0.65 ? m.glassLit : m.glass;
    const floors = options.floors ?? (Math.random() < 0.4 ? 2 : 1);
    const floorHeight = 2.8;
    const width = (options.wide ? 10 : 6) + Math.random() * 3.5;   // along x (front facade)
    const depth = 5 + Math.random() * 2;     // along z
    const height = floors * floorHeight + 0.3;
    // Lit windows: their light spills on the ground around the house at night (baked bounce light)
    if (glassMaterial === m.glassLit) registerLightEmitter(position.x, position.z, Math.max(width, depth) / 2 + 5, 0.45 + 0.35 * floors);

    // Stone base (also hides the gap on sloped ground), walls
    put(m.stone, box(width + 0.3, 1.3, depth + 0.3), 0, -0.15, 0);
    put(wallMaterial, box(width, height, depth), 0, 0.5 + height / 2, 0);
    const wallTop = 0.5 + height;

    // Gable roof: two tiled slopes (ridge along x) with overhang, plaster gable triangles
    const roofHeight = depth * (0.35 + Math.random() * 0.15);
    const halfDepth = depth / 2;
    const slope = Math.atan2(roofHeight, halfDepth);
    const slopeLength = Math.hypot(roofHeight, halfDepth) + 0.6;
    [-1, 1].forEach(s => {
        const cz = s * (halfDepth / 2 + 0.15 * Math.cos(slope)), cy = wallTop + roofHeight / 2 + 0.12;
        put(roofMaterial, box(width + 0.9, 0.16, slopeLength), 0, cy, cz, s * slope, 0, 0);
    });
    const gable = new THREE.Shape([new THREE.Vector2(-halfDepth, 0), new THREE.Vector2(halfDepth, 0), new THREE.Vector2(0, roofHeight)]);
    const gableGeometry = new THREE.ExtrudeGeometry(gable, { depth: 0.12, bevelEnabled: false });
    [-1, 1].forEach(s => put(wallMaterial, gableGeometry.clone(), s * (width / 2 - 0.06) - 0.06 * s, wallTop, 0, 0, s * Math.PI / 2, 0));

    // Chimney
    const chimneyX = (Math.random() - 0.5) * width * 0.5;
    put(m.stone, box(0.7, roofHeight + 1.2, 0.7), chimneyX, wallTop + (roofHeight + 1.2) / 2, -halfDepth * 0.35);
    put(m.stone, box(0.9, 0.14, 0.9), chimneyX, wallTop + roofHeight + 1.27, -halfDepth * 0.35);

    // Door with frame and canopy (front, +z)
    const doorX = (Math.random() - 0.5) * (width - 3.5);
    const front = halfDepth;
    put(m.frame, box(1.3, 2.3, 0.1), doorX, 0.5 + 1.15, front + 0.03);
    put(m.wood, box(1.0, 2.05, 0.12), doorX, 0.5 + 1.03, front + 0.06);
    put(m.wood, box(1.7, 0.1, 0.9), doorX, 0.5 + 2.55, front + 0.42, 0.18, 0, 0);
    put(m.stone, box(1.6, 0.2, 0.8), doorX, 0.45, front + 0.45); // doorstep

    // Windows with shutters
    const flowerColors = [0xff5d8f, 0xffd23f, 0xffffff, 0xb07bff, 0xff7a3d];
    const flowerGeometry = new THREE.IcosahedronGeometry(0.11, 0);
    const addWindow = (x, y, z, facing) => {
        // facing: rotation around y; window drawn on a wall whose outward normal is (sin, 0, cos)
        const nx = Math.sin(facing), nz = Math.cos(facing);
        const at = (along, up, out) => [x + Math.cos(facing) * along + nx * out, y + up, z - Math.sin(facing) * along + nz * out];
        put(m.frame, box(1.05, 1.25, 0.08), ...at(0, 0, 0.03), 0, facing, 0);
        put(glassMaterial, box(0.85, 1.05, 0.08), ...at(0, 0, 0.06), 0, facing, 0);
        put(m.frame, box(0.06, 1.05, 0.1), ...at(0, 0, 0.08), 0, facing, 0); // mullion
        [-1, 1].forEach(s => put(shutterMaterial, box(0.48, 1.25, 0.06), ...at(s * 0.8, 0, 0.05), 0, facing, 0));
        return at;
    };
    for (let floor = 0; floor < floors; floor++) {
        const y = 0.5 + floor * floorHeight + 1.55;
        const count = Math.max(1, Math.floor((width - 1) / 2.4));
        for (let i = 0; i < count; i++) {
            const x = -width / 2 + (i + 0.5) * (width / count);
            // Front facade (skip the door), back facade
            if (!(floor === 0 && Math.abs(x - doorX) < 1.6)) {
                const at = addWindow(x, y, front, 0);
                if (floor === 0 || Math.random() < 0.5) {
                    put(m.wood, box(1.0, 0.22, 0.3), ...at(0, -0.72, 0.18), 0, 0, 0); // flower box
                    for (let f = 0; f < 5; f++) {
                        const g = flowerGeometry.clone();
                        const color = new THREE.Color(pick(flowerColors));
                        const colors = new Float32Array(g.attributes.position.count * 3);
                        for (let c = 0; c < colors.length; c += 3) { colors[c] = color.r; colors[c + 1] = color.g; colors[c + 2] = color.b; }
                        g.setAttribute('color', new THREE.BufferAttribute(colors, 3));
                        put(m.flowers, g, ...at(-0.4 + f * 0.2, -0.55 + Math.random() * 0.08, 0.2 + (Math.random() - 0.5) * 0.1));
                    }
                }
            }
            addWindow(x, y, -front, Math.PI);
        }
        // One window on each side wall
        addWindow(width / 2, y, 0, Math.PI / 2);
        addWindow(-width / 2, y, 0, -Math.PI / 2);
    }

    // Picket fence around a front garden (sometimes)
    if (Math.random() < 0.5) {
        const yardDepth = 3.5 + Math.random() * 2;
        const yardWidth = width + 2;
        const postGeometry = box(0.09, 0.85, 0.09);
        const z0 = front + 0.2, z1 = front + yardDepth;
        const addRun = (ax, az, bx, bz, gapAt = null) => {
            const length = Math.hypot(bx - ax, bz - az);
            const steps = Math.max(1, Math.round(length / 0.35));
            for (let k = 0; k <= steps; k++) {
                const x = ax + (bx - ax) * k / steps, z = az + (bz - az) * k / steps;
                if (gapAt !== null && Math.abs(x - gapAt) < 0.8) continue; // garden gate opening
                put(m.frame, postGeometry.clone(), x, 0.5 + 0.42, z);
            }
            const angle = Math.atan2(bx - ax, bz - az);
            [0.35, 0.7].forEach(h => put(m.frame, box(0.05, 0.07, length), (ax + bx) / 2, 0.5 + h, (az + bz) / 2, 0, angle, 0));
        };
        addRun(-yardWidth / 2, z0, -yardWidth / 2, z1);
        addRun(yardWidth / 2, z0, yardWidth / 2, z1);
        addRun(-yardWidth / 2, z1, yardWidth / 2, z1, doorX);
    }

    const houseGroup = new THREE.Group();
    parts.forEach((geometries, material) => {
        // Flower geometries carry vertex colours; others don't: merge each set as-is
        const merged = mergeGeometries(geometries.map(g => {
            if (material !== m.flowers) g.deleteAttribute('color');
            return g;
        }));
        const mesh = new THREE.Mesh(merged, material);
        mesh.castShadow = true;
        mesh.receiveShadow = true;
        houseGroup.add(mesh);
    });

    // Far version: plain walls and a two-slope roof (2 draw calls, a few dozen triangles)
    const farHouse = new THREE.Group();
    const farWalls = new THREE.Mesh(new THREE.BoxGeometry(width, height + 1, depth), wallMaterial);
    farWalls.position.y = height / 2;
    const farRoofParts = [-1, 1].map(s => {
        const g = new THREE.BoxGeometry(width + 0.9, 0.2, slopeLength).toNonIndexed();
        g.applyMatrix4(new THREE.Matrix4().compose(new THREE.Vector3(0, wallTop + roofHeight / 2 + 0.12, s * (halfDepth / 2 + 0.15 * Math.cos(slope))), new THREE.Quaternion().setFromEuler(new THREE.Euler(s * slope, 0, 0)), new THREE.Vector3(1, 1, 1)));
        return g;
    });
    const farRoof = new THREE.Mesh(mergeGeometries(farRoofParts), roofMaterial);
    farHouse.add(farWalls, farRoof);

    const lod = new THREE.LOD();
    lod.addLevel(houseGroup, 0);
    lod.addLevel(farHouse, 150);
    // For the background life (life.js): smoke from the chimney top, windows that light up and go out at night
    lod.userData.house = {
        chimney: new THREE.Vector3(chimneyX, wallTop + roofHeight + 1.4, -halfDepth * 0.35),
        glass: houseGroup.children.find(mesh => mesh.material === glassMaterial) || null,
        litMaterial: m.glassLit, darkMaterial: m.glass,
    };
    finishSceneryObject(lod, position, Math.max(width, depth) / 2 * 1.2, options.yaw);
    registerFootprint(lod.position.x, lod.position.z, width + 0.3, depth + 0.3, lod.rotation.y); // ground shading at its foot
}

export function createRock(position) {
    const rockGroup = new THREE.Group();
    const rockRadius = 0.6 + Math.random() * 1.3;
    const geometry = new THREE.IcosahedronGeometry(rockRadius, 1);
    const posAttr = geometry.attributes.position;
    const v = new THREE.Vector3();
    for (let i = 0; i < posAttr.count; i++) {
        v.fromBufferAttribute(posAttr, i);
        v.multiplyScalar(1.0 + (Math.sin(v.x * 3.1) + Math.cos(v.z * 2.7) + Math.sin(v.y * 4.3)) * 0.08);
        v.y *= 0.7;
        posAttr.setXYZ(i, v.x, v.y, v.z);
    }
    geometry.computeVertexNormals();
    const rock = new THREE.Mesh(geometry, rockMaterial);
    rock.position.y = rockRadius * 0.3;
    rock.rotation.set(Math.random() * 0.4, Math.random() * Math.PI, Math.random() * 0.4);
    rock.castShadow = true;
    rock.receiveShadow = true;
    rockGroup.add(rock);
    finishSceneryObject(rockGroup, position, rockRadius);
}

function createBush(position) {
    const bushGroup = new THREE.Group();
    const count = 2 + Math.floor(Math.random() * 3);
    for (let i = 0; i < count; i++) {
        const r = 0.5 + Math.random() * 0.5;
        const blob = new THREE.Mesh(new THREE.IcosahedronGeometry(r, 0), bushMaterial);
        blob.position.set((Math.random() - 0.5) * 1.2, r * 0.6, (Math.random() - 0.5) * 1.2);
        blob.castShadow = true;
        bushGroup.add(blob);
    }
    if (Math.random() < 0.6) {
        const material = pick(flowerMaterials);
        for (let i = 0; i < 6; i++) {
            const flower = new THREE.Mesh(new THREE.SphereGeometry(0.12, 6, 4), material);
            flower.position.set((Math.random() - 0.5) * 1.6, 0.6 + Math.random() * 0.6, (Math.random() - 0.5) * 1.6);
            bushGroup.add(flower);
        }
    }
    finishSceneryObject(bushGroup, position, 0.8);
}

// Valid if not on the track (with margin) and not over a tunnel
function canPlaceAt(position, margin) {
    if (getGroundHeightAt(position.x, position.z) < WATER_LEVEL + 0.6) return false; // not in lakes
    const closest = closestTrackPointXZ(position.x, position.z);
    if (closest.distance < widthAt(closest.t) / 2 + margin) return false;
    if (closest.distance < trackWidth + 8 && isTInTunnel(closest.t)) return false;
    return true;
}

export function createSceneryCluster(clusterType, centerPosition, count, radius) {
    for (let i = 0; i < count; i++) {
        const angle = Math.random() * Math.PI * 2;
        const dist = Math.random() * radius;
        const itemPos = centerPosition.clone().add(new THREE.Vector3(Math.cos(angle) * dist, 0, Math.sin(angle) * dist));
        if (!canPlaceAt(itemPos, 4)) continue;
        if (clusterType === 'trees' || (clusterType === 'mixed' && Math.random() < 0.7)) {
            if (Math.random() < 0.55) createConeTree(itemPos);
            else createSphereTree(itemPos);
        } else if (clusterType === 'rocks' || clusterType === 'mixed') {
            if (Math.random() < 0.6) createRock(itemPos); else createBush(itemPos);
        }
    }
}

// Random position beside the track, at a given distance range
const tempPos = new THREE.Vector3();
const tempTangent = new THREE.Vector3();
const tempOffset = new THREE.Vector3();
function randomPositionBesideTrack(minDistance, spread) {
    const t = Math.random();
    trackCurve.getPointAt(t, tempPos);
    trackCurve.getTangentAt(t, tempTangent);
    const side = Math.random() < 0.5 ? -1 : 1;
    const distance = minDistance + Math.random() * spread;
    tempOffset.copy(worldYAxis).cross(tempTangent).setY(0).normalize().multiplyScalar(distance * side);
    return tempPos.add(tempOffset).clone();
}

export function createScenery(level = 1) {
    if (!trackCurve || !groundMesh) { console.warn("LOG: trackCurve ou groundMesh non prêt pour créer le décor."); return; }
    let difficultyFactor = 1.0;
    if (level > 5) difficultyFactor = 1.0 + (level - 6) * 0.05;
    const maxRetries = 15;

    const place = (count, minDistance, spread, margin, create) => {
        for (let i = 0; i < count; i++) {
            for (let retry = 0; retry < maxRetries; retry++) {
                const pos = randomPositionBesideTrack(minDistance, spread);
                if (canPlaceAt(pos, margin)) { create(pos); break; }
            }
        }
    };

    // Trees, rocks and bushes are instanced in decor.js; only the houses stay individual objects
    const flatEnough = pos => {
        const h = [getGroundHeightAt(pos.x + 4, pos.z), getGroundHeightAt(pos.x - 4, pos.z), getGroundHeightAt(pos.x, pos.z + 4), getGroundHeightAt(pos.x, pos.z - 4)];
        return Math.max(...h) - Math.min(...h) < 2.0;
    };
    place(Math.round(numHousesIndividual * difficultyFactor), trackWidth / 2 + 14, sceneryRandomSpread * 2, 10,
        pos => { if (flatEnough(pos)) createHouse(pos); });
}

// Night: windows of the houses lit from inside
export function setHouseNightLights(on) {
    const m = getHouseMaterials();
    m.glassLit.emissive.set(on ? 0xffb35a : 0x1a2430);
    m.glassLit.emissiveIntensity = on ? 1.6 : 0.4;
    m.glassLit.color.set(on ? 0x6a4a2a : 0x2a3c4e);
}

// --- Création Boîtes Objets ---
export function createItemBoxes(level = 1) {
    if (!trackCurve) { console.warn("LOG: trackCurve non prête pour créer les boîtes objets."); return; }

    itemBoxes.forEach(box => { if (box.mesh) scene.remove(box.mesh); });
    itemBoxes.length = 0;

    // Rows of boxes across the road at a few points of the lap
    const rowCount = Math.max(4, Math.round(trackCurve.getLength() / 450));
    const rows = Array.from({ length: rowCount }, (_, k) => (k + 0.5) / rowCount);
    const lanes = [-0.3, 0, 0.3];
    rows.forEach(rowT => {
        const t = (rowT + (Math.random() - 0.5) * 0.04 + 1) % 1;
        trackCurve.getPointAt(t, tempPos);
        trackCurve.getTangentAt(t, tempTangent);
        const groundY = tempPos.y + trackLiftOffset;
        lanes.forEach(lane => {
            tempOffset.copy(worldYAxis).cross(tempTangent).setY(0).normalize().multiplyScalar(lane * widthAt(t));
            const itemBoxMesh = new THREE.Mesh(itemBoxGeometry, itemBoxMaterial);
            itemBoxMesh.position.copy(tempPos).add(tempOffset);
            itemBoxMesh.position.y = groundY + itemBoxSize * 0.5 + 0.5;
            itemBoxMesh.rotation.set(Math.random(), Math.random() * Math.PI, 0);
            itemBoxMesh.castShadow = true;
            scene.add(itemBoxMesh);
            itemBoxes.push({ mesh: itemBoxMesh, visible: true, respawnTimer: 0, baseY: itemBoxMesh.position.y, phase: Math.random() * Math.PI * 2 });
        });
    });
}

// --- Fonctions pour créer le ciel ---
export function createAirplane() { const airplaneGroup = new THREE.Group(); const bodyMaterial = new THREE.MeshStandardMaterial({ color: 0xeeeeee, roughness: 0.4, metalness: 0.3 }); const wingMaterial = new THREE.MeshStandardMaterial({ color: 0xc23b3b, roughness: 0.5, metalness: 0.1 }); const bodyLength = 12; const bodyRadius = 1; const bodyGeom = new THREE.CylinderGeometry(bodyRadius*0.8, bodyRadius, bodyLength, 10); bodyGeom.rotateX(Math.PI / 2); airplaneGroup.add(new THREE.Mesh(bodyGeom, bodyMaterial)); const wingGeom = new THREE.BoxGeometry(14, 0.3, 2.5); const wing = new THREE.Mesh(wingGeom, wingMaterial); airplaneGroup.add(wing); const tailGeom = new THREE.BoxGeometry(0.2, 2.5, 2); const tailMesh = new THREE.Mesh(tailGeom, wingMaterial); tailMesh.position.set(0, 1.25, -bodyLength/2 + 1); airplaneGroup.add(tailMesh); const stabGeom = new THREE.BoxGeometry(5, 0.2, 1.4); const stab = new THREE.Mesh(stabGeom, wingMaterial); stab.position.set(0, 0.2, -bodyLength/2 + 1); airplaneGroup.add(stab); return airplaneGroup; }
export function createSkyObjects() {
    for (let i = 0; i < numAirplanes; i++) {
        const airplane = createAirplane();
        airplane.position.set(-skySpread - (i * skySpread / numAirplanes * 0.6), airplaneBaseY + Math.random() * 6, (Math.random() - 0.5) * skySpread);
        airplane.rotation.y = Math.PI / 2;
        scene.add(airplane);
        airplanes.push(airplane);
    }
}

export function createBirdGeometry() { const geometry = new THREE.BufferGeometry(); const birdScaleFactor = 2.0; const vertices = new Float32Array([ 0.0, 0.0, -0.3*birdScaleFactor, -0.5*birdScaleFactor, 0.0, 0.0, 0.0, 0.0, 0.3*birdScaleFactor, 0.5*birdScaleFactor, 0.0, 0.0 ]); const indices = [ 0, 1, 2, 0, 2, 3 ]; geometry.setIndex(indices); geometry.setAttribute('position', new THREE.BufferAttribute(vertices, 3)); geometry.computeVertexNormals(); geometry.userData.initialPositions = vertices.slice(); return geometry; }
export function initializeFlockState() { flockSpawnCorners.length = 0; flockSpawnCorners.push(new THREE.Vector3(-birdSpread, birdAltitude, -birdSpread)); flockSpawnCorners.push(new THREE.Vector3( birdSpread, birdAltitude, -birdSpread)); flockSpawnCorners.push(new THREE.Vector3( birdSpread, birdAltitude,  birdSpread)); flockSpawnCorners.push(new THREE.Vector3(-birdSpread, birdAltitude,  birdSpread)); flockCurrentCornerIndex = Math.floor(Math.random() * 4); flockTargetCornerIndex = (flockCurrentCornerIndex + 2) % 4; flockProgress = 0.0; }
export function createBirds() { birdGeometry = createBirdGeometry(); const birdMaterial = new THREE.MeshStandardMaterial({ color: 0x333333, side: THREE.DoubleSide }); if(flockSpawnCorners.length < 4) { console.error("LOG: flockSpawnCorners non initialisé avant createBirds!"); return; } const startCornerPos = flockSpawnCorners[flockCurrentCornerIndex]; const targetCornerPos = flockSpawnCorners[flockTargetCornerIndex]; birds.length = 0; for (let i = 0; i < numBirds; i++) { const birdMesh = new THREE.Mesh(birdGeometry.clone(), birdMaterial); const initialOffset = new THREE.Vector3( (Math.random() - 0.5) * birdFlockRadius, (Math.random() - 0.5) * birdFlockRadius * 0.5, (Math.random() - 0.5) * birdFlockRadius ); birdMesh.position.copy(startCornerPos).add(initialOffset); birdMesh.lookAt(targetCornerPos); scene.add(birdMesh); birds.push({ mesh: birdMesh, initialOffset: initialOffset, flapPhase: Math.random() * Math.PI * 2 }); } }

let cloudShadowMaterial = null;
export function createCloudShadows() {
    if (!groundMesh) { console.warn("LOG: Ground mesh non prêt pour créer les ombres nuages."); return; }
    cloudShadows.forEach(shadow => scene.remove(shadow));
    cloudShadows.length = 0;

    if (!cloudShadowMaterial) {
        cloudShadowMaterial = new THREE.MeshBasicMaterial({ map: radialShadowTexture, transparent: true, opacity: cloudShadowOpacity, depthWrite: false });
    }
    const shadowGeometry = new THREE.PlaneGeometry(cloudShadowSize * 1.6, cloudShadowSize);
    for (let i = 0; i < numCloudShadows; i++) {
        const shadowMesh = new THREE.Mesh(shadowGeometry, cloudShadowMaterial);
        shadowMesh.position.set((Math.random() - 0.5) * cloudShadowBounds * 2, 0, (Math.random() - 0.5) * cloudShadowBounds * 2);
        shadowMesh.rotation.x = -Math.PI / 2;
        shadowMesh.renderOrder = 1;
        scene.add(shadowMesh);
        cloudShadows.push(shadowMesh);
    }
    updateCloudShadowHeights();
}

// Cloud shadows float just above whatever is below them
export function updateCloudShadowHeights() {
    cloudShadows.forEach(shadow => {
        shadow.position.y = getGroundHeightAt(shadow.position.x, shadow.position.z) + 0.3;
    });
}

// --- Mise à jour des oiseaux ---
const birdPosition = new THREE.Vector3(); const flockStartPos = new THREE.Vector3(); const flockTargetPos = new THREE.Vector3(); const flockPathVector = new THREE.Vector3(); const flockCurrentCenter = new THREE.Vector3();
export function updateBirds(deltaTime, time) {
    if (!birds.length || flockSpawnCorners.length < 4) return;
    flockStartPos.copy(flockSpawnCorners[flockCurrentCornerIndex]); flockTargetPos.copy(flockSpawnCorners[flockTargetCornerIndex]); flockPathVector.subVectors(flockTargetPos, flockStartPos); const pathLength = flockPathVector.length();
    if (pathLength > 0.1) { flockProgress += (birdFlockSpeed / pathLength) * deltaTime; } else { flockProgress = 1.0; }
    if (flockProgress >= 1.0) { const lastTargetIndex = flockTargetCornerIndex; let newStartIndex; do { newStartIndex = Math.floor(Math.random() * 4); } while (newStartIndex === lastTargetIndex); flockCurrentCornerIndex = newStartIndex; flockTargetCornerIndex = (flockCurrentCornerIndex + 2) % 4; flockProgress = 0.0; flockStartPos.copy(flockSpawnCorners[flockCurrentCornerIndex]); flockTargetPos.copy(flockSpawnCorners[flockTargetCornerIndex]); birds.forEach(birdData => { const birdMesh = birdData.mesh; birdPosition.copy(flockStartPos).add(birdData.initialOffset); birdMesh.position.copy(birdPosition); birdMesh.lookAt(flockTargetPos); }); return; }
    flockCurrentCenter.lerpVectors(flockStartPos, flockTargetPos, flockProgress);
    birds.forEach(birdData => { const birdMesh = birdData.mesh; const positionAttribute = birdMesh.geometry.attributes.position; const initialPositions = birdMesh.geometry.userData.initialPositions; if (positionAttribute && initialPositions && initialPositions.length >= 12) { const flap = Math.sin(time * birdFlapSpeed + birdData.flapPhase) * flapAmplitude; positionAttribute.setY(1, initialPositions[4] + flap); positionAttribute.setY(3, initialPositions[10] + flap); positionAttribute.needsUpdate = true; } birdPosition.copy(flockCurrentCenter).add(birdData.initialOffset); birdMesh.position.copy(birdPosition); birdMesh.lookAt(flockTargetPos); });
}
