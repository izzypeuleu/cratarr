// RS01, the one record sheet, drawn from the record's one entity (SCENARIOS-DC1 RS1–RS8, RS12, RS14, RS23, CN8, CN13, TY1, RV8;
// DOMAIN-CORE §8): the page lays out what the server sends (its sections in order, its actions and links by section and group,
// the Play row as sent, the Head's words and the versions) and decides nothing of a record itself. Pure parts and source checks.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import type { ActionView } from '../src/lib/generated/ActionView';
import type { LinkView } from '../src/lib/generated/LinkView';
import type { Section } from '../src/lib/generated/Section';
import type { Version } from '../src/lib/generated/Version';

const { askAt, deviceItems, headChips, openerOf, PLACES, playRow, sectionsOf, stateLine, typeLine, versionLines } = await import('../src/lib/sheet/record.ts');
const { namesRecord } = await import('../src/lib/recordCache.ts');
const { when } = await import('../src/lib/settings/when.ts');
type Entity = import('../src/lib/recordCache.ts').RecordEntity;

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const sources = new Map<string, string>();
(function walk(dir: string) {
  for (const e of readdirSync(new URL(dir, SRC), { withFileTypes: true })) {
    const path = dir + e.name;
    if (e.isDirectory()) {
      if (path !== 'lib/generated') walk(path + '/');
    } else if (/\.(svelte|ts)$/.test(e.name)) sources.set(path, read(path));
  }
})('');
const shared = (f: string) => JSON.parse(readFileSync(new URL(`../../shared/${f}`, import.meta.url), 'utf8'));

function act(name: string, section: Section, more: Partial<ActionView> = {}): ActionView {
  return { name, title: name, icon: 'play', group: section === 'play' ? 'play' : 'library', section, method: 'POST', href: `/api/x/${name}`, ...more };
}
function link(name: string, group: LinkView['group'], href: string): LinkView {
  return { name, title: name, icon: 'user', group, section: 'go', href };
}
function entity(more: Partial<Entity> = {}): Entity {
  return {
    class: 'record',
    id: 'al-42',
    rev: 100,
    epoch: 'alice|User|Full|request|',
    properties: {
      type: { value: 'EP', by: [], versions: [] },
      type_why: '',
      title: { value: 'Night Ferry', by: [], versions: [] },
      artists: { value: [{ id: 'ar-1', name: 'Glass Harbour' }], by: [], versions: [] },
      credit: 'Glass Harbour',
      year: { value: 2019, by: [], versions: [] },
      labels: { value: [], by: [], versions: [] },
      cover: { value: null, by: [], versions: [] },
    },
    state: { is: 'had', words: 'In your library' },
    actions: [],
    sections: ['head'],
    entities: [],
    links: [],
    ...more,
  };
}

test('the Head draws the state as sent', () => {
  for (const s of shared('record-states.json').states as { is: Entity['state']['is']; words: string }[]) {
    const e = entity({ state: { is: s.is, words: s.words } });
    assert.equal(stateLine(e, when), s.words, `${s.is}: its words as sent`);
  }
  const at = Date.UTC(2025, 2, 3, 12) / 1000;
  const retired = entity({ state: { is: 'retired', words: 'Was in MORE until', at } });
  assert.equal(stateLine(retired, when), `Was in MORE until ${when(at)}`, 'its time said by the one when()');
  assert.deepEqual(headChips(entity()), ['Glass Harbour', 'EP', '2019'], 'artists by the one formatter, the type word, the year');
  assert.deepEqual(headChips(entity({ properties: { ...entity().properties, year: { value: null, by: [], versions: [] }, type: { value: null, by: [], versions: [] } } })), ['Glass Harbour', 'Record']);
  // No state word is written in the sheet: they come with the entity.
  for (const s of shared('record-states.json').states as { words: string }[]) {
    const words = s.words.split('{')[0];
    for (const [path, text] of sources) if (path.startsWith('lib/sheet/')) assert.ok(!text.includes(`'${words}`) && !text.includes(`>${words}`), `${path} writes "${words}"`);
  }
});

