import { scene, clock } from './game.js';
import { calculateExhaustPositions, worldPosLeft, worldPosRight, kartBackwardDir, baseVel, randomVel, finalVel } from './utils.js';

import { playerKartGroup } from './player.js';
import { wheelRadius, kartDimensions } from './constants.js';

import * as THREE from 'three';

// Particle Parameters
export const particlePoolSize = 500;
export let boostParticles, driftParticles, sparkParticles, smokeParticles;
export let boostParticleGeometry, driftParticleGeometry, sparkParticleGeometry, smokeParticleGeometry;
export let boostParticleMaterial, driftParticleMaterial, sparkParticleMaterial, smokeShaderMaterial;
export let currentBoostParticleIndex = 0, currentDriftParticleIndex = 0, currentSparkParticleIndex = 0, currentSmokeParticleIndex = 0;

export const boostParticleLifetime = 0.3;
export const driftParticleLifetime = 0.5;
export const sparkParticleLifetime = 0.2;
export const sparkSpeed = 8.0;

// Exhaust Smoke Parameters
export const smokeParticleLifetime = 1.5;
export const initialSmokeSpeed = 1.0;
export const smokeDamping = 0.5;
export const smokeRise = 1.5;
export const smokeSpread = 0.8;
export const smokeUpwardBias = 0.3;
export const smokeTurbulenceScale = 1.0;
export const smokeStartSize = 0.3;
export const smokeEndSize = 1.8;
export const smokeStartOpacity = 0.6;
export const smokeEndOpacity = 0.0;
export const smokeStartColor = new THREE.Color(0xaaaaaa);
export const smokeEndColor = new THREE.Color(0x333333);

// Fall Smoke Parameters (used for respawn effect)
export const fallSmokeCount = 30;
export const fallSmokeStartSize = 3.0;
export const fallSmokeLifetime = 1.2;
export const initialFallSmokeSpeed = 1.5;
export const fallSmokeSpread = 2.5;

// Shaders for smoke
export const smokeVertexShader = `
    attribute float lifetime;
    attribute float a_startTime;
    attribute float a_random; // Pour varier l'animation
    uniform float u_time;
    uniform float u_lifetime;
    uniform float u_startSize;
    uniform float u_endSize;
    varying float v_progress;
    varying float v_random;

    void main() {
        float elapsed = u_time - a_startTime;
        v_progress = clamp(elapsed / u_lifetime, 0.0, 1.0);
        v_random = a_random; // Passer la valeur aléatoire au fragment shader

        // Calcul taille basée sur la progression (linéaire pour l'instant)
        float currentSize = mix(u_startSize, u_endSize, v_progress);

        // Calculer la position dans l'espace de la vue
        vec4 mvPosition = modelViewMatrix * vec4(position, 1.0);

        // Appliquer la taille
        gl_PointSize = currentSize * (300.0 / -mvPosition.z); // Atténuation par distance

        gl_Position = projectionMatrix * mvPosition;
    }
`;
export const smokeFragmentShader = `
    uniform vec3 u_startColor;
    uniform vec3 u_endColor;
    uniform float u_startOpacity;
    uniform float u_endOpacity;
    varying float v_progress;
    varying float v_random; // Recevoir la valeur aléatoire

    void main() {
        // Interpoler couleur et opacité
        vec3 color = mix(u_startColor, u_endColor, v_progress);
        float opacity = mix(u_startOpacity, u_endOpacity, v_progress);

        // Créer un motif de fumée simple basé sur les coordonnées du point et le temps (via v_progress et v_random)
        vec2 coord = gl_PointCoord - vec2(0.5);
        float dist = length(coord);
        float noise = fract(sin(dot(coord + vec2(v_progress * 2.0, v_random * 5.0), vec2(12.9898, 78.233))) * 43758.5453);
        float smokePattern = smoothstep(0.5, 0.1, dist) * (0.7 + noise * 0.3); // Cercle adouci + bruit léger

        // Appliquer le motif à l'opacité
        opacity *= smokePattern;

        // Sortie finale
        gl_FragColor = vec4(color, opacity);
    }
`;

