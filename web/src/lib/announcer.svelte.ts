// Announcements on the page's own player (the 0.9 announce channel, as the app's Announcer.kt; the owner, 2026-12-04): Home
// Assistant speaks through Cratarr's player (Command::Announce {url, id}), and the music ducks by the speech itself, as a radio
// does when the DJ talks. The clip is read from its address (`clipBytes`, the one place that knows where it comes from: Home
// Assistant's, allowed to Cratarr's origin by CORS; later Cratarr's own), decoded, and played in the page's own audio graph
// (lib/localPlayer's route), beside the music, whose gain follows the clip's loudness (lib/announceMixer, the app's Mixer one for
// one): down before the first word, held through the gaps between words, back up after the last. While nothing plays here, the
// clip plays alone after a short silence, so a speaker that slept wakes before the first syllable. Each announcement is reported
// (`announcing`, the player's report's `announce`): playing, then done once its last sample is heard, or failed with why. A
// second one while one plays waits its turn.
import type { Announcing } from './generated/Announcing';
import type { Timeline } from './generated/Timeline';
import { BLOCK_MS, RELEASE_MS, STUCK_AFTER_MS, WAKE_MS, duckEnvelope, loudnessOf, riseCurve } from './announceMixer';
import { announceDuck, announceRoute, duckLevel, musicPlaysHere, pageVolume } from './localPlayer.svelte';

/** The announcement this player plays or last played, as its report tells it. */
export const announcing = $state<{ now: Announcing | null }>({ now: null });
/** The last announcement state a report got to Cratarr (`id:state`, set by lib/playOnTarget): a finished one is told before the
 *  next starts, so neither hides the other between two reports. */
export const announceTold = { key: '' };
/** How long a finished announcement waits for its report before the next goes on regardless (Cratarr unreachable). */
const TOLD_WAIT_MS = 2000;

/** The clip's bytes, from its address: the one place that knows where a clip comes from (now Home Assistant's own address, which
 *  allows Cratarr's origin; later Cratarr's). Refused or not there: why, in a few words. */
export async function clipBytes(url: string): Promise<ArrayBuffer> {
  let res: Response;
  try {
    res = await fetch(url, { mode: 'cors', credentials: 'omit', cache: 'no-store' });
  } catch (e) {
    throw new Error(`the clip could not be fetched (${e instanceof Error ? e.message : String(e)})`);
  }
  if (!res.ok) throw new Error(`the clip could not be fetched (HTTP ${res.status})`);
  return res.arrayBuffer();
}

/** An announcement asked for: its clip, its id, and its timeline from when the command came. */
type Ask = { url: string; id: string; received: number; line: Timeline };
const waiting: Ask[] = [];
let busy = false;

/** Speak the clip at `url` (Command::Announce): after any still playing (it waits its turn). */
export function announce(url: string, id: string) {
  waiting.push({ url, id, received: performance.now(), line: { gave_up: false } });
  void next();
}

/** The music's duck now (1: none), for the tests. */
export const duckNow = () => duckLevel();

const since = (a: Ask) => Math.round(performance.now() - a.received);
function tell(a: Ask, state: Announcing['state'], error?: string) {
  announcing.now = { id: a.id, state, ...(error ? { error } : {}), timeline: { ...a.line } };
}

async function next() {
  if (busy) return;
  const a = waiting.shift();
  if (!a) return;
  busy = true;
  try {
    await speak(a);
  } catch (e) {
    a.line.done_ms = since(a);
    tell(a, 'failed', e instanceof Error ? e.message : String(e));
  }
  // Its end told before the next one starts (playing would otherwise replace it before a report carried it).
  const key = `${a.id}:${announcing.now?.state}`;
  const until = performance.now() + TOLD_WAIT_MS;
  while (waiting.length && announceTold.key !== key && performance.now() < until) await new Promise((go) => setTimeout(go, 50));
  busy = false;
  void next();
}

/** A context of the announcer's own, for a clip played alone where the page has no route running (nothing played yet). */
let own: AudioContext | null = null;
async function alone(): Promise<AudioContext> {
  own ??= new AudioContext();
  if (own.state !== 'running') await Promise.race([own.resume(), new Promise((go) => setTimeout(go, 1000))]);
  if (own.state !== 'running') throw new Error('the browser lets the page make no sound until it is touched');
  return own;
}