test('the Play row is drawn in the order sent: Want last, or first from Discover', () => {
  const row = [act('play', 'play'), act('shuffle', 'play'), act('want', 'play', { group: 'want' })];
  assert.deepEqual(playRow(entity({ actions: [act('move_to', 'library'), ...row] })).map((a) => a.name), ['play', 'shuffle', 'want']);
  const discover = [act('want', 'play', { group: 'want' }), act('play', 'play')];
  assert.deepEqual(playRow(entity({ actions: discover })).map((a) => a.name), ['want', 'play'], 'the page never reorders it');
  assert.deepEqual(playRow(entity({ actions: [act('requested', 'play', { group: 'want' })] })).map((a) => a.name), ['requested'], 'Requested in its place');
});

test('versions: copies and editions in one list, the line that plays marked and with no tap', () => {
  const v: Version[] = [
    { kind: 'copy', id: 'MUSIC', record: 'al-20', library: 'MUSIC', quality: 'MP3 320', plays: true },
    { kind: 'copy', id: 'IN', record: 'al-20', library: 'IN', quality: 'FLAC', plays: false, action: 'play_from' },
    { kind: 'edition', id: 'al-21', record: 'al-21', library: 'MORE', quality: 'FLAC', tracks: 12, plays: false, action: 'view' },
  ];
  const playFrom = act('play_from', 'library', { method: 'GET', href: '/api/albums/cratarr/al-20', fields: { from: 'IN' } });
  const lines = versionLines(entity({ id: 'al-20', entities: v, actions: [playFrom] }));
  assert.deepEqual(lines.map((l) => l.text), ['MUSIC · MP3 320 · plays', 'IN · FLAC', '12 tracks · MORE · FLAC']);
  assert.deepEqual(lines.map((l) => l.plays), [true, false, false], 'one line marked "plays"');
  assert.equal(lines[0].play, null);
  assert.equal(lines[0].open, null, 'the line that plays has no tap');
  assert.equal(lines[1].play, playFrom, "a tap on IN's plays from it: the server's Play from IN");
  assert.equal(lines[2].open, 'album:cratarr/al-21', 'a tap on the edition opens its record');
  assert.deepEqual(versionLines(entity({ entities: [v[1]] })).find((l) => l.play), undefined, 'no Play from sent: no tap');
  for (const l of lines) assert.doesNotMatch(l.text, /kb\/s/);
  assert.deepEqual(versionLines(entity()), [], 'a record of one version has no section');
});

// The owner's Prism (2026-12-06; trunk plans.md 8270ef0cc): a record not had whose two services' lists differ, each of 11 tracks, read
// "11 tracks" twice. Each Tracklist line names its sources, as the server sends them (VR4): two lines, both choosable, none chosen.
test("versions: a record not had's lists each name their sources, so two of one length never read alike", () => {
  const v: Version[] = [
    { kind: 'tracklist', id: 'musicbrainz:release:1aed', record: 'al-19098', tracks: 11, plays: false, action: 'use_this', sources: ['MusicBrainz'] },
    { kind: 'tracklist', id: 'discogs:release:152138', record: 'al-19098', tracks: 11, plays: false, action: 'use_this', sources: ['Discogs'] },
  ];
  const lines = versionLines(entity({ id: 'al-19098', entities: v }));
  assert.deepEqual(lines.map((l) => l.text), ['11 tracks · MusicBrainz', '11 tracks · Discogs']);
  assert.deepEqual(lines.map((l) => l.plays), [false, false], 'none chosen for them');
  const both = versionLines(entity({ entities: [{ ...v[0], sources: ['MusicBrainz', 'Bandcamp'] }, v[1]] }));
  assert.equal(both[0].text, '11 tracks · MusicBrainz, Bandcamp', 'the sources that agree, together');
});

