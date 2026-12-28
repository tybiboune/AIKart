import { scene, gameTime } from './game.js';
import { calculateExhaustPositions, worldPosLeft, worldPosRight, kartBackwardDir, baseVel, randomVel, finalVel } from './utils.js';
import { playerKartGroup } from './player.js';
import { wheelRadius, kartDimensions } from './constants.js';
import { createSoftParticleTexture } from './textures.js';
import { weather } from './weather.js';
import { roofHeightAt } from './track.js';

import * as THREE from 'three';

// Particle Parameters
export const particlePoolSize = 600;
const smokePoolSize = 2500;
export let boostParticles, driftParticles, sparkParticles, smokeParticles;
export let boostParticleGeometry, driftParticleGeometry, sparkParticleGeometry, smokeParticleGeometry;
export let boostParticleMaterial, driftParticleMaterial, sparkParticleMaterial, smokeShaderMaterial;
export let currentBoostParticleIndex = 0, currentDriftParticleIndex = 0, currentSparkParticleIndex = 0, currentSmokeParticleIndex = 0;

export const boostParticleLifetime = 0.2;
export const driftParticleLifetime = 0.7;
export const sparkParticleLifetime = 0.45;
export const sparkSpeed = 9.0;
const sparkGravity = 18.0;

// Exhaust Smoke Parameters
export const smokeParticleLifetime = 1.4;
export const initialSmokeSpeed = 1.0;
export const smokeDamping = 0.6;
export const smokeRise = 1.2;
export const smokeSpread = 0.8;
export const smokeUpwardBias = 0.3;
export const smokeTurbulenceScale = 1.0;
export const smokeStartSize = 0.25;
export const smokeEndSize = 1.6;
export const smokeStartOpacity = 0.2;
export const smokeEndOpacity = 0.0;
export const smokeStartColor = new THREE.Color(0xe6e6e6);
export const smokeEndColor = new THREE.Color(0x9a9a9a);

// Fall Smoke Parameters (used for respawn effect)
export const fallSmokeCount = 30;
export const fallSmokeStartSize = 3.0;
export const fallSmokeLifetime = 1.2;
export const initialFallSmokeSpeed = 1.5;
export const fallSmokeSpread = 2.5;

export const smokeVertexShader = `
    attribute float a_startTime;
    attribute float a_random;
    attribute float lifetime;
    uniform float u_time;
    uniform float u_startSize;
    uniform float u_endSize;
    uniform float u_pixelRatio;
    varying float v_progress;
    varying float v_random;

    void main() {
        float elapsed = u_time - a_startTime;
        v_progress = clamp(elapsed / max(lifetime, 0.001), 0.0, 1.0);
        v_random = a_random;
        float currentSize = mix(u_startSize, u_endSize, sqrt(v_progress)) * (0.8 + a_random * 0.4);
        vec4 mvPosition = modelViewMatrix * vec4(position, 1.0);
        gl_PointSize = currentSize * u_pixelRatio * (420.0 / -mvPosition.z);
        #ifdef HARD_EDGE
        gl_PointSize = max(gl_PointSize, 2.5 * u_pixelRatio); // small bits stay visible further away
        #endif
        gl_Position = projectionMatrix * mvPosition;
    }
`;
export const smokeFragmentShader = `
    uniform vec3 u_startColor;
    uniform vec3 u_endColor;
    uniform float u_startOpacity;
    uniform float u_endOpacity;
    varying float v_progress;
    varying float v_random;

    void main() {
        vec3 color = mix(u_startColor, u_endColor, v_progress);
        float opacity = mix(u_startOpacity, u_endOpacity, v_progress);
        vec2 coord = gl_PointCoord - vec2(0.5);
        float dist = length(coord);
        #ifdef HARD_EDGE
        float puff = 1.0 - smoothstep(0.36, 0.5, dist); // crisp dot (bits of grass, droplets)
        #else
        float puff = 1.0 - smoothstep(0.05, 0.5, dist);
        #endif
        if (v_progress >= 1.0) discard;
        gl_FragColor = vec4(color, opacity * puff);
        #include <colorspace_fragment>
    }
`;

