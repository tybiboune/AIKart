import * as THREE from 'three';
import { addNightLights } from './nightlights.js';
import { Water } from 'three/addons/objects/Water.js';
import { createGrassTexture, createMeadowTexture, createSandTexture, createRockTexture } from './textures.js';
import { currentQuality } from './quality.js';

// Terrain around the track: hills and ridges away from the road, lakes in hollows,
// and several ground types blended in the shader (grass, meadow, sand/dirt, rock).

export const WATER_LEVEL = -2.2;
// Size of the terrain of the current level (bigger for the long one-lap routes)
export let TERRAIN_SIZE = 900;
export let TERRAIN_SEGMENTS = 180;
const terrainSizeUniform = { value: TERRAIN_SIZE };
const snowLineUniform = { value: 1e5 }; // height above which mountains are always white
export function setTerrainScale(size, segments) {
    TERRAIN_SIZE = size;
    TERRAIN_SEGMENTS = segments;
    terrainSizeUniform.value = size;
}
export function setSnowLine(height) { snowLineUniform.value = height; }
const OUTER_GROUND_Y = -0.6;
// The ground never comes closer than this below the road surface
const ROAD_CLEARANCE = 1.0;

// Fog that never quite covers a surface: the open sea and the far land keep a hint of their colour at the horizon
// (the fog takes the colour of the sky near the horizon, so they melt into it)
export const CAPPED_FOG_FRAGMENT = `#ifdef USE_FOG
    float fogFactor = min( smoothstep( fogNear, fogFar, vFogDepth ), 0.96 );
    gl_FragColor.rgb = mix( gl_FragColor.rgb, fogColor, fogFactor );
#endif`;

// --- Value noise ---
function hash(ix, iz, seed) {
    let h = (Math.imul(ix, 374761393) + Math.imul(iz, 668265263) + Math.imul(seed, 982451653)) | 0;
    h = Math.imul(h ^ (h >>> 13), 1274126177);
    h ^= h >>> 16;
    return (h >>> 0) / 4294967295;
}
function valueNoise(x, z, seed) {
    const ix = Math.floor(x), iz = Math.floor(z);
    const fx = x - ix, fz = z - iz;
    const ux = fx * fx * (3 - 2 * fx), uz = fz * fz * (3 - 2 * fz);
    const a = hash(ix, iz, seed), b = hash(ix + 1, iz, seed);
    const c = hash(ix, iz + 1, seed), d = hash(ix + 1, iz + 1, seed);
    return ((a * (1 - ux) + b * ux) * (1 - uz) + (c * (1 - ux) + d * ux) * uz) * 2 - 1;
}
// Fractal noise in [-1, 1]
export function fbm(x, z, seed, octaves = 4) {
    let sum = 0, amp = 0.5, freq = 1, norm = 0;
    for (let o = 0; o < octaves; o++) {
        sum += valueNoise(x * freq, z * freq, seed + o * 17) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    return sum / norm;
}
const smoothstep = (a, b, x) => {
    const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
    return t * t * (3 - 2 * t);
};

// --- Splat material ---
// --- Baked ambient occlusion for the ground ---
// One texture over the whole terrain, computed once per level:
//  - "horizon" occlusion: hollows and valley floors are darker (from the height field)
//  - contact occlusion around everything standing on the ground (trees, rocks, houses, pillars)
//  - at the foot of the track's side walls
// The terrain shader uses it on the sky/ambient light, and partly on the sun light.
const AO_SIZE = 1024;
const whiteTexture = (() => {
    const t = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1, THREE.RGBAFormat);
    t.needsUpdate = true;
    return t;
})();
const aoUniform = { value: whiteTexture };
let aoTexture = null;

/**
 * occluders: [{ x, z, radius, strength }] (strength 0..1 = darkening at the centre)
 * walls: [{ x, z, nx, nz, height }] points along the foot of the track walls, (nx, nz) pointing away from the road
 */
export function bakeGroundOcclusion({ heightAt, occluders, walls }) {
    const n = AO_SIZE;
    const cell = TERRAIN_SIZE / n;
    const ao = new Float32Array(n * n).fill(1);
    const toTexel = v => (v + TERRAIN_SIZE / 2) / cell;

    // Horizon occlusion on a coarse grid, then interpolated
    const coarse = 160;
    const coarseCell = TERRAIN_SIZE / coarse;
    const horizon = new Float32Array((coarse + 1) * (coarse + 1));
    const distances = [4, 9, 16, 28, 45];
    for (let iz = 0; iz <= coarse; iz++) {
        for (let ix = 0; ix <= coarse; ix++) {
            const x = ix * coarseCell - TERRAIN_SIZE / 2, z = iz * coarseCell - TERRAIN_SIZE / 2;
            const h0 = heightAt(x, z);
            let occlusion = 0;
            for (let d = 0; d < 8; d++) {
                const a = (d / 8) * Math.PI * 2, dx = Math.cos(a), dz = Math.sin(a);
                let maxSlope = 0;
                for (const r of distances) maxSlope = Math.max(maxSlope, (heightAt(x + dx * r, z + dz * r) - h0) / r);
                occlusion += maxSlope / Math.sqrt(1 + maxSlope * maxSlope); // sine of the horizon angle
            }
            horizon[iz * (coarse + 1) + ix] = Math.max(0.5, 1 - (occlusion / 8) * 1.1);
        }
    }
    for (let iz = 0; iz < n; iz++) {
        const fz = (iz + 0.5) * cell / coarseCell, cz = Math.min(coarse - 1, Math.floor(fz)), tz = fz - cz;
        for (let ix = 0; ix < n; ix++) {
            const fx = (ix + 0.5) * cell / coarseCell, cx = Math.min(coarse - 1, Math.floor(fx)), tx = fx - cx;
            const row = coarse + 1;
            const h = (horizon[cz * row + cx] * (1 - tx) + horizon[cz * row + cx + 1] * tx) * (1 - tz)
                    + (horizon[(cz + 1) * row + cx] * (1 - tx) + horizon[(cz + 1) * row + cx + 1] * tx) * tz;
            ao[iz * n + ix] = h;
        }
    }

    // Contact occlusion: soft dark disc around each object's base (no stacking: the darkest wins)
    const contact = new Float32Array(n * n).fill(1);
    const splat = (x, z, radius, strength) => {
        const cx = toTexel(x), cz = toTexel(z), r = radius / cell;
        const x0 = Math.max(0, Math.floor(cx - r)), x1 = Math.min(n - 1, Math.ceil(cx + r));
        const z0 = Math.max(0, Math.floor(cz - r)), z1 = Math.min(n - 1, Math.ceil(cz + r));
        for (let iz = z0; iz <= z1; iz++) {
            for (let ix = x0; ix <= x1; ix++) {
                const d = Math.hypot(ix + 0.5 - cx, iz + 0.5 - cz) / r;
                if (d >= 1) continue;
                const f = 1 - strength * (1 - d) * (1 - d);
                const i = iz * n + ix;
                if (f < contact[i]) contact[i] = f;
            }
        }
    };
    occluders.forEach(o => splat(o.x, o.z, o.radius, o.strength));
    // Wall feet: darker close to the wall, fading over ~4 m; taller walls darken more
    walls.forEach(w => {
        const strength = Math.min(0.5, 0.12 + w.height * 0.07);
        splat(w.x + w.nx * 0.8, w.z + w.nz * 0.8, 3.2, strength);
    });

    const data = new Uint8Array(n * n * 4);
    for (let i = 0; i < n * n; i++) {
        const v = Math.round(Math.max(0, Math.min(1, ao[i] * contact[i])) * 255);
        data[i * 4] = data[i * 4 + 1] = data[i * 4 + 2] = v;
        data[i * 4 + 3] = 255;
    }
    if (aoTexture) aoTexture.dispose();
    aoTexture = new THREE.DataTexture(data, n, n, THREE.RGBAFormat);
    aoTexture.magFilter = THREE.LinearFilter;
    aoTexture.minFilter = THREE.LinearMipmapLinearFilter;
    aoTexture.generateMipmaps = true;
    aoTexture.needsUpdate = true;
    aoUniform.value = aoTexture;
}

