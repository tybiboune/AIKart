import { trackCurve, trackLiftOffset, trackSamples, TRACK_SAMPLES, trackWidth } from './track.js';

import * as THREE from 'three';

export const worldYAxis = new THREE.Vector3(0, 1, 0);

// Damier (ligne d'arrivée)
export function createCheckerboardTexture(width, height, segmentsX, segmentsY) {
    const canvas = document.createElement('canvas');
    canvas.width = segmentsX * 32;
    canvas.height = segmentsY * 32;
    const context = canvas.getContext('2d');
    const squareSizeX = canvas.width / segmentsX;
    const squareSizeY = canvas.height / segmentsY;

    for (let i = 0; i < segmentsX; i++) {
        for (let j = 0; j < segmentsY; j++) {
            context.fillStyle = ((i + j) % 2 === 0) ? '#f4f4f4' : '#151515';
            context.fillRect(i * squareSizeX, j * squareSizeY, squareSizeX, squareSizeY);
        }
    }
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.needsUpdate = true;
    return texture;
}

// Dernière progression t connue du joueur (0..1 le long de la courbe)
export let lastKnownPlayerT = 0.0;
export function setLastKnownPlayerT(value) { lastKnownPlayerT = value; }

// Kept for compatibility: the samples now live in track.js and are rebuilt with each track
export function resetProgressCache() {}
export function setCurvePointsCache(value) {}
export function setCurveLengthsCache(value) {}

// Progress t (0..1, proportional to distance along the track) of the closest point of the centre line.
// A hint (previous t) keeps the search local so crossings or nearby sections don't make it jump.
export function getProgressT(position, hintT = null) {
    if (!trackSamples) return hintT ?? 0;
    const n = TRACK_SAMPLES;
    let bestIndex = -1;
    let bestDistSq = Infinity;
    const scan = (from, to) => {
        for (let k = from; k <= to; k++) {
            const i = ((k % n) + n) % n;
            const p = trackSamples[i];
            const dx = p.x - position.x;
            const dz = p.z - position.z;
            const dy = (p.y + trackLiftOffset - position.y) * 2;
            const d = dx * dx + dz * dz + dy * dy;
            if (d < bestDistSq) { bestDistSq = d; bestIndex = i; }
        }
    };
    if (hintT !== null) {
        const center = Math.round(hintT * n);
        scan(center - 25, center + 25);
    }
    if (bestIndex < 0 || bestDistSq > trackWidth * trackWidth) {
        bestIndex = -1; bestDistSq = Infinity;
        scan(0, n - 1);
    }

    // Refine by projecting onto the neighbouring segment
    const p0 = trackSamples[bestIndex];
    const pNext = trackSamples[(bestIndex + 1) % n];
    const pPrev = trackSamples[(bestIndex - 1 + n) % n];
    const project = (a, b) => {
        const abx = b.x - a.x, abz = b.z - a.z;
        const len = abx * abx + abz * abz;
        if (len < 1e-6) return 0;
        return ((position.x - a.x) * abx + (position.z - a.z) * abz) / len;
    };
    let t = bestIndex;
    const sNext = project(p0, pNext);
    if (sNext > 0) {
        t += Math.min(1, sNext);
    } else {
        const sPrev = project(pPrev, p0);
        t += Math.max(0, Math.min(1, sPrev)) - 1;
    }
    return ((t / n) % 1 + 1) % 1;
}

export function getPlayerProgressT(playerKartGroup) {
    if (!trackCurve || !playerKartGroup) return lastKnownPlayerT;
    const t = getProgressT(playerKartGroup.position, lastKnownPlayerT);
    setLastKnownPlayerT(t);
    return t;
}

// Helpers for exhaust positions
export const worldPosLeft = new THREE.Vector3();
export const worldPosRight = new THREE.Vector3();
export const kartBackwardDir = new THREE.Vector3();
export const baseVel = new THREE.Vector3();
export const randomVel = new THREE.Vector3();
export const finalVel = new THREE.Vector3();

// World positions of the two exhaust tips of a kart (a vehicle with a single pipe: both at it)
export function calculateExhaustPositions(kartGroup) {
    const visual = kartGroup.userData.visual || kartGroup;
    const tips = kartGroup.userData.exhaustTips;
    kartGroup.updateMatrixWorld();
    if (tips) {
        worldPosLeft.copy(tips[0]).applyMatrix4(visual.matrixWorld);
        worldPosRight.copy(tips[tips.length - 1]).applyMatrix4(visual.matrixWorld);
    } else {
        worldPosLeft.set(-0.3, 0.5, -1.5).applyMatrix4(kartGroup.matrixWorld);
        worldPosRight.set(0.3, 0.5, -1.5).applyMatrix4(kartGroup.matrixWorld);
    }
}
