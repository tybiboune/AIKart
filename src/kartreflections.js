import * as THREE from 'three';
import { Pass, FullScreenQuad } from 'three/addons/postprocessing/Pass.js';

// Reflections of the karts on the wet road.
// Each kart is drawn a second time, mirrored about the road surface right under it (so the reflection
// stays attached to the kart even on slopes), into a small render target that is then blurred
// and blended over the image wherever the road is the visible surface.
// Lit tail lights also leave a bright streak on the wet road, hanging from their mirror image towards
// the viewer (as lights do on wet asphalt); it is added on top, so it glows.
const REFLECTION_LAYER = 4;
const DOWNSCALE = 3; // reflections are rendered at a third of the screen resolution (they are blurred anyway)

// A soft vertical streak: bright at the top (the light's image), fading down and towards its sides
function createStreakTexture() {
    const canvas = document.createElement('canvas');
    canvas.width = 32; canvas.height = 128;
    const ctx = canvas.getContext('2d');
    const image = ctx.createImageData(32, 128);
    for (let y = 0; y < 128; y++) {
        const v = y / 127; // 0 = top
        const along = Math.pow(1 - v, 1.6) * (1 - Math.exp(-v * 40)) + Math.exp(-Math.pow((v - 0.05) / 0.035, 2)) * 0.8;
        for (let x = 0; x < 32; x++) {
            const u = (x - 15.5) / 15.5;
            const across = Math.exp(-u * u * (5 + 9 * v)); // narrower further down
            const value = Math.min(255, Math.round(255 * along * across));
            const k = (y * 32 + x) * 4;
            image.data[k] = image.data[k + 1] = image.data[k + 2] = 255;
            image.data[k + 3] = value;
        }
    }
    ctx.putImageData(image, 0, 0);
    return new THREE.CanvasTexture(canvas);
}