let terrainMaterial = null;
const snowUniform = { value: 0 };
// 0..1: snow lying on the flatter ground
export function setTerrainSnow(amount) { snowUniform.value = amount; }
function getTerrainMaterial() {
    if (terrainMaterial) return terrainMaterial;
    const textures = {
        tGrass: createGrassTexture(),
        tMeadow: createMeadowTexture(),
        tSand: createSandTexture(),
        tRock: createRockTexture(),
    };
    terrainMaterial = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1.0, metalness: 0.0 });
    terrainMaterial.customProgramCacheKey = () => 'terrain-splat';
    terrainMaterial.onBeforeCompile = shader => {
        Object.entries(textures).forEach(([name, texture]) => { shader.uniforms[name] = { value: texture }; });
        shader.uniforms.uSnow = snowUniform;
        shader.uniforms.tAO = aoUniform;
        shader.uniforms.uTerrainSize = terrainSizeUniform;
        shader.uniforms.uSnowLine = snowLineUniform;
        shader.vertexShader = 'attribute vec4 splat;\nvarying vec4 vSplat;\nvarying vec3 vTerrainPos;\nvarying float vUpness;\n' +
            shader.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>\n vSplat = splat;\n vTerrainPos = position;\n vUpness = normal.y;');
        shader.fragmentShader = 'uniform sampler2D tGrass;\nuniform sampler2D tMeadow;\nuniform sampler2D tSand;\nuniform sampler2D tRock;\nuniform float uSnow;\nuniform sampler2D tAO;\nuniform float uTerrainSize;\nuniform float uSnowLine;\nvarying vec4 vSplat;\nvarying vec3 vTerrainPos;\nvarying float vUpness;\n' +
            shader.fragmentShader.replace('#include <map_fragment>', `
                vec2 tuv = vTerrainPos.xz * 0.16;
                vec4 w = vSplat / max(vSplat.x + vSplat.y + vSplat.z + vSplat.w, 0.001);
                // Two scales per layer hide the tiling
                vec3 cGrass = mix(texture2D(tGrass, tuv).rgb, texture2D(tGrass, tuv * 0.21 + 0.37).rgb, 0.45);
                vec3 cMeadow = mix(texture2D(tMeadow, tuv * 0.8).rgb, texture2D(tMeadow, tuv * 0.17 + 0.61).rgb, 0.4);
                vec3 cSand = mix(texture2D(tSand, tuv * 0.9).rgb, texture2D(tSand, tuv * 0.23 + 0.11).rgb, 0.35);
                vec3 cRock = mix(texture2D(tRock, tuv * 0.4).rgb, texture2D(tRock, tuv * 0.1 + 0.29).rgb, 0.5);
                diffuseColor.rgb *= cGrass * w.x + cMeadow * w.y + cSand * w.z + cRock * w.w;
                // Snow settles on the flatter ground
                float snowMask = clamp(uSnow * smoothstep(0.55, 0.85, vUpness) * 1.15, 0.0, 1.0);
                // High peaks are always snowy (only the less steep faces hold it)
                float peakSnow = smoothstep(uSnowLine, uSnowLine + 30.0, vTerrainPos.y + (vSplat.x - vSplat.w) * 8.0) * smoothstep(0.35, 0.7, vUpness);
                snowMask = max(snowMask, peakSnow);
                diffuseColor.rgb = mix(diffuseColor.rgb, vec3(0.92, 0.95, 1.0), snowMask);
                // Lake bed: darker and greener under water; wet, darker ground just above the waterline
                float underwater = 1.0 - smoothstep(${(WATER_LEVEL - 1.5).toFixed(2)}, ${(WATER_LEVEL + 0.1).toFixed(2)}, vTerrainPos.y);
                diffuseColor.rgb = mix(diffuseColor.rgb, diffuseColor.rgb * vec3(0.42, 0.58, 0.6), underwater);
                float wetShore = (1.0 - smoothstep(${(WATER_LEVEL + 0.05).toFixed(2)}, ${(WATER_LEVEL + 0.7).toFixed(2)}, vTerrainPos.y)) * (1.0 - underwater);
                diffuseColor.rgb *= 1.0 - 0.32 * wetShore;
            `).replace('#include <aomap_fragment>', `
                // Baked occlusion: full effect on sky/ambient light, half on the sun
                float bakedAO = texture2D(tAO, vTerrainPos.xz / uTerrainSize + 0.5).r;
                reflectedLight.indirectDiffuse *= bakedAO;
                reflectedLight.directDiffuse *= mix(1.0, bakedAO, 0.5);
            `);
    };
    addNightLights(terrainMaterial); // street lamps and headlights light the ground
    return terrainMaterial;
}

