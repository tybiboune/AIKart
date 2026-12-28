// Kart physics shared by the player and the AI karts: the same model for everyone, only the inputs differ
// (keys for the player, a driver for the AI). Covers grip and slides (weather, shoulders, kerbs, puddles),
// drifts with a charged mini-turbo, small hops over crests, a sprung body (squat, dive, roll, landing),
// walls in tunnels and on bridges, and falling off the embankment.
import * as THREE from 'three';
import { trackCurve, widthAt, bankAt, trackLiftOffset, isTInTunnel, isTOnBridge, getGroundHeightAt, shoulderAt, SHOULDER_DROP, KERB_WIDTH_FRACTION, puddleAt, puddleWetness, isArena, tunnelHeightOffset, tunnelRadius } from './track.js';
import { rampAt } from './trackfx.js';
import { getProgressT, worldYAxis } from './utils.js';
import { acceleration, brakingForce, maxSpeed, maxReverseSpeed, drag, sidewaysDrag, steerAcceleration, maxSteerVelocity, offRoadDragFactor, offRoadSidewaysDragFactor, kartCollisionRadius, maxVisualSteerAngle } from './physics.js';
import { weather } from './weather.js';
import { wheelRadius } from './constants.js';
import { emitScrapeSparks } from './particles.js';
const awayFromWall = new THREE.Vector3(), contactPoint = new THREE.Vector3();

const GRAVITY = 22;              // a little heavier than real: hops stay short and karts feel planted
export const DRIFT_MIN_SPEED = 10;
export const DRIFT_LEVELS = [0.9, 1.9, 3.0];     // seconds of drifting for the blue, orange and purple sparks
const MINI_TURBO_TIME = [0.45, 0.8, 1.2];
const MINI_TURBO_ACCEL = 16;
// The plain kart's settings (a state without a vehicle)
const NO_VEHICLE = { accel: 1, top: 1, grip: 1, mass: 1, halfWidth: 1.07, height: 1.85, gravity: 1, spring: 1, damping: 1, travel: 1, bumps: 1, offRoad: 0, wetSlip: 1, spinResist: 0, driftRate: 1 };

export function createKartState() {
    return {
        velocity: new THREE.Vector3(),
        angularVelocity: 0,  // steering yaw rate (rad/s, before the speed factor)
        spin: 0,             // extra yaw rate from impacts (rad/s)
        forwardSpeed: 0, lateralSpeed: 0,
        vy: 0, airborne: false, airTime: 0, groundY: 0, prevGroundY: null,
        t: 0, lateral: 0, halfWidth: 4, surface: 'road', kerb: false, puddle: 0,
        falling: false, fallTimer: 0, tumble: 0, roll: 0,
        drift: 0, driftCharge: 0, driftLevel: 0, miniTurbo: 0, miniTurboLevel: 0,
        slide: 0, landing: 0, impact: 0,
        susp: { pitch: 0, pitchV: 0, roll: 0, rollV: 0, heave: 0, heaveV: 0 },
        prevForward: 0,
        normal: new THREE.Vector3(0, 1, 0), // ground normal under the kart (last step)
        mass: 1,             // in collisions (from the vehicle)
        vehicle: NO_VEHICLE, // the vehicle's physics settings (profile.js vehicleSpec)
        extraSlip: 0,        // 0..1 more slippery than the weather (a rain cloud over this kart only)
        shield: 0,           // seconds of shield left (no spin-outs, pushes bounce off)
    };
}

// Hit by something (oil, missile): the kart spins round and loses most of its speed
export function spinOut(state, strength = 1) {
    if (state.shield > 0 || state.falling) return false;
    const resist = (state.vehicle || NO_VEHICLE).spinResist; // (a heavy truck barely turns round)
    state.spin += (Math.random() < 0.5 ? -1 : 1) * (6 + 3 * strength) * (1 - resist);
    const kept = 0.3 + 0.5 * resist;
    state.velocity.x *= kept; state.velocity.z *= kept; // (most of the speed gone: it spins on the spot rather than sliding off)
    state.drift = 0; state.driftCharge = 0; state.driftLevel = 0; state.miniTurbo = 0;
    state.impact = Math.max(state.impact, 4 + 4 * strength);
    return true;
}

