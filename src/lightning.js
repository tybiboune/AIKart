import * as THREE from 'three';
import { createSoftParticleTexture } from './textures.js';

// Lightning bolts: a jagged, branching channel from the clouds to the ground, glowing (bloom) for a
// fraction of a second, with a burst of light in the cloud it comes from.
// Colours are far above 1 on purpose (HDR): the bloom pass turns them into a glow.

let group = null;
let boltMaterial = null, glowMaterial = null, cloudGlow = null;
let life = 0;
const LIFETIME = 0.6;

export function initLightning(scene) {
    group = new THREE.Group();
    group.name = 'Lightning';
    group.visible = false;
    scene.add(group);
    // Over-bright colour (not tone mapped) so the bloom pass makes it glow
    // Very over-bright: storms lower the exposure a lot, and the bolt must still read white-hot and bloom
    boltMaterial = new THREE.MeshBasicMaterial({ color: new THREE.Color(28, 30, 42), transparent: true, fog: false });
    glowMaterial = new THREE.MeshBasicMaterial({ color: new THREE.Color(3.5, 4, 7), transparent: true, opacity: 0.35, blending: THREE.AdditiveBlending, depthWrite: false, fog: false });
    cloudGlow = new THREE.Sprite(new THREE.SpriteMaterial({ map: createSoftParticleTexture(), color: new THREE.Color(3, 3.3, 4.5), transparent: true, blending: THREE.AdditiveBlending, depthWrite: false, fog: false }));
    cloudGlow.scale.set(45, 22, 1);
    scene.add(cloudGlow);
    cloudGlow.visible = false;
}

// Midpoint displacement: a jagged path between two points
function jaggedPath(start, end, roughness, depth) {
    let points = [start.clone(), end.clone()];
    for (let level = 0; level < depth; level++) {
        const next = [points[0]];
        for (let i = 0; i < points.length - 1; i++) {
            const a = points[i], b = points[i + 1];
            const mid = a.clone().lerp(b, 0.4 + Math.random() * 0.2);
            const length = a.distanceTo(b);
            mid.x += (Math.random() - 0.5) * length * roughness;
            mid.z += (Math.random() - 0.5) * length * roughness;
            mid.y += (Math.random() - 0.5) * length * roughness * 0.3;
            next.push(mid, b);
        }
        points = next;
    }
    return points;
}

function addChannel(points, radius) {
    const path = new THREE.CurvePath();
    for (let i = 0; i < points.length - 1; i++) path.add(new THREE.LineCurve3(points[i], points[i + 1]));
    const core = new THREE.Mesh(new THREE.TubeGeometry(path, points.length * 2, radius, 5, false), boltMaterial);
    const glow = new THREE.Mesh(new THREE.TubeGeometry(path, points.length * 2, radius * 6, 6, false), glowMaterial);
    group.add(core, glow);
}

function clearBolt() {
    group.children.slice().forEach(child => { group.remove(child); child.geometry.dispose(); });
}

/**
 * New strike somewhere in front of the camera. groundHeightAt(x, z) gives the impact height.
 */
export function strikeLightning(camera, groundHeightAt) {
    if (!group) return;
    clearBolt();
    const forward = new THREE.Vector3();
    camera.getWorldDirection(forward);
    forward.y = 0;
    forward.normalize();
    const side = new THREE.Vector3(-forward.z, 0, forward.x);
    const distance = 170 + Math.random() * 150;
    const ground = camera.position.clone().addScaledVector(forward, distance).addScaledVector(side, (Math.random() - 0.5) * distance * 0.6);
    ground.y = groundHeightAt(ground.x, ground.z);
    const top = ground.clone().add(new THREE.Vector3((Math.random() - 0.5) * 60, 0, (Math.random() - 0.5) * 60));
    top.y = camera.position.y + 75 + Math.random() * 30; // low enough that the whole bolt fits in the view

    const main = jaggedPath(top, ground, 0.55, 5);
    addChannel(main, 1.5);
    // Branches splitting off the upper part of the main channel
    const branches = 2 + Math.floor(Math.random() * 4);
    for (let b = 0; b < branches; b++) {
        const from = main[Math.floor(Math.random() * main.length * 0.6)];
        const to = from.clone().add(new THREE.Vector3((Math.random() - 0.5) * 70, -(20 + Math.random() * 45), (Math.random() - 0.5) * 70));
        addChannel(jaggedPath(from, to, 0.6, 3), 0.7);
    }
    cloudGlow.position.copy(top).add(new THREE.Vector3(0, 8, 0));
    life = LIFETIME;
    group.visible = true;
    cloudGlow.visible = true; // small, dim glow where the bolt leaves the cloud
}

// Full brightness for a moment, then a flickering fade (independent of the screen flash, which is shorter)
export function updateLightning(deltaTime) {
    if (!group || life <= 0) return;
    life -= deltaTime;
    const age = 1 - Math.max(0, life) / LIFETIME;
    const intensity = (age < 0.35 ? 1 : 1 - (age - 0.35) / 0.65) * (0.65 + Math.random() * 0.35);
    boltMaterial.opacity = intensity;
    glowMaterial.opacity = 0.45 * intensity;
    cloudGlow.material.opacity = 0.25 * intensity;
    if (life <= 0) {
        group.visible = false;
        cloudGlow.visible = false;
        clearBolt();
    }
}
