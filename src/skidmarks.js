import * as THREE from 'three';

// Tyre marks left on the road when a kart drifts or brakes hard.
// One ring buffer of quads (oldest marks are recycled), drawn in a single call.

const MAX_SEGMENTS = 4000;
const MARK_WIDTH = 0.32;
const MIN_STEP = 0.35; // metres between two mark segments
const HEIGHT = 0.025;  // just above the asphalt

let mesh = null;
let positions = null;
let alphas = null;
let next = 0;

const rearWheels = [new THREE.Vector3(0.86, 0, -0.95), new THREE.Vector3(-0.86, 0, -0.95)];
const contact = new THREE.Vector3();
const direction = new THREE.Vector3();
const side = new THREE.Vector3();
const up = new THREE.Vector3(0, 1, 0);

export function initSkidMarks(scene) {
    positions = new Float32Array(MAX_SEGMENTS * 4 * 3);
    alphas = new Float32Array(MAX_SEGMENTS * 4);
    const indices = new Uint32Array(MAX_SEGMENTS * 6);
    for (let i = 0; i < MAX_SEGMENTS; i++) {
        const v = i * 4;
        indices.set([v, v + 1, v + 2, v + 2, v + 1, v + 3], i * 6);
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3).setUsage(THREE.DynamicDrawUsage));
    geometry.setAttribute('alpha', new THREE.BufferAttribute(alphas, 1).setUsage(THREE.DynamicDrawUsage));
    geometry.setIndex(new THREE.BufferAttribute(indices, 1));

    const material = new THREE.MeshBasicMaterial({
        color: 0x111111, transparent: true, depthWrite: false,
        polygonOffset: true, polygonOffsetFactor: -6, polygonOffsetUnits: -6, side: THREE.DoubleSide,
    });
    // Per-vertex opacity (fades the start and end of each mark, and its strength)
    material.onBeforeCompile = shader => {
        shader.vertexShader = 'attribute float alpha;\nvarying float vMarkAlpha;\n' +
            shader.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\n vMarkAlpha = alpha;');
        shader.fragmentShader = 'varying float vMarkAlpha;\n' +
            shader.fragmentShader.replace('#include <opaque_fragment>', '#include <opaque_fragment>\n gl_FragColor.a *= vMarkAlpha;');
    };
    mesh = new THREE.Mesh(geometry, material);
    mesh.frustumCulled = false;
    mesh.renderOrder = 1;
    mesh.name = 'SkidMarks';
    scene.add(mesh);
}

export function clearSkidMarks() {
    if (!mesh) return;
    positions.fill(0);
    alphas.fill(0);
    next = 0;
    mesh.geometry.attributes.position.needsUpdate = true;
    mesh.geometry.attributes.alpha.needsUpdate = true;
}

function addSegment(from, to, strengthFrom, strengthTo) {
    direction.subVectors(to, from);
    direction.y = 0;
    if (direction.lengthSq() < 1e-6) return;
    side.crossVectors(direction, up).normalize().multiplyScalar(MARK_WIDTH / 2);
    const p = next * 12;
    positions[p] = from.x + side.x; positions[p + 1] = from.y + HEIGHT; positions[p + 2] = from.z + side.z;
    positions[p + 3] = from.x - side.x; positions[p + 4] = from.y + HEIGHT; positions[p + 5] = from.z - side.z;
    positions[p + 6] = to.x + side.x; positions[p + 7] = to.y + HEIGHT; positions[p + 8] = to.z + side.z;
    positions[p + 9] = to.x - side.x; positions[p + 10] = to.y + HEIGHT; positions[p + 11] = to.z - side.z;
    const a = next * 4;
    alphas[a] = alphas[a + 1] = strengthFrom;
    alphas[a + 2] = alphas[a + 3] = strengthTo;
    next = (next + 1) % MAX_SEGMENTS;
    mesh.geometry.attributes.position.needsUpdate = true;
    mesh.geometry.attributes.alpha.needsUpdate = true;
}

/**
 * Call every frame for each kart. intensity 0 = rolling normally, up to 1 = full skid.
 * groundY: height of the road surface under the kart (defaults to the kart origin).
 */
export function updateKartSkid(kartGroup, intensity, groundY = null) {
    if (!mesh || !kartGroup) return;
    const state = kartGroup.userData.skid || (kartGroup.userData.skid = { last: [null, null], strength: [0, 0] });
    kartGroup.updateMatrixWorld();
    rearWheels.forEach((wheel, i) => {
        if (intensity <= 0.05) { state.last[i] = null; return; }
        contact.copy(wheel).applyMatrix4(kartGroup.matrixWorld);
        if (groundY !== null) contact.y = groundY;
        const strength = Math.min(0.75, 0.25 + intensity * 0.55);
        const last = state.last[i];
        if (!last) {
            state.last[i] = contact.clone();
            state.strength[i] = 0; // marks fade in at their start
            return;
        }
        if (last.distanceToSquared(contact) < MIN_STEP * MIN_STEP) return;
        if (last.distanceToSquared(contact) > 9) { last.copy(contact); return; } // teleported (respawn)
        addSegment(last, contact, state.strength[i], strength);
        state.strength[i] = strength;
        last.copy(contact);
    });
}