export function resetKartState(state, t = 0) {
    state.velocity.set(0, 0, 0);
    state.angularVelocity = state.spin = 0;
    state.forwardSpeed = state.lateralSpeed = state.prevForward = 0;
    state.vy = 0; state.airborne = false; state.airTime = 0; state.prevGroundY = null;
    state.falling = false; state.fallTimer = 0; state.tumble = state.roll = 0;
    state.drift = 0; state.driftCharge = 0; state.driftLevel = 0; state.miniTurbo = 0; state.coinRush = 0;
    state.slide = 0; state.landing = 0; state.impact = 0;
    Object.keys(state.susp).forEach(k => { state.susp[k] = 0; });
    state.t = t;
}

// --- Where the kart is on the road ---
const centre = new THREE.Vector3();
const tangent3 = new THREE.Vector3();
const tangentH = new THREE.Vector3();
const sideH = new THREE.Vector3();
const surfaceSide = new THREE.Vector3();
const groundNormal = new THREE.Vector3();
/**
 * Fills state.t, lateral, halfWidth, surface ('road' | 'shoulder' | 'air'), kerb, puddle, and returns the height of
 * what is under the kart (groundNormal set). In tunnels and on bridges the walls keep the kart on the road.
 */
function probeGround(group, state, deltaTime) {
    const position = group.position;
    const vehicle = state.vehicle || NO_VEHICLE;
    state.t = getProgressT(position, state.t);
    const t = state.t;
    trackCurve.getPointAt(t, centre);
    trackCurve.getTangentAt(t, tangent3);
    tangentH.copy(tangent3).setY(0).normalize();
    sideH.crossVectors(worldYAxis, tangentH).normalize(); // to the left of the driving direction
    const halfWidth = widthAt(t) / 2;
    const bank = bankAt(t);
    let lateral = (position.x - centre.x) * sideH.x + (position.z - centre.z) * sideH.z;
    state.halfWidth = halfWidth;
    state.walled = isArena || isTInTunnel(t) || isTOnBridge(t);
    state.scrape = 0;
    if (state.walled) {
        // Walls / guard rails (tunnels, bridges, the arena): the vehicle's own width keeps its wheels out of them.
        // A wall takes the speed going into it (with a little bounce) and costs speed by how hard it was hit, not by
        // how long the kart rubs along it; the nose is steered along the wall, so the kart slides on instead of
        // stopping dead against it or being kicked into a spin.
        const limit = halfWidth - vehicle.halfWidth - 0.1;
        if (Math.abs(lateral) > limit) {
            const sign = Math.sign(lateral);
            position.addScaledVector(sideH, (limit - Math.abs(lateral)) * sign);
            lateral = limit * sign;
            const outward = state.velocity.dot(sideH) * sign;
            const along = Math.abs(state.velocity.dot(tangentH));
            // Sparks: a burst on a knock, a trickle while scraping along
            if (outward > 1 || (along > 6 && Math.random() < 0.4)) {
                awayFromWall.copy(sideH).multiplyScalar(-sign);
                contactPoint.copy(position).addScaledVector(sideH, sign * vehicle.halfWidth).setY(position.y + 0.35);
                emitScrapeSparks(contactPoint, awayFromWall, state.velocity, outward > 1 ? outward / 8 : 0.05);
            }
            state.scrape = Math.max(outward * 1.5, along * 0.4);
            if (outward > 0) {
                state.velocity.addScaledVector(sideH, -sign * outward * 1.25); // (a quarter of it back: a small bounce)
                const loss = Math.min(0.25, outward * 0.025 / vehicle.mass); // (a heavy truck keeps more of its speed)
                state.velocity.x *= 1 - loss; state.velocity.z *= 1 - loss;
                state.impact = Math.max(state.impact, outward);
            }
            // Nose turned along the wall (only if it points into it), quicker for a harder hit
            forward.set(0, 0, 1).applyQuaternion(group.quaternion);
            const noseInto = forward.x * sideH.x * sign + forward.z * sideH.z * sign; // sine of the angle into the wall
            if (noseInto > 0.02 && state.forwardSpeed > 2 && !state.airborne) {
                const turn = Math.min(noseInto, (2.2 + 0.25 * Math.max(0, outward)) * deltaTime);
                group.rotateY(-sign * turn);
                state.spin *= 0.6; // (a spin dies against the wall rather than carrying on)
            }
        }
    }
    state.lateral = lateral;
    const roadTop = centre.y + trackLiftOffset;
    // Tunnel roof: the highest the vehicle's base can go here (the tube is lower towards its sides)
    state.ceiling = !isArena && isTInTunnel(t)
        ? roadTop + tunnelHeightOffset + Math.sqrt(Math.max(0, tunnelRadius * tunnelRadius - lateral * lateral)) - vehicle.height
        : Infinity;
    const edge = Math.abs(lateral) - halfWidth;
    const shoulder = shoulderAt(t);
    surfaceSide.set(sideH.x, bank, sideH.z);
    groundNormal.crossVectors(tangent3, surfaceSide).normalize();
    if (groundNormal.y < 0) groundNormal.negate();
    state.kerb = false;
    state.puddle = 0;
    if (edge <= 0) {
        state.surface = 'road';
        state.kerb = edge > -(KERB_WIDTH_FRACTION * halfWidth * 2 + 0.8); // a wheel on the kerb
        const puddles = puddleWetness();
        if (puddles > 0) state.puddle = puddleAt(t, lateral) * puddles;
        // Jump ramp: the surface rises along the ramp, then drops away at its end (the kart takes off)
        const ramp = rampAt(t, lateral);
        if (ramp) {
            groundNormal.addScaledVector(tangentH, -ramp.slope).normalize();
            return roadTop + bank * lateral + ramp.height;
        }
        return roadTop + bank * lateral;
    }
    if (edge <= shoulder) {
        state.surface = 'shoulder';
        const sign = Math.sign(lateral);
        // Slopes down towards the drop
        groundNormal.addScaledVector(sideH, sign * SHOULDER_DROP / shoulder).normalize();
        return roadTop + bank * halfWidth * sign - 0.04 - SHOULDER_DROP * (edge / shoulder);
    }
    state.surface = 'air';
    groundNormal.copy(worldYAxis);
    return getGroundHeightAt(position.x, position.z);
}

