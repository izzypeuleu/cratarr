// The page's one cache, per kind (SCENARIOS-DC3 LVA.2, LVA.3; DOMAIN-CORE §13; SCENARIOS-DC1 LV2–LV9): every entity the page shows is
// one entry of @tanstack/query-core's cache under [kind, id, epoch], its kind told by its id's prefix as the server gives ids
// (serve/ids.rs: `al-` a record, `ar-` an artist). The live channel's `changed { store, rev, ids }` (app/events.rs `artists_told`,
// `account_told`) and the change log reach each id's own kind; an artist's heart is told as a `favourite` of kind `artist`. The server
// is a stand-in here: it answers `GET /api/artists/ar-<n>` as `artist_entity` does (ENT.1, ENT.4: a forgotten one its tombstone's
// words, a merged one `{ is: "merged", into }`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';
import type { ArtistEntity } from '../../src/lib/generated/ArtistEntity';
import type { ArtistIs } from '../../src/lib/generated/ArtistIs';

/** A module of the page's, or null while it isn't there: each test then fails on its own line. */
async function tryImport<T>(path: string): Promise<T | null> {
  try {
    return (await import(path)) as T;
  } catch {
    return null;
  }
}
// A history that keeps its address, as a browser's (the panel's history and address, LVA.3).
const g = globalThis as Record<string, unknown>;
const entries: { state: unknown; url: string }[] = [{ state: null, url: 'http://cratarr.test/#/library' }];
let at = 0;
const go = (url?: string) => {
  const href = url ? new URL(url, entries[at].url).href : entries[at].url;
  g.location = new URL(href);
  return href;
};
go();
g.history = {
  get state() {
    return entries[at].state;
  },
  replaceState(state: unknown, _title: string, url?: string) {
    entries[at] = { state: structuredClone(state), url: go(url) };
  },
  pushState(state: unknown, _title: string, url?: string) {
    entries.splice(at + 1);
    entries.push({ state: structuredClone(state), url: go(url) });
    at += 1;
  },
  back() {
    at -= 1;
    go();
  },
};

const kinds = await tryImport<typeof import('../../src/lib/entityCache.ts')>('../../src/lib/entityCache.ts');
const artistsMod = await tryImport<typeof import('../../src/lib/artistCache.ts')>('../../src/lib/artistCache.ts');
const { RecordCache } = await import('../../src/lib/recordCache.ts');
const { emit } = await import('../../src/lib/events.svelte.ts');
const favourites = await import('../../src/lib/favourites.svelte.ts');

type Place = import('../../src/lib/recordCache.ts').Place;
const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

/** An artist's one epoch (artist_entity: the viewer's, the place's library set none). */
const EPOCH = 'alice|User|Full|';
type Facts = { rev: number; name?: string; number?: number; namesakes?: boolean; is?: ArtistIs; into?: string; words?: string; photo?: string };
function artist(id: string, f: Facts): ArtistEntity {
  const is = f.is ?? 'known';
  const name = f.name ?? 'Kelpe';
  return {
    class: 'artist',
    id,
    rev: f.rev,
    epoch: EPOCH,
    ...(is === 'known'
      ? {
          properties: {
            name: { value: name, by: ['files@MUSIC'], versions: [] },
            sources: [],
            ...(f.number ? { number: f.number } : {}),
            namesakes: !!f.namesakes,
            title: f.number && f.namesakes ? `${name} (${f.number})` : name,
            picture: f.photo ? { url: f.photo, source: 'theaudiodb', stand_in: false } : { stand_in: true },
            relations: [],
          },
        }
      : {}),
    state: { is, words: f.words ?? (is === 'forgotten' ? 'That artist is gone' : ''), ...(is === 'forgotten' ? { at: 1_700_000_000 } : {}), ...(f.into ? { into: f.into } : {}) },
    actions: [],
    sections: [],
    links: [],
  };
}

