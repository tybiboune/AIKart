// Items from the item boxes. Which one comes out depends on the race position: the leader gets defensive
// items (oil, shield), the karts at the back get the strong ones (missile, magnet, rain cloud), so races stay close.
// - boost: a burst of speed
// - oil: a slick dropped behind; whoever drives over it spins out
// - shield: a bubble for 6 s: no spin-outs, pushes bounce off
// - missile: homes in on the kart just ahead and spins it out
// - magnet: for 3.5 s, pulls the kart towards the nearest one in front of it (to draw alongside and push it)
// - spring: a big jump (over a slick, or to cut the inside of a bend)
// - cloud: rain falls on the kart just ahead only: its grip drops for 7 s
// Agents (every kart) are passed in each frame: { group, state, isPlayer, ai, progress, out, name }.
import * as THREE from 'three';
import { scene } from './game.js';
import { spinOut } from './kartphysics.js';
import { loseCoins } from './trackfx.js';
import { emitSparkParticles, emitSmokeParticles } from './particles.js';
import { playSfx } from './audio.js';
import { getGroundHeightAt, trackCurve, isArena } from './track.js';
const MAGNET_REACH = 45; // m: how far the magnet reaches for a kart in front

export const ITEM_INFO = {
    boost:   { icon: '⚡', name: 'BOOST' },
    oil:     { icon: '🛢️', name: 'HUILE' },
    shield:  { icon: '🛡️', name: 'BOUCLIER' },
    missile: { icon: '🚀', name: 'MISSILE' },
    magnet:  { icon: '🧲', name: 'AIMANT' },
    spring:  { icon: '🦘', name: 'RESSORT' },
    cloud:   { icon: '🌧️', name: 'NUAGE' },
};
// Chances at the front (position 0) and at the back (1); in between, a blend
const FRONT = { boost: 15, oil: 35, shield: 30, missile: 0, magnet: 5, spring: 15, cloud: 0 };
const BACK  = { boost: 25, oil: 0,  shield: 0,  missile: 25, magnet: 20, spring: 10, cloud: 20 };
const BATTLE = { boost: 18, oil: 22, shield: 20, missile: 18, magnet: 8, spring: 14, cloud: 0 };

/** position: 0 = leading, 1 = last */
export function rollItem(position, battle = false) {
    const weights = Object.keys(FRONT).map(name => [name, battle ? BATTLE[name] : FRONT[name] + (BACK[name] - FRONT[name]) * position]);
    const total = weights.reduce((sum, [, w]) => sum + w, 0);
    let roll = Math.random() * total;
    for (const [name, w] of weights) { roll -= w; if (roll <= 0) return name; }
    return 'boost';
}

let group = null;
const slicks = [];    // { mesh, position, owner, age, hits }
const missiles = [];  // { mesh, position, velocity, target, owner, age }
const clouds = [];    // { group, rain, target, timer }
const magnets = [];   // { owner, target, timer, line }
const shields = new Map(); // state -> mesh
let hitListener = null;
/** Battle mode: called when a kart is hit (oil, missile) */
export function setHitListener(listener) { hitListener = listener; }

function ensureGroup() {
    if (group) return group;
    group = new THREE.Group();
    group.name = 'Items';
    scene.add(group);
    return group;
}
export function clearItems() {
    if (group) {
        scene.remove(group);
        group.traverse(object => {
            if (object.geometry) object.geometry.dispose();
            if (object.material) object.material.dispose();
        });
    }
    group = null;
    slicks.length = 0; missiles.length = 0; clouds.length = 0; magnets.length = 0;
    shields.clear();
}