// --- Create Particle System ---
function createParticleSystem(count, material) {
    const geometry = new THREE.BufferGeometry();
    const positions = new Float32Array(count * 3);
    const lifetimes = new Float32Array(count);
    const velocities = new Float32Array(count * 3);
    const startTimes = new Float32Array(count);
    const randoms = new Float32Array(count);

    for (let i = 0; i < count; i++) {
        positions[i * 3] = 0; positions[i * 3 + 1] = 10000; positions[i * 3 + 2] = 0;
        lifetimes[i] = 0;
        velocities[i*3] = 0; velocities[i*3+1] = 0; velocities[i*3+2] = 0;
        startTimes[i] = 0;
        randoms[i] = Math.random();
    }
    geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    geometry.setAttribute('lifetime', new THREE.BufferAttribute(lifetimes, 1));
    geometry.setAttribute('velocity', new THREE.BufferAttribute(velocities, 3));
    // Ajout des nouveaux attributs (seulement si shader)
    if (material instanceof THREE.ShaderMaterial) {
        geometry.setAttribute('a_startTime', new THREE.BufferAttribute(startTimes, 1));
        geometry.setAttribute('a_random', new THREE.BufferAttribute(randoms, 1));
    }


    const points = new THREE.Points(geometry, material);
    points.frustumCulled = false;
    scene.add(points);
    return { points, geometry };
}

export function createParticleSystems() {
    console.log("LOG: Création des systèmes de particules...");
    // Matériaux
    boostParticleMaterial = new THREE.PointsMaterial({ color: 0xffa500, size: 0.4, sizeAttenuation: true, transparent: true, opacity: 0.7, blending: THREE.AdditiveBlending, depthWrite: false });
    driftParticleMaterial = new THREE.PointsMaterial({ color: 0xcccccc, size: 0.25, sizeAttenuation: true, transparent: true, opacity: 0.5, blending: THREE.AdditiveBlending, depthWrite: false });
    sparkParticleMaterial = new THREE.PointsMaterial({ color: 0xffff00, size: 0.15, sizeAttenuation: true, transparent: true, opacity: 0.9, blending: THREE.AdditiveBlending, depthWrite: false });

    // *** Remplacement par ShaderMaterial pour la fumée d'échappement ***
    smokeShaderMaterial = new THREE.ShaderMaterial({
        uniforms: {
            u_time: { value: 0.0 },
            u_lifetime: { value: smokeParticleLifetime },
            u_startColor: { value: smokeStartColor },
            u_endColor: { value: smokeEndColor },
            u_startSize: { value: smokeStartSize },
            u_endSize: { value: smokeEndSize },
            u_startOpacity: { value: smokeStartOpacity },
            u_endOpacity: { value: smokeEndOpacity }
        },
        vertexShader: smokeVertexShader,
        fragmentShader: smokeFragmentShader,
        transparent: true,
        depthWrite: false,
        blending: THREE.AdditiveBlending
    });

    // Création systèmes
    const boostSystem = createParticleSystem(particlePoolSize, boostParticleMaterial);
    boostParticles = boostSystem.points; boostParticleGeometry = boostSystem.geometry;
    const driftSystem = createParticleSystem(particlePoolSize, driftParticleMaterial);
    driftParticles = driftSystem.points; driftParticleGeometry = driftSystem.geometry;
    const sparkSystem = createParticleSystem(particlePoolSize, sparkParticleMaterial);
    sparkParticles = sparkSystem.points; sparkParticleGeometry = sparkSystem.geometry;
    // *** Utilisation du ShaderMaterial pour la fumée d'échappement ***
    const smokeSystem = createParticleSystem(particlePoolSize, smokeShaderMaterial);
    smokeParticles = smokeSystem.points; smokeParticleGeometry = smokeSystem.geometry;


    console.log("LOG: Systèmes de particules créés (Boost, Drift, Spark, Smoke Shader)."); // Message mis à jour
}

// --- Mise à jour des Particules ---
const currentParticleVelocity = new THREE.Vector3();
const turbulence = new THREE.Vector3();