function createParticleSystem(count, material) {
    const geometry = new THREE.BufferGeometry();
    const positions = new Float32Array(count * 3);
    const lifetimes = new Float32Array(count);
    const velocities = new Float32Array(count * 3);
    const startTimes = new Float32Array(count);
    const randoms = new Float32Array(count);
    for (let i = 0; i < count; i++) {
        positions[i * 3 + 1] = 10000;
        startTimes[i] = -1000;
        randoms[i] = Math.random();
    }
    geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    geometry.setAttribute('lifetime', new THREE.BufferAttribute(lifetimes, 1));
    geometry.setAttribute('velocity', new THREE.BufferAttribute(velocities, 3));
    if (material instanceof THREE.ShaderMaterial) {
        geometry.setAttribute('a_startTime', new THREE.BufferAttribute(startTimes, 1));
        geometry.setAttribute('a_random', new THREE.BufferAttribute(randoms, 1));
    }
    const points = new THREE.Points(geometry, material);
    points.frustumCulled = false;
    scene.add(points);
    return { points, geometry };
}

// Render pixel ratio (the particles are sized in pixels: they follow the real render resolution)
const particlePixelRatio = { value: 1 };
export function setParticlePixelRatio(ratio) { particlePixelRatio.value = ratio; }

export function createParticleSystems() {
    const sprite = createSoftParticleTexture();
    boostParticleMaterial = new THREE.PointsMaterial({ color: 0xff8a1f, map: sprite, size: 0.7, sizeAttenuation: true, transparent: true, opacity: 0.9, blending: THREE.AdditiveBlending, depthWrite: false });
    driftParticleMaterial = new THREE.PointsMaterial({ color: 0xd8d8d8, map: sprite, size: 0.9, sizeAttenuation: true, transparent: true, opacity: 0.35, depthWrite: false });
    sparkParticleMaterial = new THREE.PointsMaterial({ color: 0xffd34d, map: sprite, size: 0.3, sizeAttenuation: true, transparent: true, opacity: 1.0, blending: THREE.AdditiveBlending, depthWrite: false });

    smokeShaderMaterial = new THREE.ShaderMaterial({
        uniforms: {
            u_time: { value: 0.0 },
            u_startColor: { value: smokeStartColor },
            u_endColor: { value: smokeEndColor },
            u_startSize: { value: smokeStartSize },
            u_endSize: { value: smokeEndSize },
            u_startOpacity: { value: smokeStartOpacity },
            u_endOpacity: { value: smokeEndOpacity },
            u_pixelRatio: particlePixelRatio,
        },
        vertexShader: smokeVertexShader,
        fragmentShader: smokeFragmentShader,
        transparent: true,
        depthWrite: false,
    });

    const boostSystem = createParticleSystem(particlePoolSize, boostParticleMaterial);
    boostParticles = boostSystem.points; boostParticleGeometry = boostSystem.geometry;
    const driftSystem = createParticleSystem(particlePoolSize, driftParticleMaterial);
    driftParticles = driftSystem.points; driftParticleGeometry = driftSystem.geometry;
    const sparkSystem = createParticleSystem(particlePoolSize, sparkParticleMaterial);
    sparkParticles = sparkSystem.points; sparkParticleGeometry = sparkSystem.geometry;
    const smokeSystem = createParticleSystem(smokePoolSize, smokeShaderMaterial);
    smokeParticles = smokeSystem.points; smokeParticleGeometry = smokeSystem.geometry;

    // Water thrown up by the wheels on a wet road, and dust kicked up when sliding on a dry one
    sprayPool = createPuffPool(puffPoolSize, { startColor: 0xdde6ee, endColor: 0xc4ced8, startSize: 0.2, endSize: 1.5, startOpacity: 0.11 });
    dustPool = createPuffPool(puffPoolSize, { startColor: 0xb8a07c, endColor: 0xa89a84, startSize: 0.35, endSize: 2.6, startOpacity: 0.14 });
    // Fine droplets (or snow grains) flicked sideways from the bottom of the tyres when sliding
    dropletPool = createPuffPool(puffPoolSize, { startColor: 0xf2f7fb, endColor: 0xdfe8ef, startSize: 0.07, endSize: 0.05, startOpacity: 0.8, hard: true });
    // Very small bits of grass (and a little soil) thrown up off the road
    grassPool = createPuffPool(puffPoolSize, { startColor: 0x7fc93a, endColor: 0x6b8a2c, startSize: 0.12, endSize: 0.09, startOpacity: 1.0, hard: true });
    // Drift sparks (recreated with the other pools for each level)
    driftSparkPools.length = 0;
    ensureDriftSparks();
}

