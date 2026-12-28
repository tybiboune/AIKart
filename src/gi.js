import * as THREE from 'three';
import { FullScreenQuad } from 'three/addons/postprocessing/Pass.js';

// Baked bounce light (a simple global illumination), computed once while the level loads.
//
// 1. The whole level is rendered from straight above with its real lighting: the light leaving the ground
//    (sunlit grass and roads, lamp-lit streets at night), plus the light spilling out of lit windows at night.
// 2. That map is blurred at two scales (light bounced off a surface spreads around it).
// 3. Every surface reads it back: walls and undersides receive the bounced light (tinted by what they face:
//    green beside a lawn, warm beside a lit street), more near the ground and on the side facing the light.
const MAP_SIZE = 512;
const uniforms = {
    giMap: { value: null },
    giBounds: { value: new THREE.Vector4(0, 0, 1, 1) }, // min x, min z, 1 / size, 1 / size
    giStrength: { value: 0 },
};
let baseStrength = 0, strengthScale = 1;
let giTarget = null;

const VERTEX = `#include <project_vertex>
    vec4 giWorld = vec4( transformed, 1.0 );
#ifdef USE_INSTANCING
    giWorld = instanceMatrix * giWorld;
#endif
    vGiWorld = ( modelMatrix * giWorld ).xyz;`;
const FRAGMENT_PARS = `varying vec3 vGiWorld;
uniform sampler2D giMap;
uniform vec4 giBounds;
uniform float giStrength;
`;
const FRAGMENT = `#include <emissivemap_fragment>
    if ( giStrength > 0.0 ) {
        vec3 giNormal = inverseTransformDirection( normal, viewMatrix );
        // Read a little in front of the surface: a wall facing a lit street gets the street's light
        vec2 giPoint = vGiWorld.xz + giNormal.xz * 2.5;
        vec2 giUv = vec2( ( giPoint.x - giBounds.x ) * giBounds.z, 1.0 - ( giPoint.y - giBounds.y ) * giBounds.w );
        if ( giUv.x > 0.0 && giUv.y > 0.0 && giUv.x < 1.0 && giUv.y < 1.0 ) {
            vec4 bounce = texture2D( giMap, giUv ); // rgb: light leaving the ground around, a: ground height
            float above = max( vGiWorld.y - bounce.a, 0.0 );
            // Facing down or sideways: sees the ground; facing up: sees the sky (little bounce)
            float facing = 0.5 - 0.45 * giNormal.y;
            totalEmissiveRadiance += diffuseColor.rgb * bounce.rgb * ( facing * exp( - above / 14.0 ) * giStrength );
        }
    }`;

/** Adds the baked bounce light to a lit material (keeps its own shader changes) */
export function addGlobalIllumination(material) {
    if (material.userData.globalIllumination) return material;
    if (!(material.isMeshStandardMaterial || material.isMeshLambertMaterial || material.isMeshPhongMaterial)) return material;
    material.userData.globalIllumination = true;
    const previous = material.onBeforeCompile;
    const previousKey = material.customProgramCacheKey;
    const previousSource = previous ? previous.toString() : '';
    material.onBeforeCompile = (shader, renderer) => {
        if (previous) previous.call(material, shader, renderer);
        Object.assign(shader.uniforms, uniforms);
        shader.vertexShader = 'varying vec3 vGiWorld;\n' + shader.vertexShader.replace('#include <project_vertex>', VERTEX);
        shader.fragmentShader = FRAGMENT_PARS + shader.fragmentShader.replace('#include <emissivemap_fragment>', FRAGMENT);
    };
    material.customProgramCacheKey = () => 'gi|' + previousSource + '|' + (previousKey ? previousKey.call(material) : '');
    material.needsUpdate = true;
    return material;
}

// --- Light sources that the view from above cannot see (lit windows on the facades) ---
const emitters = [];
/** A lit building: its light spills on the ground around it (night only) */
export function registerLightEmitter(x, z, radius, intensity) {
    emitters.push({ x, z, radius, intensity });
}
export function clearGlobalIllumination() {
    emitters.length = 0;
    uniforms.giStrength.value = 0;
    baseStrength = 0;
}

