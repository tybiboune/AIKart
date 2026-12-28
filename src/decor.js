import * as THREE from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { fbm, WATER_LEVEL, TERRAIN_SIZE } from './terrain.js';

// Dense scenery drawn with instancing: thousands of trees, bushes, rocks, reeds...
// Instances are split into spatial chunks so off-screen chunks are culled, and every
// mesh remembers its full instance count so the quality manager can thin it out.

// Instances are grouped in square chunks (90 m; 120 m on the big long-route terrains): off-screen ones are skipped,
// and each picks its own detail level
const DENSITY = 1.5; // multiplier on every count below (the quality manager thins it on slow machines)
// Distances (m) where objects switch to simpler models; small details simply stop being drawn.
// Around each switch the two models overlap over LOD_BAND metres and cross-fade with a dither pattern (no pop-in).
const LOD_NEAR = 85, LOD_FAR = 210, SMALL_DETAIL_RANGE = 120, LOD_BAND = 30; // wide bands: slow, smooth cross-fades

// Shared by every decor material: the main camera (for detail distances, also in the shadow pass), snow
const decorUniforms = {
    uSnow: { value: 0 },
    uViewPos: { value: new THREE.Vector3() },
    uLodScale: { value: 1 },
};
export function setDecorSnow(amount) { decorUniforms.uSnow.value = amount; }
// Vertex: distance of the instance to the camera
const decorVertexPars = /* glsl */`
    attribute float snowable;
    uniform float uLodScale;
    uniform vec3 uViewPos;
    varying float vSnowable, vSnowHeight, vSnowUp, vSnowJitter, vLodDist;
`;
const decorVertexMain = /* glsl */`
    vSnowable = snowable;
    vSnowHeight = position.y;
    vSnowUp = normal.y;
    vSnowJitter = 0.5;
    vLodDist = 0.0;
    #ifdef USE_INSTANCING
        vec2 instancePos = instanceMatrix[3].xz;
        vSnowJitter = fract(sin(dot(instancePos, vec2(12.9898, 78.233))) * 43758.5453);
        vLodDist = distance((modelMatrix * vec4(instanceMatrix[3].xyz, 1.0)).xyz, uViewPos) / uLodScale;
    #endif
`;
// Fragment: dithered fade in/out around the detail switch distances (same pattern on both sides = no gap, no overlap)
const decorFadePars = /* glsl */`
    uniform vec2 uLodIn, uLodOut;
    varying float vLodDist;
`;
const decorFadeMain = /* glsl */`
    {
        float dither = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
        float fadeIn = uLodIn.y > 0.0 ? smoothstep(uLodIn.x, uLodIn.y, vLodDist) : 1.0;
        float fadeOut = uLodOut.y > 0.0 ? smoothstep(uLodOut.x, uLodOut.y, vLodDist) : 0.0;
        if (dither >= fadeIn || dither < fadeOut) discard;
    }
`;

/** Fade band of one detail level: [fade-in start, end] and [fade-out start, end]; 0,0 = none */
function lodBands(level, small) {
    const band = (d) => [d - LOD_BAND / 2, d + LOD_BAND / 2];
    if (small) return { fadeIn: [0, 0], fadeOut: band(SMALL_DETAIL_RANGE) };
    return [
        { fadeIn: [0, 0], fadeOut: band(LOD_NEAR) },
        { fadeIn: band(LOD_NEAR), fadeOut: band(LOD_FAR) },
        { fadeIn: band(LOD_FAR), fadeOut: [0, 0] },
    ][level];
}