let waterMaterial = null;
function getWaterMaterial() {
    if (!waterMaterial) {
        waterMaterial = new THREE.MeshStandardMaterial({ color: 0x2c7896, roughness: 0.06, metalness: 0.25, transparent: true, opacity: 0.86 });
    }
    return waterMaterial;
}

// Tileable ripple normal map: many waves across a wide range of sizes (small ones weaker, as on real
// water), so the surface doesn't read as a repeating pattern. Built once per session.
let waterNormalTexture = null;
function getWaterNormalTexture() {
    if (waterNormalTexture) return waterNormalTexture;
    const size = 512;
    const waves = [];
    for (let i = 0; i < 48; i++) {
        let kx = 0, ky = 0;
        while (kx === 0 && ky === 0) { kx = Math.round((Math.random() - 0.5) * 48); ky = Math.round((Math.random() - 0.5) * 48); }
        const k = Math.hypot(kx, ky);
        waves.push({ kx, ky, phase: Math.random() * Math.PI * 2, amp: (0.6 + Math.random() * 0.8) / Math.pow(k, 1.6) });
    }
    const slopes = new Float32Array(size * size * 2);
    let sumSquares = 0;
    for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
            const u = x / size, v = y / size;
            let dx = 0, dy = 0;
            for (const w of waves) {
                const c = Math.cos(2 * Math.PI * (w.kx * u + w.ky * v) + w.phase) * w.amp * 2 * Math.PI;
                dx += c * w.kx; dy += c * w.ky;
            }
            const i = (y * size + x) * 2;
            slopes[i] = dx; slopes[i + 1] = dy;
            sumSquares += dx * dx + dy * dy;
        }
    }
    const scale = 0.32 / Math.sqrt(sumSquares / (size * size)); // average slope of the ripples
    const data = new Uint8Array(size * size * 4);
    for (let p = 0; p < size * size; p++) {
        let nx = -slopes[p * 2] * scale, ny = -slopes[p * 2 + 1] * scale, nz = 1;
        const len = Math.hypot(nx, ny, nz);
        data[p * 4] = (nx / len * 0.5 + 0.5) * 255;
        data[p * 4 + 1] = (ny / len * 0.5 + 0.5) * 255;
        data[p * 4 + 2] = (nz / len * 0.5 + 0.5) * 255;
        data[p * 4 + 3] = 255;
    }
    waterNormalTexture = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
    waterNormalTexture.wrapS = waterNormalTexture.wrapT = THREE.RepeatWrapping;
    waterNormalTexture.generateMipmaps = true;
    waterNormalTexture.minFilter = THREE.LinearMipmapLinearFilter;
    waterNormalTexture.magFilter = THREE.LinearFilter;
    waterNormalTexture.anisotropy = 4;
    waterNormalTexture.needsUpdate = true;
    return waterNormalTexture;
}

// Wind ripples for the water close to the camera: crests lined up across the wind (waves travelling within
// about +-35 degrees of it), short and long ones mixed, instead of the random directions of the texture above
// (whose interference reads as curls and swirls from just above the water)
let windRippleTexture = null;
function getWindRippleTexture() {
    if (windRippleTexture) return windRippleTexture;
    const size = 512;
    const waves = [];
    for (let i = 0; i < 40; i++) {
        const k = 2 + Math.pow(Math.random(), 1.2) * 18; // broad, simple ripples (few short ones)
        const angle = (Math.random() + Math.random() + Math.random() - 1.5) * 0.7; // around the wind (+x)
        let kx = Math.round(k * Math.cos(angle)), ky = Math.round(k * Math.sin(angle));
        if (kx === 0 && ky === 0) kx = 1;
        waves.push({ kx, ky, phase: Math.random() * Math.PI * 2, amp: (0.6 + Math.random() * 0.8) / Math.pow(Math.hypot(kx, ky), 2.0) });
    }
    const slopes = new Float32Array(size * size * 2);
    let sumSquares = 0;
    for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
            const u = x / size, v = y / size;
            let dx = 0, dy = 0;
            for (const w of waves) {
                const c = Math.cos(2 * Math.PI * (w.kx * u + w.ky * v) + w.phase) * w.amp * 2 * Math.PI;
                dx += c * w.kx; dy += c * w.ky;
            }
            const i = (y * size + x) * 2;
            slopes[i] = dx; slopes[i + 1] = dy;
            sumSquares += dx * dx + dy * dy;
        }
    }
    const scale = 0.3 / Math.sqrt(sumSquares / (size * size));
    const data = new Uint8Array(size * size * 4);
    for (let p = 0; p < size * size; p++) {
        const nx = -slopes[p * 2] * scale, ny = -slopes[p * 2 + 1] * scale, len = Math.hypot(nx, ny, 1);
        data[p * 4] = (nx / len * 0.5 + 0.5) * 255;
        data[p * 4 + 1] = (ny / len * 0.5 + 0.5) * 255;
        data[p * 4 + 2] = (1 / len * 0.5 + 0.5) * 255;
        data[p * 4 + 3] = 255;
    }
    windRippleTexture = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
    windRippleTexture.wrapS = windRippleTexture.wrapT = THREE.RepeatWrapping;
    windRippleTexture.generateMipmaps = true;
    windRippleTexture.minFilter = THREE.LinearMipmapLinearFilter;
    windRippleTexture.magFilter = THREE.LinearFilter;
    windRippleTexture.anisotropy = 4;
    windRippleTexture.needsUpdate = true;
    return windRippleTexture;
}