// --- Wheel spray and dust: soft puffs that grow and fade, with gravity and air drag ---
const puffPoolSize = 2400;
let sprayPool = null, dustPool = null, dropletPool = null, grassPool = null;
let wheelEffectsDensity = 1; // lowered by the quality manager
export function setWheelEffectsDensity(fraction) { wheelEffectsDensity = fraction; }

function createPuffPool(count, { startColor, endColor, startSize, endSize, startOpacity, hard = false }) {
    const material = new THREE.ShaderMaterial({
        defines: hard ? { HARD_EDGE: '' } : {},
        uniforms: {
            u_time: { value: 0.0 },
            u_startColor: { value: new THREE.Color(startColor) },
            u_endColor: { value: new THREE.Color(endColor) },
            u_startSize: { value: startSize },
            u_endSize: { value: endSize },
            u_startOpacity: { value: startOpacity },
            u_endOpacity: { value: 0.0 },
            u_pixelRatio: particlePixelRatio,
        },
        vertexShader: smokeVertexShader,
        fragmentShader: smokeFragmentShader,
        transparent: true,
        depthWrite: false,
    });
    const { points, geometry } = createParticleSystem(count, material);
    return { points, geometry, material, count, next: 0, active: 0 };
}

function updatePuffPool(pool, deltaTime, gravity, damping) {
    if (!pool) return;
    pool.material.uniforms.u_time.value = gameTime;
    if (pool.active <= 0) return;
    const positions = pool.geometry.attributes.position.array;
    const lifetimes = pool.geometry.attributes.lifetime.array;
    const velocities = pool.geometry.attributes.velocity.array;
    const startTimes = pool.geometry.attributes.a_startTime.array;
    const keep = Math.max(0, 1 - damping * deltaTime);
    let active = 0;
    for (let i = 0; i < pool.count; i++) {
        if (lifetimes[i] <= 0) continue;
        const i3 = i * 3;
        if (gameTime - startTimes[i] > lifetimes[i]) {
            lifetimes[i] = 0;
            positions[i3 + 1] = 10000;
            continue;
        }
        active++;
        velocities[i3] *= keep; velocities[i3 + 2] *= keep;
        velocities[i3 + 1] = velocities[i3 + 1] * keep - gravity * deltaTime;
        positions[i3] += velocities[i3] * deltaTime;
        positions[i3 + 1] += velocities[i3 + 1] * deltaTime;
        positions[i3 + 2] += velocities[i3 + 2] * deltaTime;
    }
    pool.active = active;
    pool.geometry.attributes.position.needsUpdate = true;
}

function emitPuff(pool, position, velocity, lifetime) {
    const i = pool.next = (pool.next + 1) % pool.count;
    const attributes = pool.geometry.attributes;
    position.toArray(attributes.position.array, i * 3);
    velocity.toArray(attributes.velocity.array, i * 3);
    attributes.lifetime.array[i] = lifetime;
    attributes.a_startTime.array[i] = gameTime;
    attributes.position.needsUpdate = true;
    attributes.lifetime.needsUpdate = true;
    attributes.a_startTime.needsUpdate = true;
    pool.active++;
}

