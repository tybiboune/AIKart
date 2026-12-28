import * as THREE from 'three';
import { fbm, WATER_LEVEL } from './terrain.js';

// Long one-lap routes ("grande traversée"): a big island crossed by a single long loop.
// The route chains several environments and road types: town streets, a highway out to the sea, a country
// road along the coast climbing onto cliffs, a suspension bridge over a river gorge, forest roads with a
// U-turn and a village, a mountain road zigzagging up a massif (hairpin bends), a long descent around the
// mountain through a tunnel, a second village, and back into town. Fields, lakes and two rivers in between.
// The layout is drawn in a canonical frame, then rotated by a multiple of 90° and maybe mirrored.

export const LONG_TERRAIN_SIZE = 2700;
export const LONG_TERRAIN_SEGMENTS = 540; // 5 m cells

// Road width by type (metres)
export const ROAD_WIDTHS = { city: 7.5, alley: 5.5, village: 7, country: 8.5, highway: 16, mountain: 6.5 };

const smooth = (a, b, x) => {
    const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
    return t * t * (3 - 2 * t);
};
const jitter = amount => (Math.random() - 0.5) * 2 * amount;

// Distance from (x, z) to a polyline given as a flat array [x0, z0, x1, z1, ...]
function distanceToPolyline(x, z, line) {
    let best = Infinity;
    for (let i = 0; i + 3 < line.length; i += 2) {
        const ax = line[i], az = line[i + 1], abx = line[i + 2] - ax, abz = line[i + 3] - az;
        let t = ((x - ax) * abx + (z - az) * abz) / (abx * abx + abz * abz);
        t = t < 0 ? 0 : t > 1 ? 1 : t;
        const dx = x - ax - abx * t, dz = z - az - abz * t;
        const d = dx * dx + dz * dz;
        if (d < best) best = d;
    }
    return Math.sqrt(best);
}
const boxOf = (line, margin) => {
    let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
    for (let i = 0; i < line.length; i += 2) {
        minX = Math.min(minX, line[i]); maxX = Math.max(maxX, line[i]);
        minZ = Math.min(minZ, line[i + 1]); maxZ = Math.max(maxZ, line[i + 1]);
    }
    return { minX: minX - margin, maxX: maxX + margin, minZ: minZ - margin, maxZ: maxZ + margin };
};

/**
 * Returns { points (Vector3, driving order, closed loop), widths (road width at each point),
 *           farHeight(x, z), riverInfo(x, z) -> { distance, river }, densityAt(x, z, h),
 *           townCenter, townRadius, villages [{ x, z, radius }], fields [{ corners: [[x, z] x4], crop }],
 *           snowLine, rockLine }
 */
