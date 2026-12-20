// The playing dots' one beat (0.19.9): a step four times a second for every dot on the page, never an animation drawn frame
// by frame (their `infinite` CSS animation kept Chromium's compositor drawing every frame: the desktop app's GPU process at
// ~117% of a core wherever a playing card showed). The clock runs only while moving dots are mounted, and steps nothing
// while the page is hidden or motion is off (lib/motion), so nothing redraws then.
import { reducedMotion } from './motion';
import { LEVELS, STEP_MS } from './dotWave';

/** The beat every moving dot reads. */
export const beat = $state({ phase: 0 });

let joined = 0;
let timer: ReturnType<typeof setInterval> | undefined;

/** A moving dots' share of the beat, from its mounting; what it returns gives it back (the last one stops the clock). */
export function joinBeat(): () => void {
  if (joined++ === 0) {
    timer = setInterval(() => {
      if (!document.hidden && !reducedMotion()) beat.phase = (beat.phase + 1) % LEVELS;
    }, STEP_MS);
  }
  return () => {
    if (--joined === 0) clearInterval(timer);
  };
}
