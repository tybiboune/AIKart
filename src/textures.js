import * as THREE from 'three';

// Procedural textures use their own random generator: created once per session, they must not consume
// the level's random sequence (a championship round is rebuilt from a seed)
let textureSeed = 0x2545f491;
export function textureRandom() {
    textureSeed = (textureSeed + 0x6d2b79f5) >>> 0;
    let t = textureSeed;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}

// Procedural canvas textures (no external assets needed)

let maxAnisotropy = 8;
export function setMaxAnisotropy(value) { maxAnisotropy = value; }

function makeCanvas(width, height) {
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    return { canvas, ctx: canvas.getContext('2d') };
}

function toTexture(canvas, repeat = true, srgb = true) {
    const texture = new THREE.CanvasTexture(canvas);
    if (repeat) {
        texture.wrapS = THREE.RepeatWrapping;
        texture.wrapT = THREE.RepeatWrapping;
    }
    if (srgb) texture.colorSpace = THREE.SRGBColorSpace;
    texture.anisotropy = maxAnisotropy;
    texture.needsUpdate = true;
    return texture;
}

function speckle(ctx, width, height, count, minSize, maxSize, colors) {
    for (let i = 0; i < count; i++) {
        ctx.fillStyle = colors[Math.floor(textureRandom() * colors.length)];
        const s = minSize + textureRandom() * (maxSize - minSize);
        ctx.fillRect(textureRandom() * width, textureRandom() * height, s, s);
    }
}

// Asphalt with curbs, edge lines and a dashed centre line.
// The canvas covers a square of road: u across the width, v along the track (1 tile = 1 track width).
// lanes = 4: highway (double centre line, dashed lane lines, no racing curbs: plain edge lines)
export function createAsphaltTexture(lanes = 2) {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);

    ctx.fillStyle = '#3b3e44';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 9000, 1, 2.5, ['#33363b', '#43464c', '#2e3135', '#4a4d52', '#383b40']);

    // Darker racing line / tyre wear
    const wear = ctx.createLinearGradient(0, 0, size, 0);
    wear.addColorStop(0.0, 'rgba(0,0,0,0)');
    wear.addColorStop(0.3, 'rgba(0,0,0,0.12)');
    wear.addColorStop(0.4, 'rgba(0,0,0,0)');
    wear.addColorStop(0.6, 'rgba(0,0,0,0)');
    wear.addColorStop(0.7, 'rgba(0,0,0,0.12)');
    wear.addColorStop(1.0, 'rgba(0,0,0,0)');
    ctx.fillStyle = wear;
    ctx.fillRect(0, 0, size, size);

    if (lanes === 4) {
        ctx.fillStyle = '#e9e9e9';
        ctx.fillRect(10, 0, 6, size); ctx.fillRect(size - 16, 0, 6, size);          // edge lines
        ctx.fillStyle = '#e8c547';
        ctx.fillRect(size / 2 - 7, 0, 4, size); ctx.fillRect(size / 2 + 3, 0, 4, size); // double centre line
        ctx.fillStyle = 'rgba(245,245,245,0.85)';
        [0.25, 0.75].forEach(f => ctx.fillRect(size * f - 2, 0, 4, size * 0.4));        // dashed lane lines
        return toTexture(canvas);
    }
    // Curbs (red / white blocks)
    const curbWidth = 26;
    const blocks = 8;
    for (let i = 0; i < blocks; i++) {
        ctx.fillStyle = i % 2 === 0 ? '#d7262b' : '#f2f2f2';
        const y = (i * size) / blocks;
        ctx.fillRect(0, y, curbWidth, size / blocks);
        ctx.fillRect(size - curbWidth, y, curbWidth, size / blocks);
    }
    // Curb shading
    ctx.fillStyle = 'rgba(0,0,0,0.18)';
    ctx.fillRect(curbWidth - 4, 0, 4, size);
    ctx.fillRect(size - curbWidth, 0, 4, size);

    // White edge lines
    ctx.fillStyle = '#e9e9e9';
    ctx.fillRect(curbWidth + 6, 0, 7, size);
    ctx.fillRect(size - curbWidth - 13, 0, 7, size);

    // Dashed centre line
    ctx.fillStyle = 'rgba(245,245,245,0.85)';
    ctx.fillRect(size / 2 - 4, 0, 8, size / 2);

    return toTexture(canvas);
}