const blurShader = {
    uniforms: { tDiffuse: { value: null }, direction: { value: new THREE.Vector2() } },
    vertexShader: /* glsl */`
        varying vec2 vUv;
        void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: /* glsl */`
        uniform sampler2D tDiffuse;
        uniform vec2 direction;
        varying vec2 vUv;
        void main() {
            vec4 sum = texture2D(tDiffuse, vUv) * 0.2270270270;
            sum += texture2D(tDiffuse, vUv + direction * 1.3846153846) * 0.3162162162;
            sum += texture2D(tDiffuse, vUv - direction * 1.3846153846) * 0.3162162162;
            sum += texture2D(tDiffuse, vUv + direction * 3.2307692308) * 0.0702702703;
            sum += texture2D(tDiffuse, vUv - direction * 3.2307692308) * 0.0702702703;
            gl_FragColor = sum;
        }`,
};

const compositeShader = {
    uniforms: { tDiffuse: { value: null }, tReflection: { value: null }, tMask: { value: null }, tGlow: { value: null }, strength: { value: 0 } },
    vertexShader: blurShader.vertexShader,
    fragmentShader: /* glsl */`
        uniform sampler2D tDiffuse, tReflection, tMask, tGlow;
        uniform float strength;
        varying vec2 vUv;
        void main() {
            vec4 base = texture2D(tDiffuse, vUv);
            vec4 reflection = texture2D(tReflection, vUv);
            float coverage = clamp(reflection.a, 0.0, 1.0);
            vec3 reflected = reflection.rgb / max(reflection.a, 0.001); // the blur keeps colours premultiplied
            vec2 roadMask = texture2D(tMask, vUv).rg; // (road, how much it reflects from this angle)
            float road = roadMask.x;
            float amount = coverage * roadMask.y * strength;
            // Tail light streaks: added light (brighter than what they lie on), only on the road
            vec3 glow = texture2D(tGlow, vUv).rgb * road * min(1.0, strength * 2.0); // (full strength on a soaked road)
            gl_FragColor = vec4(mix(base.rgb, reflected, amount) + glow, base.a);
        }`,
};

export class KartReflectionPass extends Pass {
    /**
     * getKarts(): kart groups to reflect; getRoad(): the road surface mesh;
     * maskHidden: objects left out of the road-visibility render (cheap, rarely hide the road); lights: lights the reflection needs
     */
    constructor({ scene, camera, getKarts, getRoad, maskHidden, lights }) {
        super();
        this.scene = scene;
        this.camera = camera;
        this.getKarts = getKarts;
        this.getRoad = getRoad;
        this.maskHidden = maskHidden;
        this.strength = 0;
        lights.forEach(light => light.layers.enable(REFLECTION_LAYER));

        const options = { type: THREE.HalfFloatType };
        this.reflectionTarget = new THREE.WebGLRenderTarget(1, 1, options);
        this.blurTargets = [new THREE.WebGLRenderTarget(1, 1, { ...options, depthBuffer: false }), new THREE.WebGLRenderTarget(1, 1, { ...options, depthBuffer: false })];
        this.maskTarget = new THREE.WebGLRenderTarget(1, 1);
        // Tail light streaks: a small scene of sprites, placed on the mirrored lights every frame
        this.glowTarget = new THREE.WebGLRenderTarget(1, 1, { ...options, depthBuffer: false });
        this.glowScene = new THREE.Scene();
        this.glowMaterial = new THREE.SpriteMaterial({ map: createStreakTexture(), color: 0xff2a1a, blending: THREE.AdditiveBlending,
            depthTest: false, depthWrite: false, transparent: true, fog: false });
        this.glowSprites = [];
        this.lightPosition = new THREE.Vector3();
        this.viewDirection = new THREE.Vector3();
        this.blackMaterial = new THREE.MeshBasicMaterial({ color: 0x000000, fog: false });
        // Road mask: red = the road is the visible surface; green = how much it reflects there (Fresnel: faint
        // looking down at the road near the camera, strong looking along it at a low angle, further away)
        this.roadMaskMaterial = new THREE.ShaderMaterial({
            vertexShader: /* glsl */`
                varying vec3 vViewNormal;
                varying vec3 vViewPosition;
                void main() {
                    vViewNormal = normalize(normalMatrix * normal);
                    vec4 mvPosition = modelViewMatrix * vec4(position, 1.0);
                    vViewPosition = mvPosition.xyz;
                    gl_Position = projectionMatrix * mvPosition;
                }`,
            fragmentShader: /* glsl */`
                varying vec3 vViewNormal;
                varying vec3 vViewPosition;
                void main() {
                    float facing = abs(dot(normalize(vViewNormal), normalize(-vViewPosition)));
                    float fresnel = 0.12 + 0.88 * pow(1.0 - facing, 2.2);
                    gl_FragColor = vec4(1.0, fresnel, 0.0, 1.0);
                }`,
            depthFunc: THREE.LessEqualDepth,
        });
        this.blurMaterial = new THREE.ShaderMaterial(blurShader);
        this.compositeMaterial = new THREE.ShaderMaterial(compositeShader);
        this.quad = new FullScreenQuad();
        this.reflecting = false;
        this.hooked = new WeakSet();
        this.savedMatrix = new THREE.Matrix4();
        this.clearColor = new THREE.Color();
        this.up = new THREE.Vector3();
    }

    setSize(width, height) {
        const w = Math.max(1, Math.round(width / DOWNSCALE)), h = Math.max(1, Math.round(height / DOWNSCALE));
        this.reflectionTarget.setSize(w, h);
        this.glowTarget.setSize(w, h);
        this.blurTargets.forEach(target => target.setSize(w, h));
        this.maskTarget.setSize(Math.max(1, Math.round(width / 2)), Math.max(1, Math.round(height / 2)));
    }

    // Kart meshes get drawn mirrored (only while this pass renders the reflections)
    prepareKart(kart) {
        const ud = kart.userData;
        if (!ud.visual) return;
        if (!ud.reflectMatrix) ud.reflectMatrix = new THREE.Matrix4();
        // Mirror plane: the road under the kart (its contact point, tilted with the kart)
        this.up.set(0, 1, 0).transformDirection(ud.visual.matrixWorld);
        const n = this.up, d = n.dot(kart.position);
        ud.reflectMatrix.set(
            1 - 2 * n.x * n.x, -2 * n.x * n.y, -2 * n.x * n.z, 2 * d * n.x,
            -2 * n.x * n.y, 1 - 2 * n.y * n.y, -2 * n.y * n.z, 2 * d * n.y,
            -2 * n.x * n.z, -2 * n.y * n.z, 1 - 2 * n.z * n.z, 2 * d * n.z,
            0, 0, 0, 1);
        if (this.hooked.has(kart)) return;
        this.hooked.add(kart);
        // Its tail lights (the meshes using its brake light material)
        ud.tailLightMeshes = [];
        ud.visual.traverse(mesh => { if (mesh.isMesh && mesh.material === ud.brakeMaterial) ud.tailLightMeshes.push(mesh); });
        const lightRig = new Set(ud.lightRig || []);
        const pass = this;
        ud.visual.traverse(mesh => {
            if (!mesh.isMesh || lightRig.has(mesh)) return;
            mesh.layers.enable(REFLECTION_LAYER);
            mesh.onBeforeRender = function () {
                if (!pass.reflecting) return;
                pass.savedMatrix.copy(this.matrixWorld);
                this.matrixWorld.premultiply(ud.reflectMatrix);
            };
            mesh.onAfterRender = function () {
                if (pass.reflecting) this.matrixWorld.copy(pass.savedMatrix);
            };
        });
    }

    render(renderer, writeBuffer, readBuffer) {
        const { scene, camera } = this;
        const road = this.getRoad();
        const karts = this.getKarts().filter(Boolean);
        karts.forEach(kart => this.prepareKart(kart));

        const autoClear = renderer.autoClear, shadowAuto = renderer.shadowMap.autoUpdate, layers = camera.layers.mask;
        const background = scene.background, clearAlpha = renderer.getClearAlpha();
        renderer.getClearColor(this.clearColor);
        renderer.autoClear = true;
        renderer.shadowMap.autoUpdate = false; // reuse this frame's shadows
        scene.background = null;
        renderer.setClearColor(0x000000, 0);

        // 1. Mirrored karts only
        camera.layers.set(REFLECTION_LAYER);
        this.reflecting = true;
        renderer.setRenderTarget(this.reflectionTarget);
        renderer.render(scene, camera);
        this.reflecting = false;

        // 2. Where the road is the visible surface: everything black, then the road white where it is in front
        camera.layers.mask = layers;
        camera.layers.disable(1);
        // Overlays lying on the asphalt (contact shadows, skid marks, light pools, particles) must not hide the road
        const hidden = this.maskHidden().filter(object => object && object.visible);
        scene.traverseVisible(object => {
            const material = object.material;
            if ((object.isMesh || object.isPoints || object.isSprite) && material && !Array.isArray(material) && (material.transparent || !material.depthWrite)) hidden.push(object);
        });
        hidden.forEach(object => { object.visible = false; });
        renderer.setClearColor(0x000000, 1);
        renderer.setRenderTarget(this.maskTarget);
        scene.overrideMaterial = this.blackMaterial;
        renderer.render(scene, camera);
        scene.overrideMaterial = null;
        if (road) {
            const roadMaterial = road.material;
            road.material = this.roadMaskMaterial;
            renderer.autoClear = false;
            renderer.render(road, camera);
            road.material = roadMaterial;
        }
        hidden.forEach(object => { object.visible = true; });
        camera.layers.mask = layers;

        // 2b. Tail light streaks, from each lit tail light's mirror image down the screen
        this.renderTailLightStreaks(renderer, karts);

        // 3. Blur the reflections (two separable passes)
        const [a, b] = this.blurTargets;
        const texel = 1 / this.reflectionTarget.width, texelY = 1 / this.reflectionTarget.height;
        renderer.autoClear = true;
        this.quad.material = this.blurMaterial;
        let source = this.reflectionTarget.texture;
        for (let i = 0; i < 2; i++) {
            this.blurMaterial.uniforms.tDiffuse.value = source;
            this.blurMaterial.uniforms.direction.value.set(texel * (1 + i), 0);
            renderer.setRenderTarget(a);
            this.quad.render(renderer);
            this.blurMaterial.uniforms.tDiffuse.value = a.texture;
            this.blurMaterial.uniforms.direction.value.set(0, texelY * (1 + i));
            renderer.setRenderTarget(b);
            this.quad.render(renderer);
            source = b.texture;
        }

        // 4. Blend over the image
        const u = this.compositeMaterial.uniforms;
        u.tDiffuse.value = readBuffer.texture;
        u.tReflection.value = source;
        u.tMask.value = this.maskTarget.texture;
        u.tGlow.value = this.glowTarget.texture;
        u.strength.value = this.strength;
        this.quad.material = this.compositeMaterial;
        renderer.setRenderTarget(this.renderToScreen ? null : writeBuffer);
        this.quad.render(renderer);

        renderer.autoClear = autoClear;
        renderer.shadowMap.autoUpdate = shadowAuto;
        scene.background = background;
        renderer.setClearColor(this.clearColor, clearAlpha);
    }

    renderTailLightStreaks(renderer, karts) {
        let used = 0;
        karts.forEach(kart => {
            const ud = kart.userData;
            if (!ud.tailLightMeshes || !ud.brakeMaterial || !ud.reflectMatrix) return;
            // Off (0.6) gives nothing; lights on: a clear streak; braking: a blazing one
            const level = THREE.MathUtils.clamp((ud.brakeMaterial.emissiveIntensity - 0.7) / 3.3, 0, 1);
            if (level <= 0) return;
            ud.tailLightMeshes.forEach(mesh => {
                let sprite = this.glowSprites[used];
                if (!sprite) {
                    sprite = new THREE.Sprite(this.glowMaterial.clone());
                    sprite.center.set(0.5, 0.94); // hangs from the light image, stretching down the screen
                    this.glowSprites.push(sprite);
                    this.glowScene.add(sprite);
                }
                mesh.getWorldPosition(this.lightPosition).applyMatrix4(ud.reflectMatrix);
                sprite.position.copy(this.lightPosition);
                // The viewing angle: looking along the wet road (low camera) stretches a light's reflection into a
                // long streak and makes it brighter (Fresnel); seen from above it shrinks to a short, dimmer spot
                const lookingDown = Math.max(0.05, -this.viewDirection.subVectors(this.lightPosition, this.camera.position).normalize().y);
                const stretch = THREE.MathUtils.clamp(0.16 / lookingDown, 0.25, 2.4);
                const fresnel = THREE.MathUtils.lerp(1.25, 0.45, THREE.MathUtils.smoothstep(lookingDown, 0.1, 0.7));
                sprite.scale.set(0.4, Math.max(0.4, (1.8 + 1.2 * level) * stretch), 1);
                sprite.material.color.setRGB(1, 0.08, 0.045).multiplyScalar((1.5 + 4.5 * level) * fresnel); // (pure red: stays red even when very bright)
                sprite.visible = true;
                used++;
            });
        });
        for (let i = used; i < this.glowSprites.length; i++) this.glowSprites[i].visible = false;
        renderer.setClearColor(0x000000, 0);
        renderer.setRenderTarget(this.glowTarget);
        renderer.clear();
        if (used) renderer.render(this.glowScene, this.camera);
    }

    dispose() {
        [this.reflectionTarget, this.maskTarget, this.glowTarget, ...this.blurTargets].forEach(target => target.dispose());
        [this.blackMaterial, this.roadMaskMaterial, this.blurMaterial, this.compositeMaterial, this.glowMaterial].forEach(material => material.dispose());
        this.glowSprites.forEach(sprite => sprite.material.dispose());
        this.quad.dispose();
    }
}
