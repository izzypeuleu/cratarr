// One offline mode, everywhere (0.18.12, from the offline check of 2026-12-07): every Notice in the page's components has its line out
// of reach (`away`: its page's "… needs Cratarr.", or '' for a part whose page says it), but those named here, each with why: a
// sheet's or a menu's keeps its Notice (lib/noticeAway's own rule), a tombstone or a finding is no failure, and another server's reach
// is not Cratarr's. A new Notice without `away` fails here until it has one or a why. The Library's own failure is a Notice too.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';

const root = new URL('../src/', import.meta.url);
const files = (readdirSync(root, { recursive: true }) as string[]).filter((f) => f.endsWith('.svelte')).map((f) => f.replace(/\\/g, '/'));
const src = (f: string) => readFileSync(new URL(f, root), 'utf8').replace(/\r\n/g, '\n');

/** The Notices without `away` that keep their Notice out of reach: file, a piece of the tag, why. */
const KEEPS: [file: string, piece: string, why: string][] = [
  ['lib/sheet/Record.svelte', 'rec.shown?.gone', 'a tombstone, not a failure'],
  ['lib/sheet/Record.svelte', 'rec.shown?.error', "a record's sheet: keeps its Notice (noticeAway)"],
  ['lib/RecordReferences.svelte', 'text={failed}', "a part of the record's sheet, which keeps its Notice"],
  ['lib/TrackMenu.svelte', 'versionsError', 'a menu: keeps its Notice'],
  ['lib/TrackMenu.svelte', 'detailsFailed', 'a menu: keeps its Notice'],
  ['lib/QueuesSheet.svelte', 'queues.error', 'a sheet: keeps its Notice'],
  ['lib/PlaylistView.svelte', 'artistShown.gone', 'a tombstone, not a failure'],
  ['lib/PlaylistView.svelte', 'labelShown.shown.gone', 'a tombstone, not a failure'],
  ['lib/HealthPanel.svelte', 'f.detail', "a check's finding, not a failure"],
  ['lib/SettingsPanel.svelte', 'tone="warn"', 'a warning (the settings file), not a failure'],
  ['Playlists.svelte', 'fromServer.error', "another server's reach (decision 0098), not Cratarr's"],
  ['Home.svelte', 'serverFailed[which]', "another server's reach (decision 0098), not Cratarr's"],
  ['Home.svelte', 'failedOf(part)', 'drawn only while reached (`!away()`); out of reach Home says "The rest of Home needs Cratarr."'],
];

test('every Notice has its line out of reach, or a why here', () => {
  const missing: string[] = [];
  const used = new Set<number>();
  for (const f of files) {
    for (const n of src(f).match(/<Notice\b[\s\S]*?\/>/g) ?? []) {
      if (/\baway=/.test(n)) continue;
      const k = KEEPS.findIndex(([file, piece]) => file === f && n.includes(piece));
      if (k >= 0) used.add(k);
      else missing.push(`${f}: ${n}`);
    }
  }
  assert.deepEqual(missing, [], 'a Notice with no line out of reach');
  assert.deepEqual(KEEPS.filter((_, i) => !used.has(i)).map(([f, p]) => `${f}: ${p}`), [], 'a why for a Notice no longer there');
});

test("the Library's failure, the device answering nothing either: its one line out of reach, Try again while reached", () => {
  const lib = src('Library.svelte');
  assert.doesNotMatch(lib, /<p class="error" role="alert">\{error\}<\/p>/);
  assert.match(lib, /<Notice text=\{error\} onretry=\{\(\) => load\(true\)\} away="The Library needs Cratarr\." \/>/);
});