export function createGrassTexture() {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#5f9e3a';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 14000, 1, 3, ['#4f8f2f', '#6aab43', '#578f33', '#74b54c', '#4a8529', '#66a33d']);
    // Blades
    for (let i = 0; i < 2500; i++) {
        const x = textureRandom() * size;
        const y = textureRandom() * size;
        ctx.strokeStyle = textureRandom() < 0.5 ? 'rgba(40,90,20,0.5)' : 'rgba(140,200,90,0.45)';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x + (textureRandom() - 0.5) * 3, y - 3 - textureRandom() * 4);
        ctx.stroke();
    }
    return toTexture(canvas);
}

// Lush, darker meadow with small flowers
export function createMeadowTexture() {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#3f7f2c';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 16000, 1, 3, ['#356f25', '#4a8d33', '#2f6421', '#58993b', '#3b7829']);
    for (let i = 0; i < 3500; i++) {
        const x = textureRandom() * size, y = textureRandom() * size;
        ctx.strokeStyle = textureRandom() < 0.5 ? 'rgba(25,60,15,0.55)' : 'rgba(120,180,80,0.4)';
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(x + (textureRandom() - 0.5) * 4, y - 4 - textureRandom() * 5);
        ctx.stroke();
    }
    const flowers = ['#ffffff', '#ffd23f', '#ff7bb0', '#b48cff'];
    for (let i = 0; i < 260; i++) {
        ctx.fillStyle = flowers[i % flowers.length];
        ctx.beginPath();
        ctx.arc(textureRandom() * size, textureRandom() * size, 1.4 + textureRandom() * 1.4, 0, Math.PI * 2);
        ctx.fill();
    }
    return toTexture(canvas);
}

// Sand / packed dirt with pebbles
export function createSandTexture() {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#c9ae7c';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 18000, 1, 2.5, ['#bfa270', '#d4bb8c', '#b39566', '#dcc79c', '#a88b5c']);
    for (let i = 0; i < 400; i++) {
        const x = textureRandom() * size, y = textureRandom() * size, r = 1 + textureRandom() * 3;
        ctx.fillStyle = ['#8f8478', '#a89a88', '#7a6e62'][i % 3];
        ctx.beginPath();
        ctx.ellipse(x, y, r * 1.3, r, textureRandom() * Math.PI, 0, Math.PI * 2);
        ctx.fill();
    }
    return toTexture(canvas);
}

// Grey rock with strata and cracks
export function createRockTexture() {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#7d7a74';
    ctx.fillRect(0, 0, size, size);
    for (let i = 0; i < 60; i++) {
        ctx.fillStyle = ['rgba(60,58,55,0.25)', 'rgba(150,146,138,0.25)', 'rgba(110,104,95,0.3)'][i % 3];
        ctx.beginPath();
        ctx.ellipse(textureRandom() * size, textureRandom() * size, 20 + textureRandom() * 60, 8 + textureRandom() * 20, textureRandom() * Math.PI, 0, Math.PI * 2);
        ctx.fill();
    }
    speckle(ctx, size, size, 12000, 1, 2.5, ['#6f6c66', '#8c8982', '#5f5c57', '#9a968e']);
    ctx.strokeStyle = 'rgba(40,38,35,0.6)';
    for (let i = 0; i < 45; i++) {
        let x = textureRandom() * size, y = textureRandom() * size;
        ctx.lineWidth = 1 + textureRandom() * 1.5;
        ctx.beginPath();
        ctx.moveTo(x, y);
        for (let s = 0; s < 6; s++) {
            x += (textureRandom() - 0.5) * 30;
            y += (textureRandom() - 0.3) * 22;
            ctx.lineTo(x, y);
        }
        ctx.stroke();
    }
    return toTexture(canvas);
}