const wheelPos = new THREE.Vector3();
const jittered = new THREE.Vector3();
const puffVelocity = new THREE.Vector3();
const kartBack = new THREE.Vector3();
const rearWheelOffsets = [new THREE.Vector3(-0.86, 0.1, -0.95), new THREE.Vector3(0.86, 0.1, -0.95)];
const sideWheelOffsets = [new THREE.Vector3(0.86, 0.03, -0.95), new THREE.Vector3(0.86, 0.03, 0.95)]; // tyre contact patches, x flipped to the sliding side
const kartRight = new THREE.Vector3();
// Bits of grass and soil flicked up by the four tyres off the road (snow grains when it lies on the ground)
const tyrePatches = [new THREE.Vector3(-0.86, 0.03, -0.95), new THREE.Vector3(0.86, 0.03, -0.95), new THREE.Vector3(-0.86, 0.03, 0.95), new THREE.Vector3(0.86, 0.03, 0.95)];
export function emitGrassBits(kartGroup, speed) {
    if (!grassPool || !kartGroup || wheelEffectsDensity <= 0) return;
    const rate = Math.min(1, 0.25 + Math.abs(speed) / 12) * wheelEffectsDensity;
    if (Math.abs(speed) < 1.5) return;
    const pool = weather.snowCover > 0.5 ? dropletPool : grassPool;
    kartGroup.getWorldDirection(kartBack).negate();
    kartRight.set(1, 0, 0).transformDirection(kartGroup.matrixWorld);
    tyrePatches.forEach((patch, index) => {
        const rear = index < 2;
        for (let k = 0; k < (rear ? 6 : 2); k++) {
            if (Math.random() >= rate) continue;
            wheelPos.copy(patch).applyMatrix4(kartGroup.matrixWorld);
            jittered.copy(wheelPos).addScaledVector(kartRight, (Math.random() - 0.5) * 0.25);
            // Thrown up and back off the tread, spreading a little to the sides
            puffVelocity.copy(kartBack).multiplyScalar(Math.abs(speed) * (0.15 + Math.random() * 0.25))
                .addScaledVector(kartRight, (Math.random() - 0.5) * 2.5);
            puffVelocity.y = 1.8 + Math.random() * 3.2;
            emitPuff(pool, jittered, puffVelocity, 0.6 + Math.random() * 0.5);
        }
    });
}
/**
 * Spray behind the rear wheels on a wet road, dust when sliding or braking hard on a dry one.
 * Sliding sideways on a wet or snowy road also throws a sheet of water or snow out in the direction of the slide.
 * speed: forward speed (m/s); slide: 0..1 (same as the tyre marks); lateral: sideways speed (m/s, > 0 to the right)
 */
export function emitWheelEffects(kartGroup, speed, slide, lateral = 0) {
    if (!sprayPool || !kartGroup || wheelEffectsDensity <= 0) return;
    const wet = weather.wet;
    const sprayRate = wet > 0.25 && speed > 8 ? Math.min(1, (speed - 8) / 18) * Math.min(1, (wet - 0.25) * 2) : 0;
    const dustRate = wet < 0.3 && weather.snowCover < 0.5 && slide > 0.25 && speed > 4 ? slide * (1 - wet / 0.3) : 0;
    const looseSurface = Math.max(Math.min(1, (wet - 0.25) * 2), weather.snowCover > 0.3 ? weather.snowCover : 0);
    const sideRate = looseSurface > 0 ? THREE.MathUtils.clamp((Math.abs(lateral) - 0.8) / 3, 0, 1) * looseSurface : 0;
    if (sprayRate <= 0 && dustRate <= 0 && sideRate <= 0) return;
    kartGroup.getWorldDirection(kartBack).negate();
    if (sideRate > 0) emitSlideSpray(kartGroup, speed, lateral, sideRate);
    for (const offset of rearWheelOffsets) {
        wheelPos.copy(offset).applyMatrix4(kartGroup.matrixWorld);
        if (roofHeightAt(wheelPos.x, wheelPos.z) > wheelPos.y) continue; // dry under tunnels and bridges
        // Many small, faint puffs scattered around the tyre: reads as a fine mist rather than separate balls
        for (let k = 0; k < 3; k++) {
            if (Math.random() >= sprayRate * wheelEffectsDensity) continue;
            jittered.copy(wheelPos).add(randomVel.set((Math.random() - 0.5) * 0.5, Math.random() * 0.3, (Math.random() - 0.5) * 0.6));
            puffVelocity.copy(kartBack).multiplyScalar(speed * (0.2 + Math.random() * 0.25));
            puffVelocity.x += (Math.random() - 0.5) * 3.5;
            puffVelocity.z += (Math.random() - 0.5) * 3.5;
            puffVelocity.y = 1.2 + Math.random() * 2.4;
            emitPuff(sprayPool, jittered, puffVelocity, 0.35 + Math.random() * 0.4);
        }
        for (let k = 0; k < 2; k++) {
            if (Math.random() >= dustRate * 0.8 * wheelEffectsDensity) continue;
            jittered.copy(wheelPos).add(randomVel.set((Math.random() - 0.5) * 0.6, 0, (Math.random() - 0.5) * 0.6));
            puffVelocity.copy(kartBack).multiplyScalar(speed * (0.05 + Math.random() * 0.1));
            puffVelocity.x += (Math.random() - 0.5) * 2.0;
            puffVelocity.z += (Math.random() - 0.5) * 2.0;
            puffVelocity.y = 0.4 + Math.random() * 0.9;
            emitPuff(dustPool, jittered, puffVelocity, 1.0 + Math.random() * 1.0);
        }
    }
}