// --- Who is where ---
const live = agents => agents.filter(a => a.group && a.state && !a.out);
function aheadOf(agent, agents) {
    let best = null;
    for (const other of live(agents)) {
        if (other === agent || other.progress <= agent.progress) continue;
        if (!best || other.progress < best.progress) best = other;
    }
    return best;
}
function behindOf(agent, agents) {
    let best = null;
    for (const other of live(agents)) {
        if (other === agent || other.progress >= agent.progress) continue;
        if (!best || other.progress > best.progress) best = other;
    }
    return best;
}
// The nearest kart physically in front (within reach): along the track in a race, in front of the nose in the
// battle arena (which has no direction). Never one behind, whatever the race standings say.
const nose = new THREE.Vector3(), toOther = new THREE.Vector3();
function nearestInFront(agent, agents, reach = MAGNET_REACH) {
    let best = null, bestDistance = reach;
    const length = trackCurve && !isArena ? trackCurve.getLength() : 0;
    agent.group.getWorldDirection(nose);
    for (const other of live(agents)) {
        if (other === agent) continue;
        toOther.subVectors(other.group.position, agent.group.position).setY(0);
        const straight = toOther.length();
        if (straight > reach) continue; // (also skips a stretch of track that passes close by, further round the lap)
        let distance;
        if (length) {
            distance = ((((other.state.t - agent.state.t) % 1) + 1.5) % 1 - 0.5) * length; // along the track, > 0 in front
            if (distance < 1) continue;
        } else {
            distance = straight;
            if (toOther.dot(nose) < 0.5 * straight) continue; // (within 60° of the nose)
        }
        if (distance < bestDistance) { bestDistance = distance; best = other; }
    }
    return best;
}
function nearestOther(agent, agents) {
    let best = null, bestD = Infinity;
    for (const other of live(agents)) {
        if (other === agent) continue;
        const d = other.group.position.distanceToSquared(agent.group.position);
        if (d < bestD) { bestD = d; best = other; }
    }
    return best;
}
/** Position in the race: 0 = leading, 1 = last */
export function positionShare(agent, agents) {
    const field = live(agents);
    if (field.length < 2) return 0.5;
    const ahead = field.filter(other => other !== agent && other.progress > agent.progress).length;
    return ahead / (field.length - 1);
}

function hit(target, strength, source) {
    if (!target || !target.state) return false;
    if (target.state.shield > 0) {
        // The shield takes it, and goes
        target.state.shield = 0;
        emitSparkParticles(target.group.position.clone().setY(target.group.position.y + 0.8), 20);
        playSfx('shieldBreak', target.group.position);
        return false;
    }
    if (!spinOut(target.state, strength)) return false;
    playSfx('spin', target.group.position);
    loseCoins(target.state, 2, target.group.position);
    if (hitListener) hitListener(target, source);
    target.state.shield = 2; // a moment of protection after a hit (no hit after hit)
    return true;
}

