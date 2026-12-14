// A label's sheet and what it does (SCENARIOS-DC3 LBL.2, LBL.6, LBL.7, LBL.8, LBL.4, UPG.10; TP12, TP13's page halves): lib/LabelMenu,
// the artist sheet's pattern of kind `label`, drawn from the label's entity as the server answers it from its place (`from`), opened
// from the label's page (its ⋮), search's label rows, a record's About (a label chip's long-press) and, by its Go to, the track's
// menu. Play, Shuffle, Add to queue play the label's records (`Collection::Label`); Start radio stays within the label (`within
// { kind: "label" }`); Out everywhere and Take back are commands on the one path, each with its Undo; Settings' Out everywhere list
// shows labels beside artists (`GET /api/me/excluded-labels`). A kept address `crate:label:la-<n>` opens `label:la-<n>`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

async function tryImport<T>(path: string): Promise<T | null> {
  try {
    return (await import(path)) as T;
  } catch {
    return null;
  }
}
const actions = await tryImport<Record<string, any>>('../src/lib/labelActions.ts');
const labelPage = (await import('../src/lib/labelPage.ts')) as Record<string, any>;
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test("TP13, LBL.2: each action the server offers on a label does one thing, by its name; one it doesn't know does nothing", () => {
  assert.ok(actions?.labelActionOf, 'lib/labelActions.labelActionOf');
  const rows: [string, boolean, unknown][] = [
    ['play', false, { play: 'play' }],
    ['shuffle', false, { play: 'shuffle' }],
    ['add_to_queue', false, { play: 'last' }],
    ['start_radio', false, { radio: true }],
    ['add_to_playlist', false, { playlist: true }],
    ['favourite', false, { heart: true }],
    ['favourite', true, { heart: false }],
    ['out_everywhere', false, { out: true }],
    ['take_back', false, { out: false }],
    ['join', false, null],
  ];
  for (const [name, favorite, does] of rows) assert.deepEqual(actions.labelActionOf(name, favorite), does, `${name} (${favorite})`);
  assert.deepEqual(actions.labelCollection('la-301'), { kind: 'label', id: 'la-301' }, "what plays: the label's records (Collection::Label)");
});