// The tyres on the leading side flick fine droplets (or snow grains) sideways, low over the road, ahead of the slide
function emitSlideSpray(kartGroup, speed, lateral, rate) {
    const side = Math.sign(lateral);
    kartRight.set(1, 0, 0).transformDirection(kartGroup.matrixWorld);
    for (const base of sideWheelOffsets) {
        jittered.copy(base);
        jittered.x *= side;
        wheelPos.copy(jittered).applyMatrix4(kartGroup.matrixWorld);
        if (roofHeightAt(wheelPos.x, wheelPos.z) > wheelPos.y) continue; // dry under tunnels and bridges
        for (let k = 0; k < 10; k++) {
            if (Math.random() >= rate * wheelEffectsDensity) continue;
            jittered.copy(wheelPos).addScaledVector(kartBack, (Math.random() - 0.5) * 0.35);
            // Sideways, faster than the slide, carried along with the kart, only a small hop off the ground
            puffVelocity.copy(kartRight).multiplyScalar(lateral * (1.3 + Math.random() * 1.2) + side * (1.5 + Math.random() * 2.0));
            puffVelocity.addScaledVector(kartBack, -speed * (0.75 + Math.random() * 0.2));
            puffVelocity.y = 0.4 + Math.random() * 1.6;
            emitPuff(dropletPool, jittered, puffVelocity, 0.25 + Math.random() * 0.35);
        }
    }
}

// Integrates position (and optional gravity / damping) for a simple pool
function updatePool(geometry, count, deltaTime, gravity = 0, damping = 0) {
    const positions = geometry.attributes.position.array;
    const lifetimes = geometry.attributes.lifetime.array;
    const velocities = geometry.attributes.velocity.array;
    let changed = false;
    const dampingFactor = Math.max(0, 1 - damping * deltaTime);
    for (let i = 0; i < count; i++) {
        if (lifetimes[i] <= 0) continue;
        changed = true;
        lifetimes[i] -= deltaTime;
        const i3 = i * 3;
        if (lifetimes[i] <= 0) {
            positions[i3 + 1] = 10000;
            continue;
        }
        velocities[i3 + 1] -= gravity * deltaTime;
        velocities[i3] *= dampingFactor; velocities[i3 + 1] *= dampingFactor; velocities[i3 + 2] *= dampingFactor;
        positions[i3] += velocities[i3] * deltaTime;
        positions[i3 + 1] += velocities[i3 + 1] * deltaTime;
        positions[i3 + 2] += velocities[i3 + 2] * deltaTime;
    }
    if (changed) {
        geometry.attributes.position.needsUpdate = true;
        geometry.attributes.lifetime.needsUpdate = true;
    }
}