// --- One physics step ---
const forward = new THREE.Vector3();
const right = new THREE.Vector3();
/**
 * input: { throttle 0..1, brake 0..1, steer -1..1 (> 0 left), drift (held), maxSpeed, acceleration,
 *          boost (extra acceleration, m/s²), grip (multiplier, default 1) }
 * Returns 'fell' once a kart that went over the edge should be put back on the road.
 */
export function stepKart(group, state, input, deltaTime) {
    if (!trackCurve) return null;
    state.impact = 0;
    state.landing = 0;
    if (state.shield > 0) state.shield = Math.max(0, state.shield - deltaTime);
    if (state.falling) return stepFalling(group, state, deltaTime);

    const groundY = probeGround(group, state, deltaTime);
    state.normal.copy(groundNormal);
    if (state.surface === 'air' && group.position.y > groundY + 0.6) {
        // Over the edge of the embankment
        state.falling = true;
        state.fallTimer = 1.5;
        state.tumble = (Math.random() - 0.5) * 3 + state.angularVelocity * 0.5;
        state.roll = Math.sign(state.lateral) * (1.5 + Math.random() * 2);
        state.vy = Math.max(state.vy, 1.0);
        state.drift = 0; state.driftCharge = 0; state.miniTurbo = 0;
        return null;
    }

    // --- Grip of what is under the tyres (the vehicle: how much rain and grass matter to it) ---
    const vehicle = state.vehicle || NO_VEHICLE;
    const gravity = GRAVITY * vehicle.gravity;
    const slippery = Math.min(1, (0.85 * weather.wet + weather.snow) * vehicle.wetSlip + (state.extraSlip || 0));
    const onShoulder = state.surface !== 'road';
    const grass = onShoulder ? 1 - vehicle.offRoad : 0; // (share of the grass penalty it feels)
    const puddle = state.puddle;
    let traction = (1 - 0.4 * slippery) * (1 - 0.3 * grass) * (1 - 0.6 * puddle);
    let brakeGrip = (1 - 0.55 * slippery) * (1 - 0.25 * grass) * (1 - 0.6 * puddle);
    let grip = sidewaysDrag * (1 - 0.8 * slippery) * (onShoulder ? 1 / (1 + (offRoadSidewaysDragFactor - 1) * grass) : 1) * (1 - 0.75 * puddle) * (input.grip ?? 1);
    if (state.airborne) { traction = 0; brakeGrip = 0; grip = 0; }

    // --- Speed along the kart ---
    forward.set(0, 0, 1).applyQuaternion(group.quaternion);
    right.set(1, 0, 0).applyQuaternion(group.quaternion);
    let forwardSpeed = state.velocity.dot(forward);
    let lateralSpeed = state.velocity.dot(right);
    let topSpeed = input.maxSpeed ?? maxSpeed;
    const power = input.acceleration ?? acceleration;
    const throttle = input.throttle || 0, brake = input.brake || 0;

    if (throttle > 0) forwardSpeed += (forwardSpeed < 0 ? brakingForce * brakeGrip : power * traction) * throttle * deltaTime;
    if (brake > 0) forwardSpeed -= (forwardSpeed > 0.5 ? brakingForce * brakeGrip : power * 0.6 * traction) * brake * deltaTime;
    if (throttle === 0 && brake === 0 && !state.airborne) {
        const roll = Math.min(Math.abs(forwardSpeed), 3.0 * deltaTime); // rolling resistance
        forwardSpeed -= Math.sign(forwardSpeed) * roll;
    }
    if (input.boost) { forwardSpeed += input.boost * deltaTime; }
    if (state.coinRush > 0) {
        // Coin rush (a whole row of coins): a strong push and a much higher top speed for a few seconds
        state.coinRush -= deltaTime;
        forwardSpeed += 9 * traction * deltaTime;
        topSpeed = Math.max(topSpeed, (input.maxSpeed ?? maxSpeed) * 1.22);
    }
    if (state.miniTurbo > 0) {
        state.miniTurbo -= deltaTime;
        forwardSpeed += MINI_TURBO_ACCEL * deltaTime;
        topSpeed = Math.max(topSpeed, (input.maxSpeed ?? maxSpeed) * (1.12 + 0.05 * state.miniTurboLevel));
    }

    // Gravity along the slope: climbs slow the kart down, descents speed it up
    const slopeAlong = groundNormal.dot(forward); // > 0 going downhill
    if (!state.airborne) {
        forwardSpeed += 9.8 * 0.75 * slopeAlong * deltaTime;
        topSpeed += Math.max(0, slopeAlong) * 25;
    }
    const currentDrag = onShoulder ? drag * (1 + (offRoadDragFactor * 0.6 - 1) * grass) : drag;
    forwardSpeed -= forwardSpeed * currentDrag * deltaTime;
    if (forwardSpeed > topSpeed) forwardSpeed = Math.max(topSpeed, forwardSpeed - 20 * deltaTime);
    forwardSpeed = Math.max(forwardSpeed, -maxReverseSpeed);

    // --- Drift: held in a bend at speed. The kart hops, swings its tail out and slides round the bend;
    // the longer the drift, the stronger the mini-turbo when it is let go ---
    const steer = THREE.MathUtils.clamp(input.steer || 0, -1, 1);
    if (input.drift && !state.drift && !state.airborne && Math.abs(steer) > 0.3 && forwardSpeed > DRIFT_MIN_SPEED) {
        state.drift = Math.sign(steer);
        state.driftCharge = 0;
        state.driftLevel = 0;
        state.vy = 3.2 * Math.sqrt(vehicle.gravity); state.airborne = true; // the little hop that starts it
    }
    if (state.drift && (!input.drift || forwardSpeed < DRIFT_MIN_SPEED * 0.7 || onShoulder)) {
        if (input.drift === false && state.driftLevel > 0 && !onShoulder) {
            state.miniTurbo = MINI_TURBO_TIME[state.driftLevel - 1];
            state.miniTurboLevel = state.driftLevel;
        }
        state.drift = 0; state.driftCharge = 0; state.driftLevel = 0;
    }
    if (state.drift && !state.airborne) {
        state.driftCharge += deltaTime * (0.75 + 0.5 * Math.max(0, steer * state.drift)) * vehicle.driftRate; // tighter drift charges faster
        state.driftLevel = DRIFT_LEVELS.filter(level => state.driftCharge >= level).length;
    }

    // --- Steering: only turns when moving, reversed when going backwards ---
    const speedFactor = THREE.MathUtils.clamp(forwardSpeed / 7, -1, 1);
    let targetAngular;
    if (state.drift) {
        // Locked into the bend: steering only makes it tighter or wider
        targetAngular = state.drift * maxSteerVelocity * (0.62 + 0.38 * steer * state.drift);
    } else {
        targetAngular = steer * maxSteerVelocity * (1 - Math.min(Math.abs(forwardSpeed) / 80, 0.3));
    }
    if (state.airborne) targetAngular *= 0.35;
    // On a slippery road the steering answers later and the kart keeps turning a moment after the wheel is straight
    const response = steerAcceleration * (1 - 0.6 * slippery) * (state.airborne ? 0.4 : 1);
    state.angularVelocity = THREE.MathUtils.lerp(state.angularVelocity, targetAngular, Math.min(1, response * deltaTime));
    // Catching a slide: when the kart slides sideways and the driver isn't steering against it (no steering, or
    // already steering into the slide), the nose follows the slide a little so it can be caught
    let assist = 0;
    if (!state.drift && !state.airborne && Math.abs(forwardSpeed) > 4) {
        const slipAngle = Math.atan2(lateralSpeed, Math.abs(forwardSpeed));
        if (Math.abs(slipAngle) > 0.12 && steer * slipAngle >= -0.05) assist = slipAngle * 1.6;
    }
    // Impact spin fades, faster on a grippy road
    state.spin *= Math.exp(-(state.airborne ? 0.5 : 2.5 * (1 - 0.5 * slippery)) * deltaTime);
    const yawRate = state.angularVelocity * speedFactor + assist * Math.sign(forwardSpeed) + state.spin;
    group.rotateY(yawRate * deltaTime);

    // --- Sideways: turning at speed throws the kart outwards, grip pulls it back ---
    lateralSpeed += -state.angularVelocity * speedFactor * Math.abs(forwardSpeed) * 0.35 * (1 + slippery) * (state.drift ? 1.6 : 1) * deltaTime;
    // Grip pulls the slide back, but tyres only hold so much: a hard knock sideways carries the kart a good way
    const gripRate = grip * (state.drift ? 0.42 : 1);
    const maxGripForce = 24 * (1 - 0.5 * slippery) * (1 - 0.4 * grass); // m/s² at most
    const decayed = lateralSpeed * Math.exp(-gripRate * deltaTime);
    const reduction = Math.min(Math.abs(lateralSpeed - decayed), maxGripForce * deltaTime);
    lateralSpeed -= Math.sign(lateralSpeed) * reduction;

    forward.set(0, 0, 1).applyQuaternion(group.quaternion);
    right.set(1, 0, 0).applyQuaternion(group.quaternion);
    state.velocity.copy(forward).multiplyScalar(forwardSpeed).addScaledVector(right, lateralSpeed);
    state.forwardSpeed = forwardSpeed;
    state.lateralSpeed = lateralSpeed;

    // --- Move, with hops: the kart leaves the road where it drops away faster than gravity pulls ---
    group.position.x += state.velocity.x * deltaTime;
    group.position.z += state.velocity.z * deltaTime;
    // How fast the road rises under the kart: from its slope along the kart's path (not from height changes
    // between frames, which jump where the track position skips ahead at a kink and would launch the kart)
    const n = state.normal;
    const groundVy = n.y > 0.2 ? THREE.MathUtils.clamp(-(n.x * state.velocity.x + n.z * state.velocity.z) / n.y, -15, 15) : 0;
    state.prevGroundY = groundY;
    const groundAhead = groundY + groundVy * deltaTime; // under the kart's new position
    const nextY = group.position.y + state.vy * deltaTime - 0.5 * gravity * deltaTime * deltaTime;
    const nextVy = state.vy - gravity * deltaTime;
    // Still on the ground unless the road falls away faster than gravity can pull the kart down
    const stick = state.airborne ? 0 : 0.5 * gravity * deltaTime * deltaTime + 0.01;
    if (nextY <= groundAhead + stick) {
        if (state.airborne && state.airTime > 0.05) state.landing = Math.max(0, groundVy - nextVy);
        group.position.y = groundAhead;
        state.vy = groundVy;
        state.airborne = false;
        state.airTime = 0;
    } else {
        group.position.y = nextY;
        state.vy = nextVy;
        state.airborne = true;
        state.airTime += deltaTime;
        // (a jump inside a tunnel stops at its roof)
        if (group.position.y > state.ceiling) { group.position.y = state.ceiling; state.vy = Math.min(state.vy, 0); }
    }
    state.groundY = groundY;
    state.velocity.y = state.vy;

    // --- Sprung body: squats when accelerating, dives when braking, rolls out of bends, sinks on landing ---
    // (the vehicle: softer springs and longer travel make the buggy's body sway and bounce)
    const longAccel = THREE.MathUtils.clamp((forwardSpeed - state.prevForward) / Math.max(deltaTime, 1e-3), -40, 40);
    state.prevForward = forwardSpeed;
    const latAccel = forwardSpeed * yawRate;
    const s = state.susp;
    const k = vehicle.spring, c = vehicle.damping, travel = vehicle.travel;
    const pitchTarget = state.airborne ? 0 : THREE.MathUtils.clamp(-longAccel * 0.0032, -0.07, 0.1) * travel;
    const rollTarget = state.airborne ? 0 : THREE.MathUtils.clamp(latAccel * 0.0022, -0.11, 0.11) * (state.drift ? 1.3 : 1) * travel;
    s.pitchV += (130 * k * (pitchTarget - s.pitch) - 13 * c * s.pitchV) * deltaTime; s.pitch += s.pitchV * deltaTime;
    s.rollV += (110 * k * (rollTarget - s.roll) - 12 * c * s.rollV) * deltaTime; s.roll += s.rollV * deltaTime;
    if (state.landing > 0) s.heaveV -= Math.min(state.landing, 12) * 0.09 * travel;
    if (state.kerb && Math.abs(forwardSpeed) > 3) s.heaveV += (Math.random() - 0.5) * Math.min(1, Math.abs(forwardSpeed) / 20) * 0.35 * travel; // rumble
    // Grass and soil: lumpy ground shakes the body in every direction and knocks the nose about
    state.offRoad = onShoulder && !state.airborne;
    if (state.offRoad && Math.abs(forwardSpeed) > 2) {
        const rough = Math.min(1, Math.abs(forwardSpeed) / 16);
        s.heaveV += (Math.random() - 0.5) * rough * 0.9 * travel;
        s.pitchV += (Math.random() - 0.5) * rough * 1.6 * travel;
        s.rollV += (Math.random() - 0.5) * rough * 2.2 * travel;
        state.spin += (Math.random() - 0.5) * rough * 0.5 * (0.3 + 0.7 * grass);
    }
    s.heaveV += (-160 * k * s.heave - 11 * c * s.heaveV) * deltaTime; s.heave += s.heaveV * deltaTime;
    // (a body that swings that far would go through its wheels)
    s.pitch = THREE.MathUtils.clamp(s.pitch, -0.35, 0.35); s.roll = THREE.MathUtils.clamp(s.roll, -0.4, 0.4); s.heave = THREE.MathUtils.clamp(s.heave, -0.45, 0.45);
    group.userData.susp = s;

    // Tyre marks / effects: sliding sideways, drifting, or braking hard
    const slideMark = THREE.MathUtils.clamp((Math.abs(lateralSpeed) - 1.3) / 2.5, 0, 1);
    const brakeMark = brake > 0 && forwardSpeed > 6 ? 0.3 + THREE.MathUtils.clamp((forwardSpeed - 6) / 15, 0, 0.7) : 0;
    state.slide = state.airborne ? 0 : Math.max(slideMark, brakeMark, state.drift ? 0.7 : 0);
    return null;
}

