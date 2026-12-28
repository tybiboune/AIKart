// Background life: what moves around the track besides the karts.
// - smoke from the chimneys (leaning with the wind, thicker in the cold and at night)
// - spectators in stands by the start line, flags flapping, marshals waving at the sharpest bends
// - cows and sheep grazing, small flocks of birds on the ground that take off when a kart passes
// - a railway with a train, a country road with cars, boats on the water
// - hot-air balloons on calm days, butterflies in the sun, fireflies at night, leaves falling from the trees
// - windows lighting up and going out at night, a flickering street lamp, fireworks for a win
// - wind turbines on the hills, a windmill near the village
// Everything is instanced or merged: a few dozen draw calls in all. The wind blows towards +x (as on the water).
import * as THREE from 'three';
import { scene } from './game.js';
import { trackCurve, widthAt, shoulderAt, trackLiftOffset, closestTrackPointXZ, getGroundHeightAt, getStreetLamps, decorGroup } from './track.js';
import { TERRAIN_SIZE, WATER_LEVEL } from './terrain.js';
import { sceneryObjects } from './scenery.js';
import { weather } from './weather.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

const WIND = new THREE.Vector3(1, 0, 0);
let lifeGroup = null;
let life = null; // everything built for the current level
const time = { value: 0 };

// --- Small helpers ---
const rand = (a, b) => a + Math.random() * (b - a);
const pick = list => list[Math.floor(Math.random() * list.length)];
const matrix = new THREE.Matrix4();
const quaternion = new THREE.Quaternion();
const euler = new THREE.Euler();
const position = new THREE.Vector3();
const scale = new THREE.Vector3(1, 1, 1);
const upAxis = new THREE.Vector3(0, 1, 0);
function place(mesh, index, x, y, z, yaw = 0, pitch = 0, roll = 0, s = 1) {
    euler.set(pitch, yaw, roll, 'YXZ');
    matrix.compose(position.set(x, y, z), quaternion.setFromEuler(euler), scale.set(s, s, s));
    mesh.setMatrixAt(index, matrix);
}
function instanced(geometry, material, count, castShadow = false) {
    const mesh = new THREE.InstancedMesh(geometry, material, Math.max(1, count));
    mesh.count = count;
    mesh.castShadow = castShadow;
    mesh.frustumCulled = false;
    mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
    lifeGroup.add(mesh);
    return mesh;
}
// Geometry from parts: [geometry, x, y, z, rx, ry, rz, colorHex?] merged into one (vertex colours when given)
function compose(parts, withColor = false) {
    return mergeGeometries(parts.map(([geometry, x = 0, y = 0, z = 0, rx = 0, ry = 0, rz = 0, color = 0xffffff]) => {
        const g = (geometry.index ? geometry.toNonIndexed() : geometry.clone());
        g.applyMatrix4(new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz)), new THREE.Vector3(1, 1, 1)));
        if (g.attributes.uv) g.deleteAttribute('uv');
        if (withColor) {
            const c = new THREE.Color(color);
            const colors = new Float32Array(g.attributes.position.count * 3);
            for (let i = 0; i < colors.length; i += 3) { colors[i] = c.r; colors[i + 1] = c.g; colors[i + 2] = c.b; }
            g.setAttribute('color', new THREE.BufferAttribute(colors, 3));
        }
        return g;
    }));
}
const lambert = (color, extra = {}) => new THREE.MeshLambertMaterial({ color, ...extra });

// Distance from the road edge (metres, < 0 on the road), and other placement tests
function roadClearance(x, z, reach = 60) {
    const closest = closestTrackPointXZ(x, z, reach);
    if (!isFinite(closest.distance)) return reach;
    return closest.distance - widthAt(closest.t) / 2 - shoulderAt(closest.t);
}
function insideTerrain(x, z, margin = 30) {
    const half = TERRAIN_SIZE / 2 - margin;
    return Math.abs(x) < half && Math.abs(z) < half;
}
function nearBuildings(x, z, margin, townBlocks) {
    for (const o of sceneryObjects) {
        if (!o.mesh.userData.house) continue;
        if (Math.hypot(o.mesh.position.x - x, o.mesh.position.z - z) < o.radius + margin) return true;
    }
    for (const b of townBlocks) if (Math.hypot(b.x - x, b.z - z) < b.radius + margin) return true;
    return false;
}
function slopeAt(x, z) {
    const h = getGroundHeightAt(x, z);
    return Math.max(Math.abs(getGroundHeightAt(x + 2, z) - h), Math.abs(getGroundHeightAt(x, z + 2) - h)) / 2;
}
const dryLand = (x, z, depth = 0.6) => getGroundHeightAt(x, z) > WATER_LEVEL + depth;

// Soft round sprite for smoke, fireflies, fireworks
let roundSprite = null;
function getRoundSprite() {
    if (roundSprite) return roundSprite;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 64;
    const ctx = canvas.getContext('2d');
    const g = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
    g.addColorStop(0, 'rgba(255,255,255,1)');
    g.addColorStop(0.4, 'rgba(255,255,255,0.55)');
    g.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 64, 64);
    roundSprite = new THREE.CanvasTexture(canvas);
    return roundSprite;
}

// Particle points with a colour, size and opacity per point (CPU-updated; one draw call)
function createPointCloud(count, { additive = false, sizeScale = 700, maxSize = 256 } = {}) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(count * 3).fill(0), 3));
    geometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    geometry.setAttribute('size', new THREE.BufferAttribute(new Float32Array(count), 1));
    geometry.setAttribute('alpha', new THREE.BufferAttribute(new Float32Array(count), 1));
    const material = new THREE.ShaderMaterial({
        uniforms: { map: { value: getRoundSprite() }, sizeScale: { value: sizeScale }, maxSize: { value: maxSize } },
        vertexShader: `
            attribute vec3 color; attribute float size; attribute float alpha;
            varying vec3 vColor; varying float vAlpha;
            uniform float sizeScale; uniform float maxSize;
            void main() {
                vColor = color; vAlpha = alpha;
                vec4 mv = modelViewMatrix * vec4(position, 1.0);
                gl_PointSize = alpha > 0.0 ? clamp(size * sizeScale / -mv.z, 1.5, maxSize) : 0.0;
                gl_Position = projectionMatrix * mv;
            }`,
        fragmentShader: `
            uniform sampler2D map; varying vec3 vColor; varying float vAlpha;
            void main() {
                float a = texture2D(map, gl_PointCoord).a * vAlpha;
                if (a < 0.01) discard;
                gl_FragColor = vec4(vColor, a);
                #include <colorspace_fragment>
            }`,
        transparent: true,
        depthWrite: false,
        blending: additive ? THREE.AdditiveBlending : THREE.NormalBlending,
    });
    const points = new THREE.Points(geometry, material);
    points.frustumCulled = false;
    lifeGroup.add(points);
    const cloud = { points, geometry, count, next: 0,
        pos: geometry.attributes.position.array, col: geometry.attributes.color.array,
        size: geometry.attributes.size.array, alpha: geometry.attributes.alpha.array,
        vel: new Float32Array(count * 3), age: new Float32Array(count).fill(1e9), life: new Float32Array(count).fill(1) };
    return cloud;
}
function cloudDirty(cloud) {
    const a = cloud.geometry.attributes;
    a.position.needsUpdate = a.color.needsUpdate = a.size.needsUpdate = a.alpha.needsUpdate = true;
}

// ======================================================================================================
// Build
// ======================================================================================================
/** Builds the background life of the level; returns areas where the dense decor must be cleared */
export function buildLife({ townBlocks = [], fields = [] } = {}) {
    clearLife();
    if (!trackCurve) return [];
    lifeGroup = new THREE.Group();
    lifeGroup.name = 'BackgroundLife';
    scene.add(lifeGroup);
    life = { areas: [] };
    const steps = [
        () => buildSmoke(),
        () => buildCrowd(),
        () => buildAnimals(fields, townBlocks),
        () => buildGroundBirds(townBlocks),
        () => buildCorridors(townBlocks),
        () => buildBoats(),
        () => buildBalloons(),
        () => buildSmallLife(),
        () => buildNightDetails(),
        () => buildTurbines(townBlocks),
        () => buildFireworks(),
    ];
    // One failing part must not stop the level from loading
    steps.forEach(step => { try { step(); } catch (error) { console.warn('Background life:', error); } });
    return life.areas;
}

// What was built for this level (for checks from the console)
export function describeLife() {
    if (!life) return null;
    return {
        houses: life.houses ? life.houses.length : 0,
        people: life.people ? life.people.length : 0,
        marshals: life.marshals ? life.marshals.length : 0,
        animals: life.animals ? life.animals.length : 0,
        birdFlocks: life.flocks ? life.flocks.length : 0,
        railway: life.train ? Math.round(life.train.path.total) + ' m' : 'none',
        road: life.road ? Math.round(life.road.path.total) + ' m' : 'none',
        boats: life.boats ? life.boats.boats.length : 0,
        balloons: life.balloons ? life.balloons.length : 0,
        leafyTrees: life.leafyTrees ? life.leafyTrees.length : 0,
        flickerLamp: !!life.flickerLamp,
        turbines: life.turbines ? life.turbines.list.length : 0,
        windmill: !!life.windmill,
        // Where to look (x, y, z)
        spots: {
            fans: life.people && life.people[0] ? [life.people[0].x, life.people[0].y, life.people[0].z] : null,
            marshal: life.marshals && life.marshals[0] ? [life.marshals[0].x, life.marshals[0].top, life.marshals[0].z] : null,
            animals: life.animals && life.animals[0] ? [life.animals[0].x, getGroundHeightAt(life.animals[0].x, life.animals[0].z), life.animals[0].z] : null,
            birds: life.flocks && life.flocks[0] ? [life.flocks[0].x, getGroundHeightAt(life.flocks[0].x, life.flocks[0].z), life.flocks[0].z] : null,
            train: life.train ? (() => { const p = samplePath(life.train.path, THREE.MathUtils.clamp(life.train.s, 0, life.train.path.total), new THREE.Vector3()); return [p.x, p.y, p.z]; })() : null,
            road: life.road ? (() => { const p = samplePath(life.road.path, life.road.vehicles[0].s, new THREE.Vector3()); return [p.x, p.y, p.z]; })() : null,
            boat: life.boats ? [life.boats.boats[0].x, WATER_LEVEL, life.boats.boats[0].z] : null,
            balloon: life.balloons && life.balloons[0] ? life.balloons[0].group.position.toArray() : null,
            turbine: life.turbines ? [life.turbines.list[0].x, life.turbines.list[0].y, life.turbines.list[0].z] : null,
            windmill: life.windmill ? life.windmill.sails.parent.position.toArray() : null,
            house: life.houses && life.houses[0] ? life.houses[0].object.position.toArray() : null,
        },
    };
}