export function generateLongRoute(attempt = 0) {
    const seed = Math.floor(Math.random() * 100000);
    const rotation = Math.floor(Math.random() * 4), mirror = Math.random() < 0.5;
    const toWorld = (x, z) => {
        if (mirror) x = -x;
        for (let r = 0; r < rotation; r++) [x, z] = [-z, x];
        return [x, z];
    };
    const toLocal = (x, z) => {
        for (let r = 0; r < rotation; r++) [x, z] = [z, -x];
        if (mirror) x = -x;
        return [x, z];
    };
    const calm = Math.max(0.4, 1 - attempt / 15); // later attempts: gentler bends

    // --- Features (canonical frame: sea to the west, town to the south, forest north, massif east) ---
    const town = { x: -40 + jitter(40), z: 800 + jitter(25), radius: 300 + Math.random() * 60 };
    const villages = [
        { x: -230 + jitter(30), z: -880 + jitter(15), radius: 120 },   // in the forest
        { x: 470 + jitter(20), z: 600 + jitter(20), radius: 110 },     // at the foot of the mountain
    ];
    const coastPhase = Math.random() * Math.PI * 2;
    // Coastline: ~40 m beyond the coast road, then turning south-east along the highway down to the town
    const coastX = z => -952 + Math.max(0, z - 430) * 1.12 + 18 * Math.sin(z / 170 + coastPhase) + 9 * Math.sin(z / 61 + coastPhase * 2);
    const cliffs = z => smooth(110, 40, z) * smooth(-720, -620, z); // high cliffs along the middle of the coast
    // Rivers: a gorge through the cliffs (suspension bridge) and a gentler one reaching the sea by the highway
    const rivers = [
        { line: [100, -80, -150, -230 + jitter(40), -420, -160 + jitter(40), -680, -230 + jitter(30), -905, -205, -1180, -205], gorge: true, bed: 3, bank: 0.45, width: 18 },
        { line: [430, 230 + jitter(30), 220, 420 + jitter(30), -60, 520 + jitter(25), -330, 590 + jitter(20), -560, 650, -700, 655, -900, 700], gorge: false, bed: 2.5, bank: 0.3, width: 12 },
    ];
    // A dry ravine the road crosses on a high viaduct (vertigo)
    rivers.push({ line: [130, -1150, 122 + jitter(10), -905, 140, -640], gorge: false, bed: WATER_LEVEL - 2, bank: 1.25, width: 14, ravine: true });
    rivers.forEach(r => { r.box = boxOf(r.line, 300); });
    const massif = { x: 620 + jitter(30), z: -150 + jitter(30) };
    const spurAngle = (Math.random() < 0.5 ? -0.15 : 0.35) + jitter(0.1); // ridge the descent tunnels through

    // Mountain profile: rises from the plain (d = 700 m) to ~35 m at d = 510, then steeply (0.68) to the summit
    const massifProfile = d => {
        if (d >= 700) return 0;
        if (d >= 510) return 35 * smooth(700, 510, d);
        if (d >= 200) return 35 + (510 - d) * 0.68;
        return 246 + 50 * smooth(200, 0, d);
    };
    const contourRadius = y => (y >= 35 ? 510 - (y - 35) / 0.68 : 700 - (y / 35) * 190);

    const riverInfoLocal = (x, z) => {
        let best = { distance: 500, river: -1 };
        rivers.forEach((r, k) => {
            const b = r.box;
            if (x < b.minX || x > b.maxX || z < b.minZ || z > b.maxZ) return;
            const d = distanceToPolyline(x, z, r.line);
            if (d < best.distance) best = { distance: d, river: k };
        });
        return best;
    };

    // --- Terrain heights away from the road ---
    // dry: without the rivers and lakes (the height roads keep: they bridge rivers rather than dip into them)
    const farLocal = (x, z, dry = false) => {
        // Rolling hills and valleys
        const n = fbm(x / 320, z / 320, seed, 4) * 0.5 + 0.5;
        let h = 4 + 42 * Math.pow(n, 1.5) + fbm(x / 90, z / 90, seed + 3, 3) * 6 + fbm(x / 35, z / 35, seed + 4, 2) * 1.5;
        const valley = Math.pow(1 - Math.abs(fbm(x / 520, z / 520, seed + 29, 2)), 7); // long winding valleys
        h -= valley * 16;
        // Lakes in the lowlands (and ponds in the northern forest)
        const lowland = 1 - smooth(10, 26, h);
        const lake = dry ? 0 : smooth(0.22, 0.42, fbm(x / 160, z / 160, seed + 13, 3)) * (lowland + (z < -560 ? 0.6 : 0));
        if (lake > 0) h += (WATER_LEVEL - 4 - h) * Math.min(1, lake);
        // The massif, with a rocky ridge (spur) the descent tunnels through
        const dx = x - massif.x, dz = z - massif.z, d = Math.hypot(dx, dz);
        if (d < 760) {
            let m = massifProfile(d);
            let angle = Math.atan2(dz, dx) - spurAngle;
            angle = Math.atan2(Math.sin(angle), Math.cos(angle));
            m += 60 * Math.exp(-Math.pow(angle * d / 55, 2)) * smooth(260, 380, d) * smooth(760, 560, d);
            if (m > 0) {
                m += fbm(x / 70, z / 70, seed + 5, 3) * 10 * smooth(0, 120, m);
                // Ridges and gullies on the upper slopes (not a smooth dome)
                const ridge = 1 - Math.abs(fbm(x / 110, z / 110, seed + 17, 3));
                m += ridge * ridge * 34 * smooth(60, 200, m) - 8 * smooth(60, 200, m);
            }
            h = Math.max(h * smooth(560, 760, d), 0) + m; // the plain's hills fade out on the mountain
        }
        // Town and villages: flat
        const flatten = (cx, cz, radius, level) => {
            const distance = Math.hypot(x - cx, z - cz);
            if (distance < radius * 1.25) {
                const f = 1 - smooth(radius * 0.75, radius * 1.25, distance);
                h += (level + fbm(x / 50, z / 50, seed + 9, 2) * 0.6 - h) * f;
            }
        };
        flatten(town.x, town.z, town.radius, 4.4);
        villages.forEach(v => { if (v.level !== undefined) flatten(v.x, v.z, v.radius, v.level); });
        // Coast: cliffs in the middle, beaches elsewhere, then the sea
        const sea = coastX(z) - x; // > 0 in the sea
        const cliff = cliffs(z);
        if (sea > -260) {
            const plateau = 28 * cliff * smooth(-260, -120, sea);
            h = Math.max(h, plateau);
            const beach = WATER_LEVEL + 0.4 + Math.max(0, -sea) * 0.07;
            h = THREE.MathUtils.lerp(h, Math.min(h, beach), (1 - cliff) * smooth(-200, -60, sea));
        }
        if (sea > 0) h = THREE.MathUtils.lerp(Math.min(h, WATER_LEVEL + 0.4), -16, smooth(0, cliff > 0.5 ? 25 : 150, sea));
        // Rivers: valleys, the first one a deep gorge through the cliffs
        const river = dry ? { river: -1 } : riverInfoLocal(x, z);
        if (river.river >= 0) {
            const r = rivers[river.river];
            h = Math.min(h, WATER_LEVEL - r.bed + Math.max(0, river.distance - r.width) * (r.bank + (r.gorge ? cliff * 1.6 : 0)));
        }
        return h;
    };
    // Villages sit at the height of their surroundings
    villages.forEach(v => { v.level = Math.max(4, farLocal(v.x, v.z, true)); });

    // --- Route (canonical frame) ---
    // follow: the road takes its height from the land (smoothed afterwards)
    const pt = (x, z, type, j = 12) => ({ x: x + jitter(j * calm), y: 0, z: z + jitter(j * calm), type, follow: true });
    const fixed = (x, y, z, type) => ({ x, y, z, type, follow: false });
    const S = (x, z) => ({ x: x + jitter(4), y: 4, z: z + jitter(4), type: 'city', follow: false }); // town streets
    const route = [
        // Town: start / finish line on the first point, then winding streets (a bend every 50-70 m)
        S(200, 820), S(120, 828), S(75, 790), S(10, 782),
        // Old town: a narrow, steep alley over a little hill
        { x: -30 + jitter(3), y: 9, z: 825, type: 'alley', follow: false }, { x: -100, y: 22, z: 845 + jitter(3), type: 'alley', follow: false },
        { x: -150 + jitter(3), y: 12, z: 805, type: 'alley', follow: false },
        S(-210, 790), S(-250, 830), S(-330, 835), S(-400, 805),
        // Highway out to the coast (wide, sweeping), over the second river near its mouth
        pt(-500, 760, 'highway', 6), pt(-640, 680, 'highway', 6), pt(-760, 560, 'highway', 6), pt(-850, 420, 'highway', 6),
        // Country road north along the sea with chicanes, climbing onto the cliffs
        pt(-915, 260, 'country', 22), pt(-880, 140, 'country', 22), pt(-920, 20, 'country', 18),
        // Over the river gorge (suspension bridge), along the cliff tops
        fixed(-905, 27, -120, 'country'), fixed(-905, 27, -290, 'country'), pt(-875, -470, 'country', 20), pt(-800, -650, 'country', 20),
        // Forest: a U-turn up a little valley and back, then a village
        pt(-640, -800, 'country', 15),
    ];
    // U-turn: two parallel legs joined by a half circle
    {
        const base = { x: -545 + jitter(15), z: -850 };
        const legLength = (95 + Math.random() * 30) * calm, rho = 16 + jitter(1);
        // Swing in at an angle (not a square corner into the first leg)
        route.push({ x: base.x - 30, y: 0, z: base.z + 32, type: 'country', follow: true });
        for (let i = 0; i <= 3; i++) route.push({ x: base.x, y: 0, z: base.z - (i / 3) * legLength, type: 'country', follow: true });
        for (let a = 1; a < 6; a++) {
            const phi = (a / 6) * Math.PI;
            route.push({ x: base.x + rho - rho * Math.cos(phi), y: 0, z: base.z - legLength - rho * Math.sin(phi), type: 'country', follow: true });
        }
        for (let i = 0; i <= 3; i++) route.push({ x: base.x + 2 * rho, y: 0, z: base.z - legLength + (i / 3) * legLength, type: 'country', follow: true });
        // ...and swing out the same way
        route.push({ x: base.x + 2 * rho + 30, y: 0, z: base.z + 32, type: 'country', follow: true });
    }
    route.push(
        pt(-400, -870, 'country', 8),
        pt(villages[0].x - 70, villages[0].z + 15, 'village', 4), pt(villages[0].x, villages[0].z - 15, 'village', 4), pt(villages[0].x + 75, villages[0].z + 10, 'village', 4),
    );
    // High viaduct over the ravine: a steep climb out of the village, ~60 m above the ravine floor, then down
    {
        const start = villages[0].level + 8;
        const deck = Math.min(62, start + 30);
        route.push(fixed(-40, start, -860, 'country'), fixed(70, deck, -905, 'country'), fixed(190, deck, -888, 'country'), fixed(290, (deck + 36) / 2, -790, 'country'));
    }

    // Mountain road: legs across the slope joined by hairpin bends, zigzagging up towards the summit
    const u = new THREE.Vector2(massif.x - 330, massif.z + 570).normalize(); // up the slope
    const w = new THREE.Vector2(u.y, -u.x); // across the slope
    const climbStart = new THREE.Vector2(massif.x, massif.z).addScaledVector(u, -510);
    const legs = Math.random() < 0.5 ? 4 : 6;
    const legLength = 130 + Math.random() * 40 * calm;
    const rho = 17, legGrade = 0.12 + Math.random() * 0.03 * calm, bendGrade = 0.08;
    let y = 38;
    // Arrive along the first leg's direction (not square onto it)
    const approach = climbStart.clone().addScaledVector(w, legLength / 2 + 45).addScaledVector(u, -6);
    route.push(fixed(approach.x, 36, approach.y, 'mountain'));
    for (let k = 0; k < legs; k++) {
        const s = k * 2 * rho;
        const from = k % 2 === 0 ? 1 : -1; // legs alternate across the slope
        const base = climbStart.clone().addScaledVector(u, s);
        const steps = Math.max(3, Math.round(legLength / 30));
        for (let i = 0; i <= steps; i++) {
            const along = from * (0.5 - i / steps) * legLength;
            const p = base.clone().addScaledVector(w, along);
            route.push(fixed(p.x, y + (i / steps) * legLength * legGrade, p.y, 'mountain'));
        }
        y += legLength * legGrade;
        if (k === legs - 1) break;
        // Hairpin: half circle beyond the end of the leg, up to the start of the next one
        const end = -from;
        const center = base.clone().addScaledVector(u, rho).addScaledVector(w, end * legLength / 2);
        for (let a = 1; a < 6; a++) {
            const phi = (a / 6) * Math.PI;
            const p = center.clone().addScaledVector(u, -rho * Math.cos(phi)).addScaledVector(w, end * rho * Math.sin(phi));
            route.push(fixed(p.x, y + (a / 6) * Math.PI * rho * bendGrade, p.y, 'mountain'));
        }
        y += Math.PI * rho * bendGrade;
    }

    // Descent: around the massif (east side), following its slope down and outwards
    const top = route[route.length - 1];
    const topY = top.y;
    const startAngle = Math.atan2(top.z - massif.z, top.x - massif.x);
    let endAngle = Math.atan2(420 - massif.z, 520 - massif.x);
    while (endAngle < startAngle) endAngle += Math.PI * 2;
    const endY = 22;
    const descentSteps = Math.round((endAngle - startAngle) / 0.13);
    for (let i = 1; i <= descentSteps; i++) {
        const f = i / descentSteps;
        const angle = startAngle + (endAngle - startAngle) * f;
        const yy = topY + (endY - topY) * f;
        const r = Math.max(Math.hypot(top.x - massif.x, top.z - massif.z), contourRadius(yy) + 12);
        route.push(fixed(massif.x + Math.cos(angle) * r, yy, massif.z + Math.sin(angle) * r, f < 0.75 ? 'mountain' : 'country'));
    }
    // Through the second village, then back down into town
    route.push(
        pt(villages[1].x + 15, villages[1].z - 70, 'village', 4), pt(villages[1].x - 10, villages[1].z, 'village', 4), pt(villages[1].x - 30, villages[1].z + 70, 'village', 4),
        pt(330, 760, 'country', 8),
    );

    // --- Road heights: follow the land, smoothed, with a limited grade ---
    route.forEach(p => { if (p.follow) p.y = Math.max(WATER_LEVEL + 4, farLocal(p.x, p.z, true) + 1.2); });
    for (let pass = 0; pass < 3; pass++) {
        const ys = route.map(p => p.y);
        route.forEach((p, i) => {
            if (!p.follow) return;
            const a = ys[(i - 1 + ys.length) % ys.length], b = ys[(i + 1) % ys.length];
            p.y = (a + 2 * ys[i] + b) / 4;
        });
    }
    const maxGrade = 0.11;
    for (let pass = 0; pass < 2; pass++) {
        for (let k = 0; k < route.length * 2; k++) {
            const i = k % route.length, prev = route[(i - 1 + route.length) % route.length], p = route[i];
            if (!p.follow) continue;
            const limit = Math.hypot(p.x - prev.x, p.z - prev.z) * maxGrade;
            p.y = THREE.MathUtils.clamp(p.y, prev.y - limit, prev.y + limit);
        }
        for (let k = route.length * 2; k > 0; k--) {
            const i = k % route.length, next = route[(i + 1) % route.length], p = route[i];
            if (!p.follow) continue;
            const limit = Math.hypot(p.x - next.x, p.z - next.z) * maxGrade;
            p.y = THREE.MathUtils.clamp(p.y, next.y - limit, next.y + limit);
        }
    }

    // --- Fields: on flat open land, away from the road, the town, the villages, rivers and lakes ---
    const routeLine = [];
    route.forEach(p => routeLine.push(p.x, p.z));
    routeLine.push(route[0].x, route[0].z);
    const fieldsLocal = [];
    for (let attemptField = 0; attemptField < 260 && fieldsLocal.length < 34; attemptField++) {
        const cx = -720 + Math.random() * 1250, cz = -560 + Math.random() * 1250;
        const width = 55 + Math.random() * 75, depth = 40 + Math.random() * 50, angle = Math.random() * Math.PI;
        const reach = Math.hypot(width, depth) / 2;
        if (Math.hypot(cx - massif.x, cz - massif.z) < 720 + reach) continue;
        if (Math.hypot(cx - town.x, cz - town.z) < town.radius + reach + 20) continue;
        if (villages.some(v => Math.hypot(cx - v.x, cz - v.z) < v.radius + reach)) continue;
        if (distanceToPolyline(cx, cz, routeLine) < reach + 18) continue;
        if (riverInfoLocal(cx, cz).distance < reach + 30) continue;
        if (fieldsLocal.some(f => Math.hypot(cx - f.x, cz - f.z) < reach + f.reach + 6)) continue;
        const ca = Math.cos(angle), sa = Math.sin(angle);
        const corners = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([a, b]) => [cx + (a * width / 2) * ca - (b * depth / 2) * sa, cz + (a * width / 2) * sa + (b * depth / 2) * ca]);
        const heights = corners.map(([x, z]) => farLocal(x, z)).concat([farLocal(cx, cz)]);
        if (Math.min(...heights) < WATER_LEVEL + 1.5 || Math.max(...heights) - Math.min(...heights) > 5) continue;
        if (coastX(cz) - cx > -80) continue;
        fieldsLocal.push({ x: cx, z: cz, width, depth, angle, reach, corners, crop: Math.floor(Math.random() * 4) });
    }
    const inField = (x, z) => fieldsLocal.some(f => {
        const dx = x - f.x, dz = z - f.z;
        if (dx * dx + dz * dz > f.reach * f.reach) return false;
        const ca = Math.cos(f.angle), sa = Math.sin(f.angle);
        return Math.abs(dx * ca + dz * sa) < f.width / 2 + 2 && Math.abs(-dx * sa + dz * ca) < f.depth / 2 + 2;
    });

    const points = route.map(p => {
        const [x, z] = toWorld(p.x, p.z);
        return new THREE.Vector3(x, p.y, z);
    });
    const shift = (x, z) => toLocal(x, z);
    const worldPoint = (x, z) => { const [wx, wz] = toWorld(x, z); return { x: wx, z: wz }; };
    const townWorld = worldPoint(town.x, town.z);
    return {
        points,
        widths: route.map(p => ROAD_WIDTHS[p.type]),
        types: route.map(p => p.type),
        farHeight: (x, z) => farLocal(...shift(x, z)),
        riverInfo: (x, z) => {
            const info = riverInfoLocal(...shift(x, z));
            return { distance: info.distance, river: info.river, gorge: info.river >= 0 && rivers[info.river].gorge, ravine: info.river >= 0 && !!rivers[info.river].ravine };
        },
        densityAt: (x, z, h) => {
            const [lx, lz] = shift(x, z);
            const built = Math.max(1 - smooth(town.radius * 0.6, town.radius * 1.1, Math.hypot(lx - town.x, lz - town.z)),
                ...villages.map(v => 1 - smooth(v.radius * 0.7, v.radius * 1.15, Math.hypot(lx - v.x, lz - v.z))));
            if (built > 0.99 || inField(lx, lz)) return 0;
            // Woods and clearings (not an even spread of trees)
            const woods = smooth(-0.1, 0.22, fbm(lx / 230, lz / 230, seed + 23, 3));
            const groves = smooth(0.15, 0.4, fbm(lx / 60, lz / 60, seed + 37, 2)) * 0.6;
            const forest = 1 + 0.8 * smooth(-560, -720, lz);
            const high = h > 180 ? 0.35 : 1; // bare rock and snow near the summit
            return (1 - built) * (0.08 + 1.7 * woods + groves) * forest * high;
        },
        townCenter: new THREE.Vector3(townWorld.x, 0, townWorld.z),
        townRadius: town.radius,
        villages: villages.map(v => ({ ...worldPoint(v.x, v.z), radius: v.radius })),
        fields: fieldsLocal.map(f => ({ corners: f.corners.map(([x, z]) => { const p = worldPoint(x, z); return [p.x, p.z]; }), crop: f.crop })),
        snowLine: 205,
        rockLine: 120,
    };
}
