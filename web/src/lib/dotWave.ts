// The playing dots' wave (0.19.9): its steps, and each dot's place in it at a beat. The beat itself is lib/dotBeat's.

/** A step's length: four steps a second, a wave of about a second. */
export const STEP_MS = 250;
/** The steps of one wave. */
export const LEVELS = 4;

/** Dot `i`'s height and brightness at beat `phase`: 0 low, 1 half, 2 high; each dot low, half, high, half, the next a step
 *  behind it. */
export const dotLevel = (phase: number, i: number) => {
  const k = (((phase - i) % LEVELS) + LEVELS) % LEVELS;
  return k === LEVELS - 1 ? 1 : k;
};