const decorMaterials = new Map();
/** One material per (detail level, small detail); they all share one shader program */
function getDecorMaterial(level, small) {
    const key = `${level}|${small}`;
    if (decorMaterials.has(key)) return decorMaterials.get(key);
    const bands = lodBands(level, small);
    const ownUniforms = {
        uLodIn: { value: new THREE.Vector2(...bands.fadeIn) },
        uLodOut: { value: new THREE.Vector2(...bands.fadeOut) },
    };
    const patchVertex = shader => {
        Object.assign(shader.uniforms, decorUniforms, ownUniforms);
        shader.vertexShader = decorVertexPars + shader.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\n' + decorVertexMain);
        shader.fragmentShader = decorFadePars + shader.fragmentShader.replace('void main() {', 'void main() {\n' + decorFadeMain);
    };

    const material = new THREE.MeshStandardMaterial({ vertexColors: true, flatShading: true, roughness: 0.9 });
    material.customProgramCacheKey = () => 'decor';
    // Snow on trees, bushes and rocks: grows from the top of each object downwards as uSnow goes 0 -> 1.
    // Only faces turned upwards catch snow; each instance gets a small random offset so they don't all whiten in sync.
    material.onBeforeCompile = shader => {
        patchVertex(shader);
        shader.fragmentShader = 'uniform float uSnow;\nvarying float vSnowable, vSnowHeight, vSnowUp, vSnowJitter;\n' +
            shader.fragmentShader.replace('#include <color_fragment>', `#include <color_fragment>
            if (uSnow > 0.001) {
                // Snow line comes down from about 6 m (tree tops) to the ground
                float snowLine = mix(6.5, -0.3, clamp(uSnow + (vSnowJitter - 0.5) * 0.25, 0.0, 1.0));
                float onTop = smoothstep(snowLine - 0.35, snowLine + 0.35, vSnowHeight);
                float facingUp = smoothstep(-0.05, 0.45, vSnowUp);
                diffuseColor.rgb = mix(diffuseColor.rgb, vec3(0.93, 0.96, 1.0), onTop * facingUp * vSnowable);
            }`);
    };
    // Shadows fade together with the trees
    const depth = new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking });
    depth.customProgramCacheKey = () => 'decor-depth';
    depth.onBeforeCompile = patchVertex;
    material.userData.depthMaterial = depth;
    decorMaterials.set(key, material);
    return material;
}
const lilyMaterial = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.5, side: THREE.DoubleSide });

// --- Geometry helpers: each prototype is one merged, non-indexed geometry with vertex colours ---
// snowable: 0 for wood (trunks, stems) which never turns white
function part(geometry, color, transform, snowable = 1) {
    const g = geometry.index ? geometry.toNonIndexed() : geometry;
    if (transform) {
        const m = new THREE.Matrix4();
        m.compose(
            new THREE.Vector3(...(transform.position || [0, 0, 0])),
            new THREE.Quaternion().setFromEuler(new THREE.Euler(...(transform.rotation || [0, 0, 0]))),
            new THREE.Vector3(...(transform.scale || [1, 1, 1]))
        );
        g.applyMatrix4(m);
    }
    g.deleteAttribute('uv');
    const c = new THREE.Color(color);
    const colors = new Float32Array(g.attributes.position.count * 3);
    for (let i = 0; i < colors.length; i += 3) { colors[i] = c.r; colors[i + 1] = c.g; colors[i + 2] = c.b; }
    g.setAttribute('color', new THREE.BufferAttribute(colors, 3));
    g.setAttribute('snowable', new THREE.BufferAttribute(new Float32Array(g.attributes.position.count).fill(snowable), 1));
    return g;
}
function lumpy(geometry, amount) {
    const p = geometry.attributes.position;
    const v = new THREE.Vector3();
    for (let i = 0; i < p.count; i++) {
        v.fromBufferAttribute(p, i);
        const k = 1 + (Math.sin(v.x * 4.1 + v.y * 2.3) + Math.cos(v.z * 3.7 - v.y * 1.9)) * amount;
        p.setXYZ(i, v.x * k, v.y * k, v.z * k);
    }
    return geometry;
}
const merge = parts => {
    const g = mergeGeometries(parts);
    g.computeVertexNormals();
    g.computeBoundingSphere();
    bakeVertexOcclusion(g);
    return g;
};