const currentParticleVelocity = new THREE.Vector3();
export function updateParticles(deltaTime) {
    if (driftParticles) updatePool(driftParticleGeometry, particlePoolSize, deltaTime, -0.6, 1.5);
    if (sparkParticles) updatePool(sparkParticleGeometry, particlePoolSize, deltaTime, sparkGravity, 0.5);
    driftSparkPools.forEach(geometry => updatePool(geometry, particlePoolSize, deltaTime, sparkGravity, 1.0));
    if (boostParticles) updatePool(boostParticleGeometry, particlePoolSize, deltaTime, -2.0, 2.0);
    updatePuffPool(sprayPool, deltaTime, 7.0, 1.8);
    updatePuffPool(dustPool, deltaTime, -0.15, 1.2);
    updatePuffPool(dropletPool, deltaTime, 9.8, 0.4);
    updatePuffPool(grassPool, deltaTime, 9.8, 0.6);

    if (smokeParticles) {
        const positions = smokeParticleGeometry.attributes.position.array;
        const lifetimes = smokeParticleGeometry.attributes.lifetime.array;
        const velocities = smokeParticleGeometry.attributes.velocity.array;
        const startTimes = smokeParticleGeometry.attributes.a_startTime.array;
        let changed = false;
        for (let i = 0; i < smokePoolSize; i++) {
            if (lifetimes[i] <= 0) continue;
            const i3 = i * 3;
            if (gameTime - startTimes[i] > lifetimes[i]) {
                lifetimes[i] = 0;
                positions[i3 + 1] = 10000;
                changed = true;
                continue;
            }
            currentParticleVelocity.fromArray(velocities, i3);
            currentParticleVelocity.multiplyScalar(1.0 - smokeDamping * deltaTime);
            currentParticleVelocity.y += smokeRise * deltaTime;
            currentParticleVelocity.x += (Math.random() - 0.5) * smokeTurbulenceScale * deltaTime;
            currentParticleVelocity.z += (Math.random() - 0.5) * smokeTurbulenceScale * deltaTime;
            positions[i3] += currentParticleVelocity.x * deltaTime;
            positions[i3 + 1] += currentParticleVelocity.y * deltaTime;
            positions[i3 + 2] += currentParticleVelocity.z * deltaTime;
            currentParticleVelocity.toArray(velocities, i3);
            changed = true;
        }
        if (changed) {
            smokeParticleGeometry.attributes.position.needsUpdate = true;
            smokeParticleGeometry.attributes.lifetime.needsUpdate = true;
        }
        smokeShaderMaterial.uniforms.u_time.value = gameTime;
    }
}

// --- Émission Particules ---
const particlePos = new THREE.Vector3();
const particleVelocity = new THREE.Vector3();