// Water surfaces of the current level (reflective + simple fallback), animated from the game loop
const activeWaters = [];
export function updateWater(deltaTime) {
    activeWaters.forEach(w => { w.material.uniforms.time.value += deltaTime * 6.0; });
}

// Quads only over the cells that actually hold water, in the XY plane (normal +Z, the Water object's convention)
function buildLakeGeometry(heights, size, segments, seaRing = false) {
    const cell = size / segments;
    const row = segments + 1;
    const positions = [];
    const depths = []; // water depth at each vertex (0 at the shore), for colour, clarity and foam
    const depthAt = h => Math.max(0, WATER_LEVEL - h);
    // Big island terrains: coarser water cells (where the water plane runs under the land, the terrain hides it)
    const step = seaRing && segments % 3 === 0 ? 3 : 1;
    for (let iz = 0; iz < segments; iz += step) {
        for (let ix = 0; ix < segments; ix += step) {
            const a = heights[iz * row + ix], b = heights[iz * row + ix + step];
            const c = heights[(iz + step) * row + ix], d = heights[(iz + step) * row + ix + step];
            let lowest = Math.min(a, b, c, d);
            for (let jz = 0; jz <= step && step > 1; jz++) {
                for (let jx = 0; jx <= step; jx++) lowest = Math.min(lowest, heights[(iz + jz) * row + ix + jx]);
            }
            if (lowest > WATER_LEVEL + 0.05) continue;
            const x0 = ix * cell - size / 2, x1 = x0 + cell * step;
            const y0 = -(iz * cell - size / 2), y1 = y0 - cell * step; // local y = -world z
            positions.push(x0, y1, 0, x1, y1, 0, x1, y0, 0, x0, y1, 0, x1, y0, 0, x0, y0, 0);
            depths.push(depthAt(c), depthAt(d), depthAt(b), depthAt(c), depthAt(b), depthAt(a));
        }
    }
    if (seaRing) {
        // Open sea from the terrain border out to the horizon (four deep-water quads around the square)
        const h = size / 2, far = 6000, deep = WATER_LEVEL + 16; // as deep as the sea floor at the terrain's border
        const quad = (x0, ya, x1, yb) => {
            const y0 = Math.max(ya, yb), y1 = Math.min(ya, yb); // same winding as the cells above (facing up)
            positions.push(x0, y1, 0, x1, y1, 0, x1, y0, 0, x0, y1, 0, x1, y0, 0, x0, y0, 0);
            for (let k = 0; k < 6; k++) depths.push(deep);
        };
        quad(-far, h, far, far); quad(-far, -far, far, -h); quad(-far, -h, -h, h); quad(h, -h, far, h);
    }
    if (positions.length === 0) return null;
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    geometry.setAttribute('depth', new THREE.Float32BufferAttribute(depths, 1));
    geometry.computeVertexNormals();
    geometry.computeBoundingSphere();
    return geometry;
}