// Baked ambient occlusion in the vertex colours: darker towards the base of the model
// and on faces turned downwards (the underside of a canopy, the bottom of a rock)
function bakeVertexOcclusion(geometry) {
    const position = geometry.attributes.position, normal = geometry.attributes.normal, color = geometry.attributes.color;
    geometry.computeBoundingBox();
    const minY = geometry.boundingBox.min.y, height = Math.max(0.01, geometry.boundingBox.max.y - minY);
    for (let i = 0; i < position.count; i++) {
        const h = (position.getY(i) - minY) / height;
        const lowFactor = 0.62 + 0.38 * Math.min(1, h * 1.6);
        const facing = 0.78 + 0.22 * (normal.getY(i) * 0.5 + 0.5);
        const occlusion = lowFactor * facing;
        color.setXYZ(i, color.getX(i) * occlusion, color.getY(i) * occlusion, color.getZ(i) * occlusion);
    }
    color.needsUpdate = true;
}

let prototypes = null;
function getPrototypes() {
    if (prototypes) return prototypes;
    const trunk = 0x6b4423;
    prototypes = {
        pine: merge([
            part(new THREE.CylinderGeometry(0.16, 0.26, 1.4, 6), trunk, { position: [0, 0.7, 0] }, 0),
            part(new THREE.ConeGeometry(1.7, 2.3, 7), 0x2f6b2f, { position: [0, 2.1, 0] }),
            part(new THREE.ConeGeometry(1.25, 2.0, 7), 0x347534, { position: [0, 3.25, 0], rotation: [0, 0.4, 0] }),
            part(new THREE.ConeGeometry(0.8, 1.6, 7), 0x3a7d38, { position: [0, 4.3, 0], rotation: [0, 0.9, 0] }),
        ]),
        broadleaf: merge([
            part(new THREE.CylinderGeometry(0.2, 0.3, 2.0, 6), trunk, { position: [0, 1.0, 0] }, 0),
            part(lumpy(new THREE.IcosahedronGeometry(1.35, 0), 0.06), 0x4f9a3a, { position: [0, 2.8, 0] }),
            part(lumpy(new THREE.IcosahedronGeometry(1.0, 0), 0.06), 0x5aa540, { position: [0.8, 2.4, 0.3] }),
            part(lumpy(new THREE.IcosahedronGeometry(0.95, 0), 0.06), 0x468f35, { position: [-0.7, 2.5, -0.4] }),
        ]),
        birch: merge([
            part(new THREE.CylinderGeometry(0.1, 0.14, 3.4, 5), 0xe6e2d8, { position: [0, 1.7, 0] }, 0),
            part(new THREE.CylinderGeometry(0.11, 0.11, 0.25, 5), 0x2c2a28, { position: [0, 1.3, 0] }, 0),
            part(new THREE.CylinderGeometry(0.105, 0.105, 0.2, 5), 0x2c2a28, { position: [0, 2.3, 0] }, 0),
            part(lumpy(new THREE.IcosahedronGeometry(1.0, 0), 0.08), 0x8fc04a, { position: [0, 3.6, 0], scale: [1, 1.4, 1] }),
        ]),
        bush: merge([
            part(lumpy(new THREE.IcosahedronGeometry(0.65, 0), 0.08), 0x3f7f2f, { position: [0, 0.45, 0] }),
            part(lumpy(new THREE.IcosahedronGeometry(0.5, 0), 0.08), 0x4a8c35, { position: [0.55, 0.35, 0.2] }),
            part(lumpy(new THREE.IcosahedronGeometry(0.45, 0), 0.08), 0x386f29, { position: [-0.45, 0.3, -0.25] }),
        ]),
        rock: merge([part(lumpy(new THREE.IcosahedronGeometry(0.8, 0), 0.12), 0x8a8782, { scale: [1, 0.65, 1] })]),
        boulder: merge([part(lumpy(new THREE.IcosahedronGeometry(1.8, 1), 0.07), 0x7e7b75, { scale: [1.2, 0.75, 1] })]),
        reeds: merge([0, 1, 2, 3, 4].flatMap(i => {
            const x = Math.cos(i * 1.3) * 0.25, z = Math.sin(i * 2.1) * 0.25, h = 1.1 + (i % 3) * 0.25;
            return [
                part(new THREE.CylinderGeometry(0.025, 0.035, h, 3), 0x5f8f3a, { position: [x, h / 2, z], rotation: [x * 0.4, 0, z * 0.4] }, 0),
                part(new THREE.CylinderGeometry(0.06, 0.06, 0.28, 5), 0x5a3a20, { position: [x * 1.2, h - 0.1, z * 1.2] }, 0),
            ];
        })),
        lily: merge([
            part(new THREE.CircleGeometry(0.55, 9, 0.3, Math.PI * 2 - 0.6), 0x4f8f3a, { rotation: [-Math.PI / 2, 0, 0] }),
            part(new THREE.IcosahedronGeometry(0.13, 0), 0xffb6d5, { position: [0.15, 0.08, 0.1] }),
        ]),
        mushroom: merge([
            part(new THREE.CylinderGeometry(0.07, 0.09, 0.3, 6), 0xf2ead8, { position: [0, 0.15, 0] }, 0),
            part(new THREE.SphereGeometry(0.22, 8, 4, 0, Math.PI * 2, 0, Math.PI / 2), 0xd63a2e, { position: [0, 0.28, 0] }),
        ]),
        log: merge([
            part(new THREE.CylinderGeometry(0.32, 0.36, 3.2, 7), 0x6e4a2a, { position: [0, 0.3, 0], rotation: [0, 0, Math.PI / 2] }),
            part(new THREE.CircleGeometry(0.32, 7), 0xc79a63, { position: [1.61, 0.3, 0], rotation: [0, Math.PI / 2, 0] }),
        ]),
        stump: merge([
            part(new THREE.CylinderGeometry(0.38, 0.5, 0.55, 7), 0x6b4423, { position: [0, 0.27, 0] }, 0),
            part(new THREE.CircleGeometry(0.38, 7), 0xc79a63, { position: [0, 0.551, 0], rotation: [-Math.PI / 2, 0, 0] }),
        ]),
    };
    // Simplified versions for distance: [medium, far]. null = not drawn at that distance (small details)
    const trunkColor = 0x6b4423;
    prototypes.lod = {
        pine: [
            merge([
                part(new THREE.CylinderGeometry(0.18, 0.26, 1.4, 4), trunkColor, { position: [0, 0.7, 0] }, 0),
                part(new THREE.ConeGeometry(1.6, 2.8, 5), 0x2f6b2f, { position: [0, 2.3, 0] }),
                part(new THREE.ConeGeometry(1.0, 2.2, 5), 0x3a7d38, { position: [0, 3.9, 0] }),
            ]),
            merge([part(new THREE.ConeGeometry(1.6, 4.6, 4), 0x2f6b2f, { position: [0, 2.6, 0] })]),
        ],
        broadleaf: [
            merge([
                part(new THREE.CylinderGeometry(0.22, 0.3, 2.0, 4), trunkColor, { position: [0, 1.0, 0] }, 0),
                part(new THREE.IcosahedronGeometry(1.7, 0), 0x4f9a3a, { position: [0.1, 2.8, 0] }),
            ]),
            merge([part(new THREE.OctahedronGeometry(1.9, 0), 0x4f9a3a, { position: [0, 2.6, 0], scale: [1, 0.9, 1] })]),
        ],
        birch: [
            merge([
                part(new THREE.CylinderGeometry(0.1, 0.14, 3.4, 4), 0xe6e2d8, { position: [0, 1.7, 0] }, 0),
                part(new THREE.IcosahedronGeometry(1.0, 0), 0x8fc04a, { position: [0, 3.6, 0], scale: [1, 1.4, 1] }),
            ]),
            merge([part(new THREE.ConeGeometry(0.9, 3.4, 4), 0x8fc04a, { position: [0, 3.0, 0] })]),
        ],
        boulder: [
            merge([part(new THREE.IcosahedronGeometry(1.8, 0), 0x7e7b75, { scale: [1.2, 0.75, 1] })]),
            merge([part(new THREE.OctahedronGeometry(1.8, 0), 0x7e7b75, { scale: [1.2, 0.7, 1] })]),
        ],
    };
    return prototypes;
}