// Off the edge: flies on, tumbles, drops onto the ground below, scrubs to a stop
function stepFalling(group, state, deltaTime) {
    state.fallTimer -= deltaTime;
    state.vy -= GRAVITY * deltaTime;
    state.velocity.y = state.vy;
    group.position.addScaledVector(state.velocity, deltaTime);
    const ground = getGroundHeightAt(group.position.x, group.position.z);
    if (group.position.y <= ground) {
        group.position.y = ground;
        state.vy = Math.abs(state.vy) > 4 ? -state.vy * 0.25 : 0;
        state.velocity.x *= Math.exp(-4 * deltaTime);
        state.velocity.z *= Math.exp(-4 * deltaTime);
        state.tumble *= Math.exp(-6 * deltaTime);
        state.roll *= Math.exp(-6 * deltaTime);
    }
    group.rotateY(state.tumble * deltaTime);
    group.rotateZ(-state.roll * deltaTime);
    state.slide = 0;
    if (state.fallTimer > 0) return null;
    return 'fell';
}

// Puts a kart back on the road at track position t, lateral offset (m), standing still
const placePoint = new THREE.Vector3();
const placeTangent = new THREE.Vector3();
const placeSide = new THREE.Vector3();
export function placeKartOnTrack(group, state, t, lateral = 0) {
    resetKartState(state, t);
    trackCurve.getPointAt(t, placePoint);
    trackCurve.getTangentAt(t, placeTangent).setY(0).normalize();
    placeSide.crossVectors(worldYAxis, placeTangent).normalize();
    placePoint.addScaledVector(placeSide, lateral);
    placePoint.y += trackLiftOffset + bankAt(t) * lateral;
    group.position.copy(placePoint);
    group.rotation.set(0, 0, 0);
    group.lookAt(placePoint.add(placeTangent));
    if (group.userData.visual) group.userData.visual.quaternion.identity();
    group.updateMatrixWorld();
}

