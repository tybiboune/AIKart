import * as THREE from 'three';

// Contact shading where buildings meet the ground (a cheap stand-in for the light they block there):
// - the bottom of their walls darkens over the first three metres (most at the very foot),
// - the ground (or the road) darkens a little over a short distance around their footprint.

const WALL_SHADE = 0.5;       // wall colour at its very foot (1 = no darkening)
const WALL_REACH = 3.0;       // metres up the wall
const GROUND_SHADE = 0.5;   // ground colour right against the wall
const GROUND_REACH = 2.0;    // metres out from the wall

/** Darkens the foot of a building's walls. baseOffset: height of the object's origin below the ground */
export function addBaseShade(material, baseOffset = 0) {
    if (material.userData.baseShade) return material;
    material.userData.baseShade = true;
    const previous = material.onBeforeCompile;
    const previousKey = material.customProgramCacheKey;
    const previousSource = previous ? previous.toString() : '';
    material.onBeforeCompile = (shader, renderer) => {
        if (previous) previous.call(material, shader, renderer);
        // Height above the building's own foot (its origin: exact on slopes too)
        shader.vertexShader = 'varying float vBaseHeight;\n' + shader.vertexShader.replace('#include <project_vertex>', `#include <project_vertex>
    vec4 baseWorld = vec4( transformed, 1.0 ), baseOrigin = vec4( 0.0, 0.0, 0.0, 1.0 );
#ifdef USE_INSTANCING
    baseWorld = instanceMatrix * baseWorld;
    baseOrigin = instanceMatrix * baseOrigin;
#endif
    vBaseHeight = ( modelMatrix * baseWorld ).y - ( modelMatrix * baseOrigin ).y - ${baseOffset.toFixed(2)};`);
        shader.fragmentShader = 'varying float vBaseHeight;\n' + shader.fragmentShader.replace('#include <color_fragment>', `#include <color_fragment>
    float baseFade = 1.0 - clamp( vBaseHeight / ${WALL_REACH.toFixed(2)}, 0.0, 1.0 );
    diffuseColor.rgb *= 1.0 - ${(1).toFixed(1)} * ( 1.0 - ${WALL_SHADE.toFixed(2)} ) * baseFade * baseFade; // strongest right at the ground`);
    };
    material.customProgramCacheKey = () => 'baseshade' + baseOffset + '|' + previousSource + '|' + (previousKey ? previousKey.call(material) : '');
    material.needsUpdate = true;
    return material;
}

// --- Ground around the buildings ---
const footprints = [];
/** A building's footprint: centre, size along its own x / z, rotation about the vertical */
export function registerFootprint(x, z, width, depth, yaw = 0) {
    footprints.push({ x, z, width, depth, yaw });
}
export function clearFootprints() { footprints.length = 0; }

let groundShadeMaterial = null;
function getGroundShadeMaterial() {
    if (groundShadeMaterial) return groundShadeMaterial;
    // Multiplies what is under it: result = destination x shade
    groundShadeMaterial = new THREE.ShaderMaterial({
        uniforms: THREE.UniformsUtils.merge([THREE.UniformsLib.fog]),
        vertexShader: `
            attribute vec2 local;      // position in the footprint's frame (metres from its centre)
            attribute vec2 halfSize;   // half width / depth of the footprint
            varying vec2 vLocal;
            varying vec2 vHalf;
            #include <fog_pars_vertex>
            void main() {
                vLocal = local; vHalf = halfSize;
                vec4 mvPosition = modelViewMatrix * vec4( position, 1.0 );
                gl_Position = projectionMatrix * mvPosition;
                #include <fog_vertex>
            }`,
        fragmentShader: `
            varying vec2 vLocal;
            varying vec2 vHalf;
            #include <fog_pars_fragment>
            void main() {
                // Distance to the footprint's rectangle (0 against the wall)
                vec2 outside = max( abs( vLocal ) - vHalf, 0.0 );
                float d = length( outside );
                float near = 1.0 - clamp( d / ${GROUND_REACH.toFixed(2)}, 0.0, 1.0 );
                float shade = 1.0 - ( 1.0 - ${GROUND_SHADE.toFixed(2)} ) * near * near; // strongest against the wall
            #ifdef USE_FOG
                shade = mix( shade, 1.0, smoothstep( fogNear, fogFar, vFogDepth ) );
            #endif
                gl_FragColor = vec4( vec3( shade ), 1.0 );
            }`,
        fog: true,
        transparent: true,
        depthWrite: false,
        blending: THREE.CustomBlending,
        blendEquation: THREE.AddEquation,
        blendSrc: THREE.DstColorFactor,
        blendDst: THREE.ZeroFactor,
        polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2,
    });
    return groundShadeMaterial;
}

/**
 * One mesh (one draw call) shading the ground around every registered footprint. It follows the real surface
 * (heightAt: ground or road top) on a fine grid, so it never floats over a slope or sinks into it.
 */
export function buildGroundContactShade(heightAt) {
    if (!footprints.length) return null;
    const positions = [], locals = [], halves = [], indices = [];
    const CELL = 1.2;
    footprints.forEach(f => {
        const hx = f.width / 2, hz = f.depth / 2;
        const ex = hx + GROUND_REACH, ez = hz + GROUND_REACH;
        const nx = Math.max(2, Math.ceil((2 * ex) / CELL)), nz = Math.max(2, Math.ceil((2 * ez) / CELL));
        const c = Math.cos(f.yaw), s = Math.sin(f.yaw);
        const base = positions.length / 3;
        for (let j = 0; j <= nz; j++) {
            for (let i = 0; i <= nx; i++) {
                const lx = -ex + (2 * ex * i) / nx, lz = -ez + (2 * ez * j) / nz;
                // rotation about y (same convention as object.rotation.y)
                const x = f.x + lx * c + lz * s, z = f.z - lx * s + lz * c;
                positions.push(x, heightAt(x, z) + 0.04, z);
                locals.push(lx, lz);
                halves.push(hx, hz);
            }
        }
        const row = nx + 1;
        for (let j = 0; j < nz; j++) {
            for (let i = 0; i < nx; i++) {
                // cells fully under the building are hidden by it: skipped
                const x0 = -ex + (2 * ex * i) / nx, x1 = -ex + (2 * ex * (i + 1)) / nx;
                const z0 = -ez + (2 * ez * j) / nz, z1 = -ez + (2 * ez * (j + 1)) / nz;
                if (x0 > -hx + 0.3 && x1 < hx - 0.3 && z0 > -hz + 0.3 && z1 < hz - 0.3) continue;
                const a = base + j * row + i, b = a + 1, d = a + row, e = d + 1;
                indices.push(a, d, b, b, d, e);
            }
        }
    });
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
    geometry.setAttribute('local', new THREE.Float32BufferAttribute(locals, 2));
    geometry.setAttribute('halfSize', new THREE.Float32BufferAttribute(halves, 2));
    geometry.setIndex(indices);
    geometry.computeBoundingSphere();
    const mesh = new THREE.Mesh(geometry, getGroundShadeMaterial());
    mesh.name = 'BuildingContactShade';
    mesh.renderOrder = -1; // before the other transparent things (it only darkens what is already drawn)
    return mesh;
}
