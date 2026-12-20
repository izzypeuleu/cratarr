// A stop lets its music go (the owner, 2026-12-11: "Dive deeper"; found as the Away rule stopped a desktop app's player and a resume
// 30 s later played the stopped track again, unreported, to an amp the house took as silent). The page's stop took the element's
// address away without loading it anew, so the element kept the track it held (MDN, "Stopping the download of media": "You must
// call load() after removing the attribute, because just removing the src attribute does not invoke the load algorithm"), and any
// play after (a Play On resume or toggle, a media key, the system's controls still offering the stopped track) played what was
// stopped while the page said nothing played. A stop now lets the element's track go and takes the track off the system's
// controls, and a play with nothing queued here plays nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const p = readFileSync(fileURLToPath(new URL('../src/lib/localPlayer.svelte.ts', import.meta.url)), 'utf8').replace(/\r\n/g, '\n');
const body = (head: string) => {
  const at = p.indexOf(head);
  assert.ok(at >= 0, `${head} is there`);
  return p.slice(at, p.indexOf('\n}\n', at));
};

test("a stop loads the element anew once its address is gone, so nothing of the track stays to play", () => {
  const empty = body('function empty() {');
  assert.match(empty, /audio\.removeAttribute\('src'\);\s*audio\.load\(\);/);
});

test("a stop takes the stopped track off the system's media controls", () => {
  const empty = body('function empty() {');
  assert.match(empty, /navigator\.mediaSession\.metadata = null/);
});

test('a play with nothing queued here plays nothing: a resume, a toggle, the media keys', () => {
  assert.match(body('function rampIn('), /if \(!audio \|\| local\.index < 0\) return;/, 'rampIn: the resume and the media session play');
  const toggle = body('export function togglePlay(');
  const handedEnd = toggle.indexOf("return hand('toggle'");
  assert.ok(handedEnd > 0);
  assert.match(toggle.slice(handedEnd), /if \(!audio \|\| local\.index < 0\) return;/, 'togglePlay, after a handed toggle (the app judges its own)');
  const resume = body('export function playOnCommand(').slice(body('export function playOnCommand(').indexOf("case 'resume':"));
  assert.match(resume, /case 'resume':\s*return resumeCommand\(\);/, "Play On's resume, by a helper of its own");
  assert.match(body('function resumeCommand('), /^function resumeCommand\(\): boolean \{\s*if \(local\.index < 0\) return false;/, "Play On's resume says it plays nothing");
});