function buildWater(heights, size, segments, sunDirection, seaRing = false) {
    activeWaters.length = 0;
    const geometry = buildLakeGeometry(heights, size, segments, seaRing);
    const group = new THREE.Group();
    group.name = 'Water';
    if (!geometry) return group;

    const resolution = currentQuality().reflection || 256;
    const reflective = new Water(geometry, {
        textureWidth: resolution,
        textureHeight: resolution,
        waterNormals: getWaterNormalTexture(),
        sunDirection: (sunDirection || new THREE.Vector3(0.5, 0.7, 0.3)).clone().normalize(),
        sunColor: 0xfff2dd,
        waterColor: 0x1b5a74,
        distortionScale: 1.2,
        fog: true,
    });
    reflective.material.uniforms.size.value = 14.0; // ripple scale: higher = tighter, smaller ripples
    // --- More realistic water (all per-pixel maths, no extra rendering) ---
    // Depth from the terrain: clear turquoise shallows showing the lake bed, dark deep water, foam on the shore.
    // Water-like reflections: weak looking down into it, strong at grazing angles.
    // Ripples: four layers at very different, rotated scales (no visible tiling), flattening with distance.
    const waterUniforms = reflective.material.uniforms;
    waterUniforms.shallowColor = { value: new THREE.Color(0x2f8a84) };
    waterUniforms.rippleSampler = { value: getWindRippleTexture() };
    waterUniforms.waterColor.value.set(0x0b3446);
    reflective.material.vertexShader = reflective.material.vertexShader
        .replace('varying vec4 worldPosition;', 'varying vec4 worldPosition;\nattribute float depth;\nvarying float vDepth;')
        .replace('void main() {', 'void main() {\n\tvDepth = depth;');
    reflective.material.fragmentShader = reflective.material.fragmentShader
        .replace('varying vec4 worldPosition;', 'varying vec4 worldPosition;\nvarying float vDepth;\nuniform vec3 shallowColor;')
        .replace(/vec4 getNoise\( vec2 uv \) \{[\s\S]*?return noise \* 0\.5 - 1\.0;\s*\}/, `
        // Ripple texture read without visible tiling: a smooth noise (changing about once per tile) picks two
        // random offsets and blends them, so neighbouring tiles never show the same ripples
        float waterHash( vec2 p ) { return fract( sin( dot( p, vec2( 127.1, 311.7 ) ) ) * 43758.5453 ); }
        float waterValueNoise( vec2 p ) {
            vec2 i = floor( p ), f = fract( p );
            f = f * f * ( 3.0 - 2.0 * f );
            return mix( mix( waterHash( i ), waterHash( i + vec2( 1.0, 0.0 ) ), f.x ),
                        mix( waterHash( i + vec2( 0.0, 1.0 ) ), waterHash( i + vec2( 1.0, 1.0 ) ), f.x ), f.y );
        }
        uniform sampler2D rippleSampler; // wind ripples, for the water close to the camera
        vec4 waterNoTile( sampler2D ripples, vec2 uv, float seed ) {
            float level = waterValueNoise( uv * 0.9 + seed * 17.0 ) * 8.0;
            float index = floor( level ), blend = fract( level );
            vec2 offsetA = sin( vec2( 3.0, 7.0 ) * ( index + seed ) );
            vec2 offsetB = sin( vec2( 3.0, 7.0 ) * ( index + 1.0 + seed ) );
            // Texture detail level from the continuous coordinates (the offset jumps would otherwise leave dotted seams)
            vec2 gradX = dFdx( uv ), gradY = dFdy( uv );
            vec4 a = textureGrad( ripples, uv + offsetA, gradX, gradY ), b = textureGrad( ripples, uv + offsetB, gradX, gradY );
            return mix( a, b, smoothstep( 0.2, 0.8, blend - 0.1 * dot( a - b, vec4( 1.0 ) ) ) );
        }
        vec4 getNoise( vec2 uv ) {
            const mat2 turnA = mat2(0.8, -0.6, 0.6, 0.8);
            const mat2 turnB = mat2(0.28, 0.96, -0.96, 0.28);
            const mat2 turnC = mat2(-0.53, 0.85, -0.85, -0.53);
            // No repeating pattern: the coordinates are bent by two drifting distortions, much larger than
            // the ripple tiles, and each layer is bent its own way (rows of identical ripples never line up).
            // Wind gusts drift over the water: patches of calmer and choppier water, the finest chop only where it gusts.
            vec2 warpA = (texture2D(normalSampler, uv / 1733.0 + vec2(time / 211.0, -time / 257.0)).xy - 0.5) * 140.0;
            vec2 warpB = (texture2D(normalSampler, (turnC * uv) / 587.0 - vec2(time / 97.0, time / 131.0)).xy - 0.5) * 55.0;
            float gust = smoothstep(0.4, 0.62, texture2D(normalSampler, (turnB * uv) / 911.0 + vec2(time / 90.0, time / 120.0)).x);
            vec2 uv0 = (uv + warpA) / 103.0 + vec2(time / 17.0, time / 29.0);
            vec2 uv1 = (turnA * (uv + warpB)) / 61.7 - vec2(time / -19.0, time / 31.0);
            vec2 uv2 = (turnB * (uv + warpA * 0.6 - warpB)) / 241.0 + vec2(time / 43.0, time / 37.0);
            vec2 uv3 = (turnC * (uv - warpA * 0.4)) / vec2(1091.0, 1027.0) - vec2(time / 109.0, time / -113.0);
            vec2 uv4 = (turnC * (uv + warpB * 0.5)) / 37.3 + vec2(time / 11.0, -time / 13.0);
            // Close to the camera: wind ripples (crests lined up across the wind, drifting with it) take over from
            // the random-direction layers, whose interference reads as curls and swirling bowls from just above the water.
            // (uv = world metres x size: the wind ripple tiles are about 9 m and 22 m, drifting at 2 and 1.2 m/s)
            float closeBy = 1.0 - smoothstep(8.0, 120.0, length(eye - worldPosition.xyz));
            float far = 1.0 - closeBy;
            float choppy = (0.6 + 0.8 * gust) * (1.0 - 0.85 * closeBy), fine = 0.5 * gust * far;
            float ripple = 0.9 * (1.0 - 0.85 * closeBy), swell = 1.0 - 0.75 * closeBy, longSwell = 1.4 * (1.0 - 0.85 * closeBy);
            const mat2 turnS = mat2(0.966, 0.259, -0.259, 0.966);
            vec2 windUv = uv + warpB * 0.3;
            vec4 wind = waterNoTile(rippleSampler, windUv / 126.0 + vec2(time / 27.0, 0.0), 7.3) * 0.6
                      + waterNoTile(rippleSampler, (turnS * windUv) / 308.0 + vec2(time / 110.0, 0.0), 8.9) * 0.4;
            float windWeight = 1.8 * closeBy;
            vec4 noise = waterNoTile(normalSampler, uv0, 0.0) * ripple + waterNoTile(normalSampler, uv1, 1.3) * 0.7 * choppy
                       + waterNoTile(normalSampler, uv2, 2.7) * swell + waterNoTile(normalSampler, uv3, 4.1) * longSwell
                       + waterNoTile(normalSampler, uv4, 5.9) * fine + wind * windWeight;
            float total = ripple + 0.7 * choppy + swell + longSwell + fine + windWeight;
            return noise * (2.0 / total) - 1.0; // (centred whatever the weights)
        }`)
        .replace('vec3 surfaceNormal = normalize( noise.xzy * vec3( 1.5, 1.0, 1.5 ) );',
            `float viewDistance = length(eye - worldPosition.xyz);
            float bump = mix(1.1, 0.6, smoothstep(25.0, 400.0, viewDistance)); // calmer-looking far away (still alive)
            bump *= mix(0.72, 1.0, smoothstep(8.0, 120.0, viewDistance)); // gentle, simple ripples right by the camera
            vec3 surfaceNormal = normalize( noise.xzy * vec3( bump, 1.0, bump ) );`)
        // Reflection: weak looking down into the water close by, a near mirror far away (grazing angles, distance)
        .replace('float rf0 = 0.3;', 'float rf0 = mix(0.05, 0.5, smoothstep(60.0, 500.0, viewDistance));')
        .replace('vec3 scatter = max( 0.0, dot( surfaceNormal, eyeDirection ) ) * waterColor;',
            `float deepness = smoothstep(0.0, 4.5, vDepth);
            vec3 bodyColor = mix(shallowColor, waterColor, deepness);
            vec3 scatter = (max( 0.0, dot( surfaceNormal, eyeDirection ) ) * 0.8 + 0.25) * bodyColor;`)
        .replace('gl_FragColor = vec4( outgoingLight, alpha );',
            `// Shore foam: a broken white band in the shallowest water, moving with the ripples
            float foamShape = smoothstep(0.4, 0.8, noise.x * 0.5 + 0.5 + sin(time * 1.3 + vDepth * 14.0) * 0.18);
            float foam = (1.0 - smoothstep(0.04, 0.4, vDepth)) * foamShape;
            outgoingLight = mix(outgoingLight, vec3(0.86, 0.91, 0.93), foam * 0.75);
            // Clear in the shallows (the lake bed shows through), opaque in deep water, soft at the edge
            float clarity = mix(0.45, 1.0, deepness) * smoothstep(0.0, 0.06, vDepth);
            clarity *= mix(1.0, 0.55, smoothstep(0.45, 0.95, eyeDirection.y)); // looking down into it: see-through
            gl_FragColor = vec4( outgoingLight, max(clarity, foam * 0.8) * alpha );`);
    reflective.material.fragmentShader = reflective.material.fragmentShader.replace('#include <fog_fragment>', CAPPED_FOG_FRAGMENT);
    reflective.material.transparent = true;
    reflective.material.needsUpdate = true;
    reflective.rotation.x = -Math.PI / 2;
    reflective.position.y = WATER_LEVEL;
    reflective.userData.reflectiveWater = true;
    const ownMaterial = reflective.material;
    const renderMirror = reflective.onBeforeRender;
    let mirrorFrame = 0;
    reflective.onBeforeRender = (renderer, scene, camera, ...rest) => {
        if (scene.overrideMaterial || reflective.material !== ownMaterial) return;
        // The mirror re-renders the whole scene: refresh it every other frame (invisible on rippled water)
        if (mirrorFrame++ % 2 === 1) return;
        renderMirror.call(reflective, renderer, scene, camera, ...rest);
    };
    activeWaters.push(reflective);
    group.add(reflective);

    // Cheap stand-in used on the lower quality tiers
    const simple = new THREE.Mesh(geometry, getWaterMaterial());
    simple.rotation.x = -Math.PI / 2;
    simple.position.y = WATER_LEVEL;
    simple.userData.simpleWater = true;
    group.add(simple);

    setWaterQuality(group, currentQuality().reflection > 0);
    return group;
}