// Side walls of the raised track: grass lip on top, earth and stones below.
export function createCliffTexture() {
    const width = 256, height = 256;
    const { canvas, ctx } = makeCanvas(width, height);
    const earth = ctx.createLinearGradient(0, 0, 0, height);
    earth.addColorStop(0, '#7a5a3c');
    earth.addColorStop(1, '#5c4330');
    ctx.fillStyle = earth;
    ctx.fillRect(0, 0, width, height);
    speckle(ctx, width, height, 2500, 1, 3, ['#6b4e34', '#86664a', '#584030', '#8f7357']);
    // Stones
    for (let i = 0; i < 40; i++) {
        const x = textureRandom() * width;
        const y = 40 + textureRandom() * (height - 40);
        const r = 4 + textureRandom() * 9;
        ctx.fillStyle = ['#8a8580', '#77726d', '#9a958f'][i % 3];
        ctx.beginPath();
        ctx.ellipse(x, y, r * 1.3, r, textureRandom() * Math.PI, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = 'rgba(0,0,0,0.25)';
        ctx.beginPath();
        ctx.ellipse(x + 1, y + 2, r * 1.2, r * 0.6, 0, 0, Math.PI);
        ctx.fill();
    }
    // Grass lip with a ragged edge
    ctx.fillStyle = '#5f9e3a';
    ctx.fillRect(0, 0, width, 22);
    for (let x = 0; x < width; x += 3) {
        const h = 22 + textureRandom() * 14;
        ctx.fillStyle = textureRandom() < 0.5 ? '#5f9e3a' : '#4f8f2f';
        ctx.fillRect(x, 0, 3, h);
    }
    return toTexture(canvas);
}

export function createConcreteTexture() {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#8d8d8a';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 4000, 1, 2, ['#858581', '#959592', '#7e7e7b', '#9b9b97']);
    ctx.strokeStyle = 'rgba(40,40,40,0.55)';
    ctx.lineWidth = 3;
    for (let i = 0; i <= 4; i++) {
        ctx.beginPath(); ctx.moveTo(0, i * size / 4); ctx.lineTo(size, i * size / 4); ctx.stroke();
    }
    for (let i = 0; i <= 2; i++) {
        ctx.beginPath(); ctx.moveTo(i * size / 2, 0); ctx.lineTo(i * size / 2, size); ctx.stroke();
    }
    return toTexture(canvas);
}

export function createItemBoxTexture() {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    const gradient = ctx.createLinearGradient(0, 0, size, size);
    gradient.addColorStop(0.0, '#ff4fd8');
    gradient.addColorStop(0.25, '#ffd23f');
    gradient.addColorStop(0.5, '#3fffa8');
    gradient.addColorStop(0.75, '#3fb8ff');
    gradient.addColorStop(1.0, '#a24fff');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);
    ctx.fillStyle = 'rgba(255,255,255,0.25)';
    ctx.fillRect(0, 0, size, size);
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 18;
    ctx.strokeRect(9, 9, size - 18, size - 18);
    ctx.font = 'bold 170px Poppins, Arial, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineWidth = 12;
    ctx.strokeStyle = 'rgba(60,20,90,0.8)';
    ctx.strokeText('?', size / 2, size / 2 + 10);
    ctx.fillStyle = '#ffffff';
    ctx.fillText('?', size / 2, size / 2 + 10);
    return toTexture(canvas, false);
}

export function createBannerTexture(text) {
    const width = 1024, height = 128;
    const { canvas, ctx } = makeCanvas(width, height);
    const squares = 32;
    const sq = width / squares;
    for (let i = 0; i < squares; i++) {
        for (let j = 0; j < 2; j++) {
            ctx.fillStyle = (i + j) % 2 === 0 ? '#111' : '#f5f5f5';
            ctx.fillRect(i * sq, j * (sq / 2) + (j === 0 ? 0 : height - sq), sq, sq / 2);
        }
    }
    ctx.fillStyle = '#16123a';
    ctx.fillRect(0, sq / 2, width, height - sq - sq / 2);
    ctx.font = '800 64px Poppins, Arial, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = '#ffffff';
    ctx.shadowColor = '#ff2fd0';
    ctx.shadowBlur = 18;
    ctx.fillText(text, width / 2, height / 2 - 4);
    return toTexture(canvas, false);
}

export function createHouseWallTexture() {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#e8d8b8';
    ctx.fillRect(0, 0, size, size);
    speckle(ctx, size, size, 1500, 1, 2, ['#ddcca9', '#f0e2c4', '#d6c49f']);
    // Windows
    const drawWindow = (x, y) => {
        ctx.fillStyle = '#5a3d27';
        ctx.fillRect(x - 4, y - 4, 58, 58);
        ctx.fillStyle = '#9fd0ef';
        ctx.fillRect(x, y, 50, 50);
        ctx.fillStyle = 'rgba(255,255,255,0.45)';
        ctx.fillRect(x + 4, y + 4, 14, 20);
        ctx.fillStyle = '#5a3d27';
        ctx.fillRect(x + 23, y, 4, 50);
        ctx.fillRect(x, y + 23, 50, 4);
    };
    drawWindow(40, 70);
    drawWindow(166, 70);
    // Base trim
    ctx.fillStyle = '#9c8b6c';
    ctx.fillRect(0, size - 22, size, 22);
    return toTexture(canvas, false);
}

