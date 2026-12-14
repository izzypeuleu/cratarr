// 3a-4's page halves (SCENARIOS-LOOKUPS LK.D3, LK.D4, LK.D5, LK.P1, LK.D1 (f); SCENARIOS-DC3 REL.8, ENT.14, ENT.15, ENT.16): an
// artist's lookups are jobs. The artist's open (`POST /api/artists/open { artist }`) answers at once with the artist and its job's
// task (`artist:reads`, keyed by the artist), which the page follows to its end and then reads the artist again; where the answer
// names another artist (one joined into another), the page moves there, as for `artist:open`'s. "Not in your library" says a
// list never read in F1's words (`no_list` `said: "unread"`); a name no artist here has is a 404 `{ known: false }` whose words
// show. Discover sends its open as it opens (`POST /api/discover/open`); a new artist's albums are read by `POST
// /api/discover/artist/albums` and then the GET. Bandcamp's find sends only the release group (never a search by names).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';

const albums = (await import('../../src/lib/albums.svelte.ts')) as Record<string, any>;
const api = (await import('../../src/lib/api.ts')) as Record<string, any>;
const { panel, artistSubject } = await import('../../src/lib/panel.svelte.ts');
const { emit } = await import('../../src/lib/events.svelte.ts');
const { artists } = await import('../../src/lib/cache.svelte.ts');
const { sectionPlace } = await import('../../src/lib/recordPage.ts');
const page = (await import('../../src/lib/artistSections.ts').catch(() => ({}))) as Record<string, any>;
const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

const task = (id: number, kind: string, finished: number | null = null, result: unknown = null, error: string | null = null) => ({
  id,
  kind,
  preview: false,
  started: 1,
  finished,
  step: null,
  error,
  result,
});
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
function server(answers: Record<string, (() => Response)[]>) {
  const asked: { key: string; path: string; body?: unknown }[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string, init?: { method?: string; body?: string }) => {
    const key = `${init?.method ?? 'GET'} ${path.split('?')[0]}`;
    if (path === '/api/tasks') return json(200, { tasks: [] });
    asked.push({ key, path, body: init?.body ? JSON.parse(init.body) : undefined });
    const next = answers[key]?.shift();
    return next ? next() : json(200, {});
  };
  return asked;
}
const settle = async () => {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
};

test("REL.8, LK.D3: the artist's open sends `{ artist }`, follows its reads' job by its task, and reads the artist again at its end", async () => {
  assert.equal(typeof albums.openArtistHere, 'function', 'albums.openArtistHere');
  const asked = server({ 'POST /api/artists/open': [() => json(200, { artist: 'ar-361', task: task(31, 'artist:reads') })] });
  const again: string[] = [];
  const after = artists.after.bind(artists);
  artists.after = (id: string, rev?: number | null) => void (again.push(id), after(id, rev));
  await albums.openArtistHere('ar-361');
  assert.deepEqual(asked.filter((a) => a.key === 'POST /api/artists/open').map((a) => a.body), [{ artist: 'ar-361' }]);
  assert.deepEqual(again, [], 'nothing read again before the job ends');
  emit('task', task(31, 'artist:reads', 2, null));
  await settle();
  assert.deepEqual(again, ['ar-361'], 'its end: what the job read, read again');
  artists.after = after;
});

test('REL.8, LVA.3: an open answering another artist (one joined into another) moves the page there; one that fails stays', async () => {
  panel.viewed = null;
  server({ 'POST /api/artists/open': [() => json(200, { artist: 'ar-261' })] });
  albums.goToArtist?.('cratarr', 'ar-262');
  await albums.openArtistHere?.('ar-262');
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-261'));
  server({ 'POST /api/artists/open': [() => json(500, { error: 'no' })] });
  await albums.openArtistHere?.('ar-261');
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-261'), 'a failed open is no reason to move, nor to say anything');
});

