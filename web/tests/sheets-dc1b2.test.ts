// DC1b.2's page halves (P/DC1b-2-REPORT.md "The [Page] halves"; SCENARIOS-DC1b TK1, TK2, TK7, TK8, TK12, TK14, PK1, CT1, CT7): the
// track's, a line's, the playlist's and the crate's sheets draw what the server's entity offers (`GET /api/tracks/{source}/{id}`,
// `/api/playlists/{id}/lines/{at}`, `/api/playlists/{id}`, `/api/crates/{id}`), each entry only where it is sent. Pure parts as tables
// (lib/subjectSheet), the rest read from the page's sources.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const sheet = await import('../src/lib/subjectSheet.ts').catch(() => null);
const table = await import('../src/lib/menuTable.ts');

const action = (name: string, title: string, away = false, extra: Record<string, unknown> = {}) => ({ name, title, icon: 'x', group: 'feel', section: 'feel', method: 'POST', href: `/api/${name}`, away, ...extra });
const link = (name: string, title: string, href: string, away = true) => ({ name, title, icon: 'x', group: 'go', section: 'go', href, away });

// tr-423 from Drive for alice (TK2): its entity as the server sends it.
const tr423 = {
  actions: [
    action('play_next', 'Play next', true),
    action('add_to_queue', 'Add to queue', true),
    action('remove_from_list', 'Remove from Drive', true),
    action('favourite', 'Favourite', true),
    action('exclude_artist_everywhere', 'Exclude Glass Harbour everywhere', true, { fields: { name: 'Glass Harbour' } }),
    action('add_to_playlist', 'Add to playlist', true),
    action('download', 'Download…'),
    action('info', 'Info'),
  ],
  links: [
    link('go_record', 'Go to album', 'album:cratarr/al-42'),
    link('go_artist', 'Go to Glass Harbour', 'artist:cratarr/ar-7'),
    link('go_genre', 'Go to Electronic', 'crate:genre:Electronic'),
    link('share', 'Share', 'album:cratarr/al-42', false),
    link('web_search', 'Web search', 'https://duckduckgo.com/?q=Glass+Harbour+Tidewater'),
  ],
};

