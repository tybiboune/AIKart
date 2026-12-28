import * as THREE from 'three';
import { createLightLeakTexture } from './textures.js';

// Camera lens effects, applied as one full-screen pass before the final tone mapping:
//  - light leaks: warm, softly drifting light at the screen edges (stronger in the sun, facing it)
//  - chromatic aberration: slight colour fringing towards the edges (stronger at speed / when boosting)
//  - radial speed blur towards the edges while boosting (only sampled while boosting)
//  - sun lens flare: halo and ghosts, hidden automatically when the sun is behind hills or trees
//  - colour grading: warm at sunset, cool and muted in storms, crisp in the sun
export const LensShader = {
    uniforms: {
        tDiffuse: { value: null },
        tLeak: { value: null },
        time: { value: 0 },
        leakStrength: { value: 0 },
        aberration: { value: 0.0015 },
        aspect: { value: 1 },
        radialBlur: { value: 0 },
        sunUv: { value: new THREE.Vector2(0.5, 0.5) },
        flareStrength: { value: 0 },
        gradeTint: { value: new THREE.Color(1, 1, 1) },
        saturation: { value: 1 },
    },
    vertexShader: /* glsl */`
        varying vec2 vUv;
        void main() {
            vUv = uv;
            gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }`,
    fragmentShader: /* glsl */`
        uniform sampler2D tDiffuse;
        uniform sampler2D tLeak;
        uniform float time;
        uniform float leakStrength;
        uniform float aberration;
        uniform float aspect;
        uniform float radialBlur;
        uniform vec2 sunUv;
        uniform float flareStrength;
        uniform vec3 gradeTint;
        uniform float saturation;
        varying vec2 vUv;

        // Soft disc for flare ghosts
        float ghost(vec2 uv, vec2 center, float radius) {
            float d = length((uv - center) * vec2(aspect, 1.0));
            return 1.0 - smoothstep(radius * 0.55, radius, d);
        }

        void main() {
            vec2 centered = vUv - 0.5;
            float edge2 = dot(centered, centered);
            // Chromatic aberration: red and blue split slightly apart towards the edges
            vec2 offset = centered * aberration * edge2 * 4.0;
            vec4 base = texture2D(tDiffuse, vUv);
            vec3 color = vec3(texture2D(tDiffuse, vUv + offset).r, base.g, texture2D(tDiffuse, vUv - offset).b);

            // Boost: radial blur towards the edges
            if (radialBlur > 0.001) {
                float amount = radialBlur * smoothstep(0.05, 0.5, length(centered));
                vec3 sum = color;
                for (int i = 1; i <= 4; i++) sum += texture2D(tDiffuse, vUv - centered * float(i) * 0.014 * amount).rgb;
                color = sum / 5.0;
            }

            // Sun lens flare: glow, starburst, horizontal streak and a chain of coloured ghosts through the centre.
            // Occlusion: the pixel at the sun must be bright sky (when the sun is just off screen, the nearest edge pixel)
            if (flareStrength > 0.001) {
                vec2 sampleUv = clamp(sunUv, 0.01, 0.99);
                float offScreen = step(0.002, length(sampleUv - sunUv));
                float sunLuma = dot(texture2D(tDiffuse, sampleUv).rgb, vec3(0.333));
                float sunVisible = mix(smoothstep(0.9, 2.5, sunLuma), smoothstep(0.35, 0.9, sunLuma), offScreen);
                vec2 toSun = (vUv - sunUv) * vec2(aspect, 1.0);
                float dist = length(toSun);
                float angle = atan(toSun.y, toSun.x);
                float glow = exp(-dist * 7.0);
                float rays = pow(abs(sin(angle * 6.0 + 0.4)), 18.0) * exp(-dist * 4.0) * 0.6;
                float streak = exp(-abs(toSun.y) * 90.0) * exp(-abs(toSun.x) * 2.2) * 0.45;
                vec3 flare = vec3(1.0, 0.88, 0.66) * (glow * 0.55 + rays + streak);
                vec2 axis = 0.5 - sunUv;
                flare += vec3(1.0, 0.65, 0.3) * ghost(vUv, sunUv + axis * 0.45, 0.03) * 0.28;
                flare += vec3(0.4, 0.95, 0.6) * ghost(vUv, sunUv + axis * 0.8, 0.055) * 0.16;
                flare += vec3(0.55, 0.65, 1.0) * ghost(vUv, sunUv + axis * 1.15, 0.022) * 0.3;
                flare += vec3(1.0, 0.5, 0.75) * ghost(vUv, sunUv + axis * 1.45, 0.09) * 0.12;
                flare += vec3(0.7, 0.85, 1.0) * ghost(vUv, sunUv + axis * 1.8, 0.04) * 0.2;
                // Faint rainbow ring opposite the sun
                float ringDist = length((vUv - (sunUv + axis * 2.1)) * vec2(aspect, 1.0));
                float ring = smoothstep(0.03, 0.0, abs(ringDist - 0.16));
                flare += vec3(0.5 + 0.5 * cos(ringDist * 60.0), 0.5 + 0.5 * cos(ringDist * 60.0 + 2.1), 0.5 + 0.5 * cos(ringDist * 60.0 + 4.2)) * ring * 0.08;
                color += flare * flareStrength * sunVisible;
            }

            // Light leaks, only near the edges of the frame
            vec2 leakUv = vUv * vec2(aspect, 1.0) * 0.55 + vec2(time * 0.011, time * 0.006);
            vec3 leak = texture2D(tLeak, leakUv).rgb * 0.6 + texture2D(tLeak, leakUv * 0.7 + vec2(0.37, -time * 0.004)).rgb * 0.4;
            float edge = smoothstep(0.16, 0.62, length(centered * vec2(1.15, 1.0)));
            color += leak * edge * leakStrength;

            // Colour grading
            color *= gradeTint;
            float luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
            color = max(vec3(0.0), mix(vec3(luma), color, saturation));
            gl_FragColor = vec4(color, base.a);
        }`,
};