export function updateParticles(deltaTime) {
    let needsDriftPosUpdate = false, needsDriftLifetimeUpdate = false;
    let needsSparkPosUpdate = false, needsSparkLifetimeUpdate = false, needsSparkVelUpdate = false;
    let needsBoostPosUpdate = false, needsBoostLifetimeUpdate = false;
    let needsSmokePosUpdate = false, needsSmokeLifetimeUpdate = false, needsSmokeVelUpdate = false;

    // Drift
    if (driftParticles) {
        const positions = driftParticleGeometry.attributes.position.array;
        const lifetimes = driftParticleGeometry.attributes.lifetime.array;
        for (let i = 0; i < particlePoolSize; i++) {
            if (lifetimes[i] > 0) {
                lifetimes[i] -= deltaTime;
                if (lifetimes[i] <= 0) {
                    positions[i * 3 + 1] = 10000; // Hide particle
                    needsDriftPosUpdate = true;
                }
                needsDriftLifetimeUpdate = true;
            }
        }
        if (needsDriftPosUpdate) driftParticleGeometry.attributes.position.needsUpdate = true;
        if (needsDriftLifetimeUpdate) driftParticleGeometry.attributes.lifetime.needsUpdate = true;
    }

    // Spark
    if (sparkParticles) {
        const positions = sparkParticleGeometry.attributes.position.array;
        const lifetimes = sparkParticleGeometry.attributes.lifetime.array;
        const velocities = sparkParticleGeometry.attributes.velocity.array;
        for (let i = 0; i < particlePoolSize; i++) {
            const index3 = i * 3;
            if (lifetimes[i] > 0) {
                lifetimes[i] -= deltaTime;
                if (lifetimes[i] > 0) {
                    positions[index3] += velocities[index3] * deltaTime;
                    positions[index3 + 1] += velocities[index3 + 1] * deltaTime;
                    positions[index3 + 2] += velocities[index3 + 2] * deltaTime;
                    needsSparkPosUpdate = true;
                } else {
                    positions[index3 + 1] = 10000; // Hide particle
                    needsSparkPosUpdate = true;
                }
                needsSparkLifetimeUpdate = true;
            }
        }
        if (needsSparkPosUpdate) sparkParticleGeometry.attributes.position.needsUpdate = true;
        if (needsSparkLifetimeUpdate) sparkParticleGeometry.attributes.lifetime.needsUpdate = true;
    }

    // Boost
    if (boostParticles) {
        const positions = boostParticleGeometry.attributes.position.array;
        const lifetimes = boostParticleGeometry.attributes.lifetime.array;
        for (let i = 0; i < particlePoolSize; i++) {
            if (lifetimes[i] > 0) {
                lifetimes[i] -= deltaTime;
                if (lifetimes[i] <= 0) {
                    positions[i * 3 + 1] = 10000; // Hide particle
                    needsBoostPosUpdate = true;
                }
                needsBoostLifetimeUpdate = true;
            }
        }
        if (needsBoostPosUpdate) boostParticleGeometry.attributes.position.needsUpdate = true;
        if (needsBoostLifetimeUpdate) boostParticleGeometry.attributes.lifetime.needsUpdate = true;
    }

    // *** Smoke (Shader) ***
    if (smokeParticles) {
        const positions = smokeParticleGeometry.attributes.position.array;
        const lifetimes = smokeParticleGeometry.attributes.lifetime.array;
        const velocities = smokeParticleGeometry.attributes.velocity.array;
        const startTimes = smokeParticleGeometry.attributes.a_startTime.array;
        const currentTime = clock.getElapsedTime();

        for (let i = 0; i < particlePoolSize; i++) {
            const index3 = i * 3;
            if (lifetimes[i] > 0) {
                // Check lifetime using the shader's method (elapsed time)
                const elapsed = currentTime - startTimes[i];
                if (elapsed > smokeParticleLifetime) {
                    lifetimes[i] = 0; // Mark as dead
                    positions[index3 + 1] = 10000; // Hide
                    needsSmokePosUpdate = true;
                    needsSmokeLifetimeUpdate = true;
                } else {
                    // Update physics for live particles
                    currentParticleVelocity.fromArray(velocities, index3);
                    currentParticleVelocity.multiplyScalar(1.0 - smokeDamping * deltaTime);
                    currentParticleVelocity.y += smokeRise * deltaTime;
                    turbulence.set((Math.random() - 0.5), (Math.random() - 0.5), (Math.random() - 0.5)).multiplyScalar(smokeTurbulenceScale);
                    currentParticleVelocity.addScaledVector( turbulence, deltaTime );
                    positions[index3 + 0] += currentParticleVelocity.x * deltaTime;
                    positions[index3 + 1] += currentParticleVelocity.y * deltaTime;
                    positions[index3 + 2] += currentParticleVelocity.z * deltaTime;
                    currentParticleVelocity.toArray(velocities, index3);
                    needsSmokePosUpdate = true;
                    needsSmokeVelUpdate = true;
                }
            }
        }
        if (needsSmokePosUpdate) smokeParticleGeometry.attributes.position.needsUpdate = true;
        if (needsSmokeVelUpdate) smokeParticleGeometry.attributes.velocity.needsUpdate = true;
        if (needsSmokeLifetimeUpdate) smokeParticleGeometry.attributes.lifetime.needsUpdate = true;
    }

    // *** Mise à jour de l'uniform temps pour le shader fumée ***
    if (smokeShaderMaterial) {
        smokeShaderMaterial.uniforms.u_time.value = clock.getElapsedTime();
    }
}