test('the Library section draws what is sent, in its groups, each entry naming its copy as the server words it', () => {
  const sent = [
    act('play', 'play'),
    act('move_to', 'library', { title: 'Move to MORE from MUSIC', group: 'library', fields: { from: 'MUSIC', to: 'MORE' } }),
    act('save_to', 'library', { title: 'Save to Your music from MUSIC', group: 'library' }),
    act('delete_from', 'library', { title: 'Delete from MUSIC', group: 'remove', confirm: ['Delete from MUSIC?'] }),
    act('play_from', 'library', { title: 'Play from IN', group: 'library' }),
    act('favourite', 'go', { title: 'Favourite', group: 'feel' }),
  ];
  const links = [link('view', 'go', 'album:cratarr/al-42'), link('web_search', 'know', 'https://duckduckgo.com/?q=x')];
  const e = entity({ actions: sent, links, sections: ['head', 'play', 'library', 'go'] });
  const parts = sectionsOf(e);
  assert.deepEqual(parts.map((p) => p.section), ['library', 'go'], "the entity's sections in order, after the Head and the Play row");
  const library = parts[0].cards;
  assert.deepEqual(library.map((c) => c.group), ['library', 'remove'], "the groups' order");
  assert.deepEqual(library.flatMap((c) => c.items.map((i) => i.title)), ['Move to MORE from MUSIC', 'Save to Your music from MUSIC', 'Play from IN', 'Delete from MUSIC'], 'the titles as sent');
  assert.deepEqual(library[1].items[0].action?.confirm, ['Delete from MUSIC?'], 'its confirm with it, asked first');
  assert.deepEqual(parts[1].cards.map((c) => [c.group, c.items.map((i) => i.name)]), [['go', ['view']], ['feel', ['favourite']], ['know', ['web_search']]], 'links beside actions, by group');
  assert.deepEqual(sectionsOf(entity({ sections: ['head', 'play'] })), [], 'an entry the server did not send is never drawn');
});

// RS1's `page` place counts its opener's libraries: the record's own page sends where it was opened from, derived from the panel
// stack (2026-11-21: not threaded through the album panel's 44 openers). What the panel views below the record
// names it first, else the page it shows over; Home and the rest send none, so the server's Library fallback stays.
test("the record page's opener: the stack-to-place table", () => {
  const table: [string | null, string, boolean, string | undefined][] = [
    ['artist:cratarr/ar-12', 'library', false, 'artist'],
    ['artist-tracks:cratarr/ar-12', 'discover', false, 'artist'],
    ['crate:cr-4', 'home', false, 'crate'],
    ['label:la-5', 'library', false, 'label'],
    ['server-playlist:jf/123', 'library', false, 'playlist'],
    ['pl-9', 'library', false, 'playlist'],
    ['artist:cratarr/ar-12', 'library', true, 'artist'],
    [null, 'library', true, 'search'],
    [null, 'library', false, 'library'],
    [null, 'discover', false, 'discover'],
    [null, 'crates', false, 'crate'],
    [null, 'playlists', false, 'playlist'],
    [null, 'health', false, 'problem'],
    [null, 'home', false, undefined],
    [null, 'settings', false, undefined],
    ['downloads:all', 'downloads', false, undefined],
  ];
  for (const [below, page, searching, want] of table) assert.equal(openerOf(below, page, searching), want, `${below} over ${page}${searching ? ', searching' : ''}`);
  for (const p of table.map((t) => t[3]).filter(Boolean)) assert.ok((PLACES as readonly string[]).includes(p!), `${p} is a when-table place`);
  // The prefixes are the panel's own.
  const panel = read('lib/panel.svelte.ts');
  for (const prefix of ["const ARTIST = 'artist:'", "const ARTIST_TRACKS = 'artist-tracks:'", "const SERVER_PLAYLIST = 'server-playlist:'"]) assert.ok(panel.includes(prefix), prefix);
  assert.ok(read('lib/crates.svelte.ts').includes("export const CRATE = 'crate:'") && read('lib/labelPage.ts').includes("export const LABEL = 'label:'"));
  // The record page's ⋮ sends it.
  assert.match(read('lib/PlaylistView.svelte'), /<RecordMenu id=\{album\.id\} from="page" opener=\{openerOf\(viewedBelow\(\), pageHere\(\), pageView\.query\.trim\(\) !== ''\)\}/);
});

