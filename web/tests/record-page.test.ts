// A record not had (C54, W9; lib/recordNotHad): its page from the catalogue, nothing of a copy's. Want is in its header, or
// Requested while its request is open; its Bandcamp preview plays from there (OQ14); one had through another record says so
// with no Want; a retired one says until when it was in Music (OQ16).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { albumRowSub, emptyLine, emptyPlace, keptRows, listCount, lookAgainAfter } = await import('../src/lib/recordPage.ts');
const { when } = await import('../src/lib/settings/when.ts');
const { MENUS } = await import('../src/lib/menuTable.ts');

const wanted = (state: string) => ({ state: { state } as never });

test('its rows play nothing and say no missing file; a copy short of a file still says so', () => {
  assert.equal(albumRowSub({ missing: true, artist: 'A' }, true, { artist: 'A' }), undefined);
  assert.equal(albumRowSub({ missing: true, artist: 'B' }, true, { artist: 'A' }), 'B');
  assert.equal(albumRowSub({ missing: true, artist: 'A' }, false, { artist: 'A' }), 'Missing file');
  assert.equal(albumRowSub({ missing: false, artist: 'B' }, false, { artist: 'A' }), 'B');
});

test("a row names its artists only where they, by id, are others than the record's (the owner, 2026-12-20: \"Compare by artist\")", () => {
  // "My East Is Your West" (0.19.8): every row said "Sarathy Korwar & Upaj Collective" under a record credited "Sarathy Korwar
  // And Upaj Collective", the two texts compared. The same artists, in any order or spelling: nothing.
  const record = { artist: 'Sarathy Korwar And Upaj Collective', artists: [{ name: 'Sarathy Korwar', id: 'ar-1' }, { name: 'Upaj Collective', id: 'ar-2' }] };
  const both = [{ id: 'ar-2', name: 'Upaj Collective' }, { id: 'ar-1', name: 'Sarathy Korwar' }];
  assert.equal(albumRowSub({ artist: 'Sarathy Korwar & Upaj Collective', artists: both }, false, record), undefined);
  assert.equal(albumRowSub({ artist: 'Sarathy Korwar & Guest', artists: [{ id: 'ar-1', name: 'Sarathy Korwar' }, { id: 'ar-3', name: 'Guest' }] }, false, record), 'Sarathy Korwar & Guest');
  assert.equal(albumRowSub({ artist: 'Sarathy Korwar', artists: [{ id: 'ar-1', name: 'Sarathy Korwar' }] }, false, record), 'Sarathy Korwar', 'one of the two');
  // No ids on the row or the record: the texts compared, as before.
  assert.equal(albumRowSub({ artist: 'Sarathy Korwar & Upaj Collective' }, false, record), 'Sarathy Korwar & Upaj Collective');
  assert.equal(albumRowSub({ artist: 'A', artists: [{ id: 'ar-9', name: 'A' }] }, false, { artist: 'A' }), undefined);
  const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.ok(view.includes('sub={albumRowSub(r, notHad, albumHead)}'), "the record's page gives it the record's credit");
});

// F1.12 (the owner's F1, preview 1: "Answered" opened with "No tracks yet"): the page says why a record not had has no
// tracks, from the server's `no_list`, in the same `.empty` paragraph; and keeps asking while the server reads its list.
type Said = 'off' | 'held' | 'unanswered' | 'none';
type Src = 'musicbrainz' | 'discogs' | 'bandcamp';
const of = (source: Src, said: Said, until?: number) => (until === undefined ? { source, said } : { source, said, until });
const notHad = (...no_list: ReturnType<typeof of>[]) => ({ not_had: true, no_list });
const T = Date.UTC(2026, 10, 18, 21, 30) / 1000;
const at = (t: number) => `at ${t}`;

// F6.1 (the owner's F6, preview 1: no loader while a record not had's list was read; F1.12's first bullet as the owner amended
// it): while the server reads it, the track list's place is the standard loader naming the source it reads now, never a line;
// rows replace it; F1's reason once the read ends with none; once rows show, never the loader again for that record.
test("while the server reads a record not had's list, its track list's place is the standard loader naming the source, never a line", () => {
  for (const [reading, name] of [['musicbrainz', 'MusicBrainz'], ['discogs', 'Discogs'], ['bandcamp', 'Bandcamp']] as const)
    assert.deepEqual(emptyPlace({ not_had: true, looking: true, reading }, when), { reading: `Reading its tracklist from ${name}` }, reading);
  for (const v of [{ not_had: true, looking: true, reading: 'musicbrainz' as const, no_list: [of('discogs', 'off')] }, { not_had: true, looking: true, reading: 'bandcamp' as const, no_list: [] }])
    assert.ok(!('line' in emptyPlace(v, when)), `no line while it reads: ${JSON.stringify(v)}`);
});

