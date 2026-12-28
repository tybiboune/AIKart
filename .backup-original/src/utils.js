import { trackCurve, trackLiftOffset } from './track.js'; // Import trackCurve and trackLiftOffset
import { wheelRadius } from './constants.js'; // Import wheelRadius

import * as THREE from 'three';

export const worldYAxis = new THREE.Vector3(0, 1, 0);




// *** Ajout fonction createCheckerboardTexture (pour createTrackAndPath) ***
export function createCheckerboardTexture(width, height, segmentsX, segmentsY) {
    const canvas = document.createElement('canvas');
    canvas.width = segmentsX * 16;
    canvas.height = segmentsY * 16;
    const context = canvas.getContext('2d');
    const squareSizeX = canvas.width / segmentsX;
    const squareSizeY = canvas.height / segmentsY;

    for (let i = 0; i < segmentsX; i++) {
        for (let j = 0; j < segmentsY; j++) {
            context.fillStyle = ((i + j) % 2 === 0) ? '#FFFFFF' : '#888888';
            context.fillRect(i * squareSizeX, j * squareSizeY, squareSizeX, squareSizeY);
        }
    }
    const texture = new THREE.CanvasTexture(canvas);
    texture.wrapS = THREE.RepeatWrapping;
    texture.wrapT = THREE.RepeatWrapping;
    texture.needsUpdate = true;
    return texture;
}

// *** AJOUT: Variable globale pour la dernière progression T connue du joueur ***
export let lastKnownPlayerT = 0.0;
export function setLastKnownPlayerT(value) { lastKnownPlayerT = value; }

// *** AJOUT: Fonction pour obtenir la progression T du joueur sur la courbe ***
const tempPlayerPosXZ = new THREE.Vector3();
const tempCurvePointXZ = new THREE.Vector3();
export let curvePointsCache = null; // Cache pour les points de la courbe
export function setCurvePointsCache(value) { curvePointsCache = value; }
export let curveLengthsCache = null; // Cache pour les longueurs cumulées
export function setCurveLengthsCache(value) { curveLengthsCache = value; }
export function getPlayerProgressT(playerKartGroup) { // playerKartGroup passed as argument
    if (!trackCurve || !playerKartGroup) return lastKnownPlayerT;

    if (!curvePointsCache || curvePointsCache.length === 0) {
        const divisions = 200;
        curvePointsCache = trackCurve.getPoints(divisions);
        if (!trackCurve.cacheArcLengths) {
            try {
                trackCurve.computeFrenetFrames(divisions, true);
                trackCurve.cacheArcLengths = trackCurve.getLengths(divisions);
            } catch(e) {
                console.error("Erreur computeFrenetFrames/getLengths:", e);
                trackCurve.cacheArcLengths = null;
            }
        }
        curveLengthsCache = trackCurve.cacheArcLengths;
    }

    tempPlayerPosXZ.set(playerKartGroup.position.x, 0, playerKartGroup.position.z);
    let minDistanceSq = Infinity;
    let closestPointIndex = -1;

    for (let i = 0; i < curvePointsCache.length; i++) {
        if (!curvePointsCache[i]) continue;
        tempCurvePointXZ.set(curvePointsCache[i].x, 0, curvePointsCache[i].z);
        const distSq = tempPlayerPosXZ.distanceToSquared(tempCurvePointXZ);
        if (distSq < minDistanceSq) {
            minDistanceSq = distSq;
            closestPointIndex = i;
        }
    }

    if (closestPointIndex === -1 || !curveLengthsCache || curveLengthsCache.length <= closestPointIndex) {
        let closestTFallback = 0;
        minDistanceSq = Infinity;
        for (let i=0; i<100; ++i) {
            const t = i/100;
            const pt = trackCurve.getPointAt(t, tempCurvePointXZ);
            if (!pt) continue;
            pt.y = 0;
            const distSq = tempPlayerPosXZ.distanceToSquared(pt);
            if (distSq < minDistanceSq) {
                minDistanceSq = distSq;
                closestTFallback = t;
            }
        }
        setLastKnownPlayerT(closestTFallback);
        return closestTFallback;
    }

    const totalCurveLength = trackCurve.getLength();
    if (totalCurveLength === 0) return lastKnownPlayerT;

    const t = curveLengthsCache[closestPointIndex] / totalCurveLength;
    const finalT = (t % 1.0 + 1.0) % 1.0;
    setLastKnownPlayerT(finalT);
    return finalT;
}

// Helpers for exhaust positions
export const exhaustTipLocalPosLeft = new THREE.Vector3();
export const exhaustTipLocalPosRight = new THREE.Vector3();
export const worldPosLeft = new THREE.Vector3();
export const worldPosRight = new THREE.Vector3();
export const kartBackwardDir = new THREE.Vector3();
export const baseVel = new THREE.Vector3();
export const randomVel = new THREE.Vector3();
export const finalVel = new THREE.Vector3();

// Function to calculate the positions of exhaust tips
export function calculateExhaustPositions(kartGroup, kartDimensions, wheelRadius) { // Added kartDimensions, wheelRadius as arguments
    const chassisWidth = kartDimensions.width;
    const chassisHeight = kartDimensions.height;
    const chassisDepth = 1.8;
    const engineLength = (kartDimensions.depth - chassisDepth) / 2 - 0.1;
    const engineHeight = chassisHeight * 1.5;
    const engineWidth = chassisWidth * 0.8;
    const exhaustLength = 0.6;
    const engineMeshZ = -chassisDepth / 2 - engineLength / 2;
    const exhaustY = engineHeight * 0.4;
    const exhaustZ = engineMeshZ - exhaustLength / 2 + 0.1;
    const exhaustTipZ = exhaustZ - exhaustLength / 2;

    exhaustTipLocalPosLeft.set(-engineWidth * 0.3, exhaustY, exhaustTipZ);
    exhaustTipLocalPosRight.set(engineWidth * 0.3, exhaustY, exhaustTipZ);

    kartGroup.updateMatrixWorld();
    worldPosLeft.copy(exhaustTipLocalPosLeft).applyMatrix4(kartGroup.matrixWorld);
    worldPosRight.copy(exhaustTipLocalPosRight).applyMatrix4(kartGroup.matrixWorld);
}