// VR39, OQ-VR-9 (c): while a not-had record's year has versions and none is chosen, the Head shows no year until a hand picks.
test('the Head shows no year while the sources differ', () => {
  const differs = entity({ properties: { ...entity().properties, year: { value: null, by: [], versions: [{ value: 2014, by: ['musicbrainz'] }, { value: 2015, by: ['discogs'] }] } } });
  assert.deepEqual(headChips(differs), ['Glass Harbour', 'EP'], 'no year, and no version said in the Head');
});

// VR39 (`type_why`): the record's type is said with what it is by, in the server's words, where its facts are judged against their
// sources: one top Item, "Type", in the References sheet's Group (2026-11-21: no tappable Head chip exists; no new
// pattern, no new words). A type with no value and no why shows no Item.
test("the References sheet says the record's type and what it is by", () => {
  const p = (value: string | null, why: string) => ({ ...entity().properties, type: { value, by: [], versions: [] }, type_why: why });
  assert.equal(typeLine(p('ep', 'by its sources')), 'EP · by its sources');
  assert.equal(typeLine(p('album', 'by the picked list')), 'Album · by the picked list');
  assert.equal(typeLine(p('album', 'by the release type rule')), 'Album · by the release type rule');
  assert.equal(typeLine(p(null, '')), null, 'none until a hand picks: no Item');
  const sheet = read('lib/RecordReferences.svelte');
  assert.match(sheet, /\{#if typeSaid\}<Item name="Type" line=\{typeSaid\} \/>\{\/if\}/);
});

// LOOKUPS Found 10, RV12: a Confirm or a pasted link answers with the record's read (`task`), whose findings reach the page by
// `changed` for the record: the References sheet reads them again as they land.
test('the References sheet reads again when its record changes', () => {
  assert.ok(namesRecord({ rev: 3, ids: [{ id: 'al-42', op: 'changed' }] }, 'al-42'));
  assert.ok(!namesRecord({ rev: 3, ids: [{ id: 'al-43', op: 'changed' }] }, 'al-42'));
  assert.ok(!namesRecord({ rev: 3 }, 'al-42'));
  const sheet = read('lib/RecordReferences.svelte');
  assert.match(sheet, /on<Changed>\('changed', \(c\) => namesRecord\(c, album\) && again\+\+\)/);
});

// RS25 (decision 0034, "Primary should get an extra step in the confirmation"): an action's yeses are the server's steps, asked in
// order before anything is sent; a no at any step sends nothing. The page works out no step of its own.
test('main library: two asks, then one send', () => {
  const main = act('delete_from', 'library', { title: 'Delete from MUSIC', group: 'remove', confirm: ['Delete from MUSIC?', 'MUSIC is your main library. Delete it anyway?'] });
  const other = act('delete_from', 'library', { title: 'Delete from IN', group: 'remove', confirm: ['Delete from IN?'] });
  assert.deepEqual([askAt(main, 0), askAt(main, 1), askAt(main, 2)], ['Delete from MUSIC?', 'MUSIC is your main library. Delete it anyway?', null], 'two asks, then nothing left: sent');
  assert.deepEqual([askAt(other, 0), askAt(other, 1)], ['Delete from IN?', null], 'one ask for a library that is not the main one');
  assert.equal(askAt(act('play', 'play'), 0), null, 'no yes asked: sent at once');
  const sheet = read('lib/sheet/Record.svelte');
  // Each step's words are the server's; the action is sent only once no step is left, and Cancel at any step sends nothing.
  assert.ok(sheet.includes('askAt(a, askStep)'), 'the ask shows the step it is at');
  assert.match(sheet, /askAt\(a, askStep \+ 1\) \? askStep\+\+ : void runs\.once\(/, 'a further step asks again; the last one sends');
  const script = sheet.slice(sheet.indexOf('<script'), sheet.indexOf('</script>'));
  assert.ok(!/library_kind|\.kind === 'main'/.test(script), 'the page reads no library kind to decide a step');
});

test('View is the server\'s link alone: none on the record\'s own page', () => {
  const page = entity({ links: [link('go_artist', 'go', 'artist:cratarr/ar-1')], sections: ['head', 'go'] });
  assert.ok(!sectionsOf(page).flatMap((p) => p.cards.flatMap((c) => c.items)).some((i) => i.name === 'view'));
  const sheet = read('lib/sheet/Record.svelte');
  assert.doesNotMatch(sheet, /viewName\(|ENTRY_WORDS\.view/, 'the sheet names no View of its own');
});

test('on this device: the server\'s actions, the device\'s own holding', () => {
  const sent = [act('download', 'device', { title: 'Download…', group: 'take' }), act('sync', 'device', { title: 'Sync to this device', group: 'take', method: 'GET' })];
  const e = entity({ actions: sent, sections: ['head', 'device'] });
  assert.deepEqual(deviceItems(e, { inApp: false, keeps: false }), [], 'never the section in a browser');
  assert.deepEqual(deviceItems(e, { inApp: true, keeps: true }).map((i) => i.name), ['remove_from_device'], 'kept here: Remove from this device');
  assert.deepEqual(deviceItems(e, { inApp: true, keeps: false }).map((i) => i.name), ['sync', 'download'], 'not kept: Sync and Download…, as sent');
  assert.deepEqual(deviceItems(entity(), { inApp: true, keeps: true }), [], 'the server sent none (carol): no section, kept or not');
});

test('every record opener opens the one sheet with its place', () => {
  const words: string[] = shared('when.json').places.map((p: { from: string }) => p.from);
  assert.deepEqual([...PLACES].sort(), [...new Set([...words, 'label'])].sort(), "the page's places are the when-table's words");
  let mounts = 0;
  for (const [path, text] of sources) {
    // The one sheet, mounted as every kind's sheet is named (AlbumMenu, TrackMenu…): `import RecordMenu from './sheet/Record.svelte'`.
    for (const m of text.matchAll(/<RecordMenu\b((?:=>|[^>])*?)\/>/g)) {
      mounts++;
      const from = m[1].match(/\bfrom=(?:"([a-z]+)"|\{(\w+)\})/);
      assert.ok(from, `${path}: a record opener without its place`);
      if (from[1]) assert.ok(PLACES.includes(from[1]), `${path}: "${from[1]}" is no place`);
      assert.match(m[1], /\bid=/, `${path}: a record by its id`);
    }
    // The sheet other servers' albums and this device's music keep: a Cratarr record goes to the one sheet first.
    if (/<AlbumMenu\b/.test(text)) assert.ok(/\{[#:](?:else )?if [^}\n]*\bopensRecord\(/.test(text), `${path}: a Cratarr record opened on the old sheet`);
  }
  assert.ok(mounts >= 10, `the openers moved: ${mounts}`);
  for (const f of ['lib/HealthPanel.svelte', 'lib/RecordProblemSheet.svelte', 'lib/HealthIncoming.svelte']) assert.doesNotMatch(read(f), /<AlbumMenu\b/, `${f}: only Cratarr's records`);
});

test('the sheet and the cache take the generated types; api.ts declares none of them', () => {
  for (const f of ['lib/sheet/record.ts', 'lib/sheet/Record.svelte', 'lib/recordCache.ts']) assert.match(read(f), /from '\.\.?\/(?:\.\.\/)?(?:lib\/)?generated\//, `${f} imports from generated/`);
  const api = read('lib/api.ts');
  for (const t of ['Entity', 'RecordProperties', 'ActionView', 'LinkView', 'Version', 'Shown', 'RecordRow', 'RecordCard', 'RecordChip', 'Section', 'FactView']) {
    assert.doesNotMatch(api, new RegExp(`export (?:type|interface) ${t}\\b`), `api.ts declares ${t}`);
  }
});

/** What decides a record's rights on the page; each left only where its own run removes it (named). */
const RIGHTS = /\.deletable\b|\.keepable\b|\.keep_to\b|\.replace_into\b|\bmayEdit\b|\boffersOf\b|\boffersIn\b|\bmay_request\b/g;
const WAITING: Record<string, string> = {
  'lib/copiesRule.ts': "offersOf: no page caller since RS15 (SCENARIOS-SR); it goes with its tests, then CN12 drops AlbumCopy's rights",
  'Discover.svelte': "RV7: Discover's sheet, on the server's /api/listed",
  'lib/bandcampWant.svelte.ts': "RV7: DiscoverEntries' reading, moved as it was so the sheet and the bar share one Want",
};
test('the page reads no right for a record', () => {
  const found = new Map<string, number>();
  for (const [path, text] of sources) {
    // Settings' libraries (a library's own `keep_to`) and the visuals' patch graph (a node's `deletable`) hold no record.
    if (path.startsWith('lib/settings/') || path.startsWith('lib/visuals/')) continue;
    const n = [...text.matchAll(RIGHTS)].length;
    if (n) found.set(path, n);
  }
  for (const [path] of found) assert.ok(path in WAITING, `${path} decides a record's right on the page`);
  for (const path of Object.keys(WAITING)) assert.ok(found.has(path), `${path} reads no right any more: take it off the waiting list`);
  // The record's sheet, its cache and the sheet other servers' albums keep read no role or permission at all (CN8).
  for (const f of ['lib/sheet/Record.svelte', 'lib/sheet/record.ts', 'lib/recordCache.ts', 'lib/cache.svelte.ts', 'lib/AlbumMenu.svelte', 'lib/HealthIncoming.svelte']) {
    assert.doesNotMatch(read(f), /\bme\.admin\b|\bpermissions\.request\b|\b(?:copyPlaying|copyLines|playFromEntries|moveEntries|replaceEntries|deleteEntries|adds)\(/, `${f} reads a right`);
  }
});

test("no record entry's words or icon are written in the sheet: they are the server's table", () => {
  const sheet = read('lib/sheet/Record.svelte') + read('lib/sheet/record.ts');
  for (const e of shared('entries.json').entries as { name: string; title: string; icon: string }[]) {
    // A title with a blank by its words before it ("Move to "), one that starts with its blank by its words after it (" not in
    // this crate", SCENARIOS-DC1b's track entries), any other whole.
    const first = e.title.startsWith('{');
    const words = first ? e.title.slice(e.title.indexOf('}') + 1) : e.title.split('{')[0];
    // A title that is its blank alone ("{name}": a source's link, RV9) has no words of its own to write.
    if (!words) continue;
    const quotes = first
      ? ["'", '"', '<'].map((end) => ['', end])
      : e.title.includes('{')
        ? ["'", '"', '>'].map((o) => [o, ''])
        : [["'", "'"], ['"', '"'], ['>', '<']];
    for (const [open, end] of quotes) assert.ok(!sheet.includes(`${open}${words}${end}`), `the sheet writes "${words}" (${e.name})`);
  }
});

test('out of reach a record opens the sheet it opens today, until the server marks what works away (RS8, RS17: held)', () => {
  const sheet = read('lib/sheet/Record.svelte');
  assert.match(sheet, /export const opensRecord = \(source: string\) => source === OWN && !reach\.away;/);
});

test('times are said by one when(), with the year when not this year', () => {
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 14, 5).getTime() / 1000;
  assert.doesNotMatch(when(today), /\d{4}/, 'today: its time');
  assert.match(when(today), /14|2/);
  const thisYear = new Date(now.getFullYear(), now.getMonth() === 9 ? 8 : 9, 2, 12).getTime() / 1000;
  assert.doesNotMatch(when(thisYear), new RegExp(String(now.getFullYear())), 'this year: no year');
  const lastYear = new Date(now.getFullYear() - 1, 2, 3, 12).getTime() / 1000;
  assert.match(when(lastYear), new RegExp(String(now.getFullYear() - 1)), 'last year: with its year');
  // Every caller takes the year rule with it (L14): named here, so a new one is seen.
  const callers = [...sources].filter(([, t]) => /import \{[^}]*\b(?:when|lastSeen)\b[^}]*\} from '(?:\.\/|\.\.\/)*(?:lib\/)?(?:settings\/)?when'/.test(t)).map(([p]) => p).sort();
  assert.deepEqual(callers, [
    'Discover.svelte',
    'Health.svelte',
    'lib/PlayersSettings.svelte',
    'lib/QueuesSheet.svelte',
    'lib/RecordReferences.svelte',
    'lib/RequestsPanel.svelte',
    'lib/recordPage.ts',
    'lib/requestStory.ts',
    'lib/settings/AccountPart.svelte',
    'lib/settings/ConnectionsPart.svelte',
    'lib/settings/DiagnosticsPart.svelte',
    'lib/settings/HomeAssistantPart.svelte',
    'lib/settings/KeyGroup.svelte',
    'lib/settings/McpPart.svelte',
    'lib/settings/SpotifyPart.svelte',
    'lib/settings/TastePart.svelte',
    'lib/settings/UsersPart.svelte',
    'lib/sheet/Record.svelte',
    'lib/sheet/record.ts',
  ]);
});

// VR49 (SCENARIOS-VR01.md VR49): a record's secondary types are one set, each word with the sources that say it, in the order the
// server sends them; "References' Type item names each word's sources". Never: a secondary shown without its sources where sources
// are shown; any rank. The server's `RecordProperties.secondary` (DC1a.3b); none: no secondaries.
test("VR49: References names each secondary type with the sources that say it, in the order sent", async () => {
  const { secondaryLines } = (await import('../src/lib/sheet/record.ts')) as unknown as {
    secondaryLines?: (p: Entity['properties']) => { name: string; line: string }[];
  };
  assert.equal(typeof secondaryLines, 'function', 'sheet/record secondaryLines');
  const p = (secondary?: { value: string; by: string[] }[]) => ({ ...entity().properties, ...(secondary ? { secondary } : {}) });
  assert.deepEqual(secondaryLines!(p([{ value: 'live', by: ['musicbrainz', 'discogs'] }, { value: 'remix', by: ['discogs'] }])), [
    { name: 'Live', line: 'MusicBrainz, Discogs' },
    { name: 'Remix', line: 'Discogs' },
  ]);
  assert.deepEqual(secondaryLines!(p([{ value: 'soundtrack', by: ['musicbrainz'] }, { value: 'compilation', by: ['rule'] }])), [
    { name: 'Soundtrack', line: 'MusicBrainz' },
    { name: 'Compilation', line: 'the release type rule' },
  ]);
  assert.deepEqual(secondaryLines!(p([{ value: 'live', by: ['hand'] }])), [{ name: 'Live', line: 'set by hand' }]);
  assert.deepEqual(secondaryLines!(p()), [], 'none sent: none shown');
  const sheet = read('lib/RecordReferences.svelte');
  assert.match(sheet, /\{#if typeSaid\}<Item name="Type" line=\{typeSaid\} \/>\{\/if\}\n\s*\{#each secondaries as s \(s\.name\)\}<Item name=\{s\.name\} line=\{s\.line\} \/>\{\/each\}/);
});

// RV9: the record's page and RS01 draw one entity. The page's head reads the cache's record (`['record', id, epoch]`, the place it
// was opened from); its header's actions (the preview's, Want or Requested) are that entity's Play row; it reads none of AlbumView's
// record state, which leaves AlbumView with this, but for `not_had` (0.19.9 fix 8, as the server's RV9): it is there so the page
// knows a record not had before the entity comes, its rows never "Missing file" meanwhile. CN13: its record health is the
// server's to give or refuse, never `me.admin`'s.
test("the record's page draws its head from the record's one entity, and reads no right for it (RV9, CN13)", () => {
  const view = read('lib/PlaylistView.svelte');
  assert.match(view, /\brecordOf\(/, 'the head reads the cache');
  assert.match(view, /\bplayRow\(/, "its header's actions are the entity's");
  for (const f of ['was_until', 'have', 'request', 'sources', 'editions']) {
    assert.doesNotMatch(view, new RegExp(`\\b(?:r|albumHead\\??)\\.${f}\\b`), `the page reads AlbumView's ${f}`);
  }
  for (const line of view.split('\n')) {
    if (/\bme\.admin\b/.test(line)) assert.doesNotMatch(line, /\balbum\b|\brecordHealth\b|\bnotHad\b/, `a record's right on the page: ${line.trim()}`);
  }
});
