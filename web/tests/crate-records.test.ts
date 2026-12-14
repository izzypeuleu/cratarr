// A crate as records (lib/crateRecords; the owner, 2026-10-30): its tracks grouped by album in the crate's order, the
// album orders, the crates that start as records, and what a record holds of its album.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { crateViewOf, holdsLine, orderRecords, ownOrderOf, ranksAlike, recordCell, recordOrderOf, recordOrders, recordsOf, tracksForRecords } = await import('../src/lib/crateRecords.ts');

const row = (album_id: string | undefined, album: string, artist: string, year?: number, added?: number) => ({ album_id, album, artist, year, added });
const rows = [
  row('b', 'Blue', 'Miles', 1959, 10),
  row('a', 'Alpha', 'Zed', 2001, 30),
  row('b', 'Blue', 'Miles', 1959, 12),
  row(undefined, 'Loose One', 'Ann'),
  row(undefined, 'loose one', 'ANN'),
].map((r, i) => ({ r, i }));

test('grouped by album in the order the first of each comes, a row without an id by its name and artist', () => {
  const recs = recordsOf(rows);
  assert.deepEqual(recs.map((r) => [r.title, r.at]), [['Blue', [0, 2]], ['Alpha', [1]], ['Loose One', [3, 4]]]);
  assert.equal(recs[0].added, 12, 'a record was added when its newest track was');
});

test('the album orders, equals in the crate order; the crate order turned round', () => {
  const recs = recordsOf(rows);
  assert.deepEqual(orderRecords(recs, 'own', false).map((r) => r.title), ['Blue', 'Alpha', 'Loose One']);
  assert.deepEqual(orderRecords(recs, 'own', true).map((r) => r.title), ['Loose One', 'Alpha', 'Blue']);
  assert.deepEqual(orderRecords(recs, 'bestMatch', false).map((r) => r.title), ['Blue', 'Alpha', 'Loose One'], 'Best match: as the server ordered the tracks');
  assert.deepEqual(orderRecords(recs, 'artist', false).map((r) => r.artist), ['Ann', 'Miles', 'Zed']);
  assert.deepEqual(orderRecords(recs, 'year', false).map((r) => r.title), ['Loose One', 'Blue', 'Alpha'], 'no year first');
  assert.deepEqual(orderRecords(recs, 'added', true).map((r) => r.title), ['Alpha', 'Blue', 'Loose One']);
});

test("Home's album crates start as records, the rest as tracks, a choice kept per crate", () => {
  assert.equal(crateViewOf('home:new', {}), 'records');
  assert.equal(crateViewOf('home:graves', {}), 'records');
  assert.equal(crateViewOf('like:week', {}), 'tracks');
  assert.equal(crateViewOf('c1', {}), 'tracks');
  assert.equal(crateViewOf('home:new', { 'home:new': 'tracks' }), 'tracks');
  assert.equal(crateViewOf('c1', { c1: 'records' }), 'records');
});

test('what a record holds of its album', () => {
  assert.equal(holdsLine(3, 10), '3 of 10 tracks');
  assert.equal(holdsLine(1, 1), '1 of 1 track');
  assert.equal(holdsLine(3, null), '3 tracks');
  assert.equal(holdsLine(1, undefined), '1 track');
  assert.equal(holdsLine(4, 2), '4 tracks', "an album's count below the crate's: not trusted");
});

test("a record's album total as its rows say it (album_tracks), else not said", () => {
  const recs = recordsOf([{ r: { album_id: 'x', album: 'X', artist: 'Y', album_tracks: 10 }, i: 0 }, { r: { album_id: 'z', album: 'Z', artist: 'Y' }, i: 1 }]);
  assert.equal(recs[0].of, 10);
  assert.equal(recs[1].of, null);
  assert.equal(holdsLine(3, recs[0].of), '3 of 10 tracks');
});

test('as a table: ordered by how many of its tracks the crate holds and by their length; its cells', () => {
  const timed = [
    { r: { ...row('b', 'Blue', 'Miles', 1959, 10), duration_secs: 300 }, i: 0 },
    { r: { ...row('a', 'Alpha', 'Zed', 2001, 30), duration_secs: 900 }, i: 1 },
    { r: { ...row('b', 'Blue', 'Miles', 1959, 12), duration_secs: 200 }, i: 2 },
  ];
  const recs = recordsOf(timed);
  assert.deepEqual(orderRecords(recs, 'tracks', true).map((r) => r.title), ['Blue', 'Alpha'], 'most tracks first');
  assert.deepEqual(orderRecords(recs, 'length', true).map((r) => r.title), ['Alpha', 'Blue'], 'longest first');
  const blue = recs[0];
  assert.equal(blue.secs, 500);
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  const day = (t: number) => `day ${t}`;
  assert.equal(recordCell(blue, 'tracks', 10, clock, day), '2/10');
  assert.equal(recordCell(blue, 'tracks', null, clock, day), '2', 'the album\'s own count not known');
  assert.equal(recordCell(blue, 'length', null, clock, day), '8:20');
  assert.equal(recordCell(blue, 'year', null, clock, day), '1959');
  assert.equal(recordCell(blue, 'added', null, clock, day), 'day 12');
  assert.equal(recordCell(blue, 'rating', null, clock, day), '', 'a column a record has no value for');
});