// --- Body and wheels: tilt with the ground, front wheels steer, wheels spin ---
const inverseYaw = new THREE.Quaternion();
const localNormal = new THREE.Vector3();
const tiltQuaternion = new THREE.Quaternion();
const yAxis = new THREE.Vector3(0, 1, 0);
export function animateKart(group, state, steer, deltaTime) {
    const ud = group.userData;
    const visual = ud.visual;
    if (visual && !state.falling) {
        inverseYaw.copy(group.quaternion).invert();
        localNormal.copy(state.airborne ? yAxis : state.normal).applyQuaternion(inverseYaw);
        tiltQuaternion.setFromUnitVectors(yAxis, localNormal);
        visual.quaternion.slerp(tiltQuaternion, Math.min(1, (state.airborne ? 3 : 10) * deltaTime));
    }
    // In a drift the front wheels counter-steer against the slide
    const wheelTarget = state.drift
        ? -state.drift * maxVisualSteerAngle * 0.45 + steer * maxVisualSteerAngle * 0.25
        : THREE.MathUtils.clamp(steer * maxVisualSteerAngle * 0.8, -maxVisualSteerAngle, maxVisualSteerAngle);
    if (ud.wheelFL && ud.wheelFR) {
        ud.wheelFL.rotation.y = THREE.MathUtils.lerp(ud.wheelFL.rotation.y, wheelTarget, Math.min(1, 12 * deltaTime));
        ud.wheelFR.rotation.y = ud.wheelFL.rotation.y;
    }
    if (ud.steeringWheel) ud.steeringWheel.rotation.z = ud.wheelFL ? ud.wheelFL.rotation.y * 2.5 : 0;
    if (ud.head && ud.wheelFL) ud.head.rotation.y = ud.wheelFL.rotation.y * 1.4; // look into the bend
    // Spinning wheels: they keep turning in the air, lock under hard braking on a slippery road
    if (ud.spinners) ud.spinners.forEach(spinner => { spinner.rotation.x += (state.forwardSpeed / (ud.wheelRadius || wheelRadius)) * deltaTime; });
}