export function setWaterQuality(root, reflective) {
    root.traverse(object => {
        if (object.userData.reflectiveWater) object.visible = reflective;
        if (object.userData.simpleWater) object.visible = !reflective;
    });
}

/**
 * Builds the terrain mesh, its water plane and the height grid.
 * samples: equally spaced points on the track centre line (count + 1 entries)
 * closest(x, z) -> { t, distance } on the centre line
 */
/**
 * farHeight(x, z): optional replacement for the height away from the road (long routes: sea, massif, town, river)
 * edgeHeight: height the terrain fades to at its border (the outer plain, or the sea floor around an island)
 * rockLine: height above which bare rock takes over
 */
export function buildTerrain({ samples, sampleCount, trackWidth, roadLift, closest, sunDirection, relief = 1, peak = null, baseHeight = null,
    farHeight = null, edgeHeight = OUTER_GROUND_Y, rockLine = 20, seaRing = false, roadHidden = null, halfWidthAt = null, edgeDropAt = null }) {
    // halfWidthAt(sampleIndex): half the road width there (long routes: the width varies)
    // roadHidden(sampleIndex): the road runs inside the mountain there (tunnel): leave the ground above it untouched
    const seed = Math.floor(Math.random() * 100000);
    const size = TERRAIN_SIZE, segments = TERRAIN_SEGMENTS;
    const halfWidth = trackWidth / 2;
    const halfAt = i => (halfWidthAt ? halfWidthAt(i) : halfWidth);
    const geometry = new THREE.PlaneGeometry(size, size, segments, segments);
    geometry.rotateX(-Math.PI / 2);
    const position = geometry.attributes.position;
    const count = position.count;
    const heights = new Float32Array(count);
    const distances = new Float32Array(count);
    const vertexHalf = new Float32Array(count);
    // Tunnels through a mountain: vertices over the tunnel, and road vertices just outside it (to open the portal)
    const PORTAL_REACH = 7; // the opening only spans the tube (radius ~7 m); the headwall covers its edges
    const overTunnel = roadHidden ? new Uint8Array(count) : null; // 1: ground over the tunnel, 2: right over the tube
    const nearRoad = roadHidden ? new Uint8Array(count) : null;

    for (let i = 0; i < count; i++) {
        const x = position.getX(i), z = position.getZ(i);
        const c = closest(x, z);
        const trackY = baseHeight ? baseHeight(x, z, c) : samples[Math.round(c.t * sampleCount) % sampleCount].y;
        distances[i] = c.distance;

        // Close to the road: a few metres under it, gently uneven
        const near = trackY - 0.6 + fbm(x * 0.04, z * 0.04, seed + 1, 2) * 1.2;

        // Away from the road: rolling hills, ridges and lake hollows (or the long route's own landscape)
        let far;
        if (farHeight) {
            far = farHeight(x, z);
        } else {
            const hills = Math.pow(fbm(x / 140, z / 140, seed, 4) * 0.5 + 0.5, 1.4) * 52;
            const ridge = 1 - Math.abs(fbm(x / 85, z / 85, seed + 7, 3));
            const bumps = fbm(x / 25, z / 25, seed + 3, 3) * 2.5;
            far = (hills + ridge * ridge * 14) * relief + bumps - 9;
            const lake = smoothstep(0.12, 0.38, fbm(x / 120, z / 120, seed + 13, 3));
            far = THREE.MathUtils.lerp(far, WATER_LEVEL - 5, lake * (peak ? 0.3 : 1));
            if (peak) {
                // The mountain the track climbs
                const d2 = (x - peak.x) ** 2 + (z - peak.z) ** 2;
                far += peak.height * Math.exp(-d2 / (peak.sigma * peak.sigma)) + bumps * 0.6;
            }
        }

        const hidden = roadHidden && roadHidden(Math.round(c.t * sampleCount) % sampleCount);
        const half = c.distance < 200 ? halfAt(Math.round(c.t * sampleCount) % sampleCount) : halfWidth;
        vertexHalf[i] = half;
        const blend = hidden ? 1 : smoothstep(half + 6, half + 65, c.distance);
        let h = THREE.MathUtils.lerp(near, far, blend);
        if (overTunnel && hidden && c.distance < 80) {
            // A broad hump of mountain over the tunnel (never a thin wall standing above lower ground)
            overTunnel[i] = c.distance < PORTAL_REACH ? 2 : 1;
            h = Math.max(h, trackY + roadLift + 16 - Math.max(0, c.distance - 9) * 0.45);
        } else if (overTunnel && c.distance < PORTAL_REACH) {
            nearRoad[i] = 1;
        }

        // Fade back to the flat outer plain at the edge of the terrain
        let edge = Math.max(Math.abs(x), Math.abs(z)), fadeStart = size / 2 - (seaRing ? 260 : 120);
        if (seaRing) {
            // Island: rounded corners and a wandering coastline
            edge = Math.pow(Math.pow(Math.abs(x), 6) + Math.pow(Math.abs(z), 6), 1 / 6);
            fadeStart += (fbm(x / 260, z / 260, seed + 21, 3) * 0.5 + 0.5) * 200;
        }
        h = THREE.MathUtils.lerp(edgeHeight, h, 1 - smoothstep(fadeStart, Math.max(fadeStart + 40, size / 2 - 10), edge));
        heights[i] = h;
    }

    // Hard guarantee: around every point of the road, the ground stays under the road surface
    const cell = size / segments;
    const row = segments + 1;
    for (let s = 0; s < sampleCount; s++) {
        if (roadHidden && roadHidden(s)) continue;
        const p = samples[s];
        const radius = halfAt(s) + cell * 1.8;
        const limit = p.y + roadLift - ROAD_CLEARANCE - (edgeDropAt ? edgeDropAt(s) : 0);
        const minX = Math.max(0, Math.floor((p.x - radius + size / 2) / cell));
        const maxX = Math.min(segments, Math.ceil((p.x + radius + size / 2) / cell));
        const minZ = Math.max(0, Math.floor((p.z - radius + size / 2) / cell));
        const maxZ = Math.min(segments, Math.ceil((p.z + radius + size / 2) / cell));
        for (let iz = minZ; iz <= maxZ; iz++) {
            for (let ix = minX; ix <= maxX; ix++) {
                const vx = ix * cell - size / 2, vz = iz * cell - size / 2;
                const dx = vx - p.x, dz = vz - p.z;
                if (dx * dx + dz * dz > radius * radius) continue;
                const index = iz * row + ix;
                if (overTunnel && overTunnel[index]) continue; // rock over the tunnel mouth stays above the tube
                if (heights[index] > limit) heights[index] = limit;
            }
        }
    }

    for (let i = 0; i < count; i++) position.setY(i, heights[i]);
    geometry.computeVertexNormals();

    // Ground types per vertex: (grass, meadow, sand/dirt, rock) + a subtle tint
    const normals = geometry.attributes.normal;
    const splat = new Float32Array(count * 4);
    const colors = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
        const x = position.getX(i), z = position.getZ(i), h = heights[i];
        const slope = 1 - normals.getY(i);
        const rock = Math.min(1, smoothstep(0.12, 0.3, slope) + smoothstep(rockLine, rockLine + 10, h) * 0.8);
        const shore = 1 - smoothstep(WATER_LEVEL + 0.4, WATER_LEVEL + 2.0, h);
        const dirtPatch = smoothstep(0.45, 0.7, fbm(x / 35, z / 35, seed + 21, 3)) * 0.85;
        const verge = 1 - smoothstep(vertexHalf[i] + 0.5, vertexHalf[i] + 4, distances[i]); // worn edge along the track
        const sand = Math.min(1, Math.max(shore, dirtPatch, verge * 0.75));
        const meadow = smoothstep(-0.15, 0.3, fbm(x / 55, z / 55, seed + 31, 3));

        let remaining = 1 - rock;
        const wSand = sand * remaining; remaining -= wSand;
        const wMeadow = meadow * remaining; remaining -= wMeadow;
        splat[i * 4] = remaining;
        splat[i * 4 + 1] = wMeadow;
        splat[i * 4 + 2] = wSand;
        splat[i * 4 + 3] = rock;

        const tint = 0.9 + fbm(x / 18, z / 18, seed + 41, 2) * 0.12;
        colors[i * 3] = tint; colors[i * 3 + 1] = tint; colors[i * 3 + 2] = tint;
    }
    geometry.setAttribute('splat', new THREE.BufferAttribute(splat, 4));
    geometry.setAttribute('color', new THREE.BufferAttribute(colors, 3));

    // Split into tiles sharing the same vertex data: tiles outside the view are skipped
    const mesh = new THREE.Group();
    mesh.name = 'Ground';
    const tileSegments = segments % 45 === 0 && segments > 180 ? 45 : 30;
    const TILES = segments / tileSegments;
    const sourceIndex = geometry.index.array;
    const vertexPosition = new THREE.Vector3();
    for (let tz = 0; tz < TILES; tz++) {
        for (let tx = 0; tx < TILES; tx++) {
            const indices = [];
            for (let iy = tz * tileSegments; iy < (tz + 1) * tileSegments; iy++) {
                for (let ix = tx * tileSegments; ix < (tx + 1) * tileSegments; ix++) {
                    if (overTunnel) {
                        // Tunnel portal: the cells between the road outside and the mountain over the tube are left open
                        const corners = [iy * row + ix, iy * row + ix + 1, (iy + 1) * row + ix, (iy + 1) * row + ix + 1];
                        if (corners.some(v => overTunnel[v] === 2) && corners.some(v => nearRoad[v])) continue;
                    }
                    const quad = (iy * segments + ix) * 6; // PlaneGeometry: 2 triangles per grid cell, row by row
                    for (let k = 0; k < 6; k++) indices.push(sourceIndex[quad + k]);
                }
            }
            const tile = new THREE.BufferGeometry();
            Object.entries(geometry.attributes).forEach(([name, attribute]) => tile.setAttribute(name, attribute));
            tile.setIndex(indices);
            // Bounding volume of this tile only (the shared attributes span the whole terrain)
            const box = new THREE.Box3();
            indices.forEach(i => box.expandByPoint(vertexPosition.fromBufferAttribute(position, i)));
            tile.boundingBox = box;
            tile.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
            const tileMesh = new THREE.Mesh(tile, getTerrainMaterial());
            tileMesh.receiveShadow = true;
            mesh.add(tileMesh);
        }
    }

    const water = buildWater(heights, size, segments, sunDirection, seaRing);

    return { mesh, water, grid: { size, segments, heights }, seed, splat };
}