test('every crate opens on Best match; its own order is named by what it is, and only where it has one (decision 0094)', () => {
  assert.equal(ownOrderOf('home:new'), 'As on Home');
  for (const id of ['7', 'genre:jazz', 'home:graves', 'like:now', null]) assert.equal(ownOrderOf(id), null, String(id));
  assert.deepEqual(recordOrders('7').map((f) => f.label).slice(0, 2), ['Best match', 'Artist'], 'no "Crate order"');
  assert.deepEqual(recordOrders('home:new').map((f) => f.label).slice(0, 2), ['Best match', 'As on Home']);
  assert.deepEqual(recordOrderOf('7', { key: 'own', down: true }), { key: 'bestMatch', down: false }, 'its own where it has none: Best match');
  assert.deepEqual(recordOrderOf('home:new', { key: 'own', down: true }), { key: 'own', down: true });
  assert.equal(tracksForRecords('year'), 'bestMatch', 'records by a field: their tracks in Best match, equals so');
  assert.equal(tracksForRecords('own'), 'own');
});

test('a crate with a Sounds like opens on Most alike, its records and its tracks; without one, Best match', () => {
  const like = { axis: 'like', not: false, value: { kind: 'like', of: ['ar-b'], count: 1000, min: 60 } } as const;
  const jazz = { axis: 'genre', not: false, value: { kind: 'any_of', values: ['Jazz'] } } as const;
  assert.equal(ranksAlike('7', [jazz, like]), true);
  assert.equal(ranksAlike('7', [jazz]), false);
  assert.equal(ranksAlike('7', [{ ...like, enabled: false }]), false, 'switched off, it ranks nothing');
  assert.equal(ranksAlike('7', [{ ...like, not: true }]), false, 'left out, neither');
  assert.equal(ranksAlike('like:tr-1@10'), true, 'a Sounds like crate by its id');
  assert.equal(recordOrders('7', true)[0].label, 'Most alike');
  assert.equal(recordOrders('7')[0].label, 'Best match');
  assert.equal(recordOrders('like:tr-1@10')[0].label, 'Most alike');
  assert.deepEqual(recordOrders('like:tr-1@10').map((f) => f.label).slice(0, 2), ['Most alike', 'Artist'], 'Most alike its one order, no "Closest first"');
  assert.deepEqual(recordOrderOf('like:tr-1@10', { key: 'own', down: true }), { key: 'bestMatch', down: false }, 'a kept own order falls back to it');
});

// 0.18.5 (the owner 2026-12-02: "Server groups records"): the server groups and orders a crate's records; the page asks Best match
// and its own as the tracks' order, a field by its name, and counts the records its rows hold.
test("the records order the server is asked for, and its records made by the sizes it says", async () => {
  const { recordsAsked, recordsBySize } = await import('../src/lib/crateRecords.ts');
  assert.deepEqual((['bestMatch', 'own', 'artist', 'title', 'year', 'added', 'tracks', 'length'] as const).map(recordsAsked), ['crate', 'crate', 'artist', 'title', 'year', 'added', 'tracks', 'length']);
  const row = (album_id: string | undefined, album: string, artist: string) => ({ album_id, album, artist });
  // Two records as the server grouped them, the second's two rows spelled apart (the page's own key would split them).
  const rows = [row('al-1', 'Origins', 'Skalpel'), row(undefined, 'Café', 'José'), row(undefined, 'Café (Remastered)', 'José'), row('al-2', 'Macro', 'Brijean')].map((r, i) => ({ r: { ...r, duration_secs: 60 }, i }));
  const recs = recordsBySize(rows, [1, 2, 1]);
  assert.deepEqual(recs.map((r) => [r.title, r.at, r.secs]), [['Origins', [0], 60], ['Café', [1, 2], 120], ['Macro', [3], 60]]);
  // Keyed by place too: two records the server keeps apart are two, whatever the page's key makes of their names.
  const twins = [row(undefined, 'Șase', 'Ana'), row(undefined, 'Şase', 'Ana')].map((r, i) => ({ r, i }));
  const two = recordsBySize(twins, [1, 1]);
  assert.equal(new Set(two.map((r) => r.key)).size, 2);
  // The page's search keeps some rows: a record its rows, one with none not shown.
  assert.deepEqual(recordsBySize([rows[0], rows[2]], [1, 2, 1]).map((r) => r.at), [[0], [2]]);
  assert.deepEqual(recordsBySize([], []), []);
});