/** Until `ctx` has played to `at` (its own time, so a context held still is not taken as heard), or past `deadline` (ms). */
async function reached(ctx: AudioContext, at: number, deadline: number): Promise<boolean> {
  for (;;) {
    if (ctx.currentTime >= at) return true;
    if (performance.now() > deadline) return false;
    await new Promise((go) => setTimeout(go, Math.min(100, Math.max(10, (at - ctx.currentTime) * 1000))));
  }
}

async function speak(a: Ask) {
  // Read first: a clip that can't be read fails before anything is ducked.
  const bytes = await clipBytes(a.url);
  const withMusic = musicPlaysHere();
  const route = withMusic ? await announceRoute() : null;
  const ctx = route?.ctx ?? (await alone());
  let clip: AudioBuffer;
  try {
    clip = await ctx.decodeAudioData(bytes);
  } catch {
    throw new Error('the clip could not be read');
  }
  a.line.clip_ms = Math.round(clip.duration * 1000);
  const src = ctx.createBufferSource();
  src.buffer = clip;
  const volume = ctx.createGain();
  volume.gain.value = pageVolume.level / 100;
  src.connect(volume).connect(ctx.destination);
  // Mixed in as the music plays; alone, after a short silence so a speaker that slept wakes first.
  const lead = route ? 0.05 : withMusic ? 0.05 : WAKE_MS / 1000;
  const t0 = ctx.currentTime + lead;
  const channels = Array.from({ length: clip.numberOfChannels }, (_, c) => clip.getChannelData(c));
  const { loudness, blockFrames } = loudnessOf(channels, clip.sampleRate);
  const env = route ? duckEnvelope(loudness, blockFrames, clip.length, clip.sampleRate) : null;
  if (route && env) {
    const g = route.duck.gain;
    g.cancelScheduledValues(t0);
    g.setValueAtTime(g.value, ctx.currentTime);
    g.setValueAtTime(1, t0);
    g.setValueCurveAtTime(Float32Array.of(1, ...env.gains), t0, (env.gains.length * BLOCK_MS) / 1000);
  }
  src.start(t0);
  const lengthS = Math.max(clip.duration, env ? env.endMs / 1000 : 0);
  // Its last sample heard: the output's own latency after it.
  const latency = (ctx as AudioContext & { outputLatency?: number }).outputLatency || ctx.baseLatency || 0;
  const deadline = performance.now() + (lead + lengthS) * 1000 + STUCK_AFTER_MS;
  await reached(ctx, t0, deadline);
  a.line.started_ms = since(a);
  // Beside music with no route to follow its speech: the page's coarse duck, as the app's clip played alone beside music.
  const coarse = withMusic && !route;
  if (coarse) {
    announceDuck(true);
    a.line.ducked_ms = a.line.started_ms;
  }
  tell(a, 'playing');
  const out = await reached(ctx, t0 + lengthS + latency, deadline);
  if (coarse) {
    announceDuck(false);
    a.line.released_ms = since(a);
  }
  if (env) {
    const at = a.line.started_ms;
    if (env.ducked !== null) a.line.ducked_ms = at + env.ducked;
    if (env.speechEnd !== null) a.line.speech_end_ms = at + env.speechEnd;
    if (env.released !== null) a.line.released_ms = at + env.released;
  }
  if (!out) {
    // Not out long after its length (the context held still): given up, the music rising at the release's pace.
    try {
      src.stop();
    } catch {
      /* not started */
    }
    if (route) {
      const g = route.duck.gain;
      const now = ctx.currentTime;
      const from = g.value;
      g.cancelScheduledValues(now);
      const rise = riseCurve(from, ctx.sampleRate);
      g.setValueCurveAtTime(Float32Array.of(from, ...rise), now, Math.max((rise.length * BLOCK_MS) / 1000, RELEASE_MS / 1000 / 50));
    }
    a.line.gave_up = true;
    a.line.done_ms = since(a);
    tell(a, 'failed', 'the clip stopped before its end');
    return;
  }
  a.line.done_ms = since(a);
  tell(a, 'done');
}