export function clearLife() {
    if (lifeGroup) {
        scene.remove(lifeGroup);
        lifeGroup.traverse(object => {
            if (object.geometry) object.geometry.dispose();
            if (object.material) (Array.isArray(object.material) ? object.material : [object.material]).forEach(m => m.dispose());
        });
    }
    if (life && life.flickerLamp) {
        const { heads, index, matrix: original } = life.flickerLamp;
        heads.setMatrixAt(index, original);
        heads.instanceMatrix.needsUpdate = true;
    }
    lifeGroup = null;
    life = null;
}

// --- Chimney smoke ---
function buildSmoke() {
    const houses = sceneryObjects.filter(o => o.mesh.userData.house);
    life.houses = houses.map(o => ({ object: o.mesh, data: o.mesh.userData.house, timer: Math.random(), lit: o.mesh.userData.house.glass && o.mesh.userData.house.glass.material === o.mesh.userData.house.litMaterial }));
    if (!houses.length) return;
    life.smoke = createPointCloud(Math.min(2400, houses.length * 45));
}

// --- Spectators, flags, marshals ---
const personParts = {
    body: () => compose([[new THREE.CylinderGeometry(0.2, 0.24, 0.75, 7), 0, 1.05], [new THREE.BoxGeometry(0.36, 0.7, 0.2), 0, 0.35]]),
    head: () => new THREE.SphereGeometry(0.14, 8, 6).translate(0, 1.6, 0),
    arm: () => new THREE.BoxGeometry(0.09, 0.62, 0.09).translate(0, -0.28, 0), // hangs from the shoulder
};
function buildCrowd() {
    const length = trackCurve.getLength();
    const people = []; // { x, y, z, yaw, kind: 'fan' | 'marshal', ... }
    const stands = [];
    // Two stands along the start straight, one on each side, set back from the road edge
    const t0 = 0.0;
    const centre = trackCurve.getPointAt(t0), tangent = trackCurve.getTangentAt(t0).setY(0).normalize();
    const side = new THREE.Vector3().crossVectors(upAxis, tangent).normalize();
    const roadTop = centre.y + trackLiftOffset;
    const yaw = Math.atan2(tangent.x, tangent.z);
    [-1, 1].forEach(s => {
        const offset = widthAt(t0) / 2 + shoulderAt(t0) + 3.2;
        const cx = centre.x + side.x * offset * s - tangent.x * 6, cz = centre.z + side.z * offset * s - tangent.z * 6;
        if (!insideTerrain(cx, cz, 10)) return;
        // Check the stand doesn't land on the road somewhere else
        if (roadClearance(cx, cz, 30) < 2.5) return;
        stands.push({ x: cx, z: cz, s, yaw });
        life.areas.push({ x: cx, z: cz, radius: 14 });
    });
    if (stands.length) {
        const tierParts = [], roofParts = [];
        stands.forEach(({ x, z, s, yaw: standYaw }) => {
            const ground = Math.min(getGroundHeightAt(x, z), roadTop) - 1.5;
            const facing = standYaw + (s > 0 ? -Math.PI / 2 : Math.PI / 2); // seats face the road
            const fx = Math.sin(facing), fz = Math.cos(facing); // towards the road
            for (let row = 0; row < 3; row++) {
                const top = roadTop + 0.4 + row * 0.7;
                const depthOffset = (1 - row) * 1.1; // front row closest to the road
                const px = x + fx * depthOffset, pz = z + fz * depthOffset;
                const h = top - ground;
                tierParts.push([new THREE.BoxGeometry(22, h, 1.1), px, ground + h / 2, pz, 0, facing, 0]);
                for (let k = 0; k < 18; k++) {
                    const along = -10 + k * (20 / 17) + rand(-0.2, 0.2);
                    const ax = Math.cos(facing), az = -Math.sin(facing); // along the stand
                    if (Math.random() < 0.15) continue;
                    people.push({ x: px + ax * along, y: top, z: pz + az * along, yaw: facing, kind: 'fan', phase: Math.random() * 10, excite: 0 });
                }
            }
            // Roof on posts
            const back = { x: x - fx * 1.6, z: z - fz * 1.6 };
            roofParts.push([new THREE.BoxGeometry(23, 0.2, 4.4), x, roadTop + 4.6, z, 0, facing, 0]);
            [-11, 11].forEach(a => {
                const ax = Math.cos(facing) * a, az = -Math.sin(facing) * a;
                roofParts.push([new THREE.CylinderGeometry(0.12, 0.12, roadTop + 4.6 - ground, 6), back.x + ax, (roadTop + 4.6 + ground) / 2, back.z + az]);
            });
        });
        const tiers = new THREE.Mesh(compose(tierParts), lambert(0x9aa0a8));
        tiers.receiveShadow = tiers.castShadow = true;
        const roof = new THREE.Mesh(compose(roofParts), lambert(0xd8342c));
        roof.castShadow = true;
        lifeGroup.add(tiers, roof);
        // Flags along the roof edge
        const flagSpots = [];
        stands.forEach(({ x, z }) => {
            for (let k = -2; k <= 2; k++) flagSpots.push({ x: x + tangent.x * k * 5, y: roadTop + 4.7, z: z + tangent.z * k * 5 });
        });
        buildFlags(flagSpots);
    }

    // Marshals at the three sharpest bends, on a little post on the outside of the bend
    const bends = [];
    const n = 240;
    for (let i = 0; i < n; i++) {
        const t = i / n;
        const a = trackCurve.getTangentAt(t).setY(0).normalize(), b = trackCurve.getTangentAt((t + 6 / length) % 1).setY(0).normalize();
        const left = new THREE.Vector3().crossVectors(upAxis, a).normalize();
        const turn = a.angleTo(b) * (b.dot(left) > 0 ? 1 : -1); // > 0: the road bends to the left
        bends.push({ t, turn });
    }
    bends.sort((p, q) => Math.abs(q.turn) - Math.abs(p.turn));
    const chosen = [];
    for (const bend of bends) {
        if (chosen.length >= 3 || Math.abs(bend.turn) < 0.12) break;
        if (chosen.some(c => Math.abs(c.t - bend.t) < 0.08 || Math.abs(c.t - bend.t) > 0.92)) continue;
        chosen.push(bend);
    }
    const postParts = [];
    life.marshals = [];
    chosen.forEach(bend => {
        const p = trackCurve.getPointAt(bend.t), tan = trackCurve.getTangentAt(bend.t).setY(0).normalize();
        const left = new THREE.Vector3().crossVectors(upAxis, tan).normalize();
        // Outside of the bend: away from the side the road turns to
        const outward = bend.turn > 0 ? -1 : 1;
        const offset = widthAt(bend.t) / 2 + shoulderAt(bend.t) + 1.3;
        const x = p.x + left.x * offset * outward, z = p.z + left.z * offset * outward;
        if (roadClearance(x, z, 20) < 0.8 || !insideTerrain(x, z, 5)) return;
        const top = p.y + trackLiftOffset + 0.2;
        const ground = Math.min(getGroundHeightAt(x, z), top) - 0.5;
        postParts.push([new THREE.BoxGeometry(1.4, top - ground, 1.4), x, (top + ground) / 2, z]);
        const facing = Math.atan2(-left.x * outward, -left.z * outward); // looking at the road
        const index = people.length;
        people.push({ x, y: top, z, yaw: facing, kind: 'marshal', phase: Math.random() * 10, excite: 0, t: bend.t });
        life.marshals.push({ index, t: bend.t, x, z, top });
        life.areas.push({ x, z, radius: 3 });
    });
    if (postParts.length) {
        const posts = new THREE.Mesh(compose(postParts), lambert(0xe8e8e8));
        posts.castShadow = true;
        lifeGroup.add(posts);
        // Marshal flags (yellow), held in the right hand
        const flagGeometry = new THREE.PlaneGeometry(0.75, 0.5, 6, 1).translate(0.375, 0, 0);
        const flagMaterial = new THREE.MeshLambertMaterial({ color: 0xffd21f, side: THREE.DoubleSide });
        life.marshalFlags = instanced(flagGeometry, flagMaterial, life.marshals.length);
        const stickGeometry = new THREE.CylinderGeometry(0.02, 0.02, 0.9, 4).translate(0, 0.45, 0);
        life.marshalSticks = instanced(stickGeometry, lambert(0x333333), life.marshals.length);
    }

    if (!people.length) return;
    const shirts = [0xd8342c, 0x2f6fd6, 0xf2c230, 0x2e9e5b, 0xffffff, 0x8e44ad, 0xff8a1f, 0x1f2a3a];
    const skins = [0xf1c8a5, 0xd9a47a, 0xa86d46, 0x6b4630, 0xf6d5bb];
    const material = new THREE.MeshLambertMaterial({ color: 0xffffff });
    life.people = people;
    life.bodies = instanced(personParts.body(), material, people.length, true);
    life.heads = instanced(personParts.head(), material.clone(), people.length);
    life.armsL = instanced(personParts.arm(), material.clone(), people.length);
    life.armsR = instanced(personParts.arm(), material.clone(), people.length);
    const color = new THREE.Color();
    people.forEach((person, i) => {
        const shirt = person.kind === 'marshal' ? 0xff6a00 : pick(shirts);
        life.bodies.setColorAt(i, color.setHex(shirt));
        life.armsL.setColorAt(i, color.setHex(shirt));
        life.armsR.setColorAt(i, color.setHex(shirt));
        life.heads.setColorAt(i, color.setHex(pick(skins)));
    });
}