export function initLensPass(pass) {
    pass.uniforms.tLeak.value = createLightLeakTexture();
}

const sunProjected = new THREE.Vector3();
const tintSunset = new THREE.Color(1.07, 0.97, 0.86);
const tintStorm = new THREE.Color(0.9, 0.96, 1.06);
const tintSnow = new THREE.Color(0.96, 0.99, 1.05);
const targetTint = new THREE.Color();

/**
 * camera, sunDirection: to place the sun on screen
 * sunny: 0..1 clear-sky factor; sunFacing: 0..1; speedRatio: 0..~1.6; boosting: bool
 * weather: { cloud, rain, fog, snow, storm }; sunElevation in degrees
 */
export function updateLens(pass, deltaTime, { camera, sunDirection, sunny, sunFacing, speedRatio, boosting, weather, sunElevation, inTunnel }) {
    const u = pass.uniforms;
    const ease = rate => Math.min(1, deltaTime * rate);
    u.time.value += deltaTime;
    u.aspect.value = camera.aspect;

    const targetLeak = sunny * (0.12 + 0.33 * sunFacing);
    u.leakStrength.value += (targetLeak - u.leakStrength.value) * ease(1.5);
    const targetAberration = 0.0012 + speedRatio * 0.0018 + (boosting ? 0.006 : 0);
    u.aberration.value += (targetAberration - u.aberration.value) * ease(4);
    u.radialBlur.value += ((boosting ? 1 : 0) - u.radialBlur.value) * ease(5);

    // Sun position on screen
    sunProjected.copy(sunDirection).multiplyScalar(1000).add(camera.position).project(camera);
    const inFront = sunProjected.z < 1;
    // Full strength on screen, fading out as the sun moves up to 40% beyond the edge of the frame
    const onScreen = inFront ? THREE.MathUtils.clamp((1.4 - Math.max(Math.abs(sunProjected.x), Math.abs(sunProjected.y))) / 0.4, 0, 1) : 0;
    u.sunUv.value.set(sunProjected.x * 0.5 + 0.5, sunProjected.y * 0.5 + 0.5);
    const sunVisible = inTunnel ? 0 : Math.min(1, onScreen) * sunny;
    u.flareStrength.value += (sunVisible - u.flareStrength.value) * ease(3);

    // Colour grading from the weather and the height of the sun
    const sunset = THREE.MathUtils.clamp((16 - sunElevation) / 12, 0, 1) * (1 - Math.min(1, weather.cloud));
    targetTint.setRGB(1, 1, 1).lerp(tintSunset, sunset).lerp(tintStorm, Math.min(1, weather.rain * 0.8 + weather.storm * 0.3)).lerp(tintSnow, weather.snow);
    u.gradeTint.value.lerp(targetTint, ease(1));
    const targetSaturation = 1.07 + 0.08 * sunset - 0.25 * Math.min(1, weather.cloud) - 0.15 * weather.fog;
    u.saturation.value += (targetSaturation - u.saturation.value) * ease(1);
}
