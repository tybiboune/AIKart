// The vehicles other than the kart: each builder makes the suspended body (everything but the wheels) and
// returns its layout for scenery.js (wheels, headlamps, tail lamps). See profile.js VEHICLES for how they drive.
// - buggy: a super buggy on huge knobbly wheels, an open roll cage, long-travel suspension you can see working
//   (springs and arms follow the body as it bounces), a whip antenna with a flag
// - truck: a little cab-over lorry, driver behind the windscreen, a tall box at the back, dual rear axle
// - drift: a low coupe with wide arches, a glass cabin, a big rear wing and cambered wheels
import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { vehicleKit } from './scenery.js';
import { wheelRadius } from './constants.js';

const glassMaterial = new THREE.MeshPhysicalMaterial({ color: 0x9cc4dc, roughness: 0.05, metalness: 0.1, transparent: true, opacity: 0.32, clearcoat: 1, depthWrite: false });
const tintedGlassMaterial = new THREE.MeshPhysicalMaterial({ color: 0x1c2630, roughness: 0.05, metalness: 0.3, transparent: true, opacity: 0.55, clearcoat: 1, depthWrite: false });
const cargoMaterial = new THREE.MeshStandardMaterial({ color: 0xe9e6df, roughness: 0.7 });
const springMaterial = new THREE.MeshStandardMaterial({ color: 0xffc21a, roughness: 0.35, metalness: 0.5 });
const flagMaterial = new THREE.MeshStandardMaterial({ color: 0xff6a1a, emissive: 0xff4a00, emissiveIntensity: 0.25, roughness: 0.8, side: THREE.DoubleSide });
const UP = new THREE.Vector3(0, 1, 0);

// A tube between two points (in the body), for roll cages and braces
function tube(parent, material, a, b, radius = 0.05) {
    const from = new THREE.Vector3(...a), to = new THREE.Vector3(...b);
    const mesh = new THREE.Mesh(new THREE.CylinderGeometry(radius, radius, from.distanceTo(to), 8), material);
    mesh.position.copy(from).add(to).multiplyScalar(0.5);
    mesh.quaternion.setFromUnitVectors(UP, to.clone().sub(from).normalize());
    mesh.castShadow = true;
    parent.add(mesh);
    return mesh;
}
// A flat decal of the livery (stripes and race number) on a side: facing +x (side 1) or -x (side -1)
function sideDecal(body, material, side, width, height, x, y, z) {
    const decal = new THREE.Mesh(new THREE.PlaneGeometry(width, height), material);
    decal.position.set(side * x, y, z);
    decal.rotation.y = side * Math.PI / 2;
    body.add(decal);
    return decal;
}
// Brake / tail lamps and headlamp boxes on the body
function lamps(add, kit, brakeMaterial, front, rear, size = [0.24, 0.1]) {
    front.forEach(([x, y, z]) => add(new THREE.BoxGeometry(size[0], size[1], 0.04), kit.headlightMaterial, x, y, z, false));
    rear.forEach(([x, y, z]) => add(new THREE.BoxGeometry(size[0], size[1], 0.05), brakeMaterial, x, y, z, false));
}

// --- Shared geometry, built once ---
let shared = null;
function sharedGeometry() {
    if (shared) return shared;
    const kit = vehicleKit();
    // Knobbly off-road tyre: the kart's tyre with staggered blocks all round the tread (at the kart's size,
    // scaled up with the wheel)
    const lugs = [];
    const count = 18;
    for (let i = 0; i < count; i++) {
        for (const side of [-1, 1]) {
            const lug = new THREE.BoxGeometry(0.13, 0.07, 0.085);
            lug.translate(side * 0.075 + (i % 2 ? 0.02 : -0.02) * side, wheelRadius + 0.012, 0);
            lug.rotateX((i + (side > 0 ? 0.5 : 0)) * Math.PI * 2 / count);
            lugs.push(lug.toNonIndexed());
        }
    }
    const knobbly = mergeGeometries([kit.parts.tyre.clone().toNonIndexed(), ...lugs].map(g => { g.deleteAttribute('uv'); return g; }));
    // Coil spring, 1 m tall along y (centred), stretched to length each frame; and a damper rod inside it
    const turns = 9, points = [];
    for (let i = 0; i <= turns * 16; i++) {
        const a = i / 16 * Math.PI * 2;
        points.push(new THREE.Vector3(Math.cos(a) * 0.1, i / (turns * 16) - 0.5, Math.sin(a) * 0.1));
    }
    const coil = new THREE.TubeGeometry(new THREE.CatmullRomCurve3(points), turns * 16, 0.022, 5, false);
    const damper = new THREE.CylinderGeometry(0.045, 0.045, 1, 8);
    const arm = new THREE.CylinderGeometry(0.035, 0.035, 1, 6);
    shared = { knobbly, coil, damper, arm };
    return shared;
}

