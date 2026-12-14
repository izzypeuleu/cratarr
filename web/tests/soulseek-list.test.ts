// Soulseek in Cratarr on the Requests page (decision 0099 and its amendment): what a record's row says, what can be
// ticked and what Fetch sends (lib/soulseekRules); the fetchers' lists, siblings, each where it is connected.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { approvePayload, folderLine, GROUPS, grouped, itemLine, itemTone, recordOf, refusalWord, refusedLine, searchable, tickable, trackLines, underWay } = await import('../src/lib/soulseekRules.ts');
const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

const folder = (user: string, lossless = true) => ({ user, dir: `Music\\${user}\\Late Set`, format: lossless ? 'flac' : 'mp3', lossless, free_slot: true, queue: 0, speed: 2_500_000, extra: 0 });
const item = (id: string, state: string, extra: Record<string, unknown> = {}) =>
  ({
    id,
    record: { record: 1, artist: 'M. Rivers', album: 'Late Set', year: 1998, request: 7 },
    state,
    folders: state === 'found' ? [folder('ann'), folder('bo', false)] : [],
    chosen: state === 'found' ? 0 : null,
    failed: [],
    misses: 0,
    due: 0,
    percent: 0,
    set_aside: [],
    ...extra,
  }) as Parameters<typeof itemLine>[0];

test('a Soulseek row names its record as lists serve it; an item 0.16 kept names none', () => {
  assert.equal(recordOf(item('a', 'found')), 'al-1');
  assert.equal(recordOf(item('b', 'waiting', { record: { record: 0, artist: 'M. Rivers', album: 'Late Set', request: 7 } })), null);
});

test("a record's row says where it stands", () => {
  assert.equal(folderLine(folder('ann')), 'FLAC · free slot · 2.5 MB/s · ann');
  assert.equal(folderLine({ ...folder('bob'), unchecked: 'No track lengths to check' }), 'No track lengths to check · FLAC · free slot · 2.5 MB/s · bob');
  assert.equal(itemLine(item('1', 'found')), 'M. Rivers · 1998 · FLAC · free slot · 2.5 MB/s · ann');
  assert.equal(itemLine(item('1', 'waiting')), 'M. Rivers · 1998 · Waiting to be searched');
  assert.equal(itemLine(item('1', 'waiting', { misses: 3, due: 1_000 + 86_400 }), 1_000), 'M. Rivers · 1998 · Not found · 3 times · again tomorrow');
  assert.equal(itemLine(item('1', 'fetching', { percent: 42.4 })), 'M. Rivers · 1998 · Fetching · 42%');
  assert.equal(itemLine(item('1', 'stuck', { why: 'No release to judge it by', set_aside: [{ user: 'x', path: 'p', why: {} }] })), 'M. Rivers · 1998 · No release to judge it by · 1 folder set aside');
});

test("a record held on its way says what it waits for, and goes back to its row's own words at its time", () => {
  const held = (state: string) => item('1', state, { why: 'AcoustID could not be reached', due: 1_900 });
  for (const state of ['approved', 'fetching', 'checking']) {
    assert.equal(itemLine(held(state), 1_000), 'M. Rivers · 1998 · AcoustID could not be reached · again in 15 minutes');
    assert.equal(itemTone(held(state), 1_000), 'warn');
  }
  assert.equal(itemLine(held('checking'), 1_900), 'M. Rivers · 1998 · Checking its files', 'being taken up again');
  assert.equal(itemTone(held('checking'), 1_900), null);
  // A why left from a folder before it, with no time to wait for, is not a hold.
  assert.equal(itemLine(item('1', 'approved', { why: 'bo is offline' }), 1_000), 'M. Rivers · 1998 · To be fetched');
});

test('the list is asked again soon for what is at work, not for what an outage holds', () => {
  const held = item('1', 'checking', { why: 'slskd could not be reached', due: 1_900 });
  assert.equal(underWay({ items: [item('1', 'checking')] }, 1_000), true);
  assert.equal(underWay({ items: [held] }, 1_000), false);
  assert.equal(underWay({ items: [held, item('2', 'fetching')] }, 1_000), true);
  assert.equal(underWay({ items: [held] }, 1_900), true, 'its time come');
});