export function emitSmokeParticles(kartGroup, count = 2) {
    if (!smokeParticles || !kartGroup) return;
    const positions = smokeParticleGeometry.attributes.position.array;
    const lifetimes = smokeParticleGeometry.attributes.lifetime.array;
    const velocities = smokeParticleGeometry.attributes.velocity.array;
    const startTimes = smokeParticleGeometry.attributes.a_startTime.array;
    const isFallSmoke = count > 2;

    calculateExhaustPositions(kartGroup);
    kartGroup.getWorldDirection(kartBackwardDir).negate();

    for (let i = 0; i < count; i++) {
        currentSmokeParticleIndex = (currentSmokeParticleIndex + 1) % smokePoolSize;
        const index = currentSmokeParticleIndex;
        const index3 = index * 3;
        const basePos = (i % 2 === 0) ? worldPosLeft : worldPosRight;
        positions[index3] = basePos.x + (Math.random() - 0.5) * 0.1;
        positions[index3 + 1] = basePos.y + (Math.random() - 0.5) * 0.1;
        positions[index3 + 2] = basePos.z + (Math.random() - 0.5) * 0.1;
        lifetimes[index] = smokeParticleLifetime * (0.5 + Math.random() * 0.5);
        startTimes[index] = gameTime;
        baseVel.copy(kartBackwardDir).multiplyScalar(initialSmokeSpeed);
        randomVel.set((Math.random() - 0.5) * smokeSpread, smokeUpwardBias + (Math.random() - 0.5) * smokeSpread * 0.5, (Math.random() - 0.5) * smokeSpread);
        if (isFallSmoke) {
            randomVel.multiplyScalar(fallSmokeSpread / smokeSpread);
            randomVel.y += initialFallSmokeSpeed * 0.5;
            lifetimes[index] = fallSmokeLifetime * (0.8 + Math.random() * 0.4);
            positions[index3] = kartGroup.position.x + (Math.random() - 0.5) * 1.5;
            positions[index3 + 1] = kartGroup.position.y + (Math.random() - 0.5) * 0.5;
            positions[index3 + 2] = kartGroup.position.z + (Math.random() - 0.5) * 1.5;
        }
        finalVel.addVectors(baseVel, randomVel);
        velocities[index3] = finalVel.x;
        velocities[index3 + 1] = finalVel.y;
        velocities[index3 + 2] = finalVel.z;
    }
    smokeParticleGeometry.attributes.position.needsUpdate = true;
    smokeParticleGeometry.attributes.lifetime.needsUpdate = true;
    smokeParticleGeometry.attributes.velocity.needsUpdate = true;
    smokeParticleGeometry.attributes.a_startTime.needsUpdate = true;
}

function spawn(geometry, indexRef, position, velocity, lifetime) {
    const positions = geometry.attributes.position.array;
    const lifetimes = geometry.attributes.lifetime.array;
    const velocities = geometry.attributes.velocity.array;
    const i3 = indexRef * 3;
    positions[i3] = position.x; positions[i3 + 1] = position.y; positions[i3 + 2] = position.z;
    velocities[i3] = velocity.x; velocities[i3 + 1] = velocity.y; velocities[i3 + 2] = velocity.z;
    lifetimes[indexRef] = lifetime;
}
function markDirty(geometry) {
    geometry.attributes.position.needsUpdate = true;
    geometry.attributes.lifetime.needsUpdate = true;
    geometry.attributes.velocity.needsUpdate = true;
}

// Flames from the exhausts while boosting
export function emitBoostParticles(kartGroup = playerKartGroup) {
    if (!boostParticles || !kartGroup) return;
    calculateExhaustPositions(kartGroup);
    kartGroup.getWorldDirection(kartBackwardDir).negate();
    for (let i = 0; i < 6; i++) {
        currentBoostParticleIndex = (currentBoostParticleIndex + 1) % particlePoolSize;
        const basePos = (i % 2 === 0) ? worldPosLeft : worldPosRight;
        particlePos.copy(basePos).add(randomVel.set((Math.random() - 0.5) * 0.15, (Math.random() - 0.5) * 0.15, (Math.random() - 0.5) * 0.15));
        particleVelocity.copy(kartBackwardDir).multiplyScalar(5 + Math.random() * 4);
        particleVelocity.y += Math.random();
        spawn(boostParticleGeometry, currentBoostParticleIndex, particlePos, particleVelocity, boostParticleLifetime * (0.6 + Math.random() * 0.4));
    }
    markDirty(boostParticleGeometry);
}

// Tyre smoke from the rear wheels while drifting
const wheelOffsetLeft = new THREE.Vector3(-0.86, 0.15, -0.95);
const wheelOffsetRight = new THREE.Vector3(0.86, 0.15, -0.95);
export function emitDriftParticles(kartGroup = playerKartGroup) {
    if (!driftParticles || !kartGroup) return;
    [wheelOffsetLeft, wheelOffsetRight].forEach(offset => {
        currentDriftParticleIndex = (currentDriftParticleIndex + 1) % particlePoolSize;
        particlePos.copy(offset).applyMatrix4(kartGroup.matrixWorld);
        particleVelocity.set((Math.random() - 0.5) * 1.5, 0.5 + Math.random(), (Math.random() - 0.5) * 1.5);
        spawn(driftParticleGeometry, currentDriftParticleIndex, particlePos, particleVelocity, driftParticleLifetime * (0.6 + Math.random() * 0.4));
    });
    markDirty(driftParticleGeometry);
}