/** The stand-in server for artists: what it answers now per id, and every ask, held until answered while held. */
function server() {
  assert.ok(artistsMod, 'lib/artistCache.ts: the artist kind of the one cache');
  const asks: { id: string; ok: (e: ArtistEntity) => void; no: (e: unknown) => void }[] = [];
  const now = new Map<string, ArtistEntity | { gone: string }>();
  let auto = true;
  const cache = new artistsMod.ArtistCache(
    (id: string) =>
      new Promise<ArtistEntity>((ok, no) => {
        const i = asks.push({ id, ok, no }) - 1;
        if (auto) queueMicrotask(() => answer(i));
      }),
    (e: unknown) => (e instanceof Error && e.message.startsWith('404 ') ? e.message.slice(4) : null),
  );
  function answer(i: number, given?: ArtistEntity) {
    const a = asks[i];
    const r = given ?? now.get(a.id);
    if (!r) return a.no(new Error('500 none'));
    if ('gone' in r) a.no(new Error(`404 ${r.gone}`));
    else a.ok(r);
  }
  return { cache, asks, now, answer, hold: () => (auto = false), release: () => (auto = true) };
}
/** The record cache beside it, counting its asks. */
function records() {
  const asks: string[] = [];
  const cache = new RecordCache(
    (id: string) => {
      asks.push(id);
      return Promise.reject(new Error('500 none'));
    },
    () => null,
  );
  return { cache, asks };
}
const settle = async () => {
  for (let i = 0; i < 20; i++) await new Promise((go) => setImmediate(go));
};
type Seen = { id: string; entity: ArtistEntity | null; current: boolean; gone: string | null };
/** A watcher (the header, a chip, the page): what it shows now, and all it ever showed. */
function shown(cache: { watch: (id: string, place: Place, f: (s: Seen) => void) => () => void }, id: string) {
  const all: Seen[] = [];
  const stop = cache.watch(id, { from: 'artist' }, (s) => void all.push(s));
  return { all, stop, get: () => all[all.length - 1] };
}

// ---- LVA.2

test("LVA.2: one cache per kind, each id's kind told by its prefix", () => {
  assert.ok(kinds, "lib/entityCache.ts: the page's one cache, per kind");
  const rows: [string, string | null][] = [
    ['al-42', 'record'],
    ['al-0f3a9c', 'record'],
    ['ar-231', 'artist'],
    // A label's (D1: its entity's types generated): the third kind.
    ['la-301', 'label'],
    ['tr-1', null],
    ['', null],
  ];
  for (const [id, kind] of rows) assert.equal(kinds.kindOf(id), kind, id);
  const grouped = kinds.byKind([
    { id: 'al-42', op: 'changed' },
    { id: 'ar-231', op: 'changed' },
    { id: 'ar-262', op: 'merged', into: 'ar-261' },
    { id: 'la-301', op: 'changed' },
  ]);
  assert.deepEqual(
    [...grouped].map(([k, ids]) => [k, ids.map((x) => x.id)]),
    [
      ['record', ['al-42']],
      ['artist', ['ar-231', 'ar-262']],
      ['label', ['la-301']],
    ],
    'each id to its own kind',
  );
  assert.deepEqual(kinds.entityKey('artist', 'ar-231', EPOCH), ['artist', 'ar-231', EPOCH], "['artist', id, epoch]");
});

