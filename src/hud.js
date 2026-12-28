import { trackCurve, trackSamples, TRACK_SAMPLES } from './track.js';
import { playerKartGroup } from './player.js';
import { aiKarts } from './ai.js';
import { kartColors } from './constants.js';
import { weatherIcon } from './weather.js';
import { ITEM_INFO } from './items.js';
import { playerColor } from './profile.js';

let mapCanvas, mapCtx;
let mapWidth = 0, mapHeight = 0;
let trackLayer = null; // Offscreen canvas holding the drawn track
let mapScaleFactor = 1, mapOffsetX = 0, mapOffsetZ = 0;

const $ = id => document.getElementById(id);
const toCss = hex => '#' + hex.toString(16).padStart(6, '0');

export function initHUD() {
    mapCanvas = $('map-canvas');
    if (!mapCanvas) return;
    mapCtx = mapCanvas.getContext('2d');
    // Match the canvas resolution to its displayed size so drawing lines up
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const rect = mapCanvas.getBoundingClientRect();
    mapWidth = Math.round((rect.width || 200) * ratio);
    mapHeight = Math.round((rect.height || 200) * ratio);
    mapCanvas.width = mapWidth;
    mapCanvas.height = mapHeight;
}

export function drawTrackOnMap() {
    if (!mapCtx || !trackCurve || !trackSamples) return;

    let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
    trackSamples.forEach(p => {
        minX = Math.min(minX, p.x); maxX = Math.max(maxX, p.x);
        minZ = Math.min(minZ, p.z); maxZ = Math.max(maxZ, p.z);
    });
    mapScaleFactor = Math.min(mapWidth / (maxX - minX), mapHeight / (maxZ - minZ)) * 0.8;
    mapOffsetX = mapWidth / 2 - ((minX + maxX) / 2) * mapScaleFactor;
    mapOffsetZ = mapHeight / 2 - ((minZ + maxZ) / 2) * mapScaleFactor;

    trackLayer = document.createElement('canvas');
    trackLayer.width = mapWidth;
    trackLayer.height = mapHeight;
    const ctx = trackLayer.getContext('2d');
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    const tracePath = () => {
        ctx.beginPath();
        for (let i = 0; i <= TRACK_SAMPLES; i++) {
            const p = worldToMap(trackSamples[i % TRACK_SAMPLES].x, trackSamples[i % TRACK_SAMPLES].z);
            if (i === 0) ctx.moveTo(p.x, p.y); else ctx.lineTo(p.x, p.y);
        }
    };
    const unit = mapWidth / 200;
    tracePath();
    ctx.strokeStyle = 'rgba(0,0,0,0.55)';
    ctx.lineWidth = 11 * unit;
    ctx.stroke();
    tracePath();
    ctx.strokeStyle = 'rgba(255,255,255,0.92)';
    ctx.lineWidth = 6 * unit;
    ctx.stroke();

    // Start line marker
    const start = worldToMap(trackSamples[0].x, trackSamples[0].z);
    ctx.fillStyle = '#ffd23f';
    ctx.beginPath();
    ctx.arc(start.x, start.y, 4.5 * unit, 0, Math.PI * 2);
    ctx.fill();
}

function worldToMap(x, z) {
    return { x: x * mapScaleFactor + mapOffsetX, y: z * mapScaleFactor + mapOffsetZ };
}

export function updateMap() {
    if (!mapCtx || !trackLayer) return;
    mapCtx.clearRect(0, 0, mapWidth, mapHeight);
    mapCtx.drawImage(trackLayer, 0, 0);
    const unit = mapWidth / 200;

    const drawDot = (position, color, radius, outline) => {
        const p = worldToMap(position.x, position.z);
        mapCtx.beginPath();
        mapCtx.arc(p.x, p.y, radius * unit, 0, Math.PI * 2);
        mapCtx.fillStyle = color;
        mapCtx.fill();
        mapCtx.lineWidth = (outline ? 2.5 : 1.5) * unit;
        mapCtx.strokeStyle = outline ? '#ffffff' : 'rgba(0,0,0,0.7)';
        mapCtx.stroke();
    };
    aiKarts.forEach(ai => { if (ai.mesh && !ai.out) drawDot(ai.mesh.position, toCss(ai.color), 5, false); });
    if (playerKartGroup) drawDot(playerKartGroup.position, toCss(playerColor()), 7, true);
}

// --- Text displays ---
export function setItemHUD(item) {
    const element = $('item-display');
    if (!element) return;
    element.classList.toggle('has-item', !!item);
    const icon = element.querySelector('.item-icon');
    const label = element.querySelector('.item-label');
    const info = item ? ITEM_INFO[item] : null;
    if (icon) icon.textContent = info ? info.icon : '';
    if (label) label.textContent = info ? `${info.name} · Espace` : 'Aucun objet';
}

export function setLapHUD(lap, total) {
    const element = $('lap-counter');
    // (endless modes: elimination, battle, drift: no lap total)
    if (element) element.innerHTML = `<span class="hud-label">TOUR</span><span class="hud-value">${Math.min(lap + 1, total)}${total < 99 ? `<small>/${total}</small>` : ''}</span>`;
}

const ordinal = n => (n === 1 ? 'er' : 'e');
export function setPositionHUD(rank, total) {
    const element = $('position-display');
    if (element) element.innerHTML = `<span class="pos-num">${rank}</span><span class="pos-suffix">${ordinal(rank)}</span><span class="pos-total">/${total}</span>`;
}

export function setSpeedHUD(speed, boosting) {
    const element = $('speed-display');
    if (!element) return;
    const kmh = Math.round(Math.abs(speed) * 4);
    element.querySelector('.speed-value').textContent = kmh;
    element.querySelector('.speed-bar-fill').style.width = `${Math.min(100, (kmh / 160) * 100)}%`;
    element.classList.toggle('boosting', !!boosting);
}

export function formatTime(seconds) {
    const m = Math.floor(seconds / 60);
    const s = Math.floor(seconds % 60);
    const cs = Math.floor((seconds * 100) % 100);
    return `${m}:${String(s).padStart(2, '0')}.${String(cs).padStart(2, '0')}`;
}

let lastWeatherIcon = '';
export function setWeatherHUD(state, night = false) {
    const element = $('weather-display');
    if (!element) return;
    const icon = weatherIcon(state, night);
    if (icon !== lastWeatherIcon) { element.textContent = icon; lastWeatherIcon = icon; }
}

export function setTimeHUD(seconds) {
    const element = $('race-time');
    if (element) element.textContent = formatTime(seconds);
}

export function setStatusMessage(text, kind = '') {
    const element = $('offroad-status');
    if (!element) return;
    if (element.textContent === text && element.dataset.kind === kind) return;
    element.textContent = text;
    element.dataset.kind = text ? kind : '';
    element.classList.toggle('visible', !!text);
}

export function showCountdown(text) {
    const element = $('countdown');
    if (!element) return;
    if (!text) { element.classList.remove('visible'); return; }
    if (element.textContent !== text) {
        element.textContent = text;
        element.classList.remove('pop');
        void element.offsetWidth; // restart the animation
        element.classList.add('pop');
    }
    element.classList.add('visible');
    element.classList.toggle('go', text === 'GO !');
}

export function flashBanner(text) {
    const element = $('banner');
    if (!element) return;
    element.textContent = text;
    element.classList.remove('show');
    void element.offsetWidth;
    element.classList.add('show');
}
