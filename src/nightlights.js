import * as THREE from 'three';

// Light from street lamps and headlights, computed on the real surfaces (road, ground, bridges) instead of flat
// decals laid on them: it follows slopes, banks and kerbs, and fades out smoothly.
// - Street lamps: a soft glow map of the lamp positions over the level, read at each surface point.
// - Headlights: a cone per kart (position, direction), fading with distance and towards its edges.
export const MAX_LIT_KARTS = 8;
const uniforms = {
    lampMap: { value: null },
    lampBounds: { value: new THREE.Vector4(0, 0, 0, 0) }, // min x, min z, 1 / width, 1 / depth
    lampStrength: { value: 0 },
    lampColor: { value: new THREE.Color(0xffc27a) },
    headlightColor: { value: new THREE.Color(3.2, 3.0, 2.6) }, // (asphalt is dark: strong light)
    kartLamps: { value: Array.from({ length: MAX_LIT_KARTS }, () => new THREE.Vector4()) }, // xyz + strength
    kartDirections: { value: Array.from({ length: MAX_LIT_KARTS }, () => new THREE.Vector3(0, 0, 1)) },
};

const VERTEX_PARS = 'varying vec3 vNightWorld;\n';
const VERTEX = `#include <project_vertex>
    vec4 nightWorld = vec4( transformed, 1.0 );
#ifdef USE_INSTANCING
    nightWorld = instanceMatrix * nightWorld;
#endif
    vNightWorld = ( modelMatrix * nightWorld ).xyz;`;
const FRAGMENT_PARS = `varying vec3 vNightWorld;
uniform sampler2D lampMap;
uniform vec4 lampBounds;
uniform float lampStrength;
uniform vec3 lampColor, headlightColor;
uniform vec4 kartLamps[ ${MAX_LIT_KARTS} ];
uniform vec3 kartDirections[ ${MAX_LIT_KARTS} ];
`;
const FRAGMENT = `#include <emissivemap_fragment>
    {
        vec3 nightLight = vec3( 0.0 );
        if ( lampStrength > 0.0 ) {
            vec2 lampUv = ( vNightWorld.xz - lampBounds.xy ) * lampBounds.zw;
            if ( lampUv.x > 0.0 && lampUv.y > 0.0 && lampUv.x < 1.0 && lampUv.y < 1.0 )
                nightLight += lampColor * texture2D( lampMap, lampUv ).r * lampStrength;
        }
        for ( int i = 0; i < ${MAX_LIT_KARTS}; i ++ ) {
            vec4 lamp = kartLamps[ i ];
            if ( lamp.w <= 0.0 ) continue;
            vec3 toPoint = vNightWorld - lamp.xyz;
            float along = dot( toPoint, kartDirections[ i ] );
            if ( along <= 0.0 || along > 45.0 ) continue;
            float side = length( toPoint - kartDirections[ i ] * along );
            // A cone widening ahead of the kart, soft at its edges, fading out slowly with the distance
            float cone = 1.0 - smoothstep( 0.5 + 0.1 * along, 1.2 + 0.24 * along, side );
            float reach = smoothstep( 0.5, 4.5, along ) * ( 1.0 - smoothstep( 12.0, 48.0, along ) );
            nightLight += headlightColor * cone * reach * lamp.w;
        }
        totalEmissiveRadiance += diffuseColor.rgb * nightLight;
    }`;

/** Adds the lamp / headlight lighting to a standard material (keeps its own shader changes) */
export function addNightLights(material) {
    if (material.userData.nightLights) return material;
    material.userData.nightLights = true;
    const previous = material.onBeforeCompile;
    const previousKey = material.customProgramCacheKey;
    material.onBeforeCompile = (shader, renderer) => {
        if (previous) previous.call(material, shader, renderer);
        Object.assign(shader.uniforms, uniforms);
        shader.vertexShader = VERTEX_PARS + shader.vertexShader.replace('#include <project_vertex>', VERTEX);
        shader.fragmentShader = FRAGMENT_PARS + shader.fragmentShader.replace('#include <emissivemap_fragment>', FRAGMENT);
    };
    // Its own program (the material's previous changes are part of the key)
    const previousSource = previous ? previous.toString() : '';
    material.customProgramCacheKey = () => 'nightlights|' + previousSource + '|' + (previousKey ? previousKey.call(material) : '');
    material.needsUpdate = true;
    return material;
}

/** Street lamps: [x, z] centres of their pools of light; builds the glow map over their area */
export function setLampPools(centres, radius = 8) {
    if (uniforms.lampMap.value) uniforms.lampMap.value.dispose();
    uniforms.lampMap.value = null;
    uniforms.lampBounds.value.set(0, 0, 0, 0);
    if (!centres.length) return;
    let minX = Infinity, minZ = Infinity, maxX = -Infinity, maxZ = -Infinity;
    centres.forEach(([x, z]) => { minX = Math.min(minX, x); maxX = Math.max(maxX, x); minZ = Math.min(minZ, z); maxZ = Math.max(maxZ, z); });
    minX -= radius + 2; minZ -= radius + 2; maxX += radius + 2; maxZ += radius + 2;
    const width = maxX - minX, depth = maxZ - minZ;
    const scale = Math.min(2, 2048 / Math.max(width, depth)); // pixels per metre (at most 2048 px)
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(4, Math.ceil(width * scale));
    canvas.height = Math.max(4, Math.ceil(depth * scale));
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#000';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.globalCompositeOperation = 'lighter';
    const r = radius * scale;
    centres.forEach(([x, z]) => {
        const px = (x - minX) * scale, pz = (z - minZ) * scale;
        const glow = ctx.createRadialGradient(px, pz, 0, px, pz, r);
        glow.addColorStop(0, 'rgba(255,255,255,1)');
        glow.addColorStop(0.35, 'rgba(255,255,255,0.6)');
        glow.addColorStop(0.7, 'rgba(255,255,255,0.18)');
        glow.addColorStop(1, 'rgba(255,255,255,0)');
        ctx.fillStyle = glow;
        ctx.fillRect(px - r, pz - r, r * 2, r * 2);
    });
    const texture = new THREE.CanvasTexture(canvas);
    texture.flipY = false; // canvas row 0 = min z
    texture.wrapS = texture.wrapT = THREE.ClampToEdgeWrapping;
    uniforms.lampMap.value = texture;
    uniforms.lampBounds.value.set(minX, minZ, 1 / width, 1 / depth);
}

export function setLampStrength(strength) { uniforms.lampStrength.value = strength; }

/** Headlights: one entry per kart, { position, direction, level } (level 0 = off) */
export function setKartHeadlights(karts, strength = 1) {
    for (let i = 0; i < MAX_LIT_KARTS; i++) {
        const kart = karts[i];
        if (!kart || kart.level <= 0) { uniforms.kartLamps.value[i].w = 0; continue; }
        uniforms.kartLamps.value[i].set(kart.position.x, kart.position.y, kart.position.z, kart.level * strength);
        uniforms.kartDirections.value[i].copy(kart.direction);
    }
}