// --- Émission Particules ---
const particlePos = new THREE.Vector3();
const particleOffset = new THREE.Vector3();
const particleDirection = new THREE.Vector3();
const particleVelocity = new THREE.Vector3();
// Helpers pour position échappement
const exhaustTipLocalPosLeft = new THREE.Vector3();
const exhaustTipLocalPosRight = new THREE.Vector3();

// Function to emit exhaust smoke particles
export function emitSmokeParticles(kartGroup, count = 2) { // Ajout paramètre count
    if (!smokeParticles || !kartGroup) return;
    // const count = 2; // <<< Supprimé
    const positions = smokeParticleGeometry.attributes.position.array;
    const lifetimes = smokeParticleGeometry.attributes.lifetime.array;
    const velocities = smokeParticleGeometry.attributes.velocity.array;
    const startTimes = smokeParticleGeometry.attributes.a_startTime.array; // Nouvel attribut

    calculateExhaustPositions(kartGroup, kartDimensions); // Pass kartDimensions
    kartGroup.getWorldDirection(kartBackwardDir).negate();
    const currentTime = clock.getElapsedTime();

    for (let i = 0; i < count; i++) {
        currentSmokeParticleIndex = (currentSmokeParticleIndex + 1) % particlePoolSize;
        const index = currentSmokeParticleIndex;
        const index3 = index * 3;
        const basePos = (i % 2 === 0) ? worldPosLeft : worldPosRight;

        // Position
        positions[index3] = basePos.x + (Math.random() - 0.5) * 0.1;
        positions[index3 + 1] = basePos.y + (Math.random() - 0.5) * 0.1;
        positions[index3 + 2] = basePos.z + (Math.random() - 0.5) * 0.1;
        // Durée de vie
        lifetimes[index] = smokeParticleLifetime * (0.5 + Math.random() * 0.5);
        // *** Temps de départ pour le shader ***
        startTimes[index] = currentTime;
        // Vélocité initiale
        baseVel.copy(kartBackwardDir).multiplyScalar(initialSmokeSpeed);
        randomVel.set( (Math.random() - 0.5) * smokeSpread, smokeUpwardBias + (Math.random() - 0.5) * smokeSpread * 0.5, (Math.random() - 0.5) * smokeSpread );
        // *** AJOUT: Ajuster la vélocité pour la fumée de chute (plus dispersée) ***
        if (count > 2) { // Si c'est une émission de chute
             randomVel.multiplyScalar(fallSmokeSpread / smokeSpread); // Augmenter la dispersion
             randomVel.y += initialFallSmokeSpeed * 0.5; // Plus de vitesse vers le haut
             lifetimes[index] = fallSmokeLifetime * (0.8 + Math.random() * 0.4); // Utiliser la durée de vie de chute
             // Positionner autour du point de chute (kartGroup.position) au lieu des échappements
             positions[index3] = kartGroup.position.x + (Math.random() - 0.5) * 1.5;
             positions[index3 + 1] = kartGroup.position.y + (Math.random() - 0.5) * 0.5;
             positions[index3 + 2] = kartGroup.position.z + (Math.random() - 0.5) * 1.5;
        }
        // *** FIN AJOUT ***
        finalVel.addVectors(baseVel, randomVel);
        velocities[index3 + 0] = finalVel.x;
        velocities[index3 + 1] = finalVel.y;
        velocities[index3 + 2] = finalVel.z;
    }
    smokeParticleGeometry.attributes.position.needsUpdate = true;
    smokeParticleGeometry.attributes.lifetime.needsUpdate = true;
    smokeParticleGeometry.attributes.velocity.needsUpdate = true;
    smokeParticleGeometry.attributes.a_startTime.needsUpdate = true; // Important!
}