// ======================= Super buggy =======================
function buildBuggy(ctx) {
    const kit = vehicleKit();
    const geometry = sharedGeometry();
    const { kartGroup, visual, body, add, bodyMaterial, brakeMaterial, color } = ctx;
    const cage = kit.exhaustMaterial; // (a chrome roll cage)
    const frame = kit.frameMaterial;
    const halfDepth = 1.62;

    // Floor pan and skid plate, nose, side panels, engine cover
    add(new THREE.BoxGeometry(1.15, 0.08, 2.5), frame, 0, 0.8, 0);
    add(new THREE.BoxGeometry(0.9, 0.06, 0.7), frame, 0, 0.78, 1.32).rotation.x = -0.35;
    add(new RoundedBoxGeometry(1.0, 0.3, 0.7, 2, 0.08), bodyMaterial, 0, 1.0, 1.12).rotation.x = 0.22;
    [-1, 1].forEach(s => add(new RoundedBoxGeometry(0.07, 0.42, 1.35, 2, 0.03), bodyMaterial, s * 0.6, 1.04, 0.0));
    add(new RoundedBoxGeometry(0.95, 0.52, 0.8, 2, 0.1), bodyMaterial, 0, 1.12, -0.98);
    add(new THREE.BoxGeometry(0.8, 0.06, 0.6), frame, 0, 1.4, -0.98); // engine grille
    const livery = kit.liveryMaterial(kartGroup, color);
    [-1, 1].forEach(s => sideDecal(body, livery, s, 1.25, 0.31, 0.64, 1.05, 0));

    // Driver
    const cockpit = new THREE.Group();
    cockpit.position.set(0, 0.36, 0.05);
    body.add(cockpit);
    kit.addCockpit(ctx, cockpit);

    // Roll cage: front and rear hoops, roof bars, braces down to the nose and the engine, nerf bars
    const hoopFront = [0.58, 0.84, 0.62, 0.45, 2.15, 0.18], hoopRear = [0.58, 0.84, -0.62, 0.48, 2.32, -0.56];
    [-1, 1].forEach(s => {
        tube(body, cage, [s * hoopFront[0], hoopFront[1], hoopFront[2]], [s * hoopFront[3], hoopFront[4], hoopFront[5]]);
        tube(body, cage, [s * hoopRear[0], hoopRear[1], hoopRear[2]], [s * hoopRear[3], hoopRear[4], hoopRear[5]]);
        tube(body, cage, [s * hoopFront[3], hoopFront[4], hoopFront[5]], [s * hoopRear[3], hoopRear[4], hoopRear[5]]);
        tube(body, cage, [s * 0.52, 1.35, 0.5], [s * 0.38, 0.98, 1.48]);            // down to the nose
        tube(body, cage, [s * hoopRear[3], hoopRear[4], hoopRear[5]], [s * 0.38, 1.25, -1.38]); // down to the engine
        tube(body, cage, [s * 0.74, 0.86, 0.72], [s * 0.74, 0.86, -0.72], 0.04);    // nerf bar
        tube(body, cage, [s * 0.74, 0.86, 0.72], [s * 0.58, 0.84, 0.62], 0.04);
        tube(body, cage, [s * 0.74, 0.86, -0.72], [s * 0.58, 0.84, -0.62], 0.04);
    });
    tube(body, cage, [-hoopFront[3], hoopFront[4], hoopFront[5]], [hoopFront[3], hoopFront[4], hoopFront[5]]);
    tube(body, cage, [-hoopRear[3], hoopRear[4], hoopRear[5]], [hoopRear[3], hoopRear[4], hoopRear[5]]);
    tube(body, cage, [-hoopRear[3], hoopRear[4], hoopRear[5]], [hoopRear[0], hoopRear[1], hoopRear[2]], 0.04); // diagonal
    tube(body, cage, [-0.5, 0.86, 1.52], [0.5, 0.86, 1.52], 0.06); // front bumper
    tube(body, cage, [-0.5, 1.02, -1.42], [0.5, 1.02, -1.42], 0.06); // rear bumper
    // Light bar on the roof
    add(new THREE.BoxGeometry(0.95, 0.12, 0.12), frame, 0, 2.24, 0.2, false);
    for (let i = 0; i < 4; i++) add(new THREE.BoxGeometry(0.16, 0.08, 0.03), kit.headlightMaterial, -0.33 + i * 0.22, 2.24, 0.27, false);

    // Lamps, exhaust
    lamps(add, kit, brakeMaterial, [[-0.32, 1.02, 1.47], [0.32, 1.02, 1.47]], [[-0.3, 1.2, -1.39], [0.3, 1.2, -1.39]], [0.2, 0.09]);
    const exhaust = add(new THREE.CylinderGeometry(0.06, 0.07, 0.55, 10), kit.exhaustMaterial, 0.3, 1.5, -1.2, false);
    exhaust.rotation.x = -0.5;
    kartGroup.userData.exhaustTips = [new THREE.Vector3(0.3, 1.74, -1.33)];

    // Whip antenna with a flag, on the rear hoop: it lags behind the body and whips about
    const antenna = new THREE.Group();
    antenna.position.set(-0.48, 2.32, -0.56);
    body.add(antenna);
    const rod = new THREE.Mesh(new THREE.CylinderGeometry(0.008, 0.014, 1.7, 5).translate(0, 0.85, 0), kit.frameMaterial);
    antenna.add(rod);
    const flagShape = new THREE.Shape([new THREE.Vector2(0, 0), new THREE.Vector2(-0.42, -0.13), new THREE.Vector2(0, -0.26)]);
    const flag = new THREE.Mesh(new THREE.ShapeGeometry(flagShape).rotateY(Math.PI / 2), flagMaterial);
    flag.position.y = 1.7;
    antenna.add(flag);

    // Long-travel suspension, in the wheels' space (they follow the body each frame): a coil-over from the hub up to
    // the cage, and two arms from the hub to the floor
    const wheelX = 1.2, wheelZ = 1.18, radius = 0.62;
    const wheels = [
        { x: wheelX, z: wheelZ, front: true, radius, width: 1.45 }, { x: -wheelX, z: wheelZ, front: true, radius, width: 1.45 },
        { x: wheelX, z: -wheelZ, radius, width: 1.6 }, { x: -wheelX, z: -wheelZ, radius, width: 1.6 },
    ];
    const links = [];
    // share: how much of the hub-to-mount length the part covers (the damper rod: the middle of the spring)
    const link = (geometryOf, material, wheelIndex, hub, mount, share = 1) => {
        const mesh = new THREE.Mesh(geometryOf, material);
        mesh.castShadow = true;
        visual.add(mesh);
        links.push({ mesh, wheelIndex, share, hub: new THREE.Vector3(...hub), mount: new THREE.Vector3(...mount) });
    };
    wheels.forEach((wheel, i) => {
        const s = Math.sign(wheel.x), z = wheel.z, f = Math.sign(z);
        link(geometry.coil, springMaterial, i, [-s * 0.3, 0.16, 0], [s * 0.5, 1.5, z - f * 0.3]);
        link(geometry.damper, kit.exhaustMaterial, i, [-s * 0.3, 0.16, 0], [s * 0.5, 1.5, z - f * 0.3], 0.62);
        link(geometry.arm, frame, i, [-s * 0.3, -0.05, 0], [s * 0.5, 0.82, z + 0.25]);
        link(geometry.arm, frame, i, [-s * 0.3, -0.05, 0], [s * 0.5, 0.82, z - 0.25]);
    });

    const ud = kartGroup.userData;
    ud.bumps = 2.4;
    ud.buggy = { links, antenna, flag, ax: 0, avx: 0, az: 0, avz: 0, lastRx: 0, lastRz: 0, lastY: 0 };
    ud.animateParts = animateBuggy;
    return {
        halfDepth, wheels, tyre: geometry.knobbly, tagHeight: 3.2,
        beams: [[-0.32, 1.02, 1.5], [0.32, 1.02, 1.5]],
        tailGlows: [[-0.3, 1.2, -1.42], [0.3, 1.2, -1.42]],
    };
}