test('LVA.2: the header, a chip and the page read one entry; a rename told reads it once, the records asked nothing', async () => {
  const s = server();
  const r = records();
  s.now.set('ar-231', artist('ar-231', { rev: 100 }));
  const three = [shown(s.cache, 'ar-231'), shown(s.cache, 'ar-231'), shown(s.cache, 'ar-231')];
  await settle();
  for (const w of three) assert.equal(w.get().entity?.properties?.title, 'Kelpe');
  assert.equal(s.asks.length, 1, 'one request for three');
  // root renames it: every stream is told `{ store: "catalogue", rev, ids }`.
  s.now.set('ar-231', artist('ar-231', { rev: 140, name: 'Kelpe Rework' }));
  kinds!.onChanged({ record: r.cache, artist: s.cache }, { store: 'catalogue', rev: 140, ids: [{ id: 'ar-231', op: 'changed' }] }, () => {});
  await settle();
  assert.equal(s.asks.length, 2, 'one more request for ar-231');
  assert.deepEqual(r.asks, [], 'an artist told is no record');
  for (const w of three) {
    assert.equal(w.get().entity?.properties?.title, 'Kelpe Rework', 'together');
    assert.equal(w.get().current, true);
  }
  const keys = s.cache.client.getQueryCache().findAll({ queryKey: ['artist', 'ar-231'], type: 'active' }).map((q) => JSON.stringify(q.queryKey));
  assert.deepEqual([...new Set(keys)], [JSON.stringify(['artist', 'ar-231', EPOCH])], "one key: ['artist', id, epoch]");
  // A photo picked: the picture field's address changes (PIC.5), the header and the chip with it.
  s.now.set('ar-231', artist('ar-231', { rev: 150, name: 'Kelpe Rework', photo: '/api/artists/ar-231/photo?v=1' }));
  kinds!.onChanged({ record: r.cache, artist: s.cache }, { store: 'catalogue', rev: 150, ids: [{ id: 'ar-231', op: 'changed' }] }, () => {});
  await settle();
  for (const w of three) assert.equal(artistsMod!.artistHead(w.get()).picture, '/api/artists/ar-231/photo?v=1');
  for (const w of three) w.stop();
});

test("LVA.2: each store's told reaches its own kind: alice's own (userdata) marks her artist, a burst its kind alone", async () => {
  const s = server();
  const r = records();
  const both = { record: r.cache, artist: s.cache };
  s.now.set('ar-231', artist('ar-231', { rev: 100 }));
  const w = shown(s.cache, 'ar-231');
  await settle();
  s.hold();
  // alice's heart: her streams alone are told `{ store: "userdata", rev, ids }`.
  kinds!.onChanged(both, { store: 'userdata', rev: 152, ids: [{ id: 'ar-231', op: 'changed' }] }, () => {});
  await settle();
  assert.equal(w.get().current, false, 'read below 152: stale');
  s.answer(s.asks.length - 1, artist('ar-231', { rev: 152 }));
  await settle();
  assert.equal(w.get().current, true);
  s.release();
  // The stand-in answers at the rev it told from here on (a server never answers below a rev it told).
  s.now.set('ar-231', artist('ar-231', { rev: 180 }));
  const before = s.asks.length;
  kinds!.onChanged(both, { rev: 160, stale: 'record' }, () => {});
  await settle();
  assert.equal(s.asks.length, before, 'records stale: no artist read');
  kinds!.onChanged(both, { store: 'catalogue', rev: 170, stale: 'artist' }, () => {});
  await settle();
  assert.equal(s.asks.length, before + 1, 'artists stale (a burst, LVA.5): the artist on screen read again');
  assert.deepEqual(r.asks, [], 'no record read by the artists');
  kinds!.onChanged(both, { rev: 180, reset: 'artist' }, () => {});
  await settle();
  assert.equal(s.asks.length, before + 2, "the change log's artist reset: what is on screen read again");
  w.stop();
});