// Flags: cloth flapping in the wind (vertex shader), on poles
function buildFlags(spots) {
    if (!spots.length) return;
    const poleGeometry = new THREE.CylinderGeometry(0.04, 0.05, 2.6, 5).translate(0, 1.3, 0);
    const poles = instanced(poleGeometry, lambert(0xdddddd), spots.length);
    const clothGeometry = new THREE.PlaneGeometry(1.4, 0.9, 10, 3).translate(0.7, 2.1, 0);
    const clothMaterial = new THREE.MeshLambertMaterial({ color: 0xffffff, side: THREE.DoubleSide });
    clothMaterial.onBeforeCompile = shader => {
        shader.uniforms.flagTime = time;
        shader.vertexShader = 'uniform float flagTime;\n' + shader.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>
            {
                float along = max(transformed.x, 0.0) / 1.4;
                float phase = instanceMatrix[3].x * 0.7 + instanceMatrix[3].z * 0.3;
                transformed.z += sin(along * 5.0 - flagTime * 7.0 + phase) * 0.22 * along;
                transformed.y += sin(along * 3.0 - flagTime * 5.0 + phase) * 0.05 * along;
            }`);
    };
    const cloths = instanced(clothGeometry, clothMaterial, spots.length);
    const colors = [0xd8342c, 0xffffff, 0x2f6fd6, 0xf2c230, 0x111111];
    const color = new THREE.Color();
    spots.forEach((spot, i) => {
        place(poles, i, spot.x, spot.y, spot.z);
        // Cloth streams downwind (+x)
        place(cloths, i, spot.x, spot.y, spot.z, 0);
        cloths.setColorAt(i, color.setHex(colors[i % colors.length]));
    });
}

// --- Animals: cows and sheep grazing; birds on the ground ---
function buildAnimals(fields, townBlocks) {
    const herds = [];
    const tryHerd = (x, z) => {
        if (!insideTerrain(x, z, 40) || !dryLand(x, z, 1) || slopeAt(x, z) > 0.25) return false;
        const clear = roadClearance(x, z, 140);
        if (clear < 12 || clear > 80) return false;
        if (nearBuildings(x, z, 10, townBlocks)) return false;
        if (herds.some(h => Math.hypot(h.x - x, h.z - z) < 35)) return false;
        herds.push({ x, z, kind: Math.random() < 0.55 ? 'cow' : 'sheep' });
        return true;
    };
    fields.forEach(field => { if (herds.length < 8 && Math.random() < 0.5) { const [a, , c] = field.corners; tryHerd((a[0] + c[0]) / 2, (a[1] + c[1]) / 2); } });
    for (let attempt = 0; attempt < 600 && herds.length < 8; attempt++) {
        const t = Math.random(), p = trackCurve.getPointAt(t), tan = trackCurve.getTangentAt(t).setY(0).normalize();
        const s = Math.random() < 0.5 ? -1 : 1, d = rand(16, 55);
        tryHerd(p.x - tan.z * d * s, p.z + tan.x * d * s);
    }
    const animals = [];
    herds.forEach(herd => {
        const count = herd.kind === 'cow' ? 3 + Math.floor(Math.random() * 4) : 5 + Math.floor(Math.random() * 6);
        for (let k = 0; k < count; k++) {
            const x = herd.x + rand(-9, 9), z = herd.z + rand(-9, 9);
            if (!dryLand(x, z, 1)) continue;
            animals.push({ kind: herd.kind, x, z, yaw: rand(0, Math.PI * 2), home: herd, target: null, wait: rand(0, 6), graze: Math.random(), speed: herd.kind === 'cow' ? 0.5 : 0.7 });
        }
        life.areas.push({ x: herd.x, z: herd.z, radius: 14 });
    });
    if (!animals.length) return;
    life.animals = animals;
    const legs = (w, d, h, color) => [[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([sx, sz]) => [new THREE.BoxGeometry(0.16, h, 0.16), sx * w, h / 2, sz * d, 0, 0, 0, color]);
    const cowBody = compose([[new THREE.BoxGeometry(0.9, 0.8, 1.9), 0, 1.2, 0, 0, 0, 0, 0xffffff], [new THREE.BoxGeometry(0.92, 0.35, 0.6), 0, 1.35, 0.3, 0, 0, 0, 0x222222], ...legs(0.32, 0.72, 0.85, 0xeeeeee)], true);
    const cowHead = compose([[new THREE.BoxGeometry(0.45, 0.45, 0.6), 0, 0, 0.3, 0, 0, 0, 0xffffff], [new THREE.BoxGeometry(0.5, 0.08, 0.08), 0, 0.22, 0.05, 0, 0, 0, 0xd8d0b0]], true);
    const sheepBody = compose([[new THREE.BoxGeometry(0.75, 0.65, 1.05), 0, 0.8, 0, 0, 0, 0, 0xffffff], ...legs(0.24, 0.38, 0.5, 0x2a2a2a)], true);
    const sheepHead = compose([[new THREE.BoxGeometry(0.3, 0.32, 0.42), 0, 0, 0.2, 0, 0, 0, 0x2a2a2a]], true);
    const material = new THREE.MeshLambertMaterial({ vertexColors: true });
    const cows = animals.filter(a => a.kind === 'cow'), sheep = animals.filter(a => a.kind === 'sheep');
    life.cowBodies = instanced(cowBody, material, cows.length, true);
    life.cowHeads = instanced(cowHead, material, cows.length);
    life.sheepBodies = instanced(sheepBody, material, sheep.length, true);
    life.sheepHeads = instanced(sheepHead, material, sheep.length);
    const color = new THREE.Color();
    cows.forEach((cow, i) => { cow.index = i; const brown = Math.random() < 0.4; life.cowBodies.setColorAt(i, color.setHex(brown ? 0x8a5a3a : 0xffffff)); life.cowHeads.setColorAt(i, color.setHex(brown ? 0x7a4a2c : 0xf4f4f4)); });
    sheep.forEach((s, i) => { s.index = i; life.sheepBodies.setColorAt(i, color.setHex(Math.random() < 0.1 ? 0x4a4a4a : 0xf2efe6)); life.sheepHeads.setColorAt(i, color.setHex(0xffffff)); });
}

function buildGroundBirds(townBlocks) {
    const flocks = [];
    for (let attempt = 0; attempt < 500 && flocks.length < 9; attempt++) {
        const t = Math.random(), p = trackCurve.getPointAt(t), tan = trackCurve.getTangentAt(t).setY(0).normalize();
        const s = Math.random() < 0.5 ? -1 : 1, d = widthAt(t) / 2 + shoulderAt(t) + rand(2, 9);
        const x = p.x - tan.z * d * s, z = p.z + tan.x * d * s;
        if (!insideTerrain(x, z, 10) || !dryLand(x, z) || roadClearance(x, z, 40) < 3) continue;
        if (nearBuildings(x, z, 4, townBlocks) || flocks.some(f => Math.hypot(f.x - x, f.z - z) < 35)) continue;
        flocks.push({ x, z, state: 'ground', timer: 0, birds: [] });
    }
    if (!flocks.length) return;
    const birds = [];
    flocks.forEach(flock => {
        for (let k = 0; k < 10; k++) {
            const bird = { flock, hx: flock.x + rand(-2.5, 2.5), hz: flock.z + rand(-2.5, 2.5), yaw: rand(0, 6.3), peck: Math.random() * 5,
                x: 0, y: 0, z: 0, vx: 0, vy: 0, vz: 0, flap: Math.random() * 6 };
            bird.x = bird.hx; bird.z = bird.hz; bird.y = getGroundHeightAt(bird.hx, bird.hz);
            flock.birds.push(bird);
            birds.push(bird);
        }
    });
    life.flocks = flocks;
    life.birds = birds;
    const material = lambert(0x3a3530);
    life.birdBodies = instanced(new THREE.BoxGeometry(0.12, 0.12, 0.3).translate(0, 0.1, 0), material, birds.length);
    const wing = new THREE.BoxGeometry(0.32, 0.02, 0.16).translate(0.16, 0, 0);
    life.birdWingsL = instanced(wing, material, birds.length);
    life.birdWingsR = instanced(wing.clone().translate(-0.32, 0, 0), material, birds.length);
}

// --- Railway with a train, country road with cars (each a straight-ish line across the land, clear of the track) ---
// Of several possible lines, the one that runs closest to the track (so it can be seen while racing)
function findCorridor(minClearance, townBlocks, avoid = null) {
    const candidates = [];
    for (let k = 0; k < 6; k++) {
        const candidate = findCorridorOnce(minClearance, townBlocks, avoid);
        if (!candidate) break;
        let sum = 0, n = 0;
        for (let i = 0; i < candidate.points.length; i += 4) { sum += Math.min(120, roadClearance(candidate.points[i].x, candidate.points[i].z, 120)); n++; }
        candidate.score = sum / n;
        candidates.push(candidate);
    }
    candidates.sort((a, b) => a.score - b.score);
    return candidates[0] || null;
}
function findCorridorOnce(minClearance, townBlocks, avoid = null) {
    const half = TERRAIN_SIZE / 2 - 25;
    for (let attempt = 0; attempt < 120; attempt++) {
        const angle = Math.random() * Math.PI;
        const dir = new THREE.Vector2(Math.cos(angle), Math.sin(angle));
        const normal = new THREE.Vector2(-dir.y, dir.x);
        // Just outside the circuit's footprint across this direction: the line runs alongside part of the track
        let low = Infinity, high = -Infinity;
        for (let i = 0; i < 120; i++) {
            const p = trackCurve.getPointAt(i / 120);
            const across = p.x * normal.x + p.z * normal.y;
            low = Math.min(low, across); high = Math.max(high, across);
        }
        const margin = minClearance + rand(4, 45) + 8; // (+ half the road width)
        const offset = Math.random() < 0.5 ? high + margin : low - margin;
        const bend = rand(-0.03, 0.03) * TERRAIN_SIZE, bendPhase = rand(0, Math.PI);
        if (avoid && Math.abs(Math.abs(dir.dot(avoid.dir)) - 1) < 0.05 && Math.abs(offset - avoid.offset) < 40) continue; // not on top of the other
        const points = [];
        let ok = true;
        for (let s = -TERRAIN_SIZE; s <= TERRAIN_SIZE; s += 8) {
            const u = s / TERRAIN_SIZE;
            const x = dir.x * s + normal.x * (offset + bend * Math.sin(u * Math.PI * 1.5 + bendPhase));
            const z = dir.y * s + normal.y * (offset + bend * Math.sin(u * Math.PI * 1.5 + bendPhase));
            if (Math.abs(x) > half || Math.abs(z) > half) { if (points.length) break; else continue; }
            if (roadClearance(x, z, minClearance + 10) < minClearance || nearBuildings(x, z, 6, townBlocks)) { ok = false; break; }
            points.push(new THREE.Vector3(x, 0, z));
        }
        if (!ok || points.length < 40) continue;
        // Height: the ground, smoothed, never below the water (low bridges over it), never buried in a hill
        const ground = points.map(p => getGroundHeightAt(p.x, p.z));
        // Rather around the lakes than across them (unless nothing else fits)
        const overWater = ground.filter(h => h < WATER_LEVEL).length / ground.length;
        if (overWater > (attempt < 90 ? 0.06 : 0.3)) continue;
        const smooth = ground.map((_, i) => {
            let sum = 0, n = 0;
            for (let k = -5; k <= 5; k++) { const j = i + k; if (j >= 0 && j < ground.length) { sum += ground[j]; n++; } }
            return sum / n;
        });
        points.forEach((p, i) => { p.y = Math.max(smooth[i], ground[i] + 0.2, WATER_LEVEL + 1.2); });
        for (let pass = 0; pass < 2; pass++) {
            const ys = points.map(p => p.y);
            points.forEach((p, i) => { if (i > 0 && i < points.length - 1) p.y = Math.max((ys[i - 1] + ys[i] + ys[i + 1]) / 3, ground[i] + 0.15); });
        }
        return { points, dir, offset };
    }
    return null;
}
function ribbon(points, width, lift, material, sideDepth = 2.5) {
    // A flat strip along the line, with sloped sides down into the ground (embankment)
    const positions = [], indices = [];
    for (let i = 0; i < points.length; i++) {
        const p = points[i], q = points[Math.min(points.length - 1, i + 1)], o = points[Math.max(0, i - 1)];
        const dx = q.x - o.x, dz = q.z - o.z, len = Math.hypot(dx, dz) || 1;
        const nx = -dz / len, nz = dx / len;
        const y = p.y + lift;
        // Sides go down into the ground (however deep it lies below: an embankment across a dip)
        const lx = p.x + nx * (width / 2 + sideDepth), lz = p.z + nz * (width / 2 + sideDepth);
        const rx = p.x - nx * (width / 2 + sideDepth), rz = p.z - nz * (width / 2 + sideDepth);
        positions.push(lx, Math.min(y - 0.6, getGroundHeightAt(lx, lz) - 0.4), lz);
        positions.push(p.x + nx * width / 2, y, p.z + nz * width / 2);
        positions.push(p.x - nx * width / 2, y, p.z - nz * width / 2);
        positions.push(rx, Math.min(y - 0.6, getGroundHeightAt(rx, rz) - 0.4), rz);
        if (i < points.length - 1) {
            const a = i * 4, b = a + 4;
            for (let k = 0; k < 3; k++) indices.push(a + k, b + k, a + k + 1, a + k + 1, b + k, b + k + 1);
        }
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    geometry.setIndex(indices);
    geometry.computeVertexNormals();
    const mesh = new THREE.Mesh(geometry, material);
    mesh.receiveShadow = true;
    lifeGroup.add(mesh);
    return mesh;
}
function pathOf(points) {
    const lengths = [0];
    for (let i = 1; i < points.length; i++) lengths.push(lengths[i - 1] + points[i].distanceTo(points[i - 1]));
    return { points, lengths, total: lengths[lengths.length - 1] };
}
// Point and heading at distance s along a path
const pathPoint = new THREE.Vector3();
function samplePath(path, s, out = pathPoint) {
    s = THREE.MathUtils.clamp(s, 0, path.total);
    let lo = 0, hi = path.lengths.length - 1;
    while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (path.lengths[mid] <= s) lo = mid; else hi = mid; }
    const a = path.points[lo], b = path.points[hi];
    const f = (s - path.lengths[lo]) / Math.max(1e-6, path.lengths[hi] - path.lengths[lo]);
    out.lerpVectors(a, b, f);
    out.heading = Math.atan2(b.x - a.x, b.z - a.z);
    out.grade = Math.atan2(b.y - a.y, Math.hypot(b.x - a.x, b.z - a.z));
    return out;
}
function buildCorridors(townBlocks) {
    const rail = findCorridor(16, townBlocks);
    if (rail) {
        const path = pathOf(rail.points);
        ribbon(rail.points, 3.4, 0.0, lambert(0x8a8378), 2.5); // ballast embankment
        // Sleepers and the two rails
        const sleeperCount = Math.floor(path.total / 0.9);
        const sleepers = instanced(new THREE.BoxGeometry(2.4, 0.12, 0.25), lambert(0x5a4535), sleeperCount);
        for (let i = 0; i < sleeperCount; i++) {
            const p = samplePath(path, i * 0.9);
            place(sleepers, i, p.x, p.y + 0.08, p.z, p.heading);
        }
        sleepers.receiveShadow = true;
        const railParts = [];
        for (let i = 0; i < rail.points.length - 1; i++) {
            const a = rail.points[i], b = rail.points[i + 1];
            const len = a.distanceTo(b), heading = Math.atan2(b.x - a.x, b.z - a.z), grade = Math.atan2(b.y - a.y, Math.hypot(b.x - a.x, b.z - a.z));
            [-0.72, 0.72].forEach(off => {
                const mx = (a.x + b.x) / 2 + Math.cos(heading) * off, mz = (a.z + b.z) / 2 - Math.sin(heading) * off;
                railParts.push([new THREE.BoxGeometry(0.1, 0.14, len + 0.05), mx, (a.y + b.y) / 2 + 0.2, mz, -grade, heading, 0]);
            });
        }
        lifeGroup.add(new THREE.Mesh(compose(railParts), new THREE.MeshStandardMaterial({ color: 0x9a9da3, metalness: 0.8, roughness: 0.35 })));
        // The train: a locomotive and five wagons
        const wagonColors = [0xc0392b, 0x2c5f9e, 0x4f7d3a, 0x8e6b3e, 0x6c6f75];
        const cars = [{ length: 9, color: 0xd23a2a, loco: true }].concat(Array.from({ length: 5 }, (_, i) => ({ length: 8.5, color: wagonColors[i % wagonColors.length] })));
        const bodyGeometry = compose([[new THREE.BoxGeometry(2.6, 2.4, 1), 0, 1.75, 0]]);
        const locoCab = compose([[new THREE.BoxGeometry(2.7, 0.9, 1), 0, 3.3, 0]]);
        const wheels = compose([[new THREE.BoxGeometry(2.2, 0.55, 1), 0, 0.5, 0]]);
        const bodies = instanced(bodyGeometry, new THREE.MeshLambertMaterial({ color: 0xffffff }), cars.length, true);
        const roofs = instanced(locoCab, lambert(0x2b2b2b), cars.length);
        const bogies = instanced(wheels, lambert(0x1e1e1e), cars.length);
        const windows = instanced(compose([[new THREE.BoxGeometry(2.64, 0.5, 1), 0, 2.35, 0]]), new THREE.MeshLambertMaterial({ color: 0x223040, emissive: 0xffc27a, emissiveIntensity: 0 }), cars.length);
        const color = new THREE.Color();
        cars.forEach((car, i) => bodies.setColorAt(i, color.setHex(car.color)));
        life.train = { path, cars, bodies, roofs, bogies, windows, s: -60, direction: 1, wait: 0, speed: 19 };
        for (let s = 0; s < path.total; s += 10) life.areas.push({ x: samplePath(path, s).x, z: pathPoint.z, radius: 6 });
    }
    const road = findCorridor(12, townBlocks, rail);
    if (road) {
        const path = pathOf(road.points);
        ribbon(road.points, 5.5, 0.05, lambert(0x6c6f76), 2.0);
        // Centre line dashes
        const dashCount = Math.floor(path.total / 6);
        const dashes = instanced(new THREE.BoxGeometry(0.12, 0.02, 2.2), lambert(0xe8e8e8), dashCount);
        for (let i = 0; i < dashCount; i++) { const p = samplePath(path, i * 6); place(dashes, i, p.x, p.y + 0.08, p.z, p.heading); }
        const carBody = compose([[new THREE.BoxGeometry(1.75, 0.7, 4.0), 0, 0.6, 0], [new THREE.BoxGeometry(1.55, 0.6, 2.1), 0, 1.2, -0.2]]);
        const count = 7;
        const bodies = instanced(carBody, new THREE.MeshLambertMaterial({ color: 0xffffff }), count, true);
        // Headlights (white, front) and tail lights (red, back), shown at night
        const lights = instanced(compose([[new THREE.BoxGeometry(1.5, 0.18, 0.05), 0, 0.7, 2.02, 0, 0, 0, 0xfff1c8], [new THREE.BoxGeometry(1.5, 0.15, 0.05), 0, 0.72, -2.02, 0, 0, 0, 0xff2a1a]], true),
            new THREE.MeshBasicMaterial({ vertexColors: true }), count);
        const color = new THREE.Color();
        const vehicles = [];
        for (let i = 0; i < count; i++) {
            bodies.setColorAt(i, color.setHex(pick([0xd23a2a, 0x2c5f9e, 0xf2f2f2, 0x222222, 0xe0b21c, 0x3f8f4f, 0x9a9da3])));
            vehicles.push({ s: Math.random() * path.total, direction: Math.random() < 0.5 ? 1 : -1, speed: rand(13, 21) });
        }
        life.road = { path, bodies, lights, vehicles };
        for (let s = 0; s < path.total; s += 10) life.areas.push({ x: samplePath(path, s).x, z: pathPoint.z, radius: 6 });
    }
}

// --- Boats on the water ---
function buildBoats() {
    const water = [];
    const step = 12, half = TERRAIN_SIZE / 2 - 20;
    for (let x = -half; x <= half; x += step) for (let z = -half; z <= half; z += step) if (getGroundHeightAt(x, z) < WATER_LEVEL - 1.5) water.push({ x, z });
    if (water.length < 15) return;
    const count = Math.min(6, 2 + Math.floor(water.length / 80));
    const hull = compose([[new THREE.BoxGeometry(1.6, 0.6, 4.2), 0, 0.1, 0, 0, 0, 0, 0xffffff], [new THREE.ConeGeometry(0.8, 1.4, 4, 1).rotateX(Math.PI / 2).rotateZ(Math.PI / 4).scale(1, 0.42, 1), 0, 0.1, 2.75, 0, 0, 0, 0xffffff]], true);
    const sailCloth = new THREE.BufferGeometry().setAttribute('position', new THREE.Float32BufferAttribute([0, 0.6, 0.35, 0, 5.1, 0.35, 0, 0.6, -1.8], 3));
    sailCloth.computeVertexNormals();
    const sail = compose([[new THREE.CylinderGeometry(0.05, 0.05, 5, 4), 0, 2.8, 0.3, 0, 0, 0, 0x8a7a66], [sailCloth, 0, 0, 0, 0, 0, 0, 0xfafafa]], true);
    const hulls = instanced(hull, new THREE.MeshLambertMaterial({ vertexColors: true }), count, true);
    const sails = instanced(sail, new THREE.MeshLambertMaterial({ vertexColors: true, side: THREE.DoubleSide }), count);
    const color = new THREE.Color();
    const boats = [];
    for (let i = 0; i < count; i++) {
        // Of a few spots on the water, the one closest to the track
        let spot = null, best = Infinity;
        for (let k = 0; k < 25; k++) {
            const candidate = pick(water), clear = roadClearance(candidate.x, candidate.z, 200);
            if (clear > 20 && clear < best && !boats.some(b => Math.hypot(b.x - candidate.x, b.z - candidate.z) < 25)) { best = clear; spot = candidate; }
        }
        if (!spot) { for (let k = 0; k < 40 && !spot; k++) { const c = pick(water); if (roadClearance(c.x, c.z, 60) > 20) spot = c; } }
        if (!spot) spot = { x: 0, z: 0, hidden: true }; // (no water clear of the road: this boat stays out of sight)
        hulls.setColorAt(i, color.setHex(pick([0xffffff, 0x2c5f9e, 0xd23a2a, 0x1f2a3a])));
        boats.push({ x: spot.x, z: spot.z, hidden: !!spot.hidden, heading: rand(0, 6.3), speed: rand(1.8, 3.2), turn: 0, phase: Math.random() * 6 });
    }
    life.boats = { boats, hulls, sails };
}

// --- Hot-air balloons ---
function buildBalloons() {
    const count = 1 + Math.floor(Math.random() * 2);
    const envelope = new THREE.SphereGeometry(8, 18, 14);
    envelope.scale(1, 1.18, 1);
    // Coloured gores (vertical stripes) from the vertex angle
    const colors = new Float32Array(envelope.attributes.position.count * 3);
    const palettes = [[0xd8342c, 0xf2c230], [0x2f6fd6, 0xffffff], [0x2e9e5b, 0xf2c230], [0x8e44ad, 0xff8a1f]];
    const balloons = [];
    const meshes = [];
    for (let i = 0; i < count; i++) {
        const palette = palettes[i % palettes.length];
        const g = envelope.clone();
        const c = new THREE.Color(), p = g.attributes.position;
        for (let v = 0; v < p.count; v++) {
            const gore = Math.floor(((Math.atan2(p.getZ(v), p.getX(v)) + Math.PI) / (Math.PI * 2)) * 12);
            c.setHex(palette[gore % 2]);
            colors[v * 3] = c.r; colors[v * 3 + 1] = c.g; colors[v * 3 + 2] = c.b;
        }
        g.setAttribute('color', new THREE.BufferAttribute(colors.slice(), 3));
        const parts = new THREE.Group();
        const top = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ vertexColors: true }));
        top.position.y = 9;
        const neck = new THREE.Mesh(new THREE.CylinderGeometry(1.4, 0.9, 1.6, 10, 1, true), lambert(palette[0], { side: THREE.DoubleSide }));
        neck.position.y = 2.4;
        const basket = new THREE.Mesh(new THREE.BoxGeometry(1.2, 1, 1.2), lambert(0x8a5a2b));
        const ropes = new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints([
            new THREE.Vector3(-0.6, 0.5, -0.6), new THREE.Vector3(-0.9, 2.4, -0.9), new THREE.Vector3(0.6, 0.5, -0.6), new THREE.Vector3(0.9, 2.4, -0.9),
            new THREE.Vector3(-0.6, 0.5, 0.6), new THREE.Vector3(-0.9, 2.4, 0.9), new THREE.Vector3(0.6, 0.5, 0.6), new THREE.Vector3(0.9, 2.4, 0.9)]),
            new THREE.LineBasicMaterial({ color: 0x3a3a3a }));
        parts.add(top, neck, basket, ropes);
        top.castShadow = true;
        lifeGroup.add(parts);
        meshes.push(parts);
        // Over the circuit's surroundings, low enough to be seen from the karts
        const near = trackCurve.getPointAt(Math.random());
        const angle = rand(0, Math.PI * 2), distance = rand(40, 140);
        const x = near.x + Math.cos(angle) * distance, z = near.z + Math.sin(angle) * distance;
        balloons.push({ group: parts, x, z, y: Math.max(getGroundHeightAt(x, z), near.y) + rand(35, 70), speed: rand(1.0, 2.0), phase: Math.random() * 6 });
    }
    life.balloons = balloons;
}

// --- Butterflies, fireflies, falling leaves ---
function buildSmallLife() {
    // Butterflies: two wings each, flapping
    const count = 40;
    const wing = new THREE.CircleGeometry(0.2, 6).scale(1, 0.8, 1).rotateX(-Math.PI / 2).translate(0.18, 0, 0);
    const material = new THREE.MeshBasicMaterial({ color: 0xffffff, side: THREE.DoubleSide });
    life.butterflyL = instanced(wing, material, count);
    life.butterflyR = instanced(wing.clone().scale(-1, 1, 1), material.clone(), count);
    const colors = [0xffffff, 0xffe14d, 0xff9a2e, 0x6fb8ff, 0xffffff, 0xd66bff];
    const color = new THREE.Color();
    life.butterflies = Array.from({ length: count }, (_, i) => {
        const c = color.setHex(colors[i % colors.length]);
        life.butterflyL.setColorAt(i, c); life.butterflyR.setColorAt(i, c);
        return { x: 0, y: -100, z: 0, vx: 0, vz: 0, heading: rand(0, 6.3), phase: Math.random() * 6, alive: false };
    });
    // Fireflies: glowing points that pulse
    life.fireflies = createPointCloud(200, { additive: true, sizeScale: 340, maxSize: 10 });
    life.fireflyState = Array.from({ length: 200 }, () => ({ alive: false, phase: Math.random() * 6 }));
    // Leaves: small tumbling cards
    const leafCount = 160;
    const leaf = new THREE.PlaneGeometry(0.28, 0.19);
    life.leaves = instanced(leaf, new THREE.MeshLambertMaterial({ color: 0xffffff, side: THREE.DoubleSide }), leafCount);
    const leafColors = [0x8fb03a, 0xc9a23a, 0xd9792a, 0xb5532a, 0x6f9a2e];
    life.leafState = Array.from({ length: leafCount }, (_, i) => {
        life.leaves.setColorAt(i, color.setHex(leafColors[i % leafColors.length]));
        return { alive: false, x: 0, y: -100, z: 0, rest: 0, phase: Math.random() * 6, spin: rand(2, 6) };
    });
    life.leafyTrees = sceneryObjects.filter(o => o.mesh.userData.leafy).map(o => ({ x: o.mesh.position.x, y: o.mesh.position.y, z: o.mesh.position.z, canopy: o.mesh.userData.leafy.canopy, spread: o.mesh.userData.leafy.spread }));
    // ...and the broadleaf trees and birches of the dense forest
    if (decorGroup) {
        const instanceMatrix = new THREE.Matrix4(), at = new THREE.Vector3(), size = new THREE.Vector3(), turn = new THREE.Quaternion();
        decorGroup.traverse(object => {
            if (!object.isInstancedMesh || (object.name !== 'decor-broadleaf' && object.name !== 'decor-birch')) return;
            const n = object.userData.fullCount ?? object.count;
            for (let i = 0; i < n; i++) {
                object.getMatrixAt(i, instanceMatrix);
                instanceMatrix.decompose(at, turn, size);
                if (size.y < 0.01) continue;
                life.leafyTrees.push({ x: at.x, y: at.y, z: at.z, canopy: 3.6 * size.y, spread: 1.6 * size.x });
            }
        });
    }
}

// --- Night: windows going on and off, one flickering street lamp ---
function buildNightDetails() {
    life.windowTimer = 2;
    const lamps = getStreetLamps();
    if (lamps && lamps.lamps.length >= 3) {
        const index = Math.floor(Math.random() * lamps.lamps.length);
        const original = new THREE.Matrix4();
        lamps.heads.getMatrixAt(index, original);
        // Hide that lamp's head in the shared instanced mesh; draw it on its own with a material that can flicker
        lamps.heads.setMatrixAt(index, new THREE.Matrix4().makeScale(0, 0, 0));
        lamps.heads.instanceMatrix.needsUpdate = true;
        const material = lamps.material.clone();
        const head = new THREE.Mesh(lamps.heads.geometry.clone(), material);
        head.applyMatrix4(original);
        lifeGroup.add(head);
        life.flickerLamp = { heads: lamps.heads, index, matrix: original, material, base: lamps.material, burst: 0, wait: rand(2, 6) };
    }
}

// --- Wind turbines on the hills, a windmill near the village ---
function buildTurbines(townBlocks) {
    const spots = [];
    const half = TERRAIN_SIZE / 2 - 40;
    for (let k = 0; k < 900; k++) {
        const x = rand(-half, half), z = rand(-half, half);
        if (!dryLand(x, z, 3) || roadClearance(x, z, 80) < 30 || roadClearance(x, z, 240) > 220 || nearBuildings(x, z, 25, townBlocks)) continue;
        spots.push({ x, z, h: getGroundHeightAt(x, z) });
    }
    spots.sort((a, b) => b.h - a.h);
    const chosen = [];
    for (const s of spots) {
        if (chosen.length >= 4) break;
        if (chosen.some(c => Math.hypot(c.x - s.x, c.z - s.z) < 70)) continue;
        if (slopeAt(s.x, s.z) > 0.6) continue;
        chosen.push(s);
    }
    const turbines = [];
    if (chosen.length) {
        const white = lambert(0xf1f3f5);
        const towers = instanced(new THREE.CylinderGeometry(0.55, 1.05, 34, 10).translate(0, 17, 0), white, chosen.length, true);
        const nacelles = instanced(compose([[new THREE.BoxGeometry(1.6, 1.6, 4), 0, 0, -0.6], [new THREE.SphereGeometry(0.75, 8, 6), 0, 0, 1.6]]), white, chosen.length);
        const blade = new THREE.BoxGeometry(0.55, 15, 0.18).translate(0, 7.8, 0);
        const rotor = compose([[blade, 0, 0, 0, 0, 0, 0], [blade, 0, 0, 0, 0, 0, Math.PI * 2 / 3], [blade, 0, 0, 0, 0, 0, -Math.PI * 2 / 3]]);
        const rotors = instanced(rotor, white, chosen.length, true);
        const beacons = instanced(new THREE.SphereGeometry(0.25, 6, 4), new THREE.MeshBasicMaterial({ color: 0xff2a1a }), chosen.length);
        chosen.forEach((spot, i) => {
            const y = spot.h - 0.5;
            place(towers, i, spot.x, y, spot.z);
            // Facing into the wind (which blows towards +x): the rotor on the upwind side
            place(nacelles, i, spot.x, y + 34.6, spot.z, -Math.PI / 2);
            turbines.push({ x: spot.x, y: y + 34.6, z: spot.z, angle: Math.random() * 6.3, speed: rand(0.9, 1.2) });
            life.areas.push({ x: spot.x, z: spot.z, radius: 6 });
        });
        life.turbines = { list: turbines, rotors, beacons };
    }
    // Windmill: stone tower with four sails, near a house
    const houses = sceneryObjects.filter(o => o.mesh.userData.house);
    for (let attempt = 0; attempt < 60 && houses.length; attempt++) {
        const house = pick(houses).mesh.position;
        const angle = rand(0, 6.3), d = rand(28, 55);
        const x = house.x + Math.cos(angle) * d, z = house.z + Math.sin(angle) * d;
        if (!insideTerrain(x, z, 20) || !dryLand(x, z, 1.5) || roadClearance(x, z, 40) < 18 || nearBuildings(x, z, 8, townBlocks) || slopeAt(x, z) > 0.3) continue;
        const y = getGroundHeightAt(x, z) - 0.3;
        const tower = new THREE.Mesh(new THREE.CylinderGeometry(2.2, 3.2, 11, 12), lambert(0xd9cfbf));
        tower.position.set(x, y + 5.5, z);
        const cap = new THREE.Mesh(new THREE.ConeGeometry(2.7, 3.2, 12), lambert(0x5a3b28));
        cap.position.set(x, y + 12.6, z);
        tower.castShadow = cap.castShadow = true;
        const sail = new THREE.BoxGeometry(1.5, 9, 0.12).translate(0, 5, 0);
        const spar = new THREE.BoxGeometry(0.22, 9.6, 0.22).translate(0, 4.8, 0);
        const sails = new THREE.Mesh(compose([0, 1, 2, 3].flatMap(k => [[sail, 0, 0, 0, 0, 0, k * Math.PI / 2], [spar, 0, 0, 0, 0, 0, k * Math.PI / 2]])), lambert(0xeee6d6));
        sails.castShadow = true;
        const hub = new THREE.Group();
        hub.position.set(x - 2.6, y + 11.2, z); // upwind side, facing the wind
        hub.rotation.y = -Math.PI / 2;
        hub.add(sails);
        lifeGroup.add(tower, cap, hub);
        life.windmill = { sails };
        life.areas.push({ x, z, radius: 7 });
        break;
    }
}

// --- Fireworks (for a win) ---
function buildFireworks() {
    life.fireworks = createPointCloud(2000, { additive: true, sizeScale: 650, maxSize: 26 });
    life.fireworkShows = [];
}
const fireworkColors = [0xff4a3a, 0xffd23f, 0x5ad1ff, 0x8aff6a, 0xff6ad5, 0xffffff];
/** Fireworks over the scene for a while, in front of the camera (called when the player wins) */
export function launchFireworks(camera, seconds = 12) {
    if (!life || !life.fireworks || !camera) return;
    const forward = new THREE.Vector3();
    camera.getWorldDirection(forward).setY(0).normalize();
    const centre = camera.position.clone().addScaledVector(forward, 55);
    centre.y = Math.max(camera.position.y, getGroundHeightAt(centre.x, centre.z)) + 22;
    life.fireworkShows.push({ centre, timer: seconds, next: 0 });
}
function burst(centre) {
    const cloud = life.fireworks;
    const color = new THREE.Color(pick(fireworkColors)), second = new THREE.Color(pick(fireworkColors));
    const x = centre.x + rand(-25, 25), y = centre.y + rand(-6, 14), z = centre.z + rand(-25, 25);
    const speed = rand(9, 15);
    for (let k = 0; k < 170; k++) {
        const i = cloud.next = (cloud.next + 1) % cloud.count;
        const u = Math.random() * 2 - 1, a = Math.random() * Math.PI * 2, r = Math.sqrt(1 - u * u);
        cloud.pos[i * 3] = x; cloud.pos[i * 3 + 1] = y; cloud.pos[i * 3 + 2] = z;
        cloud.vel[i * 3] = r * Math.cos(a) * speed; cloud.vel[i * 3 + 1] = u * speed; cloud.vel[i * 3 + 2] = r * Math.sin(a) * speed;
        const c = k % 3 === 0 ? second : color;
        cloud.col[i * 3] = c.r; cloud.col[i * 3 + 1] = c.g; cloud.col[i * 3 + 2] = c.b;
        cloud.age[i] = 0; cloud.life[i] = rand(1.2, 2.0); cloud.size[i] = rand(0.9, 1.4);
    }
}

// ======================================================================================================
// Update (every frame)
// ======================================================================================================
const toCamera = new THREE.Vector3();
const chimneyWorld = new THREE.Vector3();
const smokeColor = new THREE.Color();
/**
 * deltaTime, elapsed time, camera, night (bool), karts: kart groups (player first)
 */
export function updateLife(deltaTime, elapsed, camera, night, karts = []) {
    if (!life || !lifeGroup || !camera) return;
    const dt = Math.min(deltaTime, 0.05);
    time.value = elapsed;
    const calm = weather.rain < 0.2 && weather.storm < 0.5 && weather.snow < 0.3 && weather.fog < 0.6;
    const sunny = !night && weather.cloud < 0.7 && weather.rain < 0.05 && weather.snow < 0.05 && weather.fog < 0.5;
    const wind = 1 + 1.6 * weather.storm + 0.6 * weather.rain + 0.4 * weather.snow; // stronger in bad weather
    const player = karts[0] ? karts[0].position : camera.position;

    updateSmoke(dt, camera, night, wind);
    updateCrowd(dt, elapsed, karts);
    updateAnimals(dt, elapsed);
    updateGroundBirds(dt, elapsed, karts);
    updateTrain(dt, night);
    updateRoad(dt, night);
    updateBoats(dt, elapsed);
    updateBalloons(dt, elapsed, calm && !night, wind);
    updateButterflies(dt, elapsed, sunny, player);
    updateFireflies(dt, elapsed, night && weather.rain < 0.2 && weather.snow < 0.2, player);
    updateLeaves(dt, elapsed, weather.snowCover < 0.3, camera, wind);
    updateNight(dt, elapsed, night);
    updateTurbines(dt, elapsed, night, wind);
    updateFireworks(dt);
}

function updateSmoke(dt, camera, night, wind) {
    const cloud = life.smoke;
    if (!cloud) return;
    const cold = Math.max(weather.snow, weather.snowCover, night ? 0.6 : 0);
    const rate = 3 + 3 * cold; // puffs per second per chimney
    const strength = 0.25 + 0.35 * cold;
    smokeColor.setScalar(night ? 0.32 : 0.78);
    life.houses.forEach(house => {
        if (!house.data) return;
        if (house.object.position.distanceToSquared(camera.position) > 320 * 320) return;
        house.timer -= dt * rate;
        if (house.timer > 0) return;
        house.timer += 1 + Math.random() * 0.4;
        chimneyWorld.copy(house.data.chimney).applyMatrix4(house.object.matrixWorld);
        const i = cloud.next = (cloud.next + 1) % cloud.count;
        cloud.pos[i * 3] = chimneyWorld.x + rand(-0.15, 0.15); cloud.pos[i * 3 + 1] = chimneyWorld.y; cloud.pos[i * 3 + 2] = chimneyWorld.z + rand(-0.15, 0.15);
        cloud.vel[i * 3] = WIND.x * 0.9 * wind + rand(-0.15, 0.15); cloud.vel[i * 3 + 1] = rand(0.7, 1.1); cloud.vel[i * 3 + 2] = WIND.z * 0.9 * wind + rand(-0.15, 0.15);
        cloud.col[i * 3] = smokeColor.r; cloud.col[i * 3 + 1] = smokeColor.g; cloud.col[i * 3 + 2] = smokeColor.b * 1.03;
        cloud.age[i] = 0; cloud.life[i] = rand(5, 8); cloud.size[i] = strength; // (alpha holds the opacity peak below)
        cloud.alpha[i] = 0.0001;
    });
    for (let i = 0; i < cloud.count; i++) {
        if (cloud.age[i] > cloud.life[i]) { cloud.alpha[i] = 0; continue; }
        cloud.age[i] += dt;
        const f = cloud.age[i] / cloud.life[i];
        cloud.pos[i * 3] += cloud.vel[i * 3] * dt * (0.4 + f);
        cloud.pos[i * 3 + 1] += cloud.vel[i * 3 + 1] * dt * (1 - 0.6 * f);
        cloud.pos[i * 3 + 2] += cloud.vel[i * 3 + 2] * dt * (0.4 + f);
        const peak = 0.3 + 0.3 * Math.max(weather.snow, weather.snowCover, night ? 0.6 : 0);
        cloud.alpha[i] = peak * Math.min(1, f * 6) * (1 - f);
        cloud.size[i] = 0.5 + f * 3.2;
    }
    cloudDirty(cloud);
}

function updateCrowd(dt, elapsed, karts) {
    if (!life.people) return;
    const { people, bodies, heads, armsL, armsR } = life;
    people.forEach((person, i) => {
        // Excited when a kart is close: jumping and waving
        let near = Infinity;
        for (const kart of karts) { if (kart) near = Math.min(near, Math.hypot(kart.position.x - person.x, kart.position.z - person.z)); }
        const target = near < (person.kind === 'marshal' ? 45 : 35) ? 1 : 0;
        person.excite += (target - person.excite) * Math.min(1, dt * (target ? 4 : 0.8));
        const e = person.excite, ph = elapsed * (person.kind === 'marshal' ? 9 : 7) + person.phase;
        const jump = person.kind === 'fan' ? Math.max(0, Math.sin(ph)) * 0.28 * e : 0;
        const sway = Math.sin(elapsed * 1.3 + person.phase) * 0.06;
        const y = person.y + jump;
        place(bodies, i, person.x, y, person.z, person.yaw + sway, 0, sway * 0.4);
        place(heads, i, person.x, y, person.z, person.yaw + sway * 2);
        // Arms from the shoulders (1.35 m): down at rest, up and waving when excited
        const sx = Math.cos(person.yaw) * 0.27, sz = -Math.sin(person.yaw) * 0.27;
        const raise = e * (2.6 + Math.sin(ph * 1.3) * 0.5);
        const raiseL = person.kind === 'marshal' ? 0.3 * e : raise;
        place(armsL, i, person.x - sx, y + 1.35, person.z - sz, person.yaw, 0, -raiseL - 0.1);
        place(armsR, i, person.x + sx, y + 1.35, person.z + sz, person.yaw, 0, raise + 0.1);
    });
    bodies.instanceMatrix.needsUpdate = heads.instanceMatrix.needsUpdate = armsL.instanceMatrix.needsUpdate = armsR.instanceMatrix.needsUpdate = true;
    // Marshal flags: in the raised right hand, waved hard when karts come by
    if (life.marshalFlags) {
        life.marshals.forEach((marshal, k) => {
            const person = people[marshal.index];
            const e = person.excite;
            const ph = elapsed * 9 + person.phase;
            const sx = Math.cos(person.yaw) * 0.27, sz = -Math.sin(person.yaw) * 0.27;
            const raise = e * (2.6 + Math.sin(ph * 1.3) * 0.5) + 0.1;
            // Hand position: end of the right arm
            const handX = person.x + sx + Math.cos(person.yaw) * Math.sin(raise) * 0.6, handZ = person.z + sz - Math.sin(person.yaw) * Math.sin(raise) * 0.6;
            const handY = person.y + 1.35 - Math.cos(raise) * 0.6;
            const wave = Math.sin(ph * 1.6) * 0.9 * e;
            place(life.marshalSticks, k, handX, handY, handZ, person.yaw, 0, wave * 0.5);
            place(life.marshalFlags, k, handX, handY + 0.7, handZ, person.yaw + Math.PI / 2 + wave, 0, 0);
        });
        life.marshalFlags.instanceMatrix.needsUpdate = life.marshalSticks.instanceMatrix.needsUpdate = true;
    }
}

function updateAnimals(dt, elapsed) {
    if (!life.animals) return;
    life.animals.forEach(animal => {
        if (animal.target) {
            const dx = animal.target.x - animal.x, dz = animal.target.z - animal.z, d = Math.hypot(dx, dz);
            const want = Math.atan2(dx, dz);
            let turn = want - animal.yaw;
            turn = Math.atan2(Math.sin(turn), Math.cos(turn));
            animal.yaw += THREE.MathUtils.clamp(turn, -dt * 0.8, dt * 0.8);
            if (Math.abs(turn) < 0.6) { animal.x += Math.sin(animal.yaw) * animal.speed * dt; animal.z += Math.cos(animal.yaw) * animal.speed * dt; }
            if (d < 0.5) { animal.target = null; animal.wait = rand(4, 14); }
            animal.graze = Math.max(0, animal.graze - dt * 2);
        } else {
            animal.wait -= dt;
            animal.graze = Math.min(1, animal.graze + dt * 1.5);
            if (animal.wait <= 0) {
                const x = animal.home.x + rand(-11, 11), z = animal.home.z + rand(-11, 11);
                // (the way there stays off the road too: checked halfway)
                const midX = (x + animal.x) / 2, midZ = (z + animal.z) / 2;
                if (dryLand(x, z, 1) && roadClearance(x, z, 30) > 9 && roadClearance(midX, midZ, 30) > 9) animal.target = { x, z };
                else animal.wait = 2;
            }
        }
        const y = getGroundHeightAt(animal.x, animal.z);
        const cow = animal.kind === 'cow';
        const bodies = cow ? life.cowBodies : life.sheepBodies, heads = cow ? life.cowHeads : life.sheepHeads;
        const walking = animal.target ? Math.sin(elapsed * 6 + animal.index) * 0.02 : 0;
        place(bodies, animal.index, animal.x, y + walking, animal.z, animal.yaw);
        // Head at the front of the body, lowered to the grass while grazing (with a little chewing nod)
        const front = cow ? 1.05 : 0.6, neck = cow ? 1.45 : 0.95;
        const nod = animal.graze * (0.9 + Math.sin(elapsed * 3 + animal.index) * 0.08);
        place(heads, animal.index, animal.x + Math.sin(animal.yaw) * front, y + neck - nod * (cow ? 0.55 : 0.4), animal.z + Math.cos(animal.yaw) * front, animal.yaw, nod * 0.9);
    });
    [life.cowBodies, life.cowHeads, life.sheepBodies, life.sheepHeads].forEach(m => { if (m) m.instanceMatrix.needsUpdate = true; });
}

function updateGroundBirds(dt, elapsed, karts) {
    if (!life.flocks) return;
    life.flocks.forEach(flock => {
        let near = Infinity, from = null;
        for (const kart of karts) {
            if (!kart) continue;
            const d = Math.hypot(kart.position.x - flock.x, kart.position.z - flock.z);
            if (d < near) { near = d; from = kart.position; }
        }
        if (flock.state === 'ground' && near < 16) {
            // Startled: everyone takes off away from the kart
            flock.state = 'flying';
            flock.timer = 0;
            flock.birds.forEach(bird => {
                const ax = bird.x - from.x, az = bird.z - from.z, len = Math.hypot(ax, az) || 1;
                bird.vx = ax / len * rand(4, 7) + rand(-1.5, 1.5);
                bird.vz = az / len * rand(4, 7) + rand(-1.5, 1.5);
                bird.vy = rand(3.5, 6);
            });
        } else if (flock.state === 'flying') {
            flock.timer += dt;
            if (flock.timer > 25 && near > 40) {
                flock.state = 'ground';
                flock.birds.forEach(bird => { bird.x = bird.hx; bird.z = bird.hz; bird.y = getGroundHeightAt(bird.hx, bird.hz); });
            }
        }
    });
    const { birds, birdBodies, birdWingsL, birdWingsR } = life;
    birds.forEach((bird, i) => {
        if (bird.flock.state === 'flying') {
            const away = bird.flock.timer > 9;
            bird.vy = THREE.MathUtils.lerp(bird.vy, bird.y < 25 ? 2.5 : 0.3, dt * 0.8);
            bird.x += bird.vx * dt; bird.y += bird.vy * dt; bird.z += bird.vz * dt;
            bird.flap += dt * 22;
            bird.yaw = Math.atan2(bird.vx, bird.vz);
            const s = away ? Math.max(0, 1 - (bird.flock.timer - 9) / 3) : 1; // gone into the distance
            const wing = Math.sin(bird.flap) * 0.9;
            place(birdBodies, i, bird.x, bird.y, bird.z, bird.yaw, 0, 0, s);
            place(birdWingsL, i, bird.x, bird.y + 0.1 * s, bird.z, bird.yaw, 0, wing, s);
            place(birdWingsR, i, bird.x, bird.y + 0.1 * s, bird.z, bird.yaw, 0, -wing, s);
        } else {
            // On the ground: pecking, hopping now and then, wings folded
            bird.peck += dt;
            const peck = Math.max(0, Math.sin(bird.peck * 4)) * 0.4;
            if (Math.random() < dt * 0.3) bird.yaw += rand(-1, 1);
            place(birdBodies, i, bird.x, bird.y, bird.z, bird.yaw, peck);
            place(birdWingsL, i, bird.x, bird.y + 0.12, bird.z, bird.yaw, peck, 1.45, 0.6);
            place(birdWingsR, i, bird.x, bird.y + 0.12, bird.z, bird.yaw, peck, -1.45, 0.6);
        }
    });
    birdBodies.instanceMatrix.needsUpdate = birdWingsL.instanceMatrix.needsUpdate = birdWingsR.instanceMatrix.needsUpdate = true;
}

const carPoint = new THREE.Vector3();
function updateTrain(dt, night) {
    const train = life.train;
    if (!train) return;
    const trainLength = train.cars.reduce((sum, car) => sum + car.length + 0.6, 0);
    if (train.wait > 0) {
        train.wait -= dt;
        if (train.wait <= 0) { train.direction *= -1; train.s = train.direction > 0 ? -trainLength : train.path.total + trainLength; }
    } else {
        train.s += train.direction * train.speed * dt;
        if ((train.direction > 0 && train.s > train.path.total + trainLength) || (train.direction < 0 && train.s < -trainLength)) train.wait = rand(10, 25);
    }
    let offset = 0;
    train.cars.forEach((car, i) => {
        const s = train.s - train.direction * (offset + car.length / 2);
        offset += car.length + 0.6;
        const visible = train.wait <= 0 && s > 0 && s < train.path.total;
        const p = samplePath(train.path, s, carPoint);
        const heading = p.heading + (train.direction < 0 ? Math.PI : 0);
        const scaleZ = visible ? car.length : 0;
        euler.set(-p.grade * train.direction, heading, 0, 'YXZ');
        matrix.compose(position.set(p.x, p.y + 0.15, p.z), quaternion.setFromEuler(euler), scale.set(visible ? 1 : 0, visible ? 1 : 0, scaleZ));
        train.bodies.setMatrixAt(i, matrix);
        train.bogies.setMatrixAt(i, matrix);
        train.windows.setMatrixAt(i, car.loco ? new THREE.Matrix4().makeScale(0, 0, 0) : matrix);
        if (car.loco) {
            matrix.compose(position.set(p.x, p.y + 0.15, p.z), quaternion, scale.set(visible ? 1 : 0, visible ? 1 : 0, visible ? 3.2 : 0));
            const back = -car.length / 2 + 1.8; // cab at the back of the locomotive
            matrix.multiply(new THREE.Matrix4().makeTranslation(0, 0, back / 3.2));
            train.roofs.setMatrixAt(i, matrix);
        } else {
            train.roofs.setMatrixAt(i, new THREE.Matrix4().makeScale(0, 0, 0));
        }
    });
    train.windows.material.emissiveIntensity = night ? 1.6 : 0;
    [train.bodies, train.bogies, train.windows, train.roofs].forEach(m => { m.instanceMatrix.needsUpdate = true; });
}

function updateRoad(dt, night) {
    const road = life.road;
    if (!road) return;
    road.vehicles.forEach((car, i) => {
        car.s += car.direction * car.speed * dt;
        if (car.s > road.path.total) car.s -= road.path.total;
        if (car.s < 0) car.s += road.path.total;
        const p = samplePath(road.path, car.s, carPoint);
        const heading = p.heading + (car.direction < 0 ? Math.PI : 0);
        // Keep to the right-hand lane
        const lane = 1.3;
        const x = p.x - Math.cos(heading) * lane, z = p.z + Math.sin(heading) * lane;
        place(road.bodies, i, x, p.y + 0.1, z, heading, -p.grade * car.direction);
        place(road.lights, i, x, p.y + 0.1, z, heading, -p.grade * car.direction, 0, night ? 1 : 0.0001);
    });
    road.bodies.instanceMatrix.needsUpdate = road.lights.instanceMatrix.needsUpdate = true;
}

function updateBoats(dt, elapsed) {
    const fleet = life.boats;
    if (!fleet) return;
    fleet.boats.forEach((boat, i) => {
        if (boat.hidden) { place(fleet.hulls, i, 0, -500, 0, 0); place(fleet.sails, i, 0, -500, 0, 0); return; }
        // Look ahead: turn away from the shore, and from the circuit (never under a bridge: the mast would go
        // through the road). The distance to the road is checked a few times a second.
        const aheadX = boat.x + Math.sin(boat.heading) * 14, aheadZ = boat.z + Math.cos(boat.heading) * 14;
        boat.check = (boat.check || 0) - dt;
        if (boat.check <= 0) {
            boat.check = 0.3;
            boat.roadAhead = roadClearance(aheadX, aheadZ, 40) < 18;
            boat.roadNear = roadClearance(boat.x + Math.sin(boat.heading) * 4, boat.z + Math.cos(boat.heading) * 4, 30) < 12;
        }
        if (getGroundHeightAt(aheadX, aheadZ) > WATER_LEVEL - 1.0 || !insideTerrain(aheadX, aheadZ, 10) || boat.roadAhead) boat.turn = 0.5;
        else boat.turn *= Math.exp(-dt * 0.5);
        boat.heading += boat.turn * dt + Math.sin(elapsed * 0.1 + boat.phase) * 0.02 * dt;
        if (!boat.roadNear && getGroundHeightAt(boat.x + Math.sin(boat.heading) * 4, boat.z + Math.cos(boat.heading) * 4) < WATER_LEVEL - 0.8) {
            boat.x += Math.sin(boat.heading) * boat.speed * dt;
            boat.z += Math.cos(boat.heading) * boat.speed * dt;
        }
        const bob = Math.sin(elapsed * 1.3 + boat.phase) * 0.08, roll = Math.sin(elapsed * 0.9 + boat.phase) * 0.06;
        place(fleet.hulls, i, boat.x, WATER_LEVEL + bob, boat.z, boat.heading, 0, roll, 1.6);
        place(fleet.sails, i, boat.x, WATER_LEVEL + bob, boat.z, boat.heading, 0, roll - 0.08, 1.6);
    });
    fleet.hulls.instanceMatrix.needsUpdate = fleet.sails.instanceMatrix.needsUpdate = true;
}

function updateBalloons(dt, elapsed, visible, wind) {
    if (!life.balloons) return;
    const span = TERRAIN_SIZE * 0.45;
    life.balloons.forEach(balloon => {
        balloon.group.visible = visible;
        if (!visible) return;
        balloon.x += WIND.x * balloon.speed * wind * dt;
        balloon.z += Math.sin(elapsed * 0.05 + balloon.phase) * 0.4 * dt;
        if (balloon.x > span) {
            // Gone with the wind: a new one comes in upwind of the circuit
            const near = trackCurve.getPointAt(Math.random());
            balloon.x = near.x - rand(120, 200);
            balloon.z = near.z + rand(-60, 60);
        }
        balloon.group.position.set(balloon.x, balloon.y + Math.sin(elapsed * 0.15 + balloon.phase) * 4, balloon.z);
        balloon.group.rotation.y = elapsed * 0.03 + balloon.phase;
    });
}

function updateButterflies(dt, elapsed, active, around) {
    const flutter = life.butterflies;
    if (!flutter) return;
    flutter.forEach((b, i) => {
        if (!active) { b.alive = false; }
        else if (!b.alive || Math.hypot(b.x - around.x, b.z - around.z) > 45) {
            // (Re)appear near the kart, to the side of the road, over the grass
            for (let attempt = 0; attempt < 6; attempt++) {
                const angle = rand(0, 6.3), d = rand(6, 30);
                const x = around.x + Math.cos(angle) * d, z = around.z + Math.sin(angle) * d;
                const clear = roadClearance(x, z, 30);
                if (clear < 0.5 || clear > 25 || !dryLand(x, z)) continue;
                b.x = x; b.z = z; b.y = getGroundHeightAt(x, z) + rand(0.4, 1.8); b.alive = true;
                break;
            }
        }
        if (!b.alive) { place(life.butterflyL, i, 0, -500, 0, 0, 0, 0, 0.0001); place(life.butterflyR, i, 0, -500, 0, 0, 0, 0, 0.0001); return; }
        b.heading += (Math.sin(elapsed * 1.7 + b.phase) + rand(-1, 1)) * dt * 2;
        b.x += Math.sin(b.heading) * 1.2 * dt;
        b.z += Math.cos(b.heading) * 1.2 * dt;
        const ground = getGroundHeightAt(b.x, b.z);
        b.y = THREE.MathUtils.clamp(b.y + Math.sin(elapsed * 3.1 + b.phase) * 0.9 * dt, ground + 0.3, ground + 2.4);
        const flap = Math.sin(elapsed * 26 + b.phase) * 1.1;
        place(life.butterflyL, i, b.x, b.y, b.z, b.heading, 0, flap);
        place(life.butterflyR, i, b.x, b.y, b.z, b.heading, 0, -flap);
    });
    life.butterflyL.instanceMatrix.needsUpdate = life.butterflyR.instanceMatrix.needsUpdate = true;
}

function updateFireflies(dt, elapsed, active, around) {
    const cloud = life.fireflies;
    if (!cloud) return;
    life.fireflyState.forEach((fly, i) => {
        if (!active) { cloud.alpha[i] = 0; fly.alive = false; return; }
        if (!fly.alive || Math.hypot(cloud.pos[i * 3] - around.x, cloud.pos[i * 3 + 2] - around.z) > 60) {
            const angle = rand(0, 6.3), d = rand(8, 50);
            const x = around.x + Math.cos(angle) * d, z = around.z + Math.sin(angle) * d;
            if (roadClearance(x, z, 30) < 1 || !dryLand(x, z)) { cloud.alpha[i] = 0; return; }
            cloud.pos[i * 3] = x; cloud.pos[i * 3 + 1] = getGroundHeightAt(x, z) + rand(0.3, 2.5); cloud.pos[i * 3 + 2] = z;
            cloud.col[i * 3] = 0.75; cloud.col[i * 3 + 1] = 1.0; cloud.col[i * 3 + 2] = 0.35;
            cloud.size[i] = rand(0.25, 0.4);
            fly.alive = true;
        }
        cloud.pos[i * 3] += Math.sin(elapsed * 0.7 + fly.phase) * 0.35 * dt;
        cloud.pos[i * 3 + 1] += Math.sin(elapsed * 0.9 + fly.phase * 2) * 0.2 * dt;
        cloud.pos[i * 3 + 2] += Math.cos(elapsed * 0.6 + fly.phase) * 0.35 * dt;
        // Slow glow, now and then
        const pulse = Math.max(0, Math.sin(elapsed * 1.6 + fly.phase * 3));
        cloud.alpha[i] = Math.pow(pulse, 2);
    });
    cloudDirty(cloud);
}

function updateLeaves(dt, elapsed, active, camera, wind) {
    if (!life.leaves) return;
    // The leafy trees close to the camera (list refreshed once a second)
    life.nearTreesTimer = (life.nearTreesTimer ?? 0) - dt;
    if (life.nearTreesTimer <= 0) {
        life.nearTreesTimer = 1;
        const cx = camera.position.x, cz = camera.position.z;
        life.nearTrees = life.leafyTrees.filter(tree => (tree.x - cx) ** 2 + (tree.z - cz) ** 2 < 70 * 70);
    }
    const trees = life.nearTrees || [];
    life.leafState.forEach((leaf, i) => {
        if (!leaf.alive) {
            if (!active || !trees.length || Math.random() > dt * 1.5) { place(life.leaves, i, 0, -500, 0, 0, 0, 0, 0.0001); return; }
            const tree = trees[Math.floor(Math.random() * trees.length)];
            leaf.x = tree.x + rand(-tree.spread, tree.spread);
            leaf.z = tree.z + rand(-tree.spread, tree.spread);
            leaf.y = tree.y + tree.canopy + rand(-0.5, 0.8);
            leaf.alive = true; leaf.rest = 0;
        }
        const ground = getGroundHeightAt(leaf.x, leaf.z) + 0.03;
        if (leaf.y > ground) {
            // Falling: swaying side to side, drifting with the wind, tumbling
            leaf.y -= (0.7 + Math.sin(elapsed * 2.4 + leaf.phase) * 0.35) * dt;
            leaf.x += (WIND.x * 0.6 * wind + Math.sin(elapsed * 1.9 + leaf.phase) * 0.8) * dt;
            leaf.z += Math.cos(elapsed * 1.5 + leaf.phase) * 0.6 * dt;
            place(life.leaves, i, leaf.x, leaf.y, leaf.z, elapsed * leaf.spin, Math.sin(elapsed * 3 + leaf.phase) * 1.2, elapsed * leaf.spin * 0.7);
        } else {
            leaf.rest += dt;
            const s = Math.max(0.0001, 1 - Math.max(0, leaf.rest - 4) / 2);
            place(life.leaves, i, leaf.x, ground, leaf.z, leaf.phase, -Math.PI / 2, 0, s);
            if (leaf.rest > 6) leaf.alive = false;
        }
    });
    life.leaves.instanceMatrix.needsUpdate = true;
}

function updateNight(dt, elapsed, night) {
    // Windows: at night a house now and then lights up or goes dark (about two thirds stay lit)
    if (night && life.houses && life.houses.length) {
        life.windowTimer -= dt;
        if (life.windowTimer <= 0) {
            life.windowTimer = rand(1.5, 4);
            const house = pick(life.houses);
            if (house.data.glass) {
                const litShare = life.houses.filter(h => h.data.glass && h.data.glass.material === h.data.litMaterial).length / life.houses.length;
                const lightUp = Math.random() < (litShare < 0.65 ? 0.75 : 0.35);
                house.data.glass.material = lightUp ? house.data.litMaterial : house.data.darkMaterial;
            }
        }
    }
    // One street lamp flickers: steady for a while, then a burst of stutters
    const lamp = life.flickerLamp;
    if (lamp) {
        let level = 1;
        if (night) {
            if (lamp.burst > 0) {
                lamp.burst -= dt;
                level = Math.random() < 0.45 ? 0.08 : (0.6 + Math.random() * 0.4);
            } else {
                lamp.wait -= dt;
                if (lamp.wait <= 0) { lamp.burst = rand(0.4, 1.6); lamp.wait = rand(2, 7); }
            }
        }
        lamp.material.emissiveIntensity = lamp.base.emissiveIntensity * level;
    }
}

const rotorEuler = new THREE.Euler();
function updateTurbines(dt, elapsed, night, wind) {
    const t = life.turbines;
    if (t) {
        t.list.forEach((turbine, i) => {
            turbine.angle += turbine.speed * (0.6 + 0.5 * wind) * dt;
            // Rotor in front of the hub, facing the wind (blades turn in the y-z plane)

            matrix.compose(position.set(turbine.x - 2.4, turbine.y, turbine.z), quaternion.setFromEuler(rotorEuler.set(0, -Math.PI / 2, 0)), scale.set(1, 1, 1));
            matrix.multiply(new THREE.Matrix4().makeRotationZ(turbine.angle));
            t.rotors.setMatrixAt(i, matrix);
            // Red beacon on top, blinking at night
            const on = night && Math.sin(elapsed * 2.2) > 0.6;
            place(t.beacons, i, turbine.x, turbine.y + 1.0, turbine.z, 0, 0, 0, on ? 1 : 0.0001);
        });
        t.rotors.instanceMatrix.needsUpdate = t.beacons.instanceMatrix.needsUpdate = true;
    }
    if (life.windmill) life.windmill.sails.rotation.z += (0.25 + 0.2 * wind) * dt;
}

function updateFireworks(dt) {
    const cloud = life.fireworks;
    if (!cloud) return;
    life.fireworkShows = life.fireworkShows.filter(show => {
        show.timer -= dt;
        show.next -= dt;
        if (show.next <= 0 && show.timer > 0) { burst(show.centre); show.next = rand(0.15, 0.45); }
        return show.timer > -3;
    });
    let any = false;
    for (let i = 0; i < cloud.count; i++) {
        if (cloud.age[i] > cloud.life[i]) { cloud.alpha[i] = 0; continue; }
        any = true;
        cloud.age[i] += dt;
        const drag = Math.exp(-1.6 * dt);
        cloud.vel[i * 3] *= drag; cloud.vel[i * 3 + 1] = cloud.vel[i * 3 + 1] * drag - 4.5 * dt; cloud.vel[i * 3 + 2] *= drag;
        cloud.pos[i * 3] += cloud.vel[i * 3] * dt; cloud.pos[i * 3 + 1] += cloud.vel[i * 3 + 1] * dt; cloud.pos[i * 3 + 2] += cloud.vel[i * 3 + 2] * dt;
        const f = cloud.age[i] / cloud.life[i];
        cloud.alpha[i] = (1 - f) * (0.75 + 0.25 * Math.sin(cloud.age[i] * 40 + i)); // twinkling as it fades
    }
    if (any || life.fireworkShows.length) cloudDirty(cloud);
}