// Each frame (from shakeKart, after the body moved): the wheels bob on their own over the bumps, the springs and
// arms stretch between the wheels and the body, the antenna lags behind the body's moves and whips back
const hubPoint = new THREE.Vector3(), mountPoint = new THREE.Vector3(), linkDirection = new THREE.Vector3();
function animateBuggy(kartGroup, speedFactor, deltaTime, time, noise) {
    const ud = kartGroup.userData;
    const body = ud.body, buggy = ud.buggy;
    const d = ud.odometer || 0, seed = ud.shakeSeed || 0;
    // Wheels: each one rides its own bumps (the body floats over them on its soft springs)
    ud.wheelPivots.forEach((pivot, i) => {
        const bump = noise(d * 1.6 + i * 3.7, seed + i * 11) * 0.07 + noise(d * 0.45 + i, seed + i * 5) * 0.05;
        pivot.position.y = pivot.userData.rest + Math.max(-0.02, bump) * speedFactor;
    });
    body.updateMatrix();
    for (const l of buggy.links) {
        const pivot = ud.wheelPivots[l.wheelIndex];
        hubPoint.copy(l.hub).add(pivot.position);
        mountPoint.copy(l.mount).applyMatrix4(body.matrix);
        linkDirection.subVectors(mountPoint, hubPoint);
        const length = linkDirection.length();
        l.mesh.position.copy(hubPoint).addScaledVector(linkDirection, 0.5);
        l.mesh.quaternion.setFromUnitVectors(UP, linkDirection.divideScalar(length));
        l.mesh.scale.set(1, length * l.share, 1);
    }
    // Antenna: a stiff whip. When the body pitches or rolls, the rod's inertia keeps it back, then it springs over
    const dt = Math.max(deltaTime, 1e-3);
    buggy.ax -= (body.rotation.x - buggy.lastRx) * 1.3;
    buggy.az -= (body.rotation.z - buggy.lastRz) * 1.3;
    buggy.avx -= (body.position.y - buggy.lastY) / dt * 0.02 * Math.sign(buggy.ax || 1);
    buggy.lastRx = body.rotation.x; buggy.lastRz = body.rotation.z; buggy.lastY = body.position.y;
    const lean = -0.22 * speedFactor; // swept back by the wind
    buggy.avx += (70 * (lean - buggy.ax) - 2.2 * buggy.avx + (Math.random() - 0.5) * 40 * speedFactor) * dt;
    buggy.avz += (70 * -buggy.az - 2.2 * buggy.avz + (Math.random() - 0.5) * 30 * speedFactor) * dt;
    buggy.ax = THREE.MathUtils.clamp(buggy.ax + buggy.avx * dt, -0.8, 0.8);
    buggy.az = THREE.MathUtils.clamp(buggy.az + buggy.avz * dt, -0.8, 0.8);
    buggy.antenna.rotation.set(buggy.ax, 0, buggy.az);
    buggy.flag.rotation.y = Math.sin(time * (8 + 14 * speedFactor) + seed) * (0.15 + 0.35 * speedFactor);
}