test('ENT.14, LK.D4: a list never read says so in F1\'s words; a name no artist here has says the server\'s words', () => {
  assert.deepEqual(sectionPlace({ looking: false, no_list: [{ source: 'musicbrainz', said: 'unread' as never }] }, 0), { line: "No list: MusicBrainz isn't read yet" });
  assert.deepEqual(
    sectionPlace({ looking: false, no_list: [{ source: 'musicbrainz', said: 'unread' as never }, { source: 'discogs', said: 'unread' as never }] }, 0),
    { line: "No list: MusicBrainz and Discogs aren't read yet" },
  );
  assert.equal(typeof page.missingRefused, 'function', 'lib/artistSections.missingRefused');
  const unknown = new api.ApiError('No artist of that name here', false, 404);
  assert.deepEqual(page.missingRefused(unknown, true), { line: 'No artist of that name here' }, 'by a name: the 404 `{ known: false }`');
  assert.equal(page.missingRefused(unknown, false), null, 'by an id: the tombstone or the gone words are the page\'s own');
  assert.equal(page.missingRefused(new api.ApiError('Cratarr is busy', false, 503), true), null);
  const body = src('lib/ArtistBody.svelte');
  assert.match(body, /\(e\) => !gone && \(refused = missingRefused\(e, !id\)\)/);
});

test('LK.D5: Discover sends its open as it opens and follows the look it began; its re-reads are GETs', () => {
  assert.match(src('lib/api.ts'), /export const openDiscover = \(\) => post<DiscoverOpened>\('\/api\/discover\/open', \{\}\);/);
  // The open's answer: the look's task beside the view, as the server sends it.
  assert.match(src('lib/generated/DiscoverOpened.ts'), /export type DiscoverOpened = \{ task: Task \| null, found: DiscoverFound \| null,/);
  const d = src('Discover.svelte');
  assert.match(d, /openDiscover\(\)\.then\(/);
  assert.match(d, /if \(v\.task\) tasks\.begun\(v\.task\);/);
});

test("LK.D5: a new artist's albums: the read sent (`POST /api/discover/artist/albums { mbid, name }`), its job followed, then the GET", async () => {
  assert.equal(typeof api.discoverArtistAlbums, 'function', 'api.discoverArtistAlbums');
  const asked = server({
    'POST /api/discover/artist/albums': [() => json(200, { albums: null, task: task(41, 'discover:albums') })],
    'GET /api/discover/artist/albums': [() => json(200, { albums: 3 })],
  });
  const got = api.discoverArtistAlbums('mb:ltc', 'Low Tide Choir');
  await settle();
  emit('task', task(41, 'discover:albums', 2));
  assert.deepEqual(await got, { albums: 3 });
  assert.deepEqual(
    asked.map((a) => a.key),
    ['POST /api/discover/artist/albums', 'GET /api/discover/artist/albums'],
  );
  assert.deepEqual(asked[0].body, { mbid: 'mb:ltc', name: 'Low Tide Choir' });
  assert.match(asked[1].path, /mbid=mb%3Altc/);
  // Kept already: the count at once, no job, no GET.
  const kept = server({ 'POST /api/discover/artist/albums': [() => json(200, { albums: 5, task: null })] });
  assert.deepEqual(await api.discoverArtistAlbums('mb:x', 'X'), { albums: 5 });
  assert.equal(kept.length, 1);
});

test("ENT.15, ENT.16, LK.D1 (f): Bandcamp's find sends only the release group", () => {
  const a = src('lib/api.ts');
  assert.match(a, /export const findOnBandcamp = \(release_group: string\) =>\s*request<FindOnBandcampAnswer>\(`\/api\/bandcamp\/find\?\$\{new URLSearchParams\(\{ release_group \}\)\}`\);/);
  assert.match(src('lib/generated/FindOnBandcampAnswer.ts'), /export type FindOnBandcampAnswer = \{ page: string \| null, \};/);
});

test('LK.D8: global search (Find more music folded into it, 0.19) reads first, send the search on a 404, and follow its task (on trunk since page run 4)', () => {
  assert.match(src('lib/globalSearch.svelte.ts'), /searchBeyond\(q, BEYOND_PAGE, 0,/);
  assert.match(src('lib/globalSearch.svelte.ts'), /searchBeyond\(q, BEYOND_PAGE, have\)/);
  assert.doesNotMatch(src('lib/api.ts'), /\/api\/musicbrainz\/search/, 'the pre-0.9.13 fallback gone');
});
