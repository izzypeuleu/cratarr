// A track's tap plays that track alone (decision 0033 at 45a6ab86d; SCENARIOS-HP HP11, HP12): in a list of tracks a tap plays
// the one track now and keeps the queue, as a track's Play now does; the list from that track on is a step of the track's
// menu, drawn only where the menu was opened from a list. The app's lists are these pages (its WebView).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const view = src('PlaylistView.svelte');
const menu = src('TrackMenu.svelte');
const spotify = src('SpotifyLibrary.svelte');

test('HP11: a row tap in a list plays its track alone, never the list from it', () => {
  const taps = [...view.matchAll(/onclick=\{\(\) => \(selecting[^}]*\}/g)].map((m) => m[0]).filter((t) => /play/i.test(t));
  assert.ok(taps.length >= 2, 'the two row taps (a list and a record)');
  for (const tap of taps) {
    assert.doesNotMatch(tap, /playFrom\(/, `a tap does not play the list: ${tap}`);
    assert.match(tap, /playAlone\(/, `a tap plays the track alone: ${tap}`);
  }
  const alone = view.slice(view.indexOf('function playAlone('), view.indexOf('function playAlone(') + 800);
  assert.ok(/playTracks\(\[[^\]]+\], 'now'/.test(alone), "the one track, as Play now: in right after the playing one, the queue kept");
});

test("HP11: Spotify's list of local copies plays the tapped one alone", () => {
  assert.ok(!/playPlaylistFrom\([^)]*here\.indexOf\(t\)\)/.test(spotify), 'not the list from it');
  assert.ok(/playTracks\(\[[^\]]+\], 'now'/.test(spotify), 'the one track, as Play now');
});

test('HP12: "Play from here" is a step of the menu, drawn only when opened from a list', () => {
  assert.ok(/startHere\s*=\s*null/.test(menu), 'a prop, none by default');
  assert.ok(/\.\.\.\(startHere \? \[\{[^}]*label: 'Play from here'/.test(menu), 'drawn only with a list');
  assert.ok(/startHere=\{trackMenu\.startHere \?\? null\}/.test(view), 'the list hands it to the menu');
  assert.ok(/startHere: \(\) => playFrom\(/.test(view), 'and it plays the list from that track');
});