/** Follows the scene's light level after the bake (clouds rolling in, tunnels...) */
export function setGlobalIlluminationScale(scale) {
    strengthScale = scale;
    uniforms.giStrength.value = baseStrength * strengthScale;
}

const blurMaterial = new THREE.ShaderMaterial({
    uniforms: { source: { value: null }, direction: { value: new THREE.Vector2() } },
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4( position.xy, 0.0, 1.0 ); }',
    fragmentShader: `uniform sampler2D source; uniform vec2 direction; varying vec2 vUv;
        void main() {
            vec3 sum = vec3( 0.0 ); float total = 0.0;
            for ( int i = -8; i <= 8; i ++ ) {
                float w = exp( - float( i * i ) / 32.0 ); // 17 taps over +-2 sigma
                sum += texture2D( source, vUv + direction * float( i ) ).rgb * w;
                total += w;
            }
            gl_FragColor = vec4( sum / total, 1.0 );
        }`,
    depthTest: false, depthWrite: false,
});
const combineMaterial = new THREE.ShaderMaterial({
    uniforms: { near: { value: null }, wide: { value: null }, heights: { value: null } },
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4( position.xy, 0.0, 1.0 ); }',
    fragmentShader: `uniform sampler2D near, wide, heights; varying vec2 vUv;
        void main() {
            vec3 light = texture2D( near, vUv ).rgb * 0.55 + texture2D( wide, vUv ).rgb * 0.45;
            gl_FragColor = vec4( light, texture2D( heights, vUv ).r );
        }`,
    depthTest: false, depthWrite: false,
});
const quad = new FullScreenQuad(blurMaterial);

let emitterTexture = null;
function getEmitterTexture() {
    if (emitterTexture) return emitterTexture;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 64;
    const ctx = canvas.getContext('2d');
    const glow = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
    glow.addColorStop(0, 'rgba(255,255,255,1)'); glow.addColorStop(0.5, 'rgba(255,255,255,0.4)'); glow.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.fillStyle = glow; ctx.fillRect(0, 0, 64, 64);
    emitterTexture = new THREE.CanvasTexture(canvas);
    return emitterTexture;
}

/**
 * Bakes the bounce light of the level.
 * size: side of the square area (centred on 0, 0); heightAt(x, z): ground height;
 * hide: objects left out of the view from above (karts, sky, clouds...); night: lit windows count;
 * strength: how strong the bounce light is.
 */