test('LVA.2: the heart is live: an artist told a favourite shows on every heart of it, without a reload', async () => {
  assert.equal(typeof favourites.artistHeartOf, 'function', 'favourites.artistHeartOf: the hearts of artists by id');
  assert.equal(favourites.artistHeartOf('cratarr', 'ar-231'), undefined, 'nothing heard yet');
  favourites.keepArtistHeart('cratarr', 'ar-231', false);
  // alice hearts ar-231 on her phone: each of her pages is told (app/events.rs `favourite`).
  emit('favourite', { source: 'cratarr', kind: 'artist', items: ['ar-231'], on: true });
  assert.equal(favourites.artistHeartOf('cratarr', 'ar-231'), true, 'on, on her tablet too');
  emit('favourite', { source: 'cratarr', kind: 'artist', items: ['ar-231'], on: false });
  assert.equal(favourites.artistHeartOf('cratarr', 'ar-231'), false);
  // Away meanwhile: the change log's favourite names it, and its heart is read again by its id.
  const asked: string[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string) => {
    asked.push(String(path));
    return new Response(JSON.stringify({ favorite: true }), { headers: { 'content-type': 'application/json' } });
  };
  emit('changed', { area: 'favourites', ids: ['artist:cratarr/ar-231'] });
  await settle();
  assert.deepEqual(asked, ['/api/artists/cratarr/favorite?id=ar-231']);
  assert.equal(favourites.artistHeartOf('cratarr', 'ar-231'), true);
});