const smooth = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };

/**
 * heightAt(x, z), closest(x, z) -> { t, distance }, isTInTunnel(t), splatAt(x, z) -> [grass, meadow, sand, rock]
 */
/**
 * around: optional track samples: instances are then scattered in a corridor along the road (long routes)
 * countScale: multiplier on every count (bigger areas); densityAt(x, z, h): optional local multiplier (towns, beaches, forests)
 */
export function buildDenseDecor({ heightAt, closest, isTInTunnel, splatAt, trackWidth, widthAt = null, around = null, countScale = 1, densityAt = null }) {
    // On long routes the open sea mirrors a huge area: only the terrain and buildings go into its reflection
    const mainCameraOnly = !!around;
    const protos = getPrototypes();
    const seed = Math.floor(Math.random() * 100000);
    const group = new THREE.Group();
    group.name = 'DenseDecor';
    const half = trackWidth / 2;
    const area = TERRAIN_SIZE / 2 - 25;

    // Rules per kind: count, clearance from the road, acceptance probability, placement details
    const forest = (x, z) => fbm(x / 85, z / 85, seed, 3);
    const kinds = [
        { name: 'pine', count: 2800, clear: 4.5, shadow: true, scale: [0.7, 1.7],
          chance: (x, z, h, s) => (s[3] > 0.55 ? 0.1 : 1) * smooth(-0.15, 0.35, forest(x, z)) * (h > 5 ? 1 : 0.55) },
        { name: 'broadleaf', count: 1900, clear: 4.5, shadow: true, scale: [0.7, 1.5],
          chance: (x, z, h, s) => (s[3] > 0.5 ? 0.05 : 1) * smooth(-0.35, 0.15, forest(x, z)) * (h < 14 ? 1 : 0.3) },
        { name: 'birch', count: 800, clear: 4.0, shadow: true, scale: [0.8, 1.3],
          chance: (x, z, h, s) => (s[1] > 0.4 ? 0.8 : 0.25) * (s[3] > 0.5 ? 0 : 1) },
        { name: 'bush', count: 2600, clear: 2.5, shadow: false, scale: [0.6, 1.5], smallDetail: true,
          chance: (x, z, h, s) => (s[3] > 0.6 ? 0.15 : 0.8) * (0.4 + smooth(-0.4, 0.3, forest(x, z))) },
        { name: 'rock', count: 1500, clear: 2.0, shadow: false, scale: [0.5, 1.6], tilt: 0.5, sink: 0.15, smallDetail: true,
          chance: (x, z, h, s) => 0.08 + s[3] * 0.9 + s[2] * 0.2 },
        { name: 'boulder', count: 320, clear: 5.0, shadow: true, scale: [0.7, 2.0], tilt: 0.4, sink: 0.5,
          chance: (x, z, h, s) => 0.02 + s[3] * 0.9 },
        { name: 'reeds', count: 1800, clear: 2.0, shadow: false, scale: [0.8, 1.3], water: 'shore', smallDetail: true,
          chance: () => 1 },
        { name: 'lily', count: 600, clear: 3.0, shadow: false, scale: [0.6, 1.4], water: 'surface', material: lilyMaterial, smallDetail: true,
          chance: () => 1 },
        { name: 'mushroom', count: 900, clear: 2.0, shadow: false, scale: [0.6, 1.6], smallDetail: true,
          chance: (x, z) => smooth(0.0, 0.4, forest(x, z)) },
        { name: 'log', count: 160, clear: 4.0, shadow: true, scale: [0.7, 1.2], sink: 0.1, smallDetail: true,
          chance: (x, z) => 0.2 + smooth(-0.1, 0.4, forest(x, z)) },
        { name: 'stump', count: 320, clear: 3.0, shadow: false, scale: [0.6, 1.3], sink: 0.05, smallDetail: true,
          chance: (x, z) => 0.3 + smooth(-0.1, 0.4, forest(x, z)) },
    ];

    const matrix = new THREE.Matrix4();
    const position = new THREE.Vector3();
    const quaternion = new THREE.Quaternion();
    const euler = new THREE.Euler();
    const scale = new THREE.Vector3();
    const color = new THREE.Color();
    const CHUNKS = Math.ceil(TERRAIN_SIZE / (TERRAIN_SIZE > 900 ? 120 : 90));
    const chunkSize = TERRAIN_SIZE / CHUNKS;
    const lodRecords = [];
    group.userData.lodRecords = lodRecords;

    kinds.forEach(kind => {
        const chunks = new Map(); // chunk index -> array of [matrix elements..., tint]
        const target = Math.round(kind.count * DENSITY * countScale);
        let placed = 0;
        for (let attempt = 0; attempt < target * 12 && placed < target; attempt++) {
            let x = (Math.random() * 2 - 1) * area, z = (Math.random() * 2 - 1) * area;
            if (around) {
                const p = around[Math.floor(Math.random() * around.length)];
                const angle = Math.random() * Math.PI * 2, r = Math.sqrt(Math.random()) * 330;
                x = p.x + Math.cos(angle) * r; z = p.z + Math.sin(angle) * r;
                if (Math.abs(x) > area || Math.abs(z) > area) continue;
            }
            const h = heightAt(x, z);
            let y = h;
            if (kind.water === 'surface') {
                if (h > WATER_LEVEL - 0.7) continue;
                y = WATER_LEVEL + 0.03;
            } else if (kind.water === 'shore') {
                if (h < WATER_LEVEL - 0.5 || h > WATER_LEVEL + 0.9) continue;
            } else if (h < WATER_LEVEL + 0.4) {
                continue;
            }
            const c = closest(x, z);
            const roadHalf = widthAt && c.distance < 100 ? widthAt(c.t) / 2 : half;
            if (c.distance < roadHalf + kind.clear) continue;
            if (c.distance < roadHalf + 10 && isTInTunnel(c.t)) continue; // keep the tunnel mounds clear
            const s = splatAt(x, z);
            if (Math.random() > kind.chance(x, z, h, s) * (densityAt ? densityAt(x, z, h) : 1)) continue;

            const sc = kind.scale[0] + Math.random() * (kind.scale[1] - kind.scale[0]);
            const tilt = kind.tilt || 0.06;
            euler.set((Math.random() - 0.5) * tilt, Math.random() * Math.PI * 2, (Math.random() - 0.5) * tilt);
            quaternion.setFromEuler(euler);
            scale.set(sc, sc * (0.85 + Math.random() * 0.3), sc);
            position.set(x, y - (kind.sink || 0) * sc, z);
            matrix.compose(position, quaternion, scale);

            const cx = Math.min(CHUNKS - 1, Math.floor((x + TERRAIN_SIZE / 2) / chunkSize));
            const cz = Math.min(CHUNKS - 1, Math.floor((z + TERRAIN_SIZE / 2) / chunkSize));
            const key = cz * CHUNKS + cx;
            if (!chunks.has(key)) chunks.set(key, []);
            chunks.get(key).push(matrix.clone(), 0.82 + Math.random() * 0.3);
            placed++;
        }

        chunks.forEach(entries => {
            const n = entries.length / 2;
            const center = new THREE.Vector3();
            for (let i = 0; i < n; i++) center.add(position.setFromMatrixPosition(entries[i * 2]));
            center.divideScalar(n);
            // Level 0 = full model; 1 and 2 = simplified (trees, boulders) or nothing (small details)
            const levels = [protos[kind.name], ...(protos.lod[kind.name] || [null, null])];
            let spread = 0;
            for (let i = 0; i < n; i++) spread = Math.max(spread, position.setFromMatrixPosition(entries[i * 2]).distanceTo(center));
            const record = { center, radius: spread + 4, small: !!kind.smallDetail, meshes: [] };
            const tints = [];
            for (let i = 0; i < n; i++) tints.push(color.clone().setRGB(entries[i * 2 + 1], entries[i * 2 + 1] * (0.95 + Math.random() * 0.1), entries[i * 2 + 1]));
            levels.forEach((geometry, level) => {
                if (!geometry) { record.meshes.push(null); return; }
                const material = kind.material || getDecorMaterial(level, !!kind.smallDetail);
                const mesh = new THREE.InstancedMesh(geometry, material, n);
                if (material.userData.depthMaterial) mesh.customDepthMaterial = material.userData.depthMaterial;
                for (let i = 0; i < n; i++) {
                    mesh.setMatrixAt(i, entries[i * 2]);
                    mesh.setColorAt(i, tints[i]);
                }
                mesh.instanceMatrix.needsUpdate = true;
                mesh.instanceColor.needsUpdate = true;
                mesh.computeBoundingSphere();
                mesh.castShadow = kind.shadow && level < 2;
                mesh.receiveShadow = kind.name !== 'lily';
                mesh.userData.fullCount = n;
                mesh.name = level === 0 ? `decor-${kind.name}` : `decor-${kind.name}@${level}`;
                mesh.visible = level === 0;
                if (kind.smallDetail || mainCameraOnly) mesh.layers.set(1); // seen by the player, skipped by the water reflections
                group.add(mesh);
                record.meshes.push(mesh);
            });
            lodRecords.push(record);
        });
    });
    return group;
}