test("when the read ends with none, F1's reason takes the loader's place", () => {
  const ended = notHad(of('musicbrainz', 'unanswered'), of('bandcamp', 'unanswered'));
  assert.deepEqual(emptyPlace(ended, when), { line: "No tracklist: MusicBrainz and Bandcamp didn't answer" });
  assert.deepEqual(emptyPlace(ended, when), { line: emptyLine(ended, when) }, "the line is emptyLine's");
  assert.deepEqual(emptyPlace(notHad(), when), { line: 'No tracklist: it has no reference to read one from' });
  assert.deepEqual(emptyPlace({}, when), { line: 'No tracks yet.' }, 'an album or a playlist with no rows, as before');
  assert.deepEqual(emptyPlace({ not_had: false, looking: true }, when), { line: 'No tracks yet.' }, 'only a record not had waits for its list');
  assert.doesNotMatch(readFileSync(new URL('../src/lib/recordPage.ts', import.meta.url), 'utf8'), /Reading its tracklist…/, 'the text line went');
});

test('rows replace the loader; once they show, an answer with none while it reads keeps them, never the loader again', () => {
  const shown = [{ id: 't1' }, { id: 't2' }];
  const came = [{ id: 't1' }];
  assert.equal(keptRows(came, null, { not_had: true, looking: true }), came, 'its rows, read meanwhile');
  assert.equal(keptRows(came, shown, { not_had: true }), came, "the answer's rows");
  assert.equal(keptRows([], shown, { not_had: true, looking: true }), shown, 'no flicker back to the loader');
  assert.deepEqual(keptRows([], null, { not_had: true, looking: true }), [], 'none shown yet: the loader');
  assert.deepEqual(keptRows([], [], { not_had: true, looking: true }), []);
  assert.deepEqual(keptRows([], shown, { not_had: true }), [], 'the read ended: what the server has');
  assert.deepEqual(keptRows([], shown, { looking: true }), [], 'only a record not had');
});

test('every source it has a reference of switched off: said in one part', () => {
  assert.equal(emptyLine(notHad(of('musicbrainz', 'off'), of('discogs', 'off')), when), 'No tracklist: MusicBrainz and Discogs are switched off');
  assert.equal(emptyLine(notHad(of('musicbrainz', 'off')), when), 'No tracklist: MusicBrainz is switched off');
});

test('one switched off and one with none: both said; a source with none quiets no failed one, the failed one is why', () => {
  assert.equal(emptyLine(notHad(of('musicbrainz', 'off'), of('bandcamp', 'none')), when), 'No tracklist: MusicBrainz is switched off; Bandcamp has none');
  assert.equal(emptyLine(notHad(of('discogs', 'none'), of('musicbrainz', 'unanswered')), when), "No tracklist: MusicBrainz didn't answer; Discogs has none");
});

test('none of its references has a list: each named', () => {
  assert.equal(emptyLine(notHad(of('musicbrainz', 'none'), of('discogs', 'none'), of('bandcamp', 'none')), when), 'No tracklist: MusicBrainz, Discogs and Bandcamp have none');
});