test("LVA.2: the artist's page reads its header, its chips' pictures and its hearts through the one cache", () => {
  const binding = src('lib/cache.svelte.ts');
  assert.match(binding, /export const artists = new ArtistCache\(/, "the page's one artist cache");
  assert.match(binding, /onChanged\(\{ record: records, artist: artists(?:, label: labels)? \}/, 'told by kind');
  assert.match(binding, /export function artistOf\(/, "an artist as a component reads it, a rune that follows its id");
  const page = src('lib/PlaylistView.svelte');
  assert.match(page, /import \{ artistOf as artistEntityOf,(?: \w+,)* artists \} from '\.\/cache\.svelte'/, "the cache's binding, named apart from lib/panel's artistOf");
  assert.match(page, /artistEntityOf\(/, 'the header reads the artist through the cache');
  assert.match(page, /artistHead\(/, 'its title and picture from the entity');
  assert.match(page, /artists\.watch\(/, "a chip's picture from the same entry");
  assert.match(page, /artistHeartOf\(/, 'the hearts as last heard');
  const changes = src('lib/changes.svelte.ts');
  assert.match(changes, /const ARTIST = 'artist'/, "the change log's artist kind read, as records'");
});

// ---- LVA.3

test('LVA.3: an id that was merged answers with its new id, and the cache follows; never a merged artist shown as current', async () => {
  const s = server();
  // ar-262 joined into ar-261 (MATCH.8): its GET answers `{ is: "merged", into: "ar-261" }` (ENT.4).
  s.now.set('ar-262', artist('ar-262', { rev: 160, is: 'merged', into: 'ar-261' }));
  s.now.set('ar-261', artist('ar-261', { rev: 160, name: 'Salamanda', number: 1, namesakes: true }));
  const moves: [string, string][] = [];
  s.cache.onMove((from, to) => void moves.push([from, to]));
  const w = shown(s.cache, 'ar-262');
  await settle();
  assert.equal(w.get().id, 'ar-261', 'it is ar-261 now');
  assert.equal(w.get().entity?.id, 'ar-261');
  assert.equal(artistsMod!.artistHead(w.get()).title, 'Salamanda (1)');
  assert.equal(w.get().current, true);
  assert.ok(!w.all.some((x) => x.entity?.state.is === 'merged'), 'Never: a merged artist shown as current');
  assert.deepEqual(moves, [['ar-262', 'ar-261']], 'those holding ar-262 are told where it went');
  const again = shown(s.cache, 'ar-262');
  await settle();
  assert.equal(again.get().entity?.id, 'ar-261', 'asked again by its old id: ar-261');
  assert.deepEqual(
    s.asks.map((a) => a.id),
    ['ar-262', 'ar-261'],
    'ar-262 asked once',
  );
  w.stop();
  again.stop();
});

test("LVA.3: a join told re-keys what is open to the one it went into; a cached ar-262 read below the rev is stale", async () => {
  const s = server();
  s.now.set('ar-262', artist('ar-262', { rev: 150, name: 'Salamanda' }));
  const moves: [string, string][] = [];
  s.cache.onMove((from, to) => void moves.push([from, to]));
  const w = shown(s.cache, 'ar-262');
  await settle();
  assert.equal(w.get().current, true);
  s.hold();
  s.now.set('ar-261', artist('ar-261', { rev: 160, name: 'Salamanda', number: 1, namesakes: true }));
  kinds!.onChanged({ artist: s.cache }, { store: 'catalogue', rev: 160, ids: [{ id: 'ar-262', op: 'merged', into: 'ar-261' }] }, () => {});
  await settle();
  assert.equal(w.get().id, 'ar-261');
  assert.equal(w.get().current, false, 'what was read of ar-262 at 150 is not ar-261 now');
  assert.deepEqual(moves, [['ar-262', 'ar-261']]);
  assert.equal(s.cache.client.getQueryCache().findAll({ queryKey: ['artist', 'ar-262'] }).length, 0, "ar-262's entry goes");
  s.answer(s.asks.length - 1);
  await settle();
  assert.equal(w.get().entity?.id, 'ar-261');
  assert.equal(w.get().current, true);
  s.release();
  w.stop();
});

test("LVA.3: a forget shows the artist's tombstone words where it is open; an id never given, the server's", async () => {
  const s = server();
  s.now.set('ar-313', artist('ar-313', { rev: 100, name: 'Fire' }));
  const w = shown(s.cache, 'ar-313');
  await settle();
  assert.equal(artistsMod!.artistHead(w.get()).title, 'Fire');
  // The pass forgets ar-313 (Z10): told `forgotten`; its GET answers its tombstone (ENT.4).
  s.now.set('ar-313', artist('ar-313', { rev: 170, is: 'forgotten' }));
  kinds!.onChanged({ artist: s.cache }, { store: 'catalogue', rev: 170, ids: [{ id: 'ar-313', op: 'forgotten' }] }, () => {});
  await settle();
  assert.equal(w.get().gone, 'That artist is gone', "the tombstone's words");
  assert.equal(kinds!.look(w.get(), 0), 'gone');
  assert.equal(artistsMod!.artistHead(w.get()).gone, 'That artist is gone');
  assert.equal(w.get().entity, null, 'never shown as current');
  s.now.set('ar-999', { gone: 'That artist is gone' });
  const never = shown(s.cache, 'ar-999');
  await settle();
  assert.equal(never.get().gone, 'That artist is gone', "an id never given: 404 in the server's words");
  w.stop();
  never.stop();
});

test("LVA.3: the stream's join re-keys the panel, its history and its address; a forgotten one's page says its tombstone", async () => {
  const panelMod = await import('../../src/lib/panel.svelte.ts');
  const { panel, artistSubject, viewPlaylist, viewOver, backOne } = panelMod;
  // alice's panel history holds ar-262 and ar-313; ar-262's tracks are open over them.
  viewPlaylist(artistSubject('cratarr', 'ar-262'));
  viewOver(artistSubject('cratarr', 'ar-313'));
  viewOver(artistSubject('cratarr', 'ar-262', true));
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-262', true));
  assert.equal(typeof (panelMod as Record<string, unknown>).artistJoined, 'function', 'panel.artistJoined: every level of the history re-keyed');
  // The one cache's binding hears the stream (lib/cache.svelte), and re-keys what it holds.
  await import('../../src/lib/cache.svelte.ts');
  emit('changed', { store: 'catalogue', rev: 160, ids: [{ id: 'ar-262', op: 'merged', into: 'ar-261' }] });
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-261', true), 'the open level: ar-261');
  assert.ok(location.href.includes(encodeURIComponent(artistSubject('cratarr', 'ar-261', true))), `the address: ${location.href}`);
  assert.ok(!location.href.includes('ar-262'), 'ar-262 no longer in the address');
  backOne();
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-313'));
  backOne();
  assert.equal(panel.viewed, artistSubject('cratarr', 'ar-261'), 'the history: ar-261');
  // ar-313's page, where it is open, says its tombstone's words in the existing notice (as a record gone, RS4).
  const page = src('lib/PlaylistView.svelte');
  assert.match(page, /\{:else if artist && artistShown\.gone\}\s*<Notice text=\{artistShown\.gone\} \/>/, "the tombstone's words where the artist is open");
});

// ---- LVA.2's row (page run 7): a search's artist rows and their menu by the artist's id, through the one cache

const { effects } = await import('../harness/pageGlobals.ts');
const artistIds = (await import('../../src/lib/artistIds.ts')) as Record<string, unknown>;
type Hit = { kind: string; subject: string; id?: string | null };
type Row = { id: string | null; name: string; number: number | null; cover: string | null };
type ShownArtist = import('../../src/lib/entityCache.ts').Shown<ArtistEntity>;

test("LVA.2's row: a search's artist row is Cratarr's own artist by their id, where the server gives one", () => {
  const own = artistIds.ownArtistId as ((h: Hit) => string | null) | undefined;
  assert.equal(typeof own, 'function', 'artistIds.ownArtistId: whom a found row stands for, by their id');
  const rows: [Hit, string | null][] = [
    [{ kind: 'artist', subject: 'artist:cratarr/Salamanda', id: 'ar-222' }, 'ar-222'],
    // Another server's artist (its mode): no Cratarr ids.
    [{ kind: 'artist', subject: 'artist:server:nav/Salamanda', id: 'ar-222' }, null],
    // Found by name alone (no id given), or an id not an artist's.
    [{ kind: 'artist', subject: 'artist:cratarr/Salamanda' }, null],
    [{ kind: 'artist', subject: 'artist:cratarr/Salamanda', id: null }, null],
    [{ kind: 'artist', subject: 'artist:cratarr/Salamanda', id: 'Salamanda' }, null],
    [{ kind: 'album', subject: 'album:cratarr/al-42', id: 'ar-222' }, null],
  ];
  for (const [hit, want] of rows) assert.equal(own!(hit), want, JSON.stringify(hit));
});

test("LVA.2's row: a found artist's row reads their one entry: name, number and picture over the answer's; after a join, the one it went into", () => {
  const row = (artistsMod as Record<string, unknown> | null)?.artistRow as ((hit: { title: string; id?: string | null; number?: number | null; cover?: string | null }, s: ShownArtist | null) => Row) | undefined;
  assert.equal(typeof row, 'function', "artistCache.artistRow: a found artist's row from their one entry");
  const hit = { title: 'Salamanda', id: 'ar-222', number: 2, cover: '/api/artists/ar-222/photo' };
  const seen = (id: string, entity: ArtistEntity | null, more: Partial<ShownArtist> = {}): ShownArtist => ({ id, entity, current: !!entity, fetching: false, gone: null, error: null, ...more });
  const asIs: Row = { id: 'ar-222', name: 'Salamanda', number: 2, cover: '/api/artists/ar-222/photo' };
  const rows: [string, { title: string; id?: string; number?: number; cover: string | null }, ShownArtist | null, Row][] = [
    ['nothing known of their entry yet: the answer as it came', hit, null, asIs],
    ['their read failed: the answer as it came', hit, seen('ar-222', null, { error: new Error('500 none') }), asIs],
    [
      'their entry: a rename and a photo picked show on the row',
      hit,
      seen('ar-222', artist('ar-222', { rev: 150, name: 'Salamanda Duo', number: 2, namesakes: true, photo: '/api/artists/ar-222/photo?v=3' })),
      { id: 'ar-222', name: 'Salamanda Duo', number: 2, cover: '/api/artists/ar-222/photo?v=3' },
    ],
    ['their entry with no photo (the stand-in): none', hit, seen('ar-222', artist('ar-222', { rev: 150, name: 'Salamanda', number: 2, namesakes: true })), { ...asIs, cover: null }],
    // Joined into ar-261 while shown (LVA.3): whom it opens is ar-261; the merged one's number and picture are not theirs.
    ['joined, the entry it went into not in yet', hit, seen('ar-261', null, { fetching: true }), { id: 'ar-261', name: 'Salamanda', number: null, cover: null }],
    [
      'joined, the entry it went into',
      hit,
      seen('ar-261', artist('ar-261', { rev: 160, name: 'Salamanda', number: 1, namesakes: true, photo: '/api/artists/ar-261/photo?v=1' })),
      { id: 'ar-261', name: 'Salamanda', number: 1, cover: '/api/artists/ar-261/photo?v=1' },
    ],
    // Forgotten while shown: the row as the answer said; their page says the tombstone's words where it is opened (LVA.3).
    ['forgotten while shown', hit, seen('ar-222', null, { gone: 'That artist is gone' }), asIs],
    ['a row the server gave no id', { title: 'Air', cover: null }, null, { id: null, name: 'Air', number: null, cover: null }],
  ];
  for (const [why, h, s, want] of rows) assert.deepEqual(row!(h, s), want, why);
});

test("LVA.2's row: a list's artists follow the one cache by id: a rename told shows on the row and the page together, one request for both", async () => {
  const binding = (await import('../../src/lib/cache.svelte.ts')) as Record<string, unknown> & typeof import('../../src/lib/cache.svelte.ts');
  assert.equal(typeof binding.artistsOf, 'function', "cache.artistsOf: a list's artists by id, through the one cache");
  let answer = artist('ar-241', { rev: 100, name: 'Kelpe' });
  const asked: string[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string) => {
    asked.push(String(path));
    return new Response(JSON.stringify(answer), { headers: { 'content-type': 'application/json' } });
  };
  const from = effects.length;
  const rows = (binding.artistsOf as (get: () => readonly string[]) => { of: (id: string) => ShownArtist | null })(() => ['ar-241']);
  const page = binding.artistOf(() => 'ar-241');
  for (const run of effects.slice(from)) run();
  await settle();
  assert.equal(rows.of('ar-241')?.entity?.properties?.name.value, 'Kelpe', 'the row reads their entry');
  assert.deepEqual(asked, ['/api/artists/ar-241'], 'one request for the row and the page');
  // root renames them: every stream is told `{ store: "catalogue", rev, ids }`.
  answer = artist('ar-241', { rev: 140, name: 'Kelpe Rework' });
  emit('changed', { store: 'catalogue', rev: 140, ids: [{ id: 'ar-241', op: 'changed' }] });
  await settle();
  assert.equal(rows.of('ar-241')?.entity?.properties?.name.value, 'Kelpe Rework', 'the row, told');
  assert.equal(page.shown?.entity?.properties?.name.value, 'Kelpe Rework', 'the page, together');
  assert.equal(asked.length, 2, 'read once more for both');
  assert.equal(rows.of('ar-999'), null, 'none for an artist the list does not show');
});

test("LVA.2's row: the search's artist rows and their menu go by the artist's id: their entry, their heart as last heard", () => {
  const results = src('lib/GlobalResults.svelte');
  assert.match(results, /artistsOf\(/, "the rows' artists through the one cache");
  assert.match(results, /artistRow\(/, 'each row from their entry');
  assert.match(results, /ownArtistId\(/, 'by their id where the server gives one');
  assert.match(results, /<ArtistRowMenu\b[^>]*\bid=\{/, "the row's menu by their id");
  const menu = src('lib/ArtistRowMenu.svelte');
  assert.match(menu, /artistView\(source, id \?\? name\b/, 'read by their id');
  assert.match(menu, /artistHeartOf\(/, 'their heart as last heard (LVA.2: live on every device)');
  assert.match(menu, /setArtistHeart\(source, name, on, id\)/, 'set by their id');
  assert.match(menu, /<ArtistMenu\b[^>]*\{id\}/, "the artist's sheet with their id (Share, kept, Out by id)");
  assert.match(menu, /playCollection\(\{ kind: 'artist', source, name, \.\.\.\(id \? \{ id \} : \{\}\) \}/, 'played by their id: a namesake never played for them');
});

// ---- LVA.4 (page run 9): the polls go. A list read that lands is told by the stream (`changed { store: "catalogue", ids: [ar-<n>] }`
// or `[la-<n>]`, a burst `stale: "artist" | "label"`), and the page reads what is on screen again.

/** Each `$effect` body of a page's file (the `$effect(() => {` to its closing brace). */
function effectBodies(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/\$effect(?:\.pre)?\(\s*\(\)\s*=>\s*\{/g)) {
    let d = 0;
    for (let k = m.index! + m[0].length - 1; k < text.length; k++) {
      if (text[k] === '{') d++;
      else if (text[k] === '}' && --d === 0) {
        out.push(text.slice(m.index!, k + 1));
        break;
      }
    }
  }
  return out;
}
/** What reads an artist or a label: their entity, their About, their lists. */
const READS = /\b(?:getArtistEntity|getArtistAbout|getArtistMissing|getArtistDiscogs|getRelatedArtists|getLabel|artistView)\(/;
/** Read by a timer still, and why, until its own run: none but these. */
const WAITS: Record<string, string> = {
  'lib/RelatedArtists.svelte': "its look is begun by its GET until the relations run's open (REL.8, batch 6) lands; no live tell of its end on trunk",
};

test("LVA.4: no setTimeout or setInterval reads an artist or a label outside the cache (LV8's scan, widened)", () => {
  const root = new URL('../../src/', import.meta.url);
  const found: string[] = [];
  for (const f of readdirSync(root, { recursive: true }).map((x) => String(x).replace(/\\/g, '/'))) {
    if (!/\.svelte$|\.svelte\.ts$/.test(f) || WAITS[f]) continue;
    for (const body of effectBodies(src(f))) if (/\b(?:window\.)?set(?:Timeout|Interval)\(/.test(body) && READS.test(body)) found.push(f);
  }
  assert.deepEqual(found, [], 'a poll reading an artist or a label');
});

test('LVA.4: a change told names an artist by their id, or all artists by a burst', () => {
  const names = artistsMod?.namesArtist as ((c: import('../../src/lib/entityCache.ts').Changed, id: string) => boolean) | undefined;
  assert.equal(typeof names, 'function', 'artistCache.namesArtist');
  const rows: [import('../../src/lib/entityCache.ts').Changed, boolean][] = [
    [{ store: 'catalogue', rev: 9, ids: [{ id: 'ar-231', op: 'changed' }] }, true],
    [{ store: 'catalogue', rev: 9, ids: [{ id: 'ar-262', op: 'merged', into: 'ar-231' }] }, false],
    [{ store: 'catalogue', rev: 9, ids: [{ id: 'la-301', op: 'changed' }] }, false],
    [{ store: 'catalogue', rev: 9, stale: 'artist' }, true],
    [{ store: 'catalogue', rev: 9, stale: 'label' }, false],
    [{ reset: 'artist' }, true],
    [{ area: 'favourites' }, false],
  ];
  for (const [c, yes] of rows) assert.equal(names!(c, 'ar-231'), yes, JSON.stringify(c));
});

test("LVA.4: the artist's Not in your library is read again when the stream tells the artist, never by a timer", () => {
  const body = src('lib/ArtistBody.svelte');
  assert.match(body, /on<Changed>\('changed', \(c\) => namesArtist\(c, told\) && void ask\(\)\)/);
  assert.doesNotMatch(body, /lookAgainAfter/);
});
