// Graphics quality tiers. The game starts at the top and steps down whenever the
// measured framerate falls too low, so it stays playable (> 30 fps) on slower machines.
export const qualityLevels = [
    // roadReflections: screen-space reflections on the wet asphalt;
    // cloudDetail: noise octaves of the cloud layer;
    // pixelBudget: most pixels drawn per frame (millions), whatever the window size (a bigger window or fullscreen
    // is drawn at a lower pixel ratio and stretched to fit, so it costs no more than a mid-sized window)
    { name: 'ultra',   decor: 1.0,  reflection: 512, maxPixelRatio: 1.5,  pixelBudget: 1.4, shadows: true,  bloom: true,  roadReflections: true,  cloudDetail: 4 },
    { name: 'high',    decor: 0.65, reflection: 512, maxPixelRatio: 1.25, pixelBudget: 1.2, shadows: true,  bloom: true,  roadReflections: true,  cloudDetail: 4 },
    { name: 'medium',  decor: 0.4,  reflection: 256, maxPixelRatio: 1.0,  pixelBudget: 1.0, shadows: true,  bloom: true,  roadReflections: false, cloudDetail: 3 },
    { name: 'low',     decor: 0.22, reflection: 0,   maxPixelRatio: 0.85, pixelBudget: 0.8, shadows: false, bloom: true,  roadReflections: false, cloudDetail: 2 },
    { name: 'minimal', decor: 0.08, reflection: 0,   maxPixelRatio: 0.7,  pixelBudget: 0.6, shadows: false, bloom: false, roadReflections: false, cloudDetail: 2 },
];

export let qualityIndex = 0;
export function setQualityIndex(index) {
    qualityIndex = Math.max(0, Math.min(qualityLevels.length - 1, index));
}
export function currentQuality() {
    return qualityLevels[qualityIndex];
}