// ======================= Truck =======================
function buildTruck(ctx) {
    const kit = vehicleKit();
    const { kartGroup, body, add, bodyMaterial, brakeMaterial, color } = ctx;
    const frame = kit.frameMaterial;
    const halfDepth = 1.66;

    // Chassis rails, the cab (lower body above the front wheels, a narrow block between them), roof and deflector
    add(new THREE.BoxGeometry(1.15, 0.22, 3.1), frame, 0, 0.62, -0.08);
    add(new RoundedBoxGeometry(1.74, 0.42, 1.18, 2, 0.06), bodyMaterial, 0, 1.2, 1.02);
    add(new RoundedBoxGeometry(1.08, 0.45, 1.1, 2, 0.05), bodyMaterial, 0, 0.82, 1.05);
    add(new RoundedBoxGeometry(1.76, 0.14, 1.22, 2, 0.05), bodyMaterial, 0, 2.02, 1.02);
    add(new RoundedBoxGeometry(1.5, 0.3, 0.55, 2, 0.1), bodyMaterial, 0, 2.2, 0.86).rotation.x = -0.32;
    [[-0.82, 1.55], [0.82, 1.55], [-0.82, 0.5], [0.82, 0.5]].forEach(([x, z]) => add(new THREE.BoxGeometry(0.08, 0.62, 0.08), bodyMaterial, x, 1.7, z));
    add(new THREE.BoxGeometry(1.7, 0.62, 0.06), bodyMaterial, 0, 1.7, 0.47);
    // Windows (the driver shows through them)
    add(new THREE.PlaneGeometry(1.56, 0.58), glassMaterial, 0, 1.7, 1.58, false);
    [-1, 1].forEach(s => { const pane = add(new THREE.PlaneGeometry(1.0, 0.56), glassMaterial, s * 0.84, 1.7, 1.02, false); pane.rotation.y = s * Math.PI / 2; });
    // Grille, bumper, mirrors
    add(new THREE.BoxGeometry(1.1, 0.3, 0.05), frame, 0, 1.18, 1.62, false);
    for (let i = 0; i < 3; i++) add(new THREE.BoxGeometry(1.0, 0.03, 0.03), kit.exhaustMaterial, 0, 1.08 + i * 0.1, 1.645, false);
    add(new RoundedBoxGeometry(1.9, 0.26, 0.28, 2, 0.06), kit.exhaustMaterial, 0, 0.62, 1.66);
    [-1, 1].forEach(s => {
        tube(body, frame, [s * 0.86, 1.62, 1.35], [s * 1.08, 1.62, 1.35], 0.025);
        add(new THREE.BoxGeometry(0.06, 0.26, 0.15), frame, s * 1.1, 1.62, 1.35, false);
    });

    // Driver behind the windscreen
    const cockpit = new THREE.Group();
    cockpit.position.set(0, 0.36, 1.0);
    cockpit.scale.setScalar(0.9);
    body.add(cockpit);
    kit.addCockpit(ctx, cockpit);

    // Box at the back with a stripe of the truck's colour and the livery on its sides; mud flaps
    add(new RoundedBoxGeometry(1.82, 1.22, 1.95, 2, 0.05), cargoMaterial, 0, 1.68, -0.64);
    add(new THREE.BoxGeometry(1.84, 0.2, 1.97), bodyMaterial, 0, 1.2, -0.64);
    const livery = kit.liveryMaterial(kartGroup, color);
    [-1, 1].forEach(s => sideDecal(body, livery, s, 1.8, 0.45, 0.925, 1.78, -0.64));
    [-1, 1].forEach(s => add(new THREE.BoxGeometry(0.34, 0.36, 0.03), frame, s * 0.82, 0.5, -1.68, false));

    // Exhaust stack behind the cab (smoke from its top), lamps
    add(new THREE.CylinderGeometry(0.07, 0.07, 1.4, 10), kit.exhaustMaterial, 0.72, 1.78, 0.4, false);
    kartGroup.userData.exhaustTips = [new THREE.Vector3(0.72, 2.5, 0.4)];
    lamps(add, kit, brakeMaterial, [[-0.62, 0.92, 1.64], [0.62, 0.92, 1.64]], [[-0.7, 0.74, -1.66], [0.7, 0.74, -1.66]], [0.26, 0.14]);

    // (the two rear axles a tyre's width apart, with a gap between the tyres)
    const radius = 0.5, rearRadius = 0.45;
    return {
        halfDepth, tagHeight: 3.2,
        wheels: [
            { x: 0.82, z: 1.02, front: true, radius, width: 1.3 }, { x: -0.82, z: 1.02, front: true, radius, width: 1.3 },
            { x: 0.82, z: -0.2, radius: rearRadius, width: 1.5 }, { x: -0.82, z: -0.2, radius: rearRadius, width: 1.5 },
            { x: 0.82, z: -1.18, radius: rearRadius, width: 1.5 }, { x: -0.82, z: -1.18, radius: rearRadius, width: 1.5 },
        ],
        beams: [[-0.62, 0.92, 1.68], [0.62, 0.92, 1.68]],
        tailGlows: [[-0.7, 0.74, -1.7], [0.7, 0.74, -1.7]],
    };
}