test('only found records are ticked; Fetch sends the ticked, each with its picked folder', () => {
  const items = [item('a', 'found'), item('b', 'found'), item('c', 'waiting')];
  assert.deepEqual(items.map(tickable), [true, true, false]);
  assert.deepEqual(items.map(searchable), [false, false, true]);
  assert.deepEqual(approvePayload(items, new Set(['a', 'b', 'c']), { b: 1 }), [{ id: 'a' }, { id: 'b', folder: 1 }]);
});

test("the fetchers' lists show where each is connected; Soulseek's to administrators", async () => {
  const { listsShown } = await import('../src/lib/requestLists.ts');
  // No Queue (SCENARIOS-DC2 SD3: no request waits for anyone's yes).
  const ids = (admin: boolean, fetchers: string[]) => listsShown(admin, fetchers).map((l: { id: string }) => l.id);
  assert.deepEqual(ids(true, ['lidarr', 'soulseek']), ['mine', 'lidarr', 'soulseek']);
  assert.deepEqual(ids(true, ['soulseek']), ['mine', 'soulseek'], 'Soulseek without Lidarr');
  assert.deepEqual(ids(false, ['lidarr', 'soulseek']), ['mine', 'lidarr']);
  assert.deepEqual(ids(true, []), ['mine']);
});

test('a found record waiting for room or space says so; one picked by Cratarr reads as any picked one', () => {
  const f = { user: 'peer-a', dir: 'Music\peer-a\Tide Tables', format: 'flac', lossless: true, free_slot: true, queue: 0, speed: 1_500_000, extra: 0 };
  const glass = { record: 11, artist: 'Glass Harbour', album: 'Tide Tables', year: 2012, request: 7 };
  assert.equal(itemLine(item('1', 'found', { record: glass, why: 'Waits for space', folders: [f], chosen: null })), 'Glass Harbour · 2012 · FLAC · free slot · 1.5 MB/s · peer-a · Waits for space');
  assert.equal(itemLine(item('1', 'found', { record: glass, why: 'Waits for room', folders: [f], chosen: null })), 'Glass Harbour · 2012 · FLAC · free slot · 1.5 MB/s · peer-a · Waits for room');
  assert.ok(tickable(item('1', 'found', { why: 'Waits for room', folders: [f] })), 'an administrator may still pick it');
  // Picked by Cratarr (`auto`): the words of any picked record; waiting for its user's other record, said from the list.
  const picked = item('2', 'approved', { record: glass, folders: [f], chosen: 0, auto: true });
  const other = item('3', 'fetching', { folders: [f], chosen: 0, percent: 42 });
  assert.equal(itemLine(picked), 'Glass Harbour · 2012 · To be fetched');
  assert.equal(itemLine(picked, 0, [picked, other]), "Glass Harbour · 2012 · Waiting for peer-a's other record");
  assert.equal(itemLine(item('4', 'fetching', { record: glass, folders: [f], chosen: 0, percent: 42, auto: true })), 'Glass Harbour · 2012 · Fetching · 42%');
});

// LI1 (SCENARIOS-DC2; the owner, 2026-11-20 ~16:10: "something that is being looked for is not on its way"): the groups replaced by
// the owner's decision. Looking for it at the top, then Found, On its way (only what is really coming), Not found yet, Stuck, and
// Done (placed) folded at the end; each item in one group by its state, an empty group not shown, within a group as asked.
test('the list groups as the owner decided', () => {
  assert.deepEqual(
    GROUPS.map((g: { title: string; states: string[] }) => [g.title, g.states]),
    [
      ['Looking for it', ['searching']],
      ['Found', ['found']],
      ['On its way', ['approved', 'fetching', 'checking']],
      ['Not found yet', ['waiting']],
      ['Stuck', ['stuck']],
      ['Done', ['placed']],
    ],
  );
  for (const s of ['waiting', 'searching', 'found', 'approved', 'fetching', 'checking', 'placed', 'stuck'])
    assert.equal(GROUPS.filter((g: { states: string[] }) => g.states.includes(s)).length, 1, `${s} is in one group`);
  // Items in every state, in the list's order (as asked); a held one stays in its state's group (LI2).
  const items = [
    item('a', 'checking'),
    item('b', 'searching'),
    item('c', 'waiting', { misses: 2 }),
    item('d', 'found'),
    item('e', 'approved', { why: 'The server is short of space' }),
    item('f', 'placed'),
    item('g', 'fetching', { percent: 30 }),
    item('h', 'searching'),
    item('i', 'stuck'),
    item('j', 'waiting'),
  ];
  const ids = (list: typeof items) => grouped(list).map((g: { title: string; items: typeof items }) => [g.title, g.items.map((i) => i.id)]);
  assert.deepEqual(ids(items), [
    ['Looking for it', ['b', 'h']],
    ['Found', ['d']],
    ['On its way', ['a', 'e', 'g']],
    ['Not found yet', ['c', 'j']],
    ['Stuck', ['i']],
    ['Done', ['f']],
  ]);
  assert.deepEqual(ids([item('a', 'fetching'), item('b', 'searching')]), [
    ['Looking for it', ['b']],
    ['On its way', ['a']],
  ], 'never a Searching item under On its way; no empty group');
  // The page draws the list through these groups, none of its own.
  const panel = src('RequestsPanel.svelte');
  assert.ok(panel.includes('grouped(slskShown)'), 'RequestsPanel groups by grouped()');
  assert.ok(!panel.includes('{#each GROUPS'), 'no grouping of the panel\'s own');
});