// Soft round sprite for particles
export function createSoftParticleTexture() {
    const size = 64;
    const { canvas, ctx } = makeCanvas(size, size);
    const gradient = ctx.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
    gradient.addColorStop(0.0, 'rgba(255,255,255,1)');
    gradient.addColorStop(0.35, 'rgba(255,255,255,0.75)');
    gradient.addColorStop(1.0, 'rgba(255,255,255,0)');
    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, size, size);
    return toTexture(canvas, false);
}

// Rendered plaster walls (tileable), in a given base colour
export function createPlasterTexture(baseColor) {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = baseColor;
    ctx.fillRect(0, 0, size, size);
    for (let i = 0; i < 2600; i++) {
        ctx.fillStyle = textureRandom() < 0.5 ? 'rgba(0,0,0,0.05)' : 'rgba(255,255,255,0.07)';
        const s = 1 + textureRandom() * 3;
        ctx.fillRect(textureRandom() * size, textureRandom() * size, s, s);
    }
    // Faint weathering streaks
    for (let i = 0; i < 6; i++) {
        const x = textureRandom() * size;
        const gradient = ctx.createLinearGradient(0, 0, 0, size);
        gradient.addColorStop(0, 'rgba(60,50,40,0.06)');
        gradient.addColorStop(1, 'rgba(60,50,40,0)');
        ctx.fillStyle = gradient;
        ctx.fillRect(x, 0, 6 + textureRandom() * 12, size);
    }
    return toTexture(canvas);
}

// Clay roof tiles (greyscale-ish, tinted by the material colour)
export function createRoofTileTexture() {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#d9d2cc';
    ctx.fillRect(0, 0, size, size);
    const rows = 8, cols = 8;
    const rh = size / rows, cw = size / cols;
    for (let r = 0; r < rows; r++) {
        for (let c = -1; c <= cols; c++) {
            const x = c * cw + (r % 2) * cw / 2;
            const y = r * rh;
            const shade = 200 + Math.floor(textureRandom() * 40);
            ctx.fillStyle = `rgb(${shade},${shade - 8},${shade - 14})`;
            ctx.beginPath();
            ctx.moveTo(x, y);
            ctx.lineTo(x + cw, y);
            ctx.lineTo(x + cw, y + rh * 0.7);
            ctx.quadraticCurveTo(x + cw / 2, y + rh * 1.15, x, y + rh * 0.7);
            ctx.closePath();
            ctx.fill();
            ctx.strokeStyle = 'rgba(0,0,0,0.25)';
            ctx.lineWidth = 2;
            ctx.stroke();
        }
    }
    return toTexture(canvas);
}

// Rough stone for foundations and chimneys
export function createStoneTexture() {
    const size = 256;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#6f6a63';
    ctx.fillRect(0, 0, size, size);
    for (let row = 0; row < 8; row++) {
        let x = -textureRandom() * 30;
        while (x < size) {
            const w = 24 + textureRandom() * 30;
            const shade = 120 + Math.floor(textureRandom() * 50);
            ctx.fillStyle = `rgb(${shade},${shade - 4},${shade - 10})`;
            ctx.fillRect(x + 2, row * 32 + 2, w - 4, 28);
            x += w;
        }
    }
    return toTexture(canvas);
}

// Light leaks: soft warm blobs of light (tileable), drifted slowly across the screen edges
export function createLightLeakTexture() {
    const size = 512;
    const { canvas, ctx } = makeCanvas(size, size);
    ctx.fillStyle = '#000';
    ctx.fillRect(0, 0, size, size);
    ctx.globalCompositeOperation = 'lighter';
    const colors = ['255,150,60', '255,90,110', '255,200,110', '220,90,180', '255,120,40'];
    for (let i = 0; i < 9; i++) {
        const x = textureRandom() * size, y = textureRandom() * size, r = 90 + textureRandom() * 160;
        const color = colors[i % colors.length];
        // Drawn at the wrapped positions too, so the texture tiles seamlessly
        for (const ox of [-size, 0, size]) {
            for (const oy of [-size, 0, size]) {
                const gradient = ctx.createRadialGradient(x + ox, y + oy, 0, x + ox, y + oy, r);
                gradient.addColorStop(0, `rgba(${color},0.55)`);
                gradient.addColorStop(0.5, `rgba(${color},0.18)`);
                gradient.addColorStop(1, `rgba(${color},0)`);
                ctx.fillStyle = gradient;
                ctx.fillRect(x + ox - r, y + oy - r, r * 2, r * 2);
            }
        }
    }
    ctx.globalCompositeOperation = 'source-over';
    const texture = toTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    return texture;
}