// ======================= Drift car =======================
function buildDriftCar(ctx) {
    const kit = vehicleKit();
    const { kartGroup, body, add, bodyMaterial, brakeMaterial, color } = ctx;
    const frame = kit.frameMaterial;
    const halfDepth = 1.64;

    // Low body, hood, rear deck, arches over the wheels, glass cabin with a roof
    add(new RoundedBoxGeometry(1.42, 0.42, 3.2, 3, 0.12), bodyMaterial, 0, 0.5, 0);
    add(new RoundedBoxGeometry(1.36, 0.12, 1.15, 2, 0.05), bodyMaterial, 0, 0.73, 0.98).rotation.x = 0.07;
    add(new RoundedBoxGeometry(1.36, 0.12, 0.8, 2, 0.05), bodyMaterial, 0, 0.74, -1.18);
    [-1, 1].forEach(s => [-1, 1].forEach(f => {
        add(new RoundedBoxGeometry(0.42, 0.13, 0.98, 2, 0.05), bodyMaterial, s * 0.86, 0.84, f * 1.06);
        add(new RoundedBoxGeometry(0.2, 0.32, 0.98, 2, 0.05), bodyMaterial, s * 0.75, 0.64, f * 1.06);
    }));
    add(new RoundedBoxGeometry(1.2, 0.42, 1.35, 3, 0.15), tintedGlassMaterial, 0, 0.92, -0.2, false);
    add(new RoundedBoxGeometry(1.08, 0.06, 0.9, 2, 0.03), bodyMaterial, 0, 1.14, -0.26);
    // Splitter, side skirts, diffuser
    add(new THREE.BoxGeometry(1.6, 0.04, 0.3), frame, 0, 0.3, 1.6, false);
    [-1, 1].forEach(s => add(new THREE.BoxGeometry(0.08, 0.1, 1.2), frame, s * 0.72, 0.32, 0, false));
    add(new THREE.BoxGeometry(1.2, 0.12, 0.2), frame, 0, 0.34, -1.6, false);
    // Big rear wing on two struts
    add(new RoundedBoxGeometry(1.7, 0.06, 0.42, 2, 0.025), frame, 0, 1.28, -1.42);
    [-1, 1].forEach(s => {
        add(new THREE.BoxGeometry(0.06, 0.48, 0.22), frame, s * 0.42, 1.03, -1.42);
        add(new THREE.BoxGeometry(0.04, 0.3, 0.5), bodyMaterial, s * 0.86, 1.24, -1.42);
    });
    // Livery: stripes and number along the sides and down the bonnet
    const livery = kit.liveryMaterial(kartGroup, color);
    [-1, 1].forEach(s => sideDecal(body, livery, s, 1.5, 0.32, 0.712, 0.52, 0));
    const hoodGeometry = new THREE.PlaneGeometry(0.46, 1.05);
    const uv = hoodGeometry.attributes.uv;
    for (let k = 0; k < uv.count; k++) uv.setXY(k, uv.getY(k), 1 - uv.getX(k));
    const hood = new THREE.Mesh(hoodGeometry, livery);
    hood.position.set(0, 0.795, 0.98);
    hood.rotation.x = -Math.PI / 2 + 0.07;
    body.add(hood);

    // Driver, low in the cabin
    const cockpit = new THREE.Group();
    cockpit.position.set(0, -0.18, 0.04);
    cockpit.scale.setScalar(0.75);
    body.add(cockpit);
    kit.addCockpit(ctx, cockpit);

    // Lamps, twin exhausts in the middle
    lamps(add, kit, brakeMaterial, [[-0.5, 0.6, 1.6], [0.5, 0.6, 1.6]], [[-0.5, 0.62, -1.61], [0.5, 0.62, -1.61]], [0.36, 0.07]);
    const exhaustGeometry = new THREE.CylinderGeometry(0.06, 0.06, 0.3, 10).rotateX(Math.PI / 2);
    [-1, 1].forEach(s => add(exhaustGeometry, kit.exhaustMaterial, s * 0.13, 0.36, -1.6, false));
    kartGroup.userData.exhaustTips = [new THREE.Vector3(-0.13, 0.36, -1.76), new THREE.Vector3(0.13, 0.36, -1.76)];

    const radius = 0.38;
    return {
        halfDepth, tagHeight: 2.3,
        wheels: [
            { x: 0.88, z: 1.06, front: true, radius, width: 1.35, camber: 0.03 }, { x: -0.88, z: 1.06, front: true, radius, width: 1.35, camber: 0.03 },
            { x: 0.88, z: -1.06, radius, width: 1.6, camber: 0.08 }, { x: -0.88, z: -1.06, radius, width: 1.6, camber: 0.08 },
        ],
        beams: [[-0.5, 0.6, 1.64], [0.5, 0.6, 1.64]],
        tailGlows: [[-0.5, 0.62, -1.65], [0.5, 0.62, -1.65]],
    };
}

export const VEHICLE_BUILDERS = { buggy: buildBuggy, truck: buildTruck, drift: buildDriftCar };