/**
 * Tufts of grass and wild flowers scattered on grassy ground (two instanced draw calls).
 */
// around: optional track samples; tufts are then scattered along the road (long routes) instead of a square in the middle
export function buildVegetation({ grid, splat, heightAt, closest, trackWidth, widthAt = null, around = null }) {
    const group = new THREE.Group();
    const bladeGeometry = new THREE.BufferGeometry();
    const blades = [];
    for (let b = 0; b < 3; b++) {
        const angle = (b / 3) * Math.PI;
        const ca = Math.cos(angle) * 0.14, sa = Math.sin(angle) * 0.14;
        const lean = (b - 1) * 0.12;
        blades.push(-ca, 0, -sa, ca, 0, sa, lean, 0.75, lean * 0.5);
    }
    bladeGeometry.setAttribute('position', new THREE.Float32BufferAttribute(blades, 3));
    bladeGeometry.computeVertexNormals();
    const bladeMaterial = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.9, side: THREE.DoubleSide });

    const flowerGeometry = new THREE.IcosahedronGeometry(0.16, 0);
    const flowerMaterial = new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.6, emissive: 0x222222 });

    const lengthScale = around ? Math.min(4, around.length / 400) : 1;
    const maxTufts = Math.round(7000 * lengthScale), maxFlowers = Math.round(900 * lengthScale);
    // Collected per 45 m chunk, so chunks out of view (or far away) are skipped
    const CHUNK = 45;
    const chunks = new Map(); // key -> { tufts: [[matrix, color]], flowers: [...] }
    const chunkOf = (x, z) => {
        const key = Math.floor((x + 180) / CHUNK) + ',' + Math.floor((z + 180) / CHUNK);
        if (!chunks.has(key)) chunks.set(key, { tufts: [], flowers: [] });
        return chunks.get(key);
    };
    const matrix = new THREE.Matrix4();
    const quaternion = new THREE.Quaternion();
    const scale = new THREE.Vector3();
    const pos = new THREE.Vector3();
    const up = new THREE.Vector3(0, 1, 0);
    const color = new THREE.Color();
    const greens = [0x3f7a28, 0x356b22, 0x4a8a2c, 0x2f6420, 0x5a9436];
    const petals = [0xffffff, 0xffd23f, 0xff6fa8, 0xb48cff, 0xff8a3d];
    const cell = grid.size / grid.segments;
    const row = grid.segments + 1;
    let tuftCount = 0, flowerCount = 0;

    for (let attempt = 0; attempt < 30000 * lengthScale && (tuftCount < maxTufts || flowerCount < maxFlowers); attempt++) {
        let x = (Math.random() - 0.5) * 360, z = (Math.random() - 0.5) * 360;
        if (around) {
            const p = around[Math.floor(Math.random() * around.length)];
            const angle = Math.random() * Math.PI * 2, r = trackWidth / 2 + 1.5 + Math.random() * 70;
            x = p.x + Math.cos(angle) * r; z = p.z + Math.sin(angle) * r;
        }
        if (Math.abs(x) > grid.size / 2 - 2 || Math.abs(z) > grid.size / 2 - 2) continue;
        const ix = Math.round((x + grid.size / 2) / cell), iz = Math.round((z + grid.size / 2) / cell);
        const v = (iz * row + ix) * 4;
        const grassy = splat[v] + splat[v + 1];
        if (grassy < 0.6 || Math.random() > grassy) continue;
        const y = heightAt(x, z);
        if (y < WATER_LEVEL + 0.5) continue;
        const road = closest(x, z);
        if (road.distance < (widthAt ? widthAt(road.t) : trackWidth) / 2 + 1.5) continue;

        pos.set(x, y - 0.05, z);
        quaternion.setFromAxisAngle(up, Math.random() * Math.PI * 2);
        if (flowerCount < maxFlowers && splat[v + 1] > 0.4 && Math.random() < 0.15) {
            scale.setScalar(0.7 + Math.random() * 0.6);
            pos.y += 0.35;
            matrix.compose(pos, quaternion, scale);
            chunkOf(x, z).flowers.push([matrix.clone(), color.set(petals[Math.floor(Math.random() * petals.length)]).clone()]);
            flowerCount++;
        } else if (tuftCount < maxTufts) {
            const s = 0.5 + Math.random() * 0.6;
            scale.set(s, s * (0.8 + Math.random() * 0.6), s);
            matrix.compose(pos, quaternion, scale);
            chunkOf(x, z).tufts.push([matrix.clone(), color.set(greens[Math.floor(Math.random() * greens.length)]).clone()]);
            tuftCount++;
        }
    }
    const lodRecords = [];
    chunks.forEach(chunk => {
        const center = new THREE.Vector3();
        const all = [...chunk.tufts, ...chunk.flowers];
        all.forEach(([m]) => center.add(pos.setFromMatrixPosition(m)));
        center.divideScalar(Math.max(1, all.length));
        const meshes = [];
        [[chunk.tufts, bladeGeometry, bladeMaterial], [chunk.flowers, flowerGeometry, flowerMaterial]].forEach(([entries, geometry, material]) => {
            if (!entries.length) return;
            const mesh = new THREE.InstancedMesh(geometry, material, entries.length);
            entries.forEach(([m, c], i) => { mesh.setMatrixAt(i, m); mesh.setColorAt(i, c); });
            mesh.instanceMatrix.needsUpdate = true;
            mesh.instanceColor.needsUpdate = true;
            mesh.computeBoundingSphere();
            mesh.userData.fullCount = entries.length; // thinned by the quality manager
            mesh.layers.set(1); // small details: drawn by the main camera only, not in water reflections
            group.add(mesh);
            meshes.push(mesh);
        });
        // Small details: drawn only near the camera (see updateDecorLOD)
        lodRecords.push({ center, radius: CHUNK * 0.7, small: true, meshes });
    });
    group.userData.lodRecords = lodRecords;
    return group;
}