// Function Boost modified to emit from exhausts
export function emitBoostParticles() {
    if (!boostParticles || !playerKartGroup) return;
    const count = 8;
    const positions = boostParticleGeometry.attributes.position.array;
    const lifetimes = boostParticleGeometry.attributes.lifetime.array;

    calculateExhaustPositions(playerKartGroup, kartDimensions);

    for (let i = 0; i < count; i++) {
        currentBoostParticleIndex = (currentBoostParticleIndex + 1) % particlePoolSize;
        const index = currentBoostParticleIndex;
        const index3 = index * 3;
        const basePos = (i % 2 === 0) ? worldPosLeft : worldPosRight;

        positions[index3] = basePos.x + (Math.random() - 0.5) * 0.2;
        positions[index3 + 1] = basePos.y + (Math.random() - 0.5) * 0.2;
        positions[index3 + 2] = basePos.z + (Math.random() - 0.5) * 0.2;
        lifetimes[index] = boostParticleLifetime * (0.7 + Math.random() * 0.3);
    }
    boostParticleGeometry.attributes.position.needsUpdate = true;
    boostParticleGeometry.attributes.lifetime.needsUpdate = true;
}

// Function Drift unchanged
const wheelOffsetLeft = new THREE.Vector3(-kartDimensions.width * 0.4, -wheelRadius * 0.8, -kartDimensions.depth * 0.4);
const wheelOffsetRight = new THREE.Vector3(kartDimensions.width * 0.4, -wheelRadius * 0.8, -kartDimensions.depth * 0.4);
export function emitDriftParticles() {
    if (!driftParticles || !playerKartGroup) return;
    const count = 4;
    const positions = driftParticleGeometry.attributes.position.array;
    const lifetimes = driftParticleGeometry.attributes.lifetime.array;
    particlePos.copy(playerKartGroup.position).add(wheelOffsetLeft.clone().applyQuaternion(playerKartGroup.quaternion));
    for (let i = 0; i < count / 2; ++i) {
        currentDriftParticleIndex = (currentDriftParticleIndex + 1) % particlePoolSize;
        const index = currentDriftParticleIndex;
        const index3 = index * 3;
        positions[index3] = particlePos.x + (Math.random() - 0.5) * 0.3;
        positions[index3 + 1] = particlePos.y + (Math.random() - 0.5) * 0.1;
        positions[index3 + 2] = particlePos.z + (Math.random() - 0.5) * 0.3;
        lifetimes[index] = driftParticleLifetime;
    }
    particlePos.copy(playerKartGroup.position).add(wheelOffsetRight.clone().applyQuaternion(playerKartGroup.quaternion));
    for (let i = 0; i < count / 2; ++i) {
        currentDriftParticleIndex = (currentDriftParticleIndex + 1) % particlePoolSize;
        const index = currentDriftParticleIndex;
        const index3 = index * 3;
        positions[index3] = particlePos.x + (Math.random() - 0.5) * 0.3;
        positions[index3 + 1] = particlePos.y + (Math.random() - 0.5) * 0.1;
        positions[index3 + 2] = particlePos.z + (Math.random() - 0.5) * 0.3;
        lifetimes[index] = driftParticleLifetime;
    }
    driftParticleGeometry.attributes.position.needsUpdate = true;
    driftParticleGeometry.attributes.lifetime.needsUpdate = true;
}
// Function Spark unchanged
export function emitSparkParticles(collisionPoint) {
    if (!sparkParticles) return;
    const count = 15;
    const positions = sparkParticleGeometry.attributes.position.array;
    const lifetimes = sparkParticleGeometry.attributes.lifetime.array;
    const velocities = sparkParticleGeometry.attributes.velocity.array;
    for (let i = 0; i < count; i++) {
        currentSparkParticleIndex = (currentSparkParticleIndex + 1) % particlePoolSize;
        const index = currentSparkParticleIndex;
        const index3 = index * 3;
        positions[index3] = collisionPoint.x;
        positions[index3 + 1] = collisionPoint.y;
        positions[index3 + 2] = collisionPoint.z;
        particleVelocity.set(Math.random() - 0.5, Math.random() - 0.5, Math.random() - 0.5).normalize().multiplyScalar(sparkSpeed * (0.5 + Math.random() * 0.5));
        velocities[index3] = particleVelocity.x;
        velocities[index3 + 1] = particleVelocity.y;
        velocities[index3 + 2] = particleVelocity.z;
        lifetimes[index] = sparkParticleLifetime;
    }
    sparkParticleGeometry.attributes.position.needsUpdate = true;
    sparkParticleGeometry.attributes.lifetime.needsUpdate = true;
    sparkParticleGeometry.attributes.velocity.needsUpdate = true;
}
