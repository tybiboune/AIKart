import * as THREE from 'three';

// --- Animated cloud layer: one large plane high above the camera, drawn with a noise shader ---
// Coverage, darkness and drift follow the weather; the number of noise layers follows the quality level.
const CLOUD_HEIGHT = 260;
const CLOUD_SIZE = 3600;

const cloudVertexShader = /* glsl */`
    varying vec3 vWorld;
    void main() {
        vec4 world = modelMatrix * vec4(position, 1.0);
        vWorld = world.xyz;
        gl_Position = projectionMatrix * viewMatrix * world;
    }`;
const cloudFragmentShader = /* glsl */`
    uniform float uTime, uCoverage, uDarkness, uFlash;
    uniform int uOctaves;
    uniform vec2 uWind;
    uniform vec3 uSunDir, uLitColor, uShadeColor, uViewPos;
    varying vec3 vWorld;

    float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
    float noise(vec2 p) {
        vec2 i = floor(p), f = fract(p);
        f = f * f * (3.0 - 2.0 * f);
        return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
    }
    float fbm(vec2 p) {
        float value = 0.0, amplitude = 0.5;
        const mat2 turn = mat2(0.8, -0.6, 0.6, 0.8);
        for (int i = 0; i < 5; i++) {
            if (i >= uOctaves) break;
            value += amplitude * noise(p);
            p = turn * p * 2.03 + 11.7;
            amplitude *= 0.5;
        }
        return value;
    }
    void main() {
        vec2 p = vWorld.xz / 420.0 + uWind * uTime;
        float shape = fbm(p);
        float threshold = mix(0.62, 0.18, uCoverage);
        float density = smoothstep(threshold, threshold + 0.12, shape);
        if (density < 0.01) discard;
        // Fake lighting: denser parts are darker underneath; edges catch the light, more so towards the sun
        vec3 toPoint = normalize(vWorld - uViewPos);
        float towardsSun = pow(max(0.0, dot(toPoint, uSunDir)), 6.0);
        float thickness = smoothstep(threshold, threshold + 0.5, shape);
        vec3 color = mix(uLitColor, uShadeColor, thickness * (0.55 + 0.45 * uDarkness));
        color += uLitColor * towardsSun * (1.0 - thickness) * 0.6;
        color += vec3(0.7, 0.75, 1.0) * uFlash * (1.0 - thickness * 0.5);
        // Fade out towards the horizon so the layer melts into the sky
        float distance2D = length(vWorld.xz - uViewPos.xz);
        float horizon = 1.0 - smoothstep(${(CLOUD_SIZE * 0.3).toFixed(1)}, ${(CLOUD_SIZE * 0.45).toFixed(1)}, distance2D);
        gl_FragColor = vec4(color, density * horizon);
        #include <tonemapping_fragment>
        #include <colorspace_fragment>
    }`;

let cloudLayer = null;
const litColor = new THREE.Color();
const shadeColor = new THREE.Color();
const shadeStorm = new THREE.Color(0x3a4048);
const shadeFair = new THREE.Color(0x9aa4b2);

export function createCloudLayer(scene) {
    const material = new THREE.ShaderMaterial({
        uniforms: {
            uTime: { value: 0 },
            uCoverage: { value: 0.3 },
            uDarkness: { value: 0 },
            uFlash: { value: 0 },
            uOctaves: { value: 4 },
            uWind: { value: new THREE.Vector2(0.006, 0.0025) },
            uSunDir: { value: new THREE.Vector3(0, 1, 0) },
            uLitColor: { value: new THREE.Color(1, 1, 1) },
            uShadeColor: { value: new THREE.Color(0.6, 0.65, 0.7) },
            uViewPos: { value: new THREE.Vector3() },
        },
        vertexShader: cloudVertexShader,
        fragmentShader: cloudFragmentShader,
        transparent: true,
        depthWrite: false,
        side: THREE.DoubleSide,
        fog: false,
    });
    cloudLayer = new THREE.Mesh(new THREE.PlaneGeometry(CLOUD_SIZE, CLOUD_SIZE), material);
    cloudLayer.rotation.x = -Math.PI / 2;
    cloudLayer.frustumCulled = false;
    cloudLayer.renderOrder = -1; // before other transparent objects (it is behind all of them)
    cloudLayer.name = 'CloudLayer';
    scene.add(cloudLayer);
    return cloudLayer;
}

/**
 * camera; weather: { cloud, rain, storm, flash }; sunDirection; sunColor: the sun light colour;
 * octaves: noise layers from the quality level; inTunnel hides the layer
 */
export function updateCloudLayer(deltaTime, { camera, weather, sunDirection, sunColor, octaves, hidden, night = false }) {
    if (!cloudLayer) return;
    cloudLayer.visible = !hidden;
    if (hidden) return;
    const u = cloudLayer.material.uniforms;
    cloudLayer.position.set(camera.position.x, Math.max(CLOUD_HEIGHT, camera.position.y + 120), camera.position.z);
    u.uViewPos.value.copy(camera.position);
    const windSpeed = 1 + weather.storm * 1.5 + weather.rain * 0.8;
    u.uTime.value += deltaTime * windSpeed;
    const cloud = Math.min(1, weather.cloud);
    const coverage = Math.min(1, 0.42 + cloud * 0.58 + weather.rain * 0.2); // a few fair-weather clouds even in the sun
    u.uCoverage.value += (coverage - u.uCoverage.value) * Math.min(1, deltaTime * 0.5);
    u.uDarkness.value = Math.min(1, cloud * 0.5 + weather.rain * 0.6 + weather.storm * 0.4);
    u.uFlash.value = weather.flash;
    u.uOctaves.value = octaves;
    u.uSunDir.value.copy(sunDirection);
    litColor.copy(sunColor).lerp(shadeFair, cloud * 0.55);
    u.uLitColor.value.copy(litColor).multiplyScalar(3.2 - 2.0 * cloud); // brighter than the sky behind
    shadeColor.copy(shadeFair).lerp(shadeStorm, u.uDarkness.value);
    u.uShadeColor.value.copy(shadeColor);
    if (night) { // dark clouds, faintly moonlit
        u.uLitColor.value.multiplyScalar(0.12);
        u.uShadeColor.value.multiplyScalar(0.08);
    }
}