export function bakeGlobalIllumination({ renderer, scene, size, heightAt, hide = [], night = false, strength = 1 }) {
    const half = size / 2;
    uniforms.giStrength.value = 0; // the view from above must not include the previous bounce
    if (!giTarget) {
        giTarget = new THREE.WebGLRenderTarget(MAP_SIZE, MAP_SIZE, { type: THREE.HalfFloatType });
    }
    const radiance = new THREE.WebGLRenderTarget(MAP_SIZE, MAP_SIZE, { type: THREE.HalfFloatType });
    const ping = new THREE.WebGLRenderTarget(MAP_SIZE, MAP_SIZE, { type: THREE.HalfFloatType, depthBuffer: false });
    const near = new THREE.WebGLRenderTarget(MAP_SIZE, MAP_SIZE, { type: THREE.HalfFloatType, depthBuffer: false });
    const wide = new THREE.WebGLRenderTarget(MAP_SIZE, MAP_SIZE, { type: THREE.HalfFloatType, depthBuffer: false });

    // Saved state
    const previousTarget = renderer.getRenderTarget();
    const previousClear = renderer.getClearColor(new THREE.Color()), previousAlpha = renderer.getClearAlpha();
    const previousAutoClear = renderer.autoClear;
    const fog = scene.fog, fogNear = fog ? fog.near : 0, fogFar = fog ? fog.far : 0;
    const hidden = hide.filter(object => object && object.visible);
    hidden.forEach(object => { object.visible = false; });
    if (fog) { fog.near = 1e7; fog.far = 2e7; }

    // 1. The level seen from straight above (x to the right, -z up)
    const camera = new THREE.OrthographicCamera(-half, half, half, -half, 1, 3000);
    camera.position.set(0, 1500, 0);
    camera.up.set(0, 0, -1);
    camera.lookAt(0, 0, 0);
    camera.layers.enable(1);
    camera.updateMatrixWorld();
    renderer.setClearColor(0x000000, 1);
    renderer.setRenderTarget(radiance);
    renderer.clear();
    renderer.render(scene, camera);

    // 2. At night, the light of the lit windows spilling around their buildings
    if (night && emitters.length) {
        const spill = new THREE.InstancedMesh(new THREE.PlaneGeometry(2, 2).rotateX(-Math.PI / 2),
            new THREE.MeshBasicMaterial({ map: getEmitterTexture(), color: 0xffb066, transparent: true, blending: THREE.AdditiveBlending, depthTest: false, depthWrite: false }),
            emitters.length);
        const matrix = new THREE.Matrix4(), color = new THREE.Color();
        emitters.forEach((e, k) => {
            spill.setMatrixAt(k, matrix.makeScale(e.radius, 1, e.radius).setPosition(e.x, 0, e.z));
            spill.setColorAt(k, color.setRGB(e.intensity, e.intensity * 0.72, e.intensity * 0.42));
        });
        const spillScene = new THREE.Scene();
        spillScene.add(spill);
        renderer.autoClear = false;
        renderer.render(spillScene, camera);
        renderer.autoClear = previousAutoClear;
        spill.geometry.dispose();
        spill.material.dispose();
    }

    // 3. Spread: a short and a long blur (6 m and 20 m)
    const metresPerTexel = size / MAP_SIZE;
    const blur = (source, target, metres) => {
        const step = Math.max(0.5, metres / metresPerTexel / 4) / MAP_SIZE; // 17 taps over +-2 sigma
        quad.material = blurMaterial;
        blurMaterial.uniforms.source.value = source.texture;
        blurMaterial.uniforms.direction.value.set(step, 0);
        renderer.setRenderTarget(ping);
        quad.render(renderer);
        blurMaterial.uniforms.source.value = ping.texture;
        blurMaterial.uniforms.direction.value.set(0, step);
        renderer.setRenderTarget(target);
        quad.render(renderer);
    };
    blur(radiance, near, 6);
    blur(radiance, wide, 20);

    // 4. With the ground height (the bounce weakens away from the ground)
    const heights = new Float32Array(MAP_SIZE * MAP_SIZE);
    for (let row = 0; row < MAP_SIZE; row++) {
        const z = half - ((row + 0.5) / MAP_SIZE) * size; // row 0 = bottom of the view = +z
        for (let col = 0; col < MAP_SIZE; col++) {
            const h = heightAt(-half + ((col + 0.5) / MAP_SIZE) * size, z);
            heights[row * MAP_SIZE + col] = Number.isFinite(h) ? h : 0;
        }
    }
    const heightTexture = new THREE.DataTexture(heights, MAP_SIZE, MAP_SIZE, THREE.RedFormat, THREE.FloatType);
    heightTexture.needsUpdate = true;
    quad.material = combineMaterial;
    combineMaterial.uniforms.near.value = near.texture;
    combineMaterial.uniforms.wide.value = wide.texture;
    combineMaterial.uniforms.heights.value = heightTexture;
    renderer.setRenderTarget(giTarget);
    quad.render(renderer);

    // Restore
    renderer.setRenderTarget(previousTarget);
    renderer.setClearColor(previousClear, previousAlpha);
    hidden.forEach(object => { object.visible = true; });
    if (fog) { fog.near = fogNear; fog.far = fogFar; }
    [radiance, ping, near, wide].forEach(target => target.dispose());
    heightTexture.dispose();

    uniforms.giMap.value = giTarget.texture;
    uniforms.giBounds.value.set(-half, -half, 1 / size, 1 / size);
    baseStrength = strength;
    uniforms.giStrength.value = baseStrength * strengthScale;
}
