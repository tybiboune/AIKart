import * as THREE from 'three';

// Night sky: a dark gradient dome, stars (fading behind clouds) and the moon, following the camera.
// Used instead of the daytime sky model when a level is raced at night.
let nightSky = null, starMaterial = null, domeMaterial = null, moon = null;

export function createNightSky(scene) {
    nightSky = new THREE.Group();
    nightSky.name = 'NightSky';
    nightSky.visible = false;
    domeMaterial = new THREE.ShaderMaterial({
        uniforms: { horizon: { value: new THREE.Color(0x1a2640) }, zenith: { value: new THREE.Color(0x02040b) } },
        vertexShader: /* glsl */`
            varying vec3 vDir;
            void main() { vDir = normalize(position); gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
        fragmentShader: /* glsl */`
            uniform vec3 horizon, zenith;
            varying vec3 vDir;
            void main() { gl_FragColor = vec4(mix(horizon, zenith, pow(clamp(vDir.y, 0.0, 1.0), 0.45)), 1.0); }`,
        side: THREE.BackSide, depthWrite: false, fog: false,
    });
    const dome = new THREE.Mesh(new THREE.SphereGeometry(3500, 24, 12), domeMaterial);
    dome.renderOrder = -2;
    nightSky.add(dome);

    // Stars: random directions on the upper sky, a few brighter ones
    const count = 2200, positions = new Float32Array(count * 3), colors = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
        const y = Math.pow(Math.random(), 0.7) * 0.95 + 0.05, a = Math.random() * Math.PI * 2, r = Math.sqrt(1 - y * y);
        positions.set([Math.cos(a) * r * 3300, y * 3300, Math.sin(a) * r * 3300], i * 3);
        const b = 0.4 + Math.pow(Math.random(), 4) * 1.6, warm = Math.random() * 0.15;
        colors.set([b, b * (1 - warm * 0.3), b * (1 - warm)], i * 3);
    }
    const stars = new THREE.BufferGeometry();
    stars.setAttribute('position', new THREE.BufferAttribute(positions, 3));
    stars.setAttribute('color', new THREE.BufferAttribute(colors, 3));
    starMaterial = new THREE.PointsMaterial({ size: 2.2, sizeAttenuation: false, vertexColors: true, transparent: true, depthWrite: false, fog: false });
    const points = new THREE.Points(stars, starMaterial);
    points.renderOrder = -1;
    nightSky.add(points);

    // Moon: a glowing disc (blooms a little)
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext('2d');
    const glow = ctx.createRadialGradient(64, 64, 10, 64, 64, 64);
    glow.addColorStop(0, 'rgba(255,255,245,1)'); glow.addColorStop(0.32, 'rgba(240,242,255,1)');
    glow.addColorStop(0.36, 'rgba(200,210,255,0.35)'); glow.addColorStop(1, 'rgba(160,180,255,0)');
    ctx.fillStyle = glow; ctx.fillRect(0, 0, 128, 128);
    ctx.fillStyle = 'rgba(180,185,200,0.35)'; // a few "seas"
    [[54, 52, 9], [72, 66, 7], [60, 74, 5]].forEach(([x, y, r]) => { ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.fill(); });
    moon = new THREE.Sprite(new THREE.SpriteMaterial({ map: new THREE.CanvasTexture(canvas), color: new THREE.Color(2.2, 2.2, 2.1), fog: false, depthWrite: false }));
    moon.scale.setScalar(260);
    nightSky.add(moon);
    scene.add(nightSky);
    return nightSky;
}

/** on: night sky shown; camera: the sky follows it; moonDirection: towards the moon; cloud 0..1 hides the stars */
export function updateNightSky(on, camera, moonDirection, cloud) {
    if (!nightSky) return;
    nightSky.visible = on;
    if (!on) return;
    nightSky.position.copy(camera.position);
    // Always inside the camera's view distance (short on the small circuits: the dome and stars were clipped)
    nightSky.scale.setScalar(Math.min(1, (camera.far * 0.92) / 3500));
    // The moon stays well above the hills, whatever the angle of the (moon)light
    moon.position.set(moonDirection.x, Math.max(moonDirection.y, 0.42), moonDirection.z).normalize().multiplyScalar(3000);
    moon.material.opacity = 1 - 0.85 * cloud;
    starMaterial.opacity = Math.max(0, 1 - 1.3 * cloud);
}

/** A copy of the dome for the reflections' environment map */
export function nightEnvironmentScene() {
    const envScene = new THREE.Scene();
    envScene.add(new THREE.Mesh(new THREE.SphereGeometry(100, 16, 8), domeMaterial));
    return envScene;
}