// LI3 (SB21, F22; OQ-DC2-1 (a)): a placed item never leaves the list, by itself or by hand. Kept as history in Done, folded at the
// list's end, newest first; no Clear, and the page never asks the server to clear.
test('done folds with no clear', () => {
  const list = [item('p1', 'placed'), item('s', 'searching'), item('p2', 'placed'), item('w', 'waiting'), item('p3', 'placed')];
  const groups = grouped(list);
  const done = groups.at(-1);
  assert.equal(done.title, 'Done');
  assert.equal(done.folded, true, 'Done folds');
  assert.deepEqual(done.items.map((i: { id: string }) => i.id), ['p3', 'p2', 'p1'], 'newest first, every one kept');
  assert.ok(groups.slice(0, -1).every((g: { folded: boolean }) => !g.folded), 'only Done folds');
  const panel = src('RequestsPanel.svelte');
  assert.ok(!panel.includes('clearPlaced') && !/>Clear</.test(panel), 'no Clear');
  assert.ok(!src('soulseek.svelte.ts').includes('clearPlaced'));
  assert.ok(!src('api.ts').includes("request<import('./soulseekRules').SoulseekView>('/api/soulseek', { method: 'DELETE' })"), 'nothing asks to clear');
  // A folded group is a list's section (lib/Section), folded at first; the others are the list's groups.
  assert.ok(panel.includes('let slskDoneOpen = $state(false);'));
  assert.match(panel, /\{#if g\.folded\}\s*<Section title=\{g\.title\} count=\{plural\(g\.items\.length, 'record'\)\} bind:open=\{slskDoneOpen\}>/);
});

test("a picked record held by the floor says so, never its user's other record (as its request reads it)", () => {
  const f = { user: 'peer-a', dir: 'Music\peer-a\Tide Tables', format: 'flac', lossless: true, free_slot: true, queue: 0, speed: 1_500_000, extra: 0 };
  const held = item('5', 'approved', { folders: [f], chosen: 0, why: 'The server is short of space', due: 0 });
  const other = item('6', 'fetching', { folders: [f], chosen: 0, percent: 10 });
  assert.equal(itemLine(held, 1_000, [held, other]), 'M. Rivers · 1998 · The server is short of space');
});

// SKR3.2: each refused track says its own reason; the item's line counts them, why in one word each, and says when one waits for a
// word while the search goes on; held tracks show as held, a taken one as taken by hand.
const tracks = [1, 2, 3, 4].map((position) => ({ disc: 1, position, title: ['Dawn', 'Tide', 'Neap', 'Ebb'][position - 1] }));
const refusal = (position: number, why: string, extra: Record<string, unknown> = {}) => ({ disc: 1, position, user: 'ann', dir: 'Music\\ann\\Late Set', file: `0${position}.flac`, why, ...extra });
const partly = item('p', 'waiting', {
  tracks,
  held: [
    { disc: 1, position: 1, path: '/held/01.flac', user: 'ann', dir: 'd' },
    { disc: 1, position: 4, path: '/held/r/04.flac', user: 'bo', dir: 'e', note: 'Not lossless: it stops at 16 kHz', taken: { by: 'oz', at: 1 } },
  ],
  refused: [
    refusal(2, 'Not lossless: it stops at 16 kHz', { kept: '/held/refused-copies/1-2/02.flac' }),
    refusal(3, 'It is 3 s longer than the recording'),
    refusal(4, 'Not lossless: it stops at 16 kHz'),
  ],
});

test('a refusal says its rule in one word', () => {
  const words = [
    ['Not lossless: it stops at 16 kHz', 'lossy'],
    ['Re-encoded from a lower bitrate: it stops at 16 kHz', 're-encoded'],
    ['AcoustID knows this file as another recording (Tide (live))', 'recording'],
    ['It is 3 s longer than the recording', 'length'],
    ['It is 2 s shorter than the recording', 'length'],
    ["It is not in Soulseek's folder", 'missing'],
    ['12 frames would not decode', 'damaged'],
  ];
  for (const [why, word] of words) assert.equal(refusalWord(why), word, why);
});

test("each track shows its own standing: held, taken by hand, waiting for a word, refused and looked for again", () => {
  const lines = trackLines(partly).map((t) => [t.position, t.state, t.line]);
  assert.deepEqual(lines, [
    [1, 'held', 'Held'],
    [2, 'waits', 'Not lossless: it stops at 16 kHz · ann · waits for your word, other copies still looked for'],
    [3, 'refused', 'Looked for again · last refused: It is 3 s longer than the recording'],
    [4, 'taken', 'Taken by hand by oz: Not lossless: it stops at 16 kHz'],
  ]);
  assert.deepEqual(trackLines(item('w', 'waiting', { tracks })), [], 'nothing held or refused: no track lines');
});

test("the item's line counts its refused tracks, why in one word each, and says when one waits for a word", () => {
  assert.equal(refusedLine(partly), '2 tracks refused: lossy, length · waits for your word, still looking', 'a taken track no longer refused');
  assert.ok(itemLine(partly, 0).includes('2 tracks refused: lossy, length'), itemLine(partly, 0));
  const one = item('o', 'waiting', { tracks, refused: [refusal(3, 'It is 3 s longer than the recording')] });
  assert.equal(refusedLine(one), '1 track refused: length', 'none waits: no word asked');
  assert.equal(refusedLine(item('n', 'waiting')), null);
});

test('a waiting refused track offers Take this track anyway and Look for another copy, each sending its word on that track', () => {
  const panel = src('RequestsPanel.svelte');
  assert.match(panel, /label="Take this track anyway" onclick=\{\(\) => void takeSoulseekTrack\(i\.id, t\.disc, t\.position\)\}/);
  assert.match(panel, /label="Look for another copy" onclick=\{\(\) => void letGoSoulseekTrack\(i\.id, t\.disc, t\.position\)\}/);
  assert.match(panel, /\{#if t\.state === 'waits'\}/, 'only on a track waiting for a word');
  const api = src('api.ts');
  assert.match(api, /`\/api\/soulseek\/\$\{encodeURIComponent\(id\)\}\/track`, \{ disc, position, word \}/);
});

// A hold's wait in plain words (2026-12-06, the owner's screenshot: "again within the hour" for slskd's five minutes): under an
// hour it counts minutes; one rule for Soulseek's list and Health's missing tracks.
test('a wait under an hour counts its minutes, and both lists say it by one rule', async () => {
  const { againIn } = await import('../src/lib/soulseekRules.ts');
  const now = 1_000_000;
  assert.equal(againIn(now + 300, now), 'again in 5 minutes');
  assert.equal(againIn(now + 60, now), 'again in a minute');
  assert.equal(againIn(now + 20, now), 'again in a minute', 'a moment on reads as a minute, not "0 minutes"');
  assert.equal(againIn(now + 45 * 60, now), 'again in 45 minutes');
  assert.equal(againIn(now + 3 * 3600, now), 'again in 3 hours', 'an hour or more as before');
  assert.equal(againIn(now, now), null);
  assert.ok(!/export function againIn\(/.test(src('trackIntake.ts')), "trackIntake's own copy of againIn goes: it takes soulseekRules'");
});