test('Bandcamp held back says until when, as the page says a time, where nothing answered', () => {
  const line = emptyLine(notHad(of('bandcamp', 'held', T)), when);
  assert.equal(line, 'No tracklist: Bandcamp is held back until ' + when(T));
  assert.equal(emptyLine(notHad(of('musicbrainz', 'unanswered'), of('bandcamp', 'held', T)), at), `No tracklist: Bandcamp is held back until at ${T}; MusicBrainz didn't answer`);
  assert.equal(emptyLine(notHad(of('musicbrainz', 'none'), of('bandcamp', 'held', T)), at), `No tracklist: Bandcamp is held back until at ${T}; MusicBrainz has none`);
  assert.doesNotMatch(line, /didn't answer/, 'a hold Cratarr keeps itself is no silence');
});

test("a source that didn't answer is said so", () => {
  assert.equal(emptyLine(notHad(of('discogs', 'unanswered')), when), "No tracklist: Discogs didn't answer");
});

test('no reference to read one from', () => {
  assert.equal(emptyLine(notHad(), when), 'No tracklist: it has no reference to read one from');
});

test('parts in the order off, held, unanswered, none; sources in the order they were read inside a part, never by name', () => {
  assert.equal(
    emptyLine(notHad(of('bandcamp', 'unanswered'), of('musicbrainz', 'unanswered'), of('discogs', 'off')), at),
    "No tracklist: Discogs is switched off; Bandcamp and MusicBrainz didn't answer",
  );
  assert.equal(
    emptyLine(notHad(of('musicbrainz', 'unanswered'), of('bandcamp', 'held', T), of('discogs', 'off')), at),
    `No tracklist: Discogs is switched off; Bandcamp is held back until at ${T}; MusicBrainz didn't answer`,
  );
  assert.equal(emptyLine(notHad(of('bandcamp', 'none'), of('musicbrainz', 'none')), at), 'No tracklist: Bandcamp and MusicBrainz have none');
  assert.equal(emptyLine(notHad(of('discogs', 'off'), of('musicbrainz', 'off')), at), 'No tracklist: Discogs and MusicBrainz are switched off');
  assert.equal(emptyLine(notHad(of('bandcamp', 'none'), of('discogs', 'none'), of('musicbrainz', 'none')), at), 'No tracklist: Bandcamp, Discogs and MusicBrainz have none');
});

test('an album or a playlist with no rows that is no record not had says "No tracks yet." as before; a record not had never', () => {
  assert.equal(emptyLine({}, when), 'No tracks yet.');
  assert.equal(emptyLine({ not_had: false }, when), 'No tracks yet.');
  assert.equal(emptyLine({ not_had: false, no_list: [] }, when), 'No tracks yet.');
  for (const v of [{ not_had: true }, { not_had: true, looking: true }, notHad(), notHad(of('discogs', 'off'))]) assert.notEqual(emptyLine(v, when), 'No tracks yet.', JSON.stringify(v));
});

test('asked again every 4 s for its first eight asks, then every 30 s, with no last ask', () => {
  for (const n of [0, 1, 7]) assert.equal(lookAgainAfter(n), 4000, String(n));
  for (const n of [8, 9, 60, 1000]) assert.equal(lookAgainAfter(n), 30000, String(n));
});

// The panel's use of them, read from the source, as the view does not run here.
const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');

test("an empty album's place: PageLoading naming the read while a record not had's list is read, else emptyLine's line in the .empty paragraph where \"No tracks yet.\" sat", () => {
  assert.match(view, /import \{ albumRowSub, emptyPlace, isNotHad, keptRows, listCount, lookAgainAfter, opensOnView \} from '\.\/recordPage';/);
  assert.match(
    view,
    /\{:else if rows && !rows\.length\}\s*\{#if nothing\}[\s\S]{0,300}?\{:else\}\s*(<!--[^>]*-->\s*)?\{@const place = emptyPlace\(notHad && albumHead \? \{ \.\.\.albumHead, not_had: true \} : \{\}\)\}\s*\{#if 'reading' in place\}<PageLoading held=\{false\}><p class="opening">\{place\.reading\}<\/p><\/PageLoading>\{:else\}<p class="empty">\{place\.line\}<\/p>\{\/if\}/,
  );
  assert.equal(view.split('<p class="empty">No tracks yet.</p>').length - 1, 1, "only several playlists' sections keep it");
  assert.match(view, /'bandcamp' \| 'looking' \| 'no_list' \| 'reading' \| 'not_had'>/, "the album's head keeps them (its sources are its entity's links, RV9)");
  assert.match(view, /bandcamp: r\.bandcamp, looking: r\.looking, no_list: r\.no_list, reading: r\.reading, not_had: r\.not_had \};/);
  assert.match(view, /\.opening \{\s*margin: 0;\s*color: var\(--muted\);\s*\}/, "said under the mark as PageLoading's own line");
});

test("a record not had's rows, once shown, stay while the server reads again: never the loader again for it", () => {
  assert.match(view, /const kept = keptRows\(r\.rows, rowsFor === want \? rows : null, \{ not_had: !!r\.looking, looking: r\.looking \}\);\s*return \{ \.\.\.r, rows: kept, total: kept\.length \};/);
});

test('a record not had is asked again through lookAgainAfter while the server reads, until it stops or the page shows another', () => {
  assert.match(view, /if \(want === id\) lookAgain\(want, !!r\.looking\);/);
  assert.match(
    view,
    /function lookAgain\(subject: string, reading: boolean\) \{\s*clearTimeout\(lookTimer\);\s*if \(lookedFor\.subject !== subject \|\| !reading\) lookedFor = \{ subject, n: 0 \};\s*if \(reading\) lookTimer = setTimeout\(\(\) => id === subject && saved\+\+, lookAgainAfter\(lookedFor\.n\+\+\)\);\s*\}/,
  );
  assert.doesNotMatch(view, /LOOK_TRIES|LOOK_MS/, 'no last ask');
});

// PB1 (the review of preview 1's fixes): the track list's loader is a part of the page, not the page: it holds no panel (lib/Hold),
// so a record not had shows its header, Want and About at once while its list is read, and only its track list waits.
const pageLoading = readFileSync(new URL('../src/lib/PageLoading.svelte', import.meta.url), 'utf8');

test("a record not had's track list loader holds no panel: its header, Want and About show at once, only its track list waits", () => {
  assert.match(pageLoading, /let \{ children, held = true, row = false, shown = true \}: \{ children\?: import\('svelte'\)\.Snippet; held\?: boolean; row\?: boolean; shown\?: boolean \} = \$props\(\);/);
  assert.match(pageLoading, /if \(untrack\(\(\) => held && !row\)\)\s*holdUntil\(/, 'it claims its place only where it loads a page or a panel whole');
  assert.equal(pageLoading.match(/holdUntil\(/g)?.length, 1, 'its one claim');
  assert.equal(view.match(/<PageLoading held=\{false\}>/g)?.length, 1, "the track list's loader alone: the page's own still hold it");
  assert.match(view, /\{#if 'reading' in place\}<PageLoading held=\{false\}><p class="opening">\{place\.reading\}<\/p><\/PageLoading>/);
  assert.match(view, /<p class="empty">\{place\.line\}<\/p>\{\/if\}\s*\{#if notHad\}\{@render albumFoot\(\)\}\{\/if\}/, 'its About under the waiting track list');
  const foot = view.match(/\{#snippet albumFoot\(\)\}([\s\S]*?)\{\/snippet\}/)?.[1] ?? '';
  assert.match(foot, /\{#if notHad\}\s*<AlbumAbout source=\{album\.source\} album=\{album\.id\}[^>]*more=\{albumHead\} labels=\{albumHead\.labels \?\? \[\]\} sources=\{headSources\} again=\{saved\} onsaved=\{\(\) => saved\+\+\} \/>/, "a record not had's About");
  assert.match(view, /<SimilarLists kind="crate" id=\{crate\} \/>\{\/if\}\s*\{\/if\}\s*\{@render albumFoot\(\)\}/, 'the same foot under its tracks once they come');
});

// F17: a record not had's list head counts the tracks it lists, never "0 tracks" beside a list or a loader.
test('a record not had counts the tracks it lists, or none; never 0 beside a list', () => {
  assert.equal(listCount({ notHad: true, shown: 11, playable: 0 }), '11 tracks', 'Night Ferry: 11 rows read from MusicBrainz');
  assert.equal(listCount({ notHad: true, shown: 0, playable: 0 }), '', 'its list being read: no count beside the loader');
  assert.equal(listCount({ notHad: true, shown: 3, playable: 0 }), '3 tracks', "the page's own search narrowing it: the rows shown");
  assert.equal(listCount({ notHad: true, shown: 1, playable: 0 }), '1 track');
  for (const shown of [0, 1, 11]) assert.notEqual(listCount({ notHad: true, shown, playable: 0 }), '0 tracks');
  const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.match(view, /count=\{crate \? plural\(total, 'track'\) : listCount\(\{ notHad, shown: shownRows\.length, playable: shownPlayable\.length \}\)\}/, "the list head's count is listCount's");
  assert.doesNotMatch(view, /count=\{plural\(crate \? total : shownPlayable\.length, 'track'\)\}/);
});

test('the count follows the rows kept', () => {
  const eleven = Array.from({ length: 11 }, (_, i) => ({ id: null, title: `Track ${i + 1}` }));
  const reading = { not_had: true, looking: true };
  assert.equal(listCount({ notHad: true, shown: keptRows([], null, reading).length, playable: 0 }), '', 'no rows yet: no count');
  const shown = keptRows(eleven, null, reading);
  assert.equal(listCount({ notHad: true, shown: shown.length, playable: 0 }), '11 tracks', 'its rows come: the count with them');
  assert.equal(listCount({ notHad: true, shown: keptRows([], shown, reading).length, playable: 0 }), '11 tracks', 'an answer with none while it reads again keeps the rows and the count');
});

test("a had album's and a crate's count are as before (F17.3)", () => {
  assert.equal(listCount({ notHad: false, shown: 10, playable: 8 }), '8 tracks', 'a had album: its playable rows (2 missing files left out, SB11 being preview 2\'s)');
  const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  // A pin (green before F17 and after): a crate's count is its total, read or not.
  assert.match(view, /count=\{(plural\(crate \? total : |crate \? plural\(total, 'track'\))/, 'a crate: its total, 340 tracks with 100 read');
});