const tmp = new THREE.Vector3(), back = new THREE.Vector3();
/** Uses an item; battle: targets the nearest kart instead of the one ahead */
export function useItem(agent, item, agents, { battle = false } = {}) {
    if (!agent || !item) return;
    ensureGroup();
    const { group: kart, state } = agent;
    switch (item) {
        case 'boost':
            // (the player's boost is handled in player.js; AI karts get the same burst here)
            if (agent.ai) { agent.ai.isBoosting = true; agent.ai.boostTimer = 2.0; playSfx('boost', kart.position); }
            break;
        case 'oil': {
            kart.getWorldDirection(back).negate();
            const position = kart.position.clone().addScaledVector(back, 2.6);
            position.y = state.groundY + 0.03;
            const mesh = new THREE.Mesh(new THREE.CircleGeometry(1.35, 20).rotateX(-Math.PI / 2),
                new THREE.MeshStandardMaterial({ color: 0x0c0c10, roughness: 0.05, metalness: 0.4, transparent: true, opacity: 0.92, polygonOffset: true, polygonOffsetFactor: -4 }));
            mesh.position.copy(position);
            mesh.scale.set(1, 1, 0.75 + Math.random() * 0.4);
            mesh.rotation.y = Math.random() * Math.PI;
            group.add(mesh);
            slicks.push({ mesh, position, owner: agent, age: 0, hits: 0, hitBy: new Set() });
            playSfx('oil', position);
            break;
        }
        case 'shield':
            state.shield = 6;
            playSfx('shieldUp', kart.position);
            break;
        case 'missile': {
            const target = battle ? nearestOther(agent, agents) : aheadOf(agent, agents);
            const body = new THREE.Group();
            const tube = new THREE.Mesh(new THREE.CylinderGeometry(0.14, 0.14, 1.0, 8).rotateX(Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0xd8342c, metalness: 0.4, roughness: 0.4 }));
            const nose = new THREE.Mesh(new THREE.ConeGeometry(0.14, 0.35, 8).rotateX(Math.PI / 2).translate(0, 0, 0.65), new THREE.MeshStandardMaterial({ color: 0xf2f2f2 }));
            const flame = new THREE.Mesh(new THREE.ConeGeometry(0.12, 0.5, 8).rotateX(-Math.PI / 2).translate(0, 0, -0.75), new THREE.MeshBasicMaterial({ color: 0xffa020 }));
            body.add(tube, nose, flame);
            kart.getWorldDirection(tmp);
            const position = kart.position.clone().addScaledVector(tmp, 1.6);
            position.y += 1.0;
            body.position.copy(position);
            group.add(body);
            missiles.push({ mesh: body, position, velocity: tmp.clone().multiplyScalar(Math.max(30, state.forwardSpeed + 22)), target, owner: agent, age: 0 });
            playSfx('missileLaunch', position);
            break;
        }
        case 'magnet': {
            const target = nearestInFront(agent, agents); // (looked for again every frame: see updateItems)
            const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), new THREE.Vector3()]), new THREE.LineBasicMaterial({ color: 0x5ad1ff, transparent: true, opacity: 0.8 }));
            line.frustumCulled = false;
            group.add(line);
            magnets.push({ owner: agent, target, timer: 3.5, line });
            playSfx('magnet', kart.position);
            break;
        }
        case 'spring':
            state.vy = 10;
            state.airborne = true;
            kart.getWorldDirection(tmp);
            state.velocity.addScaledVector(tmp, 4);
            emitSmokeParticles(kart, 12);
            playSfx('spring', kart.position);
            break;
        case 'cloud': {
            const target = battle ? nearestOther(agent, agents) : (aheadOf(agent, agents) || behindOf(agent, agents));
            if (!target) break;
            const cloud = new THREE.Group();
            const puff = new THREE.MeshLambertMaterial({ color: 0x5a6070, transparent: true, opacity: 0.95 });
            [[0, 0, 0, 1.3], [1.1, -0.1, 0.2, 0.95], [-1.0, -0.15, -0.1, 1.0], [0.3, 0.45, -0.4, 0.9]].forEach(([x, y, z, r]) => {
                const blob = new THREE.Mesh(new THREE.IcosahedronGeometry(r, 1), puff);
                blob.position.set(x, y, z);
                cloud.add(blob);
            });
            const drops = [];
            for (let k = 0; k < 40; k++) drops.push(new THREE.Vector3((Math.random() - 0.5) * 3, -Math.random() * 4, (Math.random() - 0.5) * 3));
            const rainGeometry = new THREE.BufferGeometry();
            rainGeometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(drops.length * 6), 3));
            const rain = new THREE.LineSegments(rainGeometry, new THREE.LineBasicMaterial({ color: 0xaecbe8, transparent: true, opacity: 0.7 }));
            rain.frustumCulled = false;
            cloud.add(rain);
            group.add(cloud);
            clouds.push({ group: cloud, rain, drops, target, timer: 7 });
            playSfx('cloud', target.group.position);
            break;
        }
    }
}

