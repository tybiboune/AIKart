// Adaptive difficulty: the opponents' skill follows the player's level, so races stay close.
//
// After each race, the player's pace is measured against the best opponent (distance covered in the same time),
// and turned into a rating on an absolute scale (the opponents' pace at the skill they had in that race).
// The target skill matches the player's typical rating, the median of the last races: one deliberately poor race
// (to get an easy one next) barely moves it. The skill then moves only part of the way, a capped step per race,
// so even a big gap between the player and the field closes progressively.
// - A win always raises the bar a little; a defeat never does.
// - The field only gets easier after 3 races in a row without a win.
// Kept between sessions in the browser.
const STORAGE_KEY = 'aikart.difficulty';
export const SKILL_MIN = 0.65, SKILL_MAX = 1.9;
const LOSSES_BEFORE_EASING = 3;
const HISTORY = 7;            // races remembered for the player's rating
const FOLLOW = 0.65;          // share of the gap to the target closed per race
const MAX_STEP_UP = 0.12, MAX_STEP_DOWN = 0.06;
const CHALLENGE = 1.015;      // the field's pace relative to the player's: a little faster, only a clean race wins

const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
// Opponents' race pace at a given skill (relative to skill 1), roughly: faster bends, a little faster straights
export function paceAtSkill(skill) { return 1 + (skill - 1) * 0.6; }
function skillForPace(pace) { return 1 + (pace - 1) / 0.6; }

const state = { skill: 1, losses: 0, ratings: [] };
try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY));
    if (saved && Number.isFinite(saved.skill)) {
        state.skill = clamp(saved.skill, SKILL_MIN, SKILL_MAX);
        state.losses = Math.max(0, saved.losses | 0);
        if (Array.isArray(saved.ratings)) state.ratings = saved.ratings.filter(Number.isFinite).slice(-HISTORY);
    }
} catch (error) { /* storage unavailable: start from the default level */ }

function save() {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch (error) { /* not kept */ }
}

/** Current opponents' skill (1 = normal) */
export function aiSkill() { return clamp(state.skill + challengeBonus, SKILL_MIN, SKILL_MAX + 0.3); }

// An extra challenge on top of the player's level (championship rounds get harder one after the other)
let challengeBonus = 0;
export function setChallengeBonus(bonus) { challengeBonus = bonus; }

// The player's typical level: median of the recent ratings (padded with the current field's pace while
// there are only a few, so the first races don't swing it)
function typicalRating() {
    const values = state.ratings.slice();
    while (values.length < 3) values.push(paceAtSkill(state.skill));
    values.sort((a, b) => a - b);
    const mid = values.length >> 1;
    return values.length % 2 ? values[mid] : (values[mid - 1] + values[mid]) / 2;
}

/**
 * After a finished race. rank: 1 = win; paceRatio: the player's distance divided by the best opponent's,
 * over the same race time (> 1: faster than the whole field).
 * Returns the change of skill (> 0 harder, < 0 easier).
 */
export function recordRaceResult(rank, paceRatio = 1) {
    const before = state.skill;
    state.ratings.push(paceAtSkill(aiSkill()) * clamp(paceRatio, 0.6, 1.5)); // (the field's real pace, bonus included)
    if (state.ratings.length > HISTORY) state.ratings.shift();

    const target = clamp(skillForPace(typicalRating() * CHALLENGE) - challengeBonus, SKILL_MIN, SKILL_MAX);
    let step = (target - state.skill) * FOLLOW;
    if (rank === 1) {
        state.losses = 0;
        step = Math.max(step, 0.04); // a win always raises the bar
    } else {
        state.losses++;
        step = state.losses >= LOSSES_BEFORE_EASING ? Math.min(step, -0.012) : 0;
    }
    state.skill = clamp(state.skill + clamp(step, -MAX_STEP_DOWN, MAX_STEP_UP), SKILL_MIN, SKILL_MAX);
    save();
    return state.skill - before;
}