// Thins every quality-scalable instanced mesh under root (instances are in random order)
// Distances (m) where objects switch to simpler models; small details simply stop being drawn
const CHUNK_HALF_DIAGONAL = 90 * 0.7; // fallback (each chunk normally records its own radius)
/**
 * Picks the detail level of every decor chunk from its distance to the camera.
 * distanceScale > 1 keeps detail further away (e.g. 0.6 during the high flyover = simpler sooner).
 * maxDistance: chunks entirely beyond it (lost in the fog) are not drawn at all
 */
export function updateDecorLOD(root, cameraPosition, distanceScale = 1, maxDistance = Infinity) {
    if (!root) return;
    decorUniforms.uViewPos.value.copy(cameraPosition);
    decorUniforms.uLodScale.value = distanceScale;
    const half = LOD_BAND / 2;
    root.children.forEach(child => {
        const records = child.userData.lodRecords;
        if (!records) return;
        for (const record of records) {
            // Closest and furthest instance the chunk may hold: a level is drawn if any instance may need it
            // (each instance then fades itself in or out in the shader)
            const centerDistance = record.center.distanceTo(cameraPosition);
            const radius = record.radius ?? CHUNK_HALF_DIAGONAL;
            if (centerDistance - radius > maxDistance) {
                record.meshes.forEach(mesh => { if (mesh) mesh.visible = false; });
                continue;
            }
            const nearest = Math.max(0, centerDistance - radius) / distanceScale;
            const furthest = (centerDistance + radius) / distanceScale;
            if (record.small) {
                const near = nearest < SMALL_DETAIL_RANGE + half;
                record.meshes.forEach(mesh => { if (mesh) mesh.visible = near; });
                continue;
            }
            const [full, medium, far] = record.meshes;
            if (full) full.visible = nearest < LOD_NEAR + half;
            if (medium) medium.visible = nearest < LOD_FAR + half && furthest > LOD_NEAR - half;
            if (far) far.visible = furthest > LOD_FAR - half;
        }
    });
}

