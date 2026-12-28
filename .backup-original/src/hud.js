import { trackCurve } from './track.js';
import { playerKartGroup } from './player.js';
import { aiKarts } from './ai.js';

let mapCanvas, mapCtx;
let mapWidth, mapHeight;
let trackPath2D;
let mapScaleFactor, mapOffsetX, mapOffsetZ; // New global variables

export function initHUD() {
    mapCanvas = document.getElementById('map-canvas');
    if (mapCanvas) {
        mapCtx = mapCanvas.getContext('2d');
        mapWidth = mapCanvas.width;
        mapHeight = mapCanvas.height;
    }
}

export function drawTrackOnMap() {
    if (!mapCtx || !trackCurve) return;

    mapCtx.clearRect(0, 0, mapWidth, mapHeight);

    const points = trackCurve.getPoints(200); // Get points from the track curve

    // Find the bounding box of the track to center and scale it
    let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
    points.forEach(p => {
        minX = Math.min(minX, p.x);
        maxX = Math.max(maxX, p.x);
        minZ = Math.min(minZ, -p.z); // Invert Z for min/max calculation
        maxZ = Math.max(maxZ, -p.z); // Invert Z for min/max calculation
    });

    const trackWorldWidth = maxX - minX;
    const trackWorldHeight = maxZ - minZ;
    const scaleX = mapWidth / trackWorldWidth;
    const scaleZ = mapHeight / trackWorldHeight;
    mapScaleFactor = Math.min(scaleX, scaleZ) * 0.8; // Add padding factor

    const trackCenterX = (minX + maxX) / 2;
    const trackCenterZ = (minZ + maxZ) / 2; // This is now based on inverted Z

    mapOffsetX = mapWidth / 2 - trackCenterX * mapScaleFactor;
    mapOffsetZ = mapHeight / 2 - trackCenterZ * mapScaleFactor; // Use the new trackCenterZ

    mapCtx.strokeStyle = '#fff';
    mapCtx.lineWidth = 3;
    mapCtx.beginPath();

    points.forEach((p, i) => {
        const x = p.x * mapScaleFactor + mapOffsetX;
        const y = -p.z * mapScaleFactor + mapOffsetZ; // Invert Z for Y-axis
        if (i === 0) {
            mapCtx.moveTo(x, y);
        } else {
            mapCtx.lineTo(x, y);
        }
    });

    mapCtx.closePath();
    mapCtx.stroke();

    // Create AI dots here, after the map is drawn and scaled
    const mapContainer = document.getElementById('map-container');
    // Remove existing AI dots to prevent duplicates on track change
    Array.from(mapContainer.getElementsByClassName('ai')).forEach(dot => dot.remove());

    for (let i = 0; i < aiKarts.length; i++) {
        const aiDot = document.createElement('div');
        aiDot.classList.add('map-dot', 'ai');
        aiDot.id = `ai-dot-${i}`;
        mapContainer.appendChild(aiDot);
    }
}

function worldToMap(x, z) {
    return {
        x: x * mapScaleFactor + mapOffsetX,
        y: -z * mapScaleFactor + mapOffsetZ // Invert Z for Y-axis
    };
}

export function updateMap() {
    if (!mapCanvas) return;

    // Update player dot
    const playerDot = document.getElementById('player-dot');
    if (playerDot && playerKartGroup) {
        const mapPos = worldToMap(playerKartGroup.position.x, playerKartGroup.position.z);
        playerDot.style.left = `${mapPos.x - 4}px`;
        playerDot.style.top = `${mapPos.y - 4}px`;
    }

    // Update AI dots
    for (let i = 0; i < aiKarts.length; i++) {
        const aiDot = document.getElementById(`ai-dot-${i}`);
        const aiKart = aiKarts[i];
        if (aiDot && aiKart && aiKart.mesh) {
            const mapPos = worldToMap(aiKart.mesh.position.x, aiKart.mesh.position.z);
            aiDot.style.left = `${mapPos.x - 4}px`;
            aiDot.style.top = `${mapPos.y - 4}px`;
        }
    }
}
