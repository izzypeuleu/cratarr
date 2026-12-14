// Health › Activity (RN item 6): every job Cratarr runs or that waits, from the server's runner, a row each: what it does now and
// to what, how far, what it waits for and until when, and whose. Its words are the jobs' one table (shared/states.json, the server's
// `runner::words`; tests/health-activity.test.ts holds the two equal), a time said by the page's `when()`. Pure.

import type { ActivityJob } from './generated/ActivityJob';
/** A job as `/api/activity` and the live channel's `activity` give it: the runner's own row. */
export type { ActivityJob };

/** The jobs' words by their key (shared/states.json's `words`). */
export const WORDS = {
  waits_for_room: 'Waits for room · {used} of {room} GB',
  waits_for_space: 'Waits for space · {free} GB free',
  waits_for_release: 'Waits for its release · {day}',
  not_found_yet: 'Not found yet · again in {in}',
  stuck: 'Stuck: {why} · tried again at {at}',
  paused_until: 'Paused until {until}',
  paused_for: 'Paused for {source} until {until}',
  percent: '{percent}%',
  waits_to_be_checked: 'Waits to be checked',
  checked: '{done} of {of} checked',
  files: '{done} of {of} files',
  count: '{done} of {of}',
  waits_for_turn: 'Waits for its turn to {what}',
  waits_for_memory: 'Waits for memory',
  resting: 'Resting',
  background_off: 'Background reading is paused',
  asked_for: 'asked for',
  catching_up: 'catching up',
  again_at: 'Tried again at {at}',
  owed: 'Lidarr is told again at {at}',
  due_at: 'Due at {at}',
  last_looked: 'Last looked at {at}',
  waits_for_pace: 'Waits for its pace',
  waits_for_requests: 'Waits for requests',
  waits_until: '{what} until {until}',
} as const;

/** A word, its parts filled. */
export const say = (key: keyof typeof WORDS, parts: Record<string, string> = {}) => WORDS[key].replace(/\{(\w+)\}/g, (m, k: string) => parts[k] ?? m);

const number = (n: number) => n.toLocaleString('en-US');

/** How far it is ("1,204 of 3,580", "4 of 9 files"), where it counts. */
export function farOf(j: ActivityJob): string | null {
  if (j.done == null || j.of == null) return null;
  return say(j.unit === 'files' ? 'files' : 'count', { done: number(j.done), of: number(j.of) });
}

/** What it waits for and until when ("Discogs · Paused until 14:05" says only the time; a hold its own words first). */
export function waitsOf(j: ActivityJob, when: (s: number) => string): string | null {
  if (!j.waits) return null;
  const until = j.waits.until ? when(j.waits.until) : '';
  // A hold of its own with a time, said as one (SCENARIOS-AN1 AN1.6, the runner's `waits_until`): "Waits for its pace until 14:05".
  if (j.waits.what && until && !j.waits.source) return say('waits_until', { what: j.waits.what, until });
  // A job on a held service's turn names the service (RN2.4): "Paused for MusicBrainz until 14:05".
  const paused = until ? (j.waits.source ? say('paused_for', { source: j.waits.source, until }) : say('paused_until', { until })) : '';
  const parts = [j.waits.what, paused].filter(Boolean);
  return parts.length ? parts.join(' · ') : null;
}

/** What waits for a time (SCENARIOS-RN2 RN2.3), as `Row::words`: a schedule between its rounds, waiting for nothing else, when it is
 *  due ("Due at 14:05"); a poll, when it last looked. Only a time the runner sent. */
export function timeOf(j: ActivityJob, when: (s: number) => string): string | null {
  const due = j.state === 'scheduled' && !j.waits && j.at != null ? say('due_at', { at: when(j.at) }) : null;
  const last = j.last != null ? say('last_looked', { at: when(j.last) }) : null;
  return [due, last].filter(Boolean).join(' · ') || null;
}

/** Its whole line, as the server's `Row::words` says it: what, to what, how far, what it waits for, when it is due. */
export function lineOf(j: ActivityJob, when: (s: number) => string): string {
  return [j.what, j.detail, farOf(j), waitsOf(j, when), timeOf(j, when)].filter(Boolean).join(' · ');
}

/** Its row on Health (lib/settings/Item): its work as the name; to what, what it waits for and whose as the line; how far as the
 *  value and the bar. */
export function activityItem(j: ActivityJob, when: (s: number) => string) {
  const whose = j.whose ? `${j.whose}'s` : null;
  return {
    key: j.id,
    name: j.what,
    line: [j.detail, waitsOf(j, when), timeOf(j, when), whose].filter(Boolean).join(' · ') || null,
    value: farOf(j),
    progress: j.done != null && j.of ? j.done / j.of : null,
    waiting: !!j.waits,
  };
}

/** The list after a patch: a job told again replaces itself, one that ended leaves. */
export function patched(jobs: ActivityJob[], j: ActivityJob): ActivityJob[] {
  if (j.finished != null || ['done', 'failed', 'cancelled'].includes(j.state)) return jobs.filter((x) => x.id !== j.id);
  const at = jobs.findIndex((x) => x.id === j.id);
  return at < 0 ? [...jobs, j] : jobs.map((x, i) => (i === at ? j : x));
}