export function applyDecorDensity(root, fraction) {
    if (!root) return;
    root.traverse(object => {
        if (object.isInstancedMesh && object.userData.fullCount !== undefined) {
            object.count = Math.max(0, Math.floor(object.userData.fullCount * fraction));
        }
    });
}

// Removes decor instances standing where houses (or other objects) were placed afterwards.
// areas: [{ x, z, radius }]
export function clearDecorAround(root, areas) {
    if (!root || !areas.length) return;
    const matrix = new THREE.Matrix4();
    const position = new THREE.Vector3();
    const hidden = new THREE.Matrix4().makeScale(0, 0, 0);
    root.traverse(object => {
        if (!object.isInstancedMesh || object.userData.fullCount === undefined) return;
        let changed = false;
        for (let i = 0; i < object.userData.fullCount; i++) {
            object.getMatrixAt(i, matrix);
            position.setFromMatrixPosition(matrix);
            for (const area of areas) {
                const dx = position.x - area.x, dz = position.z - area.z;
                if (dx * dx + dz * dz < area.radius * area.radius) {
                    object.setMatrixAt(i, hidden.clone().setPosition(position.x, position.y, position.z));
                    changed = true;
                    break;
                }
            }
        }
        if (changed) object.instanceMatrix.needsUpdate = true;
    });
}