test("LBL.7, LBL.8: Out everywhere and Take back say so with the command's Undo, the label by its title", () => {
  assert.ok(actions?.labelOutWords, 'lib/labelActions.labelOutWords');
  assert.equal(actions.labelOutWords('Warp', true), 'Warp out everywhere.');
  assert.equal(actions.labelOutWords('Ninja Tune (2)', false), 'Ninja Tune (2) back everywhere.');
  const store = source('excludedLabels.svelte.ts');
  assert.match(store, /const \{ result, undo, rev \} = on \? await excludeLabel\(id\) : await includeLabel\(id\);/);
  assert.match(store, /withUndo\(labelOutWords\(title, on\), \[undo\], \{ after: \(\) => \(loadExcludedLabels\(true\), labels\.refused\(id\)\) \}\);/);
  assert.match(store, /labels\.after\(id, rev\);/, "the label's sheet offers Take back once it is out (its entity read again at the command's rev)");
  const api = source('api.ts');
  assert.match(api, /export const getExcludedLabels = \(\) => quietly<LabelOuted\[\]>\('\/api\/me\/excluded-labels'\);/);
  assert.match(api, /export const excludeLabel = \(id: string\) =>\s*later<Answer<LabelOuted>>\(`\/api\/me\/excluded-labels\/\$\{encodeURIComponent\(id\)\}`, \{ method: 'PUT' \}/);
  assert.match(api, /export const includeLabel = \(id: string\) =>\s*later<Answer<LabelOuted>>\(`\/api\/me\/excluded-labels\/\$\{encodeURIComponent\(id\)\}`, \{ method: 'DELETE' \}/);
});

test('TP13, L6: Start radio from a label stays within the label; a label plays as a collection of its own', () => {
  assert.match(source('generated/Collection.ts'), /\{ "kind": "label", id: string, without\?: Array<string>, \}/, "Collection's label kind (the server's Collection::Label)");
  assert.match(source('generated/Within.ts'), /\{ "kind": "label", id: string, without\?: Array<string>, \}/, "a radio's within, the label (Within::Label)");
  assert.match(source('radioAsk.svelte.ts'), /export type RadioKind = [^;]*'label'/);
  assert.match(source('RadioSheet.svelte'), /label: 'label'/, '"Only this label"');
  const sheet = source('LabelSheet.svelte');
  assert.match(sheet, /openRadio\(\{ name: title, kind: 'label', within: collectionIn\(labelCollection\(id\)\), seed:/);
  assert.match(sheet, /playCollection\(labelCollection\(id\), does\.play, title\)/);
});

test("LBL.2, LBL.6: the label's sheet reads its entity from its place and draws only what it offers; the heart by its id", () => {
  const sheet = source('LabelSheet.svelte');
  assert.match(sheet, /const shown = labelEntityOf\(\(\) => \(\{ id, place: \{ from \} \}\)\);/);
  assert.match(sheet, /<LabelMenu\b[^>]*\{title\}[^>]*actions=\{e\.actions\}[^>]*links=\{e\.links\}/s);
  assert.match(sheet, /await favoriteLabel\(id, does\.heart\)/);
  assert.match(sheet, /setLabelOut\(id, title, does\.out\)/);
  assert.match(sheet, /if \(l\.name === 'go_label'\) return void viewOver\(l\.href\);/);
});

test("LBL.2: the label's sheet opens from its page's ⋮ (with its heart), search's label rows, a record's About and Go to in a track's menu", () => {
  const view = source('PlaylistView.svelte');
  assert.match(view, /if \(label\) return labelEntity \? \[\.\.\.\(labelHeart !== null \? \[heart\(labelHeart, toggleLabelFavorite\)\] : \[\]\), menu\(`Menu of \$\{title\}`, \(\) => \(labelMenuOpen = true\)\)\] : \[\];/);
  assert.match(view, /<LabelSheet id=\{label\} from="label" onclose=\{\(\) => \(labelMenuOpen = false\)\} \/>/);
  const results = source('GlobalResults.svelte');
  assert.match(results, /if \(labelOfRow\(it\)\) return \{ kind: 'label', id: labelOfRow\(it\)! \};/);
  assert.match(results, /\{@const m = shownMenu as Extract<Menu, \{ kind: 'label' \}>\}\s*<LabelSheet id=\{m\.id\} from="search" onclose=\{\(\) => \(menu = null\)\} \/>/);
  const about = source('AlbumAbout.svelte');
  assert.match(about, /<button class="chip" onclick=\{\(\) => openLabel\(l\)\} use:longpress=\{\(\) => l\.id && \(labelSheet = l\.id\)\}>/);
  assert.match(about, /<LabelSheet id=\{labelSheet\} from="record" onclose=\{\(\) => \(labelSheet = null\)\} \/>/);
  // LBL.4: Go to <label> in the track's menu, one per label of its record, from the record's own links (never by name).
  const track = source('TrackMenu.svelte');
  assert.match(track, /\{:else if e === 'goLabel'\}\s*\{#each labelLinks as l \(l\.href\)\}<MenuEntry icon=\{ICON_OF\.label\} label=\{l\.title\} onclick=\{\(\) => goToLabel\(l\)\} \/>\{\/each\}/);
  assert.match(source('menuTable.ts'), /\{ group: 'go', entries: \['goAlbum', 'goArtist', 'goLabel', 'goGenre', 'soundsLike', 'otherVersions'\] \}/);
});

test("LBL.7: Settings' Out everywhere lists labels beside artists, each to take back", () => {
  const taste = source('settings/TastePart.svelte');
  assert.match(taste, /loadExcludedLabels\(true\);/);
  assert.match(taste, /\{#if excludedLabels\.everywhere\?\.length\}<Item name="Labels" line="Out of every crate, radio, Autoplay and Discover" value=\{count\(excludedLabels\.everywhere\.length\)\} onclick=\{\(\) => openThing\('taste', LABELS\)\} \/>\{\/if\}/);
  assert.match(taste, /<Item name=\{l\.name \?\? l\.label\} line=\{l\.at \? `Since \$\{when\(l\.at\)\}` : null\}><button onclick=\{\(\) => setLabelOut\(l\.label, l\.name \?\? l\.label, false\)\}>Take back<\/button><\/Item>/);
});

test('UPG.10: a kept address of a label by its id opens its page; a word stays as it is', () => {
  assert.equal(typeof labelPage.labelAddress, 'function', 'lib/labelPage.labelAddress');
  const rows: [string, string][] = [
    ['crate:label:la-301', 'label:la-301'],
    ['crate:label:Warp', 'crate:label:Warp'],
    ['label:la-301', 'label:la-301'],
    ['crate:genre:Jazz', 'crate:genre:Jazz'],
  ];
  for (const [kept, opens] of rows) assert.equal(labelPage.labelAddress(kept), opens, kept);
  // Every read of the address's views (its own, a link's) goes through labelAddress before anything opens them.
  const reads = source('panel.svelte.ts').match(/q\.getAll\('view'\)(\.map\(labelAddress\))?/g) ?? [];
  assert.ok(reads.length > 0 && reads.every((r) => r.endsWith('.map(labelAddress)')), reads.join(' | '));
});

test("SD3 (page run 10's words): Discover's request row says the server's \"On its way\", never an approval word", () => {
  const d = readFileSync(new URL('../src/Discover.svelte', import.meta.url), 'utf8');
  assert.doesNotMatch(d, /'Approved'/);
  assert.match(d, /label=\{r\.status === 'pending' \? 'Requested' : ON_ITS_WAY\}/);
  assert.match(source('requestState.ts'), /export const ON_ITS_WAY = 'On its way';/);
});
