// Settings › Connections says each service's state as Health's own row does (SCENARIOS-HS01 HL.1's One state, T-HS01-10; lane E
// run 2: `GET /api/settings/connections/state` answers Health's word for 11 services, `failing: bool` gone). The page reads that
// route and shows each service's `state` word; its own failing rule (`mbFailing`, an error later than the last answer) goes.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const states = await import('../src/lib/connectionStates.ts').catch(() => null);

test("Connections: each service's word is the server's, the page works none out", () => {
  assert.ok(states, 'lib/connectionStates.ts: the route\'s answer read as words');
  const { stateWord, connectionLine, stateTone } = states!;
  const answer = {
    connections: [
      { name: 'musicbrainz', label: 'MusicBrainz', last_ok: 100, last_error: { at: 200, message: 'timed out' }, state: 'failing' },
      { name: 'discogs', label: 'Discogs', last_ok: null, last_error: { at: 50, message: '503' }, state: 'not answering' },
      { name: 'lastfm', label: 'Last.fm', last_ok: 300, last_error: { at: 200, message: 'old' }, state: null },
    ],
  };
  const rows: [string, string | null][] = [
    ['musicbrainz', 'failing'],
    ['discogs', 'not answering'],
    ['lastfm', null],
    ['acoustid', null],
  ];
  for (const [name, word] of rows) assert.equal(stateWord(answer, name), word, name);
  assert.equal(stateWord(null, 'musicbrainz'), null, 'not read yet: no word');
  // The word leads the row's own line, as Health's row says it; the rest of the line stays.
  assert.equal(connectionLine('failing', 'releases 4 of 10'), 'Failing · releases 4 of 10');
  assert.equal(connectionLine('not answering', null), 'Not answering');
  assert.equal(connectionLine(null, 'Reached today'), 'Reached today');
  // Failing and can't be reached are Health's Warning and above: the row's bad tone; not answering is Info.
  assert.equal(stateTone('failing'), 'bad');
  assert.equal(stateTone("can't be reached"), 'bad');
  assert.equal(stateTone('not answering'), null);
  assert.equal(stateTone(null), null);
});

test('Connections reads the route; its own mbFailing goes', () => {
  const api = read('lib/api.ts');
  assert.match(api, /export const getConnectionStates = \(\) => \w+<ConnectionStates>\('\/api\/settings\/connections\/state'\)/);
  const part = read('lib/settings/ConnectionsPart.svelte');
  assert.doesNotMatch(part, /mbFailing|last_error\.at > mb\.last_ok/, 'no failing rule of the page\'s own');
  assert.match(part, /getConnectionStates\(\)/);
  for (const name of ['musicbrainz', 'lastfm', 'discogs', 'acoustid', 'bandcamp', 'slskd'])
    assert.match(part, new RegExp(`stateWord\\(conn, '${name}'\\)`), `${name}'s row says its state`);
});