/** Each frame: moves the missiles, checks the slicks, keeps clouds, magnets and shields on their karts */
export function updateItems(deltaTime, elapsed, agents) {
    if (!group) ensureGroup();
    const field = live(agents);
    // Slicks: a kart on the ground driving over one spins out (each kart once; three hits and it's gone)
    for (let i = slicks.length - 1; i >= 0; i--) {
        const slick = slicks[i];
        slick.age += deltaTime;
        for (const agent of field) {
            if (slick.hitBy.has(agent) || (agent === slick.owner && slick.age < 1.5) || agent.state.airborne) continue;
            const dx = agent.group.position.x - slick.position.x, dz = agent.group.position.z - slick.position.z;
            if (dx * dx + dz * dz < 1.55 * 1.55 && Math.abs(agent.group.position.y - slick.position.y) < 1.2) {
                slick.hitBy.add(agent);
                if (hit(agent, 1, slick.owner)) slick.hits++;
            }
        }
        if (slick.age > 30 || slick.hits >= 3) {
            group.remove(slick.mesh);
            slick.mesh.geometry.dispose(); slick.mesh.material.dispose();
            slicks.splice(i, 1);
        }
    }
    // Missiles: home in on the target, low over the road
    for (let i = missiles.length - 1; i >= 0; i--) {
        const missile = missiles[i];
        missile.age += deltaTime;
        let done = missile.age > 7;
        if (missile.target && !missile.target.out && missile.target.state && !missile.target.state.falling) {
            tmp.copy(missile.target.group.position).setY(missile.target.group.position.y + 0.8).sub(missile.position);
            const distance = tmp.length();
            if (distance < 1.7) {
                hit(missile.target, 1.5, missile.owner);
                missile.target.state.vy = Math.max(missile.target.state.vy, 2.5);
                missile.target.state.airborne = true;
                emitSparkParticles(missile.position.clone(), 30);
                emitSmokeParticles(missile.target.group, 20);
                playSfx('explosion', missile.position);
                done = true;
            } else {
                // Turn towards it (limited turn rate), speed up
                const speed = Math.min(48, missile.velocity.length() + 20 * deltaTime);
                tmp.normalize();
                const heading = missile.velocity.clone().normalize();
                heading.lerp(tmp, Math.min(1, 3.2 * deltaTime)).normalize();
                missile.velocity.copy(heading).multiplyScalar(speed);
            }
        }
        missile.position.addScaledVector(missile.velocity, deltaTime);
        // Never through the ground
        const ground = getGroundHeightAt(missile.position.x, missile.position.z);
        if (missile.position.y < ground + 0.4) missile.position.y = ground + 0.4;
        missile.mesh.position.copy(missile.position);
        missile.mesh.lookAt(tmp.copy(missile.position).add(missile.velocity));
        missile.mesh.children[2].scale.setScalar(0.8 + Math.random() * 0.5); // flickering flame
        if (done) {
            if (missile.age > 7) { emitSparkParticles(missile.position.clone(), 24); playSfx('explosion', missile.position, { level: 0.6 }); } // (out of fuel: it blows up on its own)
            group.remove(missile.mesh);
            missile.mesh.traverse(o => { if (o.geometry) o.geometry.dispose(); if (o.material) o.material.dispose(); });
            missiles.splice(i, 1);
        }
    }
    // Magnets: for their whole time, pull towards the nearest kart in front (looked for again each frame: once it is
    // overtaken, the next one in front; none in reach, no pull)
    for (let i = magnets.length - 1; i >= 0; i--) {
        const magnet = magnets[i];
        magnet.timer -= deltaTime;
        const owner = magnet.owner;
        const target = magnet.timer > 0 && !owner.out ? nearestInFront(owner, agents) : null;
        magnet.target = target;
        let active = !!target;
        if (active) {
            tmp.subVectors(target.group.position, owner.group.position);
            const distance = tmp.length();
            active = distance > 1.5;
            if (active) {
                tmp.setY(0).normalize();
                owner.state.velocity.addScaledVector(tmp, 15 * deltaTime);
                owner.state.magnet = 0.2; // (top speed raised while pulled)
                const positions = magnet.line.geometry.attributes.position;
                positions.setXYZ(0, owner.group.position.x, owner.group.position.y + 0.9, owner.group.position.z);
                positions.setXYZ(1, target.group.position.x, target.group.position.y + 0.9, target.group.position.z);
                positions.needsUpdate = true;
                magnet.line.material.opacity = 0.5 + 0.4 * Math.sin(elapsed * 30);
            }
        }
        magnet.line.visible = active;
        if (magnet.timer <= 0) {
            group.remove(magnet.line);
            magnet.line.geometry.dispose(); magnet.line.material.dispose();
            magnets.splice(i, 1);
        }
    }
    // Clouds: follow their kart and rain on it (its grip drops)
    for (let i = clouds.length - 1; i >= 0; i--) {
        const cloud = clouds[i];
        cloud.timer -= deltaTime;
        const target = cloud.target;
        if (target && target.state && !target.out) {
            target.state.extraSlip = cloud.timer > 0 ? 0.85 : 0;
            cloud.group.position.lerp(tmp.copy(target.group.position).setY(target.group.position.y + 4.6), Math.min(1, 8 * deltaTime));
            const positions = cloud.rain.geometry.attributes.position;
            cloud.drops.forEach((drop, k) => {
                drop.y -= 14 * deltaTime;
                if (drop.y < -4.3) { drop.y = 0; drop.x = (Math.random() - 0.5) * 3; drop.z = (Math.random() - 0.5) * 3; }
                positions.setXYZ(k * 2, drop.x, drop.y, drop.z);
                positions.setXYZ(k * 2 + 1, drop.x, drop.y - 0.45, drop.z);
            });
            positions.needsUpdate = true;
        }
        if (cloud.timer <= 0 || !target || target.out) {
            if (target && target.state) target.state.extraSlip = 0;
            group.remove(cloud.group);
            cloud.group.traverse(o => { if (o.geometry) o.geometry.dispose(); if (o.material) o.material.dispose(); });
            clouds.splice(i, 1);
        }
    }
    // Shields: a bubble around each shielded kart
    for (const agent of agents) {
        if (!agent.state) continue;
        let bubble = shields.get(agent.state);
        const on = agent.state.shield > 0 && !agent.out;
        if (on && !bubble) {
            bubble = new THREE.Mesh(new THREE.SphereGeometry(1.7, 20, 14), new THREE.MeshBasicMaterial({ color: 0x5ad1ff, transparent: true, opacity: 0.22, blending: THREE.AdditiveBlending, depthWrite: false }));
            group.add(bubble);
            shields.set(agent.state, bubble);
        }
        if (bubble) {
            bubble.visible = on;
            if (on) {
                bubble.position.copy(agent.group.position).setY(agent.group.position.y + 0.7);
                const fading = agent.state.shield < 1.2 ? (Math.sin(elapsed * 25) > 0 ? 1 : 0.3) : 1; // blinks before it goes
                bubble.material.opacity = (0.16 + 0.08 * Math.sin(elapsed * 6)) * fading;
            }
        }
        if (agent.state.magnet > 0) agent.state.magnet = Math.max(0, agent.state.magnet - deltaTime);
    }
}

