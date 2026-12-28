// The showroom: the vehicles in 3D, one at a time, from the menu. Drag to turn round it, wheel to zoom; arrows or
// the name buttons to switch; "Faire rebondir" drops the body on its springs (the buggy's are the fun ones).
// Its own small renderer and scene, only while it is open.
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { createAdvancedKart, removeKart, shakeKart } from './scenery.js';
import { VEHICLES, vehicleSpec, playerColor } from './profile.js';

let view = null; // { renderer, scene, camera, controls, group, key, susp, ... } while open
const keys = Object.keys(VEHICLES);

// Stats as bars (0..1) from the vehicle's numbers
function statBars(key) {
    const v = vehicleSpec(key);
    const bar = (value, low, high) => THREE.MathUtils.clamp((value - low) / (high - low), 0.08, 1);
    return [
        ['Accélération', bar(v.accel, 0.7, 1.32)],
        ['Vitesse max', bar(v.top, 0.9, 1.12)],
        ['Adhérence', bar(v.grip, 0.7, 1.04)],
        ['Poids', bar(v.mass, 0.6, 1.7)],
        ['Suspension', bar(v.travel, 0.5, 2.7)],
    ];
}

export function openShowroom(startKey, onChoose) {
    const overlay = document.getElementById('showroom-overlay');
    if (!overlay || view) return;
    overlay.style.display = 'flex';
    const holder = overlay.querySelector('.showroom-view');

    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.05;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    holder.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x1b1836);
    const pmrem = new THREE.PMREMGenerator(renderer);
    const environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environment = environment;
    scene.add(new THREE.HemisphereLight(0xcfe6ff, 0x2a2140, 0.9));
    const sun = new THREE.DirectionalLight(0xfff1dc, 2.4);
    sun.position.set(4, 7, 3);
    sun.castShadow = true;
    sun.shadow.mapSize.set(1024, 1024);
    Object.assign(sun.shadow.camera, { left: -4, right: 4, top: 4, bottom: -4, near: 1, far: 20 });
    sun.shadow.bias = -0.0005;
    scene.add(sun);
    // A round turntable floor with a soft rim
    const floor = new THREE.Mesh(new THREE.CircleGeometry(4.2, 64), new THREE.MeshStandardMaterial({ color: 0x3a3560, roughness: 0.55, metalness: 0.1 }));
    floor.rotation.x = -Math.PI / 2;
    floor.receiveShadow = true;
    scene.add(floor);
    const rim = new THREE.Mesh(new THREE.RingGeometry(4.2, 4.35, 64), new THREE.MeshBasicMaterial({ color: 0xff3d7f }));
    rim.rotation.x = -Math.PI / 2;
    rim.position.y = 0.005;
    scene.add(rim);

    const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 100);
    camera.position.set(6.2, 2.9, 6.6);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.target.set(0, 0.95, 0);
    controls.enableDamping = true;
    controls.enablePan = false;
    controls.minDistance = 3.5;
    controls.maxDistance = 13;
    controls.maxPolarAngle = Math.PI * 0.49;
    controls.autoRotate = true;
    controls.autoRotateSpeed = 1.2;
    controls.addEventListener('start', () => { controls.autoRotate = false; }); // (the player took over)

    view = { overlay, holder, renderer, scene, camera, controls, environment, pmrem, group: null, key: null, onChoose,
        susp: { pitch: 0, pitchV: 0, roll: 0, rollV: 0, heave: 0, heaveV: 0 }, time: 0, last: performance.now(), frame: 0 };
    resize();
    window.addEventListener('resize', resize);
    window.addEventListener('keydown', onKey, true);
    show(startKey);
    view.frame = requestAnimationFrame(loop);
}

function closeShowroom() {
    if (!view) return;
    cancelAnimationFrame(view.frame);
    window.removeEventListener('resize', resize);
    window.removeEventListener('keydown', onKey, true);
    dropVehicle();
    view.controls.dispose();
    view.environment.dispose();
    view.pmrem.dispose();
    view.scene.traverse(o => { if (o.isMesh) { o.geometry.dispose(); o.material.dispose(); } });
    view.renderer.dispose();
    view.renderer.forceContextLoss();
    view.renderer.domElement.remove();
    view.overlay.style.display = 'none';
    view = null;
}

function dropVehicle() {
    if (!view.group) return;
    view.scene.remove(view.group);
    removeKart(view.group); // (frees its geometry and materials)
    view.group = null;
}

