// What a Want says (0.19.9 fix 15). The owner's report: a Want of a record only Discogs knows showed a red toast and a red "!"
// with "Not handed over to Lidarr: Lidarr does not know Quiet Lanes by Rowan Fell" while Soulseek searched for it; their ruling:
// its line says only "Soulseek searches for it", with no red mark. The server says it all: `line`, the words to show as given;
// `fetches`, something fetches it now; `hand_over_again`, wanted with nothing fetching it. The page never reads `fetched`'s
// words: the red mark, the toast and Try again come from `hand_over_again`, their words from `line`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const { cardStanding, notFetching, ON_ITS_WAY, standing, standingTone } = await import('../src/lib/requestState.ts');

const said = (t: number) => `at ${t}`;
const FETCHED = 'Not handed over to Lidarr: Lidarr does not know Quiet Lanes by Rowan Fell; Soulseek searches for it';
// The owner's case, as the server now answers it.
const quiet = { status: 'approved', at: 5, state: { state: 'wanted' } as never, fetched: FETCHED, fetches: true, line: 'Soulseek searches for it', hand_over_again: false };
// Nothing fetches it: Lidarr refused and Soulseek is off.
const none = { ...quiet, fetched: 'Not handed over to Lidarr: it answered 500', fetches: false, line: 'Not handed over to Lidarr: it answered 500', hand_over_again: true };

test("a Want Soulseek searches for says the server's line, with no red mark, no toast and no Try again", () => {
  assert.equal(standing(quiet, said), 'Soulseek searches for it');
  assert.equal(standingTone(quiet), null);
  assert.equal(notFetching(quiet), null, 'no toast, no "!"');
  assert.equal(cardStanding(quiet, said), ON_ITS_WAY, "a card says its standing, never the fetcher's words");
});

test('a Want nothing fetches is red, its toast and Try again in its line, read from the flag, never the words', () => {
  assert.equal(standing(none, said), 'Not handed over to Lidarr: it answered 500');
  assert.equal(standingTone(none), 'bad');
  assert.equal(notFetching(none), 'Not handed over to Lidarr: it answered 500');
  assert.equal(cardStanding(none, said), '', 'its card says nothing: the "!" and its sheet say it');
  // The flag alone, whatever words `fetched` holds.
  assert.equal(notFetching({ ...none, fetched: null }), none.line);
  assert.equal(standingTone({ ...quiet, fetched: 'Not handed over' }), null);
});

test("nothing handed yet: the line is empty and the row says it is on its way", () => {
  assert.equal(standing({ ...quiet, line: '', fetched: null }, said), ON_ITS_WAY);
});

test("no view reads `fetched`'s words", () => {
  const src = fileURLToPath(new URL('../src', import.meta.url));
  const files = (dir: string): string[] =>
    readdirSync(dir).flatMap((f) => {
      const p = join(dir, f);
      if (f === 'generated') return [];
      return statSync(p).isDirectory() ? files(p) : /\.(ts|svelte)$/.test(f) ? [p] : [];
    });
  const readers = files(src).filter((f) => /\bfetched(\?\.|\s*\?\?|\.startsWith)/.test(readFileSync(f, 'utf8')));
  assert.deepEqual(readers.map((f) => f.slice(src.length + 1).split('\\').join('/')), []);
});