/** Is a missile heading for this kart? (the AI raises its shield) */
export function missileIncoming(agent) {
    return missiles.some(missile => missile.target === agent && missile.position.distanceTo(agent.group.position) < 35);
}

/**
 * An AI kart decides whether to use its item now, by personality and situation.
 * kart: the AI kart (item, holdTime, personality); returns true if it used it.
 */
export function aiConsiderItem(kart, agent, agents, deltaTime, { battle = false, straight = false } = {}) {
    if (!kart.item) return false;
    kart.holdTime = (kart.holdTime || 0) + deltaTime;
    const p = kart.personality || { aggression: 0.5, caution: 0.5 };
    const ahead = battle ? nearestOther(agent, agents) : aheadOf(agent, agents);
    const behind = behindOf(agent, agents);
    const gapAhead = ahead ? ahead.group.position.distanceTo(agent.group.position) : Infinity;
    const gapBehind = behind ? behind.group.position.distanceTo(agent.group.position) : Infinity;
    let use = false;
    switch (kart.item) {
        case 'boost': use = straight || kart.holdTime > 6; break;
        case 'oil': use = gapBehind < 10 + 10 * p.aggression || kart.holdTime > 14 - 6 * p.aggression; break;
        case 'shield': use = missileIncoming(agent) || (gapBehind < 4 && p.caution > 0.5) || kart.holdTime > 16 - 8 * p.aggression; break;
        case 'missile': use = (gapAhead < 70 && kart.holdTime > 1.5 - p.aggression) || kart.holdTime > 9; break;
        case 'magnet': use = (gapAhead > 6 && gapAhead < 40 && straight) || kart.holdTime > 10; break;
        case 'spring': use = straight && (Math.random() < deltaTime * 0.5 || kart.holdTime > 9); break;
        case 'cloud': use = (!!ahead && kart.holdTime > 2 - p.aggression) || kart.holdTime > 8; break;
    }
    if (!use || kart.holdTime < 0.6) return false;
    const item = kart.item;
    kart.item = null;
    kart.holdTime = 0;
    useItem(agent, item, agents, { battle });
    return true;
}