// Shows a vehicle: built like in a race, in the player's colour; it drops onto its springs
function show(key) {
    dropVehicle();
    const group = createAdvancedKart(playerColor(), false, key);
    const shadow = group.userData.fakeShadow; // (the race scene's blob shadow: not here, real shadows instead)
    if (shadow) { shadow.parent?.remove(shadow); delete group.userData.fakeShadow; }
    group.traverse(o => { if (o.isMesh) { o.castShadow = true; } });
    group.rotation.y = -0.5;
    view.scene.add(group);
    view.group = group;
    view.key = key;
    Object.keys(view.susp).forEach(k => { view.susp[k] = 0; });
    group.userData.susp = view.susp;
    bounce(1.3);
    refreshPanel();
}

// Drops the body on its springs (a jolt of heave, a little pitch and roll), like a landing
function bounce(strength = 1) {
    if (!view) return;
    const travel = vehicleSpec(view.key).travel;
    view.susp.heaveV -= 1.6 * strength * travel;
    view.susp.pitchV += (Math.random() - 0.5) * 1.6 * strength * travel;
    view.susp.rollV += (Math.random() - 0.5) * 2.2 * strength * travel;
}

function refreshPanel() {
    const { overlay, key } = view;
    const v = VEHICLES[key];
    overlay.querySelector('.showroom-title').textContent = `${v.icon} ${v.label}`;
    overlay.querySelector('.showroom-blurb').textContent = v.blurb;
    overlay.querySelector('.showroom-stats').innerHTML = statBars(key).map(([label, value]) =>
        `<div class="showroom-stat"><span>${label}</span><div class="showroom-bar"><div style="width:${Math.round(value * 100)}%"></div></div></div>`).join('');
    overlay.querySelector('.showroom-tabs').innerHTML = keys.map(k =>
        `<button class="class-button${k === key ? ' active' : ''}" data-key="${k}">${VEHICLES[k].icon} ${VEHICLES[k].label}</button>`).join('');
    overlay.querySelectorAll('.showroom-tabs button').forEach(button => button.addEventListener('click', () => show(button.dataset.key)));
}

function step(direction) {
    show(keys[(keys.indexOf(view.key) + direction + keys.length) % keys.length]);
}

function onKey(event) {
    if (!view) return;
    if (event.key === 'ArrowRight') step(1);
    else if (event.key === 'ArrowLeft') step(-1);
    else if (event.key === ' ') bounce();
    else if (event.key === 'Enter') choose();
    else if (event.key === 'Escape') closeShowroom();
    else return;
    event.preventDefault();
    event.stopImmediatePropagation();
}

function choose() {
    if (!view) return;
    const { key, onChoose } = view;
    closeShowroom();
    if (onChoose) onChoose(key);
}

function resize() {
    if (!view) return;
    const width = view.holder.clientWidth, height = view.holder.clientHeight;
    view.renderer.setSize(width, height);
    view.camera.aspect = width / Math.max(1, height);
    view.camera.updateProjectionMatrix();
}

function loop(now) {
    if (!view) return;
    view.frame = requestAnimationFrame(loop);
    const deltaTime = Math.min(0.05, (now - view.last) / 1000);
    view.last = now;
    view.time += deltaTime;
    // The body on its springs (the vehicle's own stiffness and damping: the buggy's sway and bounce)
    const v = vehicleSpec(view.key), s = view.susp, k = v.spring, c = v.damping;
    s.pitchV += (-130 * k * s.pitch - 13 * c * s.pitchV) * deltaTime; s.pitch += s.pitchV * deltaTime;
    s.rollV += (-110 * k * s.roll - 12 * c * s.rollV) * deltaTime; s.roll += s.rollV * deltaTime;
    s.heaveV += (-160 * k * s.heave - 11 * c * s.heaveV) * deltaTime; s.heave += s.heaveV * deltaTime;
    s.heave = THREE.MathUtils.clamp(s.heave, -0.45, 0.45);
    const group = view.group;
    if (group) {
        shakeKart(group, 0, deltaTime, view.time);
        // The driver turns the wheel now and then
        const steer = Math.sin(view.time * 0.7) * 0.35;
        const ud = group.userData;
        if (ud.wheelFL) { ud.wheelFL.rotation.y = steer; ud.wheelFR.rotation.y = steer; }
        if (ud.steeringWheel) ud.steeringWheel.rotation.z = steer * 2.5;
        if (ud.head) ud.head.rotation.y = steer * 1.4;
    }
    view.controls.update();
    view.renderer.render(view.scene, view.camera);
}

export function showroomOpen() { return !!view; }

// Buttons of the overlay (wired once)
export function initShowroom() {
    const overlay = document.getElementById('showroom-overlay');
    if (!overlay) return;
    overlay.querySelector('.showroom-prev')?.addEventListener('click', () => step(-1));
    overlay.querySelector('.showroom-next')?.addEventListener('click', () => step(1));
    overlay.querySelector('.showroom-bounce')?.addEventListener('click', () => bounce());
    overlay.querySelector('.showroom-choose')?.addEventListener('click', choose);
    overlay.querySelector('.showroom-close')?.addEventListener('click', closeShowroom);
}