// Drift sparks from under the rear wheels: blue, then orange, then purple as the mini-turbo charges
const driftSparkColors = [0x58b8ff, 0xff9a2e, 0xc76bff];
const driftSparkPools = [];
let driftSparkIndex = 0;
function ensureDriftSparks() {
    if (driftSparkPools.length || !sparkParticleMaterial) return;
    driftSparkColors.forEach(color => {
        const material = sparkParticleMaterial.clone();
        material.color.setHex(color);
        material.size = 0.22;
        driftSparkPools.push(createParticleSystem(particlePoolSize, material).geometry);
    });
}
const sparkOffset = new THREE.Vector3();
const sparkSide = new THREE.Vector3();
export function emitDriftSparks(kartGroup, level, direction) {
    if (!kartGroup || level < 1) return;
    ensureDriftSparks();
    const geometry = driftSparkPools[Math.min(level, 3) - 1];
    if (!geometry) return;
    kartGroup.getWorldDirection(kartBackwardDir).negate();
    sparkSide.set(1, 0, 0).transformDirection(kartGroup.matrixWorld);
    for (const offset of [wheelOffsetLeft, wheelOffsetRight]) {
        for (let k = 0; k < 2 + level; k++) {
            driftSparkIndex = (driftSparkIndex + 1) % particlePoolSize;
            sparkOffset.copy(offset).setY(0.05).applyMatrix4(kartGroup.matrixWorld);
            // Thrown back and out of the bend, low over the road
            particleVelocity.copy(kartBackwardDir).multiplyScalar(2 + Math.random() * 3)
                .addScaledVector(sparkSide, -direction * (1 + Math.random() * 2.5));
            particleVelocity.y = 0.8 + Math.random() * 1.8;
            spawn(geometry, driftSparkIndex, sparkOffset, particleVelocity, 0.18 + Math.random() * 0.2);
        }
    }
    markDirty(geometry);
}

export function emitSparkParticles(collisionPoint, count = 14) {
    if (!sparkParticles) return;
    for (let i = 0; i < count; i++) {
        currentSparkParticleIndex = (currentSparkParticleIndex + 1) % particlePoolSize;
        particleVelocity.set(Math.random() - 0.5, Math.random() * 0.8 + 0.2, Math.random() - 0.5).normalize().multiplyScalar(sparkSpeed * (0.5 + Math.random() * 0.5));
        spawn(sparkParticleGeometry, currentSparkParticleIndex, collisionPoint, particleVelocity, sparkParticleLifetime * (0.5 + Math.random() * 0.5));
    }
    markDirty(sparkParticleGeometry);
}

// Kart against a wall, a barrier or the scenery: a spray of sparks thrown back off the contact point,
// dragged along by the kart's motion. away: from the obstacle towards the kart; velocity: the kart's
const scrapeVelocity = new THREE.Vector3();
export function emitScrapeSparks(point, away, velocity, strength = 1) {
    if (!sparkParticles) return;
    const count = Math.round(6 + 26 * Math.min(1, strength));
    for (let i = 0; i < count; i++) {
        currentSparkParticleIndex = (currentSparkParticleIndex + 1) % particlePoolSize;
        scrapeVelocity.copy(away).multiplyScalar(2 + Math.random() * 5)
            .addScaledVector(velocity, 0.35 + Math.random() * 0.4)
            .add(particleVelocity.set((Math.random() - 0.5) * 4, 1.5 + Math.random() * 5, (Math.random() - 0.5) * 4));
        spawn(sparkParticleGeometry, currentSparkParticleIndex, point, scrapeVelocity, sparkParticleLifetime * (0.6 + Math.random() * 0.8));
    }
    markDirty(sparkParticleGeometry);
}

// Burst of colourful sparks when grabbing an item box
export function emitPickupParticles(position) {
    emitSparkParticles(position, 40);
}