test('TK2: each entry of the one track sheet is drawn only where the entity sends it (SCENARIOS-DC1b TK2)', () => {
  assert.ok(sheet, "lib/subjectSheet.ts: a sheet's entries from its entity, pure");
  const { offered } = sheet!;
  const titles = (e: string) => offered(tr423 as never, e as never).map((x: { title: string }) => x.title);
  const rows: [string, string[]][] = [
    ['goAlbum', ['Go to album']],
    ['goArtist', ['Go to Glass Harbour']],
    // TK14: Go to <genre> from the entity's links, GEN's genre, never a raw file genre.
    ['goGenre', ['Go to Electronic']],
    ['favourite', ['Favourite']],
    ['excludeArtist', ['Exclude Glass Harbour everywhere']],
    ['removeFromList', ['Remove from Drive']],
    ['addToPlaylist', ['Add to playlist']],
    ['download', ['Download…']],
    ['share', ['Share']],
    ['info', ['Info']],
    ['webSearch', ['Web search']],
    // Not sent: not drawn (bob from Drive has no Remove; no Edit or Find a better copy for a viewer the server didn't offer them).
    ['edit', []],
    ['betterCopy', []],
    ['geniusSearch', []],
    ['soundsLike', []],
  ];
  for (const [e, want] of rows) assert.deepEqual(titles(e), want, e);
  // TK2's Never: the page decides no right of its own for Edit or Find a better copy.
  const tm = read('lib/TrackMenu.svelte');
  assert.doesNotMatch(tm, /me\.admin/, 'TrackMenu decides no administrator entry');
  assert.match(tm, /trackEntity\(/, 'it reads the track route');
  const api = read('lib/api.ts');
  assert.match(api, /export const trackEntity = \(source: string, id: string, place: TrackPlace\)/);
  assert.match(api, /`\/api\/tracks\/\$\{encodeURIComponent\(source\)\}\/\$\{encodeURIComponent\(id\)\}\?\$\{q\}`/);
  // A crate's sheet reads its entity whole (CrateEntity, its head's fields flattened in): the generated type, as the others.
  for (const t of ['SubjectEntity', 'TrackProperties', 'TrackShown', 'PlaylistProperties', 'CrateEntity']) assert.match(api, new RegExp(`import type \\{ ${t} \\} from './generated/${t}'`), `${t}: the generated type`);
});

test("TK2: a track sheet's place, as its opener says it (SCENARIOS-DC1b TK2)", () => {
  const { trackQuery } = sheet!;
  assert.equal(trackQuery({ from: 'playlist', in: 'pl-a1' }), 'from=playlist&in=pl-a1');
  assert.equal(trackQuery({ from: 'library' }), 'from=library');
  assert.equal(trackQuery({ from: 'crate', in: 'c19a' }), 'from=crate&in=c19a');
  // DOMAIN-CORE §14: the device's own music and another server's mode have no Cratarr answer: never asked.
  const { asksServer } = sheet!;
  for (const [source, asks] of [['cratarr', true], ['device', false], ['jf-1', false], ['bandcamp', false]] as const) assert.equal(asksServer(source, (s: string) => s === 'jf-1'), asks, source);
});

test('TK7: Adjust BPM goes from every sheet (SCENARIOS-DC1b TK7)', () => {
  assert.ok(!existsSync(new URL('lib/TempoStep.svelte', SRC)), 'TempoStep.svelte goes');
  for (const f of ['lib/TrackMenu.svelte', 'lib/SelectionMenu.svelte', 'lib/menuTable.ts']) {
    const text = read(f);
    assert.doesNotMatch(text, /Adjust BPM|adjustBpm|TempoStep/, f);
  }
  const used = Object.values(table.MENUS).flatMap((k) => k.cards.flatMap((c) => c.entries as readonly string[]));
  assert.ok(!used.includes('adjustBpm'));
});

test('TK8: every playlist row opens a sheet, a line with no track its line route (SCENARIOS-DC1b TK8)', () => {
  const api = read('lib/api.ts');
  // By the line's own id (DC1b.5's server: the place form answers "That line is gone."), never its place among the rows shown.
  assert.match(api, /export const lineEntity = \(id: string, entry: string\) =>/);
  assert.match(api, /`\/api\/playlists\/\$\{encodeURIComponent\(id\)\}\/lines\/\$\{encodeURIComponent\(entry\)\}`/);
  const pv = read('lib/PlaylistView.svelte');
  assert.doesNotMatch(pv, /if \(!ok \|\| \(onDevice && !isServerSource\(src\)\)\) return;/, "a row without a track no longer returns before its sheet");
  assert.match(pv, /line: \{ playlist: listId, entry: r\.entry_id \}/, "a line with no playable file opens by its line's own id");
  assert.doesNotMatch(pv, /lineAt/, 'no line is named by its place');
  const menu = read('lib/TrackMenu.svelte');
  assert.match(menu, /line\?: \{ playlist: string; entry: string \} \| null;/);
  assert.match(menu, /lineEntity\(a, b\)/);
});

test('TK12: away, a sheet draws the server-sent entries marked away, the page none of its own (SCENARIOS-DC1b TK12)', () => {
  const { awayOffered } = sheet!;
  const rows: [string, boolean][] = [
    ['goAlbum', true],
    ['goGenre', true],
    ['favourite', true],
    ['excludeArtist', true],
    ['removeFromList', true],
    ['addToPlaylist', true],
    ['webSearch', true],
    ['download', false],
    ['info', false],
    ['share', false],
    // Not sent at all: not offered away either.
    ['edit', false],
  ];
  for (const [e, away] of rows) assert.equal(awayOffered(tr423 as never, e as never), away, e);
  const mt = read('lib/menuTable.ts');
  assert.doesNotMatch(mt, /export const WORKS_AWAY\b/, "the page's own away set goes for the server's sheets");
  assert.match(read('lib/MenuTable.svelte'), /marks\?: \(e: EntryId\) => boolean/, 'a sheet drawn from its entity hands its away marks');
  assert.match(read('lib/TrackMenu.svelte'), /<MenuTable kind="track" \{entry\} marks=/);
});

test('PK1: no playlist sheet from a stand-in (SCENARIOS-DC1b PK1)', () => {
  const map = read('lib/InsightsMap.svelte');
  assert.doesNotMatch(map, /\?\? \{ id: name, name, count: point\?\.tracks \?\? 0, dead: 0 \}/, 'no stand-in item from a map point');
  const pm = read('lib/PlaylistMenu.svelte');
  assert.match(pm, /playlistEntity\(/, 'one playlist: the playlist route');
  assert.match(read('lib/api.ts'), /export const playlistEntity = \(id: string\) =>/);
  // Rename, Spoken as…, Repair…, Delete and Shared with other users only where the entity offers them.
  for (const name of ['rename', 'spoken_as', 'repair', 'delete', 'shared_with_users']) assert.match(pm, new RegExp(`sends\\('${name}'\\)`), name);
});

test("CT1: a genre crate's sheet is a crate's; its facts from the crate route (SCENARIOS-DC1b CT1)", () => {
  const cm = read('lib/CrateMenu.svelte');
  assert.match(cm, /crateEntity\(/, 'the crate route');
  assert.doesNotMatch(cm, /crateRows\(/, 'no rows?limit=1 ask for its facts');
  assert.ok(!('genre' in table.MENUS), "no menu kind of a genre's own");
  assert.match(read('lib/api.ts'), /export const crateEntity = \(id: string, record\?: string \| null\) =>/);
});

test('CT7: Remove from this record is offered by the entity, opened from a record (SCENARIOS-DC1b CT7)', () => {
  const cm = read('lib/CrateMenu.svelte');
  assert.match(cm, /crateEntity\(c, from\?\.album \?\? null\)/, "asked with the record whose chip opened it (?record=al-n)");
  assert.match(cm, /sends\('remove_from_record'\)/);
  assert.doesNotMatch(cm, /wordAdmin && from\?\.words\.includes/, "the page's own right goes");
});

test('TK1: a heart opens the one track sheet at its Feel step; HeartSheet goes (SCENARIOS-DC1b TK1)', () => {
  assert.ok(!existsSync(new URL('lib/HeartSheet.svelte', SRC)), 'HeartSheet.svelte goes');
  for (const f of ['lib/RowHeart.svelte', 'lib/MiniPlayer.svelte', 'lib/NowPlaying.svelte', 'lib/QueueSheet.svelte']) {
    const text = read(f);
    assert.doesNotMatch(text, /HeartSheet/, f);
    assert.match(text, /<TrackMenu\b[^>]*start="feel"/, `${f}: the heart's long-press opens the track sheet at Feel`);
  }
  const tm = read('lib/TrackMenu.svelte');
  assert.match(tm, /start\?: 'menu' \| 'lists' \| 'versions' \| 'feel'/);
  // "Exclude this track everywhere" is a switch in the one sheet, never a danger action.
  assert.doesNotMatch(tm, /label="Exclude this track everywhere" danger/);
  // The crate's Excludes in the Feel step only, never the menu step.
  assert.match(tm, /\{#if step === 'feel'\}[^]*?\{#each feelOuts as o/);
});
