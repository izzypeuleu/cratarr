// The Library's release types in three layers (lib/recordTypeRules; the owner, 2026-10-31): the picker offers the Type
// axis as the server counts it, reads the Type rows only (one type's name, else Selected types), a pick replaces them;
// rows saved before the layers read once as the layers have them; the Filter sheet says "or" within the release types.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { ALL, SELECTED, tapTakes, layerIn, layeredRows, recordWord, recordsTitle, recordsWord, rowsOfType, typeLabel, typeOfRows, typeOptions, typesLadder, typesSaid, typesShown } = await import('../src/lib/recordTypeRules.ts');

const row = (values: string[], not = false) => ({ axis: 'type', not, value: { kind: 'any_of' as const, values } });
// The layers as the Type axis says them: release types 1, extra types 2, Classical 3; and the label read with them.
const LAYERS = layerIn({
  values: ['Album', 'EP', 'Single', 'Live', 'Compilation', 'Soundtrack', 'DJ-mix', 'Mixtape/Street', 'Classical'],
  layers: [1, 1, 1, 2, 2, 2, 2, 2, 3],
});
const shown = (on: Parameters<typeof typesShown>[0]) => typesShown(on, LAYERS);

test("the picker offers Records, then the axis's types with records, in its order, with their counts", () => {
  const options = typeOptions({ values: ['Album', 'Live', 'Classical', 'Broadcast', 'Single'], counts: [2100, 230, 180, 0, 95] });
  assert.deepEqual(options, [
    { id: ALL, label: 'Records', apart: 'All' },
    { id: 'Album', label: 'Albums', count: 2100 },
    { id: 'Live', label: 'Live', count: 230 },
    { id: 'Classical', label: 'Classical', count: 180 },
    { id: 'Single', label: 'Singles', count: 95 },
  ]);
  assert.deepEqual(typeOptions(null), [{ id: ALL, label: 'Records', apart: 'All' }], 'before the axis: Records only');
});

test('types named in the plural where it reads so, else as they are', () => {
  assert.deepEqual(['Album', 'EP', 'Single', 'Broadcast', 'Compilation', 'DJ-mix', 'Mixtape/Street', 'Spokenword', 'Audio drama', 'Live', 'Other', 'Classical', 'Something new'].map(typeLabel), [
    'Albums', 'EPs', 'Singles', 'Broadcasts', 'Compilations', 'DJ-mixes', 'Mixtapes', 'Spoken word', 'Audio dramas', 'Live', 'Other', 'Classical', 'Something new',
  ]);
});

test('the label reads the Type rows only: none Records, one plain value its name, anything else Selected types', () => {
  assert.equal(shown([]), 'Records');
  assert.equal(shown([row(['Album'])]), 'Albums');
  assert.equal(shown([row(['Live'])]), 'Live');
  assert.equal(shown([row(['Album', 'EP'])]), SELECTED);
  assert.equal(shown([row(['Compilation'], true)]), 'Records excl.', 'Not: Records, some left out');
  assert.equal(shown([row(['Album']), row(['Live'])]), SELECTED, 'two rows');
  assert.equal(shown([{ axis: 'type', not: false, value: { kind: 'all_of', values: ['Live'] } }]), SELECTED);
  assert.equal(typeOfRows([row(['Album', 'EP'])]), null, 'Selected types ticks nothing');
});

test('a pick is its one row, Records none, and reads back as itself', () => {
  assert.deepEqual(rowsOfType(ALL), []);
  assert.deepEqual(rowsOfType('Live'), [row(['Live'])]);
  for (const t of [ALL, 'Album', 'Live', 'Classical']) assert.equal(typeOfRows(rowsOfType(t)), t);
});

test('rows saved before the layers: Incomplete leaves them, the old Other becomes any of Other', () => {
  const year = { axis: 'year', not: false, value: { kind: 'range' as const, min: 1990, max: null } };
  assert.deepEqual(layeredRows([row(['Incomplete'])]), []);
  assert.deepEqual(layeredRows([row(['Album', 'Incomplete']), year]), [row(['Album']), year]);
  assert.deepEqual(layeredRows([row(['Album', 'EP', 'Single', 'Compilation', 'Incomplete', 'Classical'], true)]), [row(['Other'])]);
  assert.deepEqual(layeredRows([row(['Album', 'EP', 'Single', 'Compilation'], true)]), [row(['Other'])], 'the Other from before Incomplete');
  assert.deepEqual(layeredRows([row(['Compilation'], true)]), [row(['Compilation'], true)], 'a Not of its own stays');
  assert.deepEqual(layeredRows([row(['Live'])]), [row(['Live'])]);
});

test('the Filter sheet says "or" within a layer and "and" across, as the server reads them', () => {
  const axis = { values: ['Album', 'Live', 'Classical', 'EP', 'Compilation'], layers: [1, 2, 3, 1, 2] };
  const said = (v: string[]) => typesSaid(v, layerIn(axis));
  assert.equal(said(['Album', 'EP']), 'Album or EP');
  assert.equal(said(['Album', 'Live']), 'Album and Live');
  assert.equal(said(['Live', 'Album', 'Classical', 'EP']), 'Album or EP and Live and Classical');
  assert.equal(said(['Compilation', 'Live']), 'Compilation or Live', 'one layer: either');
  assert.equal(typesSaid(['Album', 'EP'], layerIn(null)), 'Album and EP', 'no layers known: each its own');
});

test('records are named by their one release type, else records (the owner, 2026-11-01)', () => {
  assert.equal(recordWord('ep'), 'EP');
  assert.equal(recordWord('album'), 'album');
  assert.equal(recordWord('other'), 'record', 'Other names no kind');
  assert.equal(recordWord(null), 'record');
  assert.equal(recordsWord(['single', 'single']), 'single');
  assert.equal(recordsWord(['album', 'ep']), 'record');
  assert.equal(recordsWord(['album', undefined]), 'record', 'one without a type: records');
  assert.equal(recordsWord([]), 'record');
  assert.equal(recordsTitle(['ep']), 'EPs');
  assert.equal(recordsTitle(['album', 'album']), 'Albums');
  assert.equal(recordsTitle(['album', 'single']), 'Records');
});

test('the picker ticks every type the rows select (the owner, 2026-11-02; its gestures APP-1, below)', async () => {
  const { typesTicked } = await import('../src/lib/recordTypeRules.ts');
  const row = (values: string[], not = false) => ({ axis: 'type', not, value: { kind: 'any_of' as const, values } });
  assert.deepEqual(typesTicked([]), [ALL]);
  assert.deepEqual(typesTicked([row(['Album'])]), ['Album']);
  assert.deepEqual(typesTicked([row(['Album', 'EP']), row(['Live'])]), ['Album', 'EP', 'Live']);
  assert.deepEqual(typesTicked([row(['Album']), row(['Live'], true)]), ['Album'], 'what a Not row leaves out is not ticked');
});

// APP-1 (the owner, 2026-12-03): a left-out type shows struck through; from off a tap takes a type in (alone while one or none
// is ticked, beside them while several are), a long-press leaves it out; either gesture on one taken in or left out turns it
// off. Nothing drops a Type row it does not change.
test('APP-1: the picker shows what the Type rows leave out, and no gesture drops a row it does not change', async () => {
  const { typesLeftOut, typeGesture: gestureIn, ALL } = await import('../src/lib/recordTypeRules.ts');
  // The layers as the Type axis says them: release types 1, extra types 2, Classical 3.
  const layers = layerIn({ values: ['Album', 'EP', 'Classical', 'Live', 'Compilation', 'Soundtrack'], layers: [1, 1, 3, 2, 2, 2] });
  const typeGesture = (on: Parameters<typeof gestureIn>[0], id: string, g: 'tap' | 'hold') => gestureIn(on, id, g, layers);
  const all = (values: string[]) => ({ axis: 'type', not: false, value: { kind: 'all_of' as const, values } });
  assert.deepEqual(typesLeftOut([]), []);
  assert.deepEqual(typesLeftOut([row(['Album']), row(['Classical', 'Live'], true)]), ['Classical', 'Live']);
  // From off: a long-press leaves out, into the Not row of its own layer there is, else a row of its own. A Not row's values
  // of two layers leave out only what has both ("not live classical"), never each of them.
  assert.deepEqual(typeGesture([row(['Album'])], 'Classical', 'hold'), [row(['Album']), row(['Classical'], true)]);
  assert.deepEqual(typeGesture([row(['Album']), row(['Classical'], true)], 'Live', 'hold'), [row(['Album']), row(['Classical'], true), row(['Live'], true)]);
  assert.deepEqual(typeGesture([row(['Album']), row(['Live'], true)], 'Compilation', 'hold'), [row(['Album']), row(['Live', 'Compilation'], true)], 'one layer: neither');
  assert.deepEqual(typeGesture([], 'Classical', 'hold'), [row(['Classical'], true)], 'from Records: everything but Classical');
  // From off: a tap picks alone while one or none is ticked, the Not rows kept; beside them while several are.
  assert.deepEqual(typeGesture([row(['Album']), row(['Classical'], true)], 'EP', 'tap'), [row(['EP']), row(['Classical'], true)]);
  assert.deepEqual(typeGesture([row(['Classical'], true)], 'EP', 'tap'), [row(['Classical'], true), row(['EP'])]);
  assert.deepEqual(typeGesture([row(['Album', 'EP']), row(['Classical'], true)], 'Live', 'tap'), [row(['Album', 'EP', 'Live']), row(['Classical'], true)]);
  // Taken in or left out: either gesture turns it off; a row left empty goes.
  for (const g of ['tap', 'hold'] as const) {
    assert.deepEqual(typeGesture([row(['Album']), row(['Classical'], true)], 'Classical', g), [row(['Album'])], `${g} on a left-out type`);
    assert.deepEqual(typeGesture([row(['Album', 'EP']), row(['Classical'], true)], 'EP', g), [row(['Album']), row(['Classical'], true)], `${g} on a type taken in`);
    assert.deepEqual(typeGesture([row(['Album']), row(['Classical'], true)], 'Album', g), [row(['Classical'], true)], `${g} on the one taken in`);
  }
  // Never: a Not row (or a row of the Filter sheet's) dropped by a gesture on another type.
  const sheet = [all(['Live', 'Compilation']), row(['Classical'], true)];
  assert.deepEqual(typeGesture(sheet, 'Soundtrack', 'hold'), [all(['Live', 'Compilation']), row(['Classical'], true), row(['Soundtrack'], true)]);
  assert.deepEqual(typeGesture(sheet, 'Live', 'tap'), [all(['Compilation']), row(['Classical'], true)]);
  // Records: none.
  assert.deepEqual(typeGesture(sheet, ALL, 'tap'), []);
});

test("OQ-F35: a compilation is said so, whatever its primary type", () => {
  assert.equal(recordWord('album', ['compilation']), 'compilation');
  assert.equal(recordWord('album', ['live']), 'album');
  assert.equal(recordsWord(['ep', 'ep']), 'EP', 'several records keep their one word');
});

// 0.18.6 (the owner, 2026-12-02: "When the dropdown is in multi-select mode, a short tap on a not selected row exits multi-select
// mode instead of selecting that row"): while several types are ticked a tap takes one in or out, as a long-press does; with one
// or none ticked a tap picks one alone; Records always picks Records.
test('a tap while several types are ticked takes one in or out; else it picks one alone', () => {
  assert.equal(tapTakes('Live', ['DJ-mix', 'Mixtape']), 'toggle', 'not ticked: taken in');
  assert.equal(tapTakes('Mixtape', ['DJ-mix', 'Mixtape']), 'toggle', 'ticked: taken out');
  assert.equal(tapTakes(ALL, ['DJ-mix', 'Mixtape']), 'choose', 'Records: all of them');
  assert.equal(tapTakes('Live', ['Album']), 'choose', 'one ticked: picked alone');
  assert.equal(tapTakes('Live', []), 'choose', 'none ticked (Records): picked alone');
});

// 0.18.6 (the owner, 2026-12-02: "how can something be an EP and a single at the same time?"; "we need to group the menu's rows
// by layer"): with the axis's layers, the types come grouped by layer (release types, extra types, Classical), each group in the
// axis's order, each type carrying its layer so the picker draws a line between groups; Records first, in no layer.
test("the picker's types come grouped by their layer, in the axis's order within each", () => {
  const options = typeOptions({ values: ['Album', 'Compilation', 'EP', 'Classical', 'Live', 'Single'], counts: [2972, 193, 479, 250, 5, 35], layers: [1, 2, 1, 3, 2, 1] });
  assert.deepEqual(
    options.map((o) => [o.label, o.layer]),
    [['Records', undefined], ['Albums', 1], ['EPs', 1], ['Singles', 1], ['Compilations', 2], ['Live', 2], ['Classical', 3]],
  );
});

// The owner's case (APP-1, on staging): every type but Albums left out on the picker, one long-press each, read "Selected types"
// and counted every record (3,359 of 3,359): the server reads a Type row "or" within a layer and "and" across them, and a Not
// row as its opposite, so one Not row of all nine left out only what was all three at once. Left out one by one, each is left
// out: one Not row per layer.
test("APP-1: types left out on the picker are each left out, one Not row per layer", async () => {
  const { typeGesture } = await import('../src/lib/recordTypeRules.ts');
  const out = ['EP', 'Single', 'Compilation', 'Soundtrack', 'Remix', 'DJ-mix', 'Mixtape/Street', 'Live', 'Classical'];
  const layers = layerIn({ values: ['Album', ...out], layers: [1, 1, 1, 2, 2, 2, 2, 2, 2, 3] });
  const rows = out.reduce((on, id) => typeGesture(on, id, 'hold', layers), [] as ReturnType<typeof typeGesture>);
  assert.deepEqual(rows, [
    row(['EP', 'Single'], true),
    row(['Compilation', 'Soundtrack', 'Remix', 'DJ-mix', 'Mixtape/Street', 'Live'], true),
    row(['Classical'], true),
  ]);
  // A layer the axis does not know (before its answer): a row of its own, never joined to another's.
  const none = layerIn(null);
  assert.deepEqual(typeGesture(typeGesture([], 'EP', 'hold', none), 'Live', 'hold', none), [row(['EP'], true), row(['Live'], true)]);
});

// The picker's label with types left out (APP-1; the owner's choice): one type taken in and some left out reads "<Type> excl.",
// none taken in "Records excl."; several taken in stays Selected types, whatever is left out.
test('APP-1: the label says what is left out beside Records or the one type taken in', () => {
  assert.equal(shown([row(['Album']), row(['EP', 'Single'], true), row(['Live'], true)]), 'Albums excl.');
  assert.equal(shown([row(['Classical'], true), row(['Live'])]), 'Live excl.', 'the row taken in wherever it stands');
  assert.equal(shown([row(['EP', 'Single'], true), row(['Classical'], true)]), 'Records excl.');
  assert.equal(shown([row(['Album', 'EP']), row(['Live'], true)]), `${SELECTED} excl.`, "several taken in: the ladder's last rung");
  assert.equal(shown([row(['Album']), row(['EP'])]), SELECTED, 'two rows taken in');
  const all = { axis: 'type', not: true, value: { kind: 'all_of' as const, values: ['Live', 'Compilation'] } };
  assert.equal(shown([row(['Album']), all]), 'Albums excl.', 'a Not row of all of leaves out too');
  assert.equal(shown([row(['Album'])]), 'Albums', 'nothing left out: its name');
  assert.equal(shown([]), 'Records');
});

// A narrowing named (the owner's answer): one release type taken in, or none ("records"), narrowed by one type of each other layer
// at most (an extra type, then Classical): "Live albums". With Classical the noun goes: "Live classical", Albums + Classical
// "Classical". Two of one layer anywhere, a row the picker did not make, or a layer not known: Selected types. One type alone is
// its name, as before; "excl." follows as before.
test('APP-1: the label names a narrowing, and only a narrowing', () => {
  assert.equal(shown([row(['Album', 'Live'])]), 'Live albums');
  assert.equal(shown([row(['Album', 'Live', 'Classical'])]), 'Live classical', 'one of each layer: with Classical, no noun');
  assert.equal(shown([row(['Album', 'Classical'])]), 'Classical');
  assert.equal(shown([row(['Live', 'Classical'])]), 'Live classical');
  assert.equal(shown([row(['Live', 'Classical']), row(['EP'], true)]), 'Live classical excl.');
  assert.equal(shown([row(['Classical'])]), 'Classical', 'alone, as before');
  assert.equal(shown([row(['EP', 'DJ-mix'])]), 'DJ-mix EPs', 'its own spelling kept');
  assert.equal(shown([row(['Single', 'Mixtape/Street'])]), 'Mixtape singles');
  assert.equal(shown([row(['Album', 'Live']), row(['EP', 'Single'], true)]), 'Live albums excl.');
  // Not named: no narrowing, or more than the picker says in a few words.
  assert.equal(shown([row(['Album', 'EP'])]), SELECTED, 'one layer: both, unnamed');
  assert.equal(shown([row(['Live', 'Compilation'])]), SELECTED, 'extra types alone, one layer');
  assert.equal(shown([row(['Album', 'EP', 'Live'])]), SELECTED, 'two release types');
  assert.equal(shown([row(['Album', 'Live', 'Compilation'])]), SELECTED, 'two extra types narrowing');
  assert.equal(shown([row(['Live', 'Compilation', 'Classical'])]), SELECTED, 'two extra types, no release type');
  assert.equal(shown([row(['Album']), row(['Live'])]), SELECTED, 'two rows: not the picker\'s');
  assert.equal(shown([{ axis: 'type', not: false, value: { kind: 'all_of', values: ['Album', 'Live'] } }]), SELECTED, 'all of: not the picker\'s');
  assert.equal(typesShown([row(['Album', 'Live'])], layerIn(null)), SELECTED, 'the layers not known yet');
  // As before: one type its name, none Records.
  assert.equal(shown([row(['Live'])]), 'Live');
  assert.equal(shown([]), 'Records');
});

// The label's ladder (APP-1, the owner's choice), longest first: the picker shows the first that fits. What is left out collapses
// first, then what is taken in; "excl." stays to the end. A single type, Records or a single narrowing never becomes Selected types.
test("APP-1: the label is a ladder of forms, longest first, in the owner's order", () => {
  const ladder = (on: Parameters<typeof typesLadder>[0]) => typesLadder(on, LAYERS);
  assert.deepEqual(ladder([row(['Album', 'EP']), row(['Live', 'Compilation'], true)]), ['Albums and EPs excluding live, compilations', 'Albums and EPs excl.', `${SELECTED} excl.`]);
  assert.deepEqual(ladder([row(['EP', 'Single'], true)]), ['Records excluding EPs, singles', 'Records excl.']);
  assert.deepEqual(ladder([row(['Album', 'Live']), row(['EP'], true)]), ['Live albums excluding EPs', 'Live albums excl.'], 'a single narrowing');
  assert.deepEqual(ladder([row(['Album']), row(['EP', 'Single'], true), row(['Live'], true)]), ['Albums excluding EPs, singles, live', 'Albums excl.'], 'one Not row a layer');
  assert.deepEqual(ladder([row(['Live', 'Classical']), row(['Compilation'], true)]), ['Live classical excluding compilations', 'Live classical excl.'], 'with Classical, no noun at every rung');
  // Without exclusions: what is taken in spelled out, then Selected types; a single one is only its name.
  assert.deepEqual(ladder([row(['Album', 'EP'])]), ['Albums and EPs', SELECTED]);
  assert.deepEqual(ladder([row(['Album', 'EP', 'Live', 'Compilation'])]), ['Live or compilation albums and EPs', SELECTED]);
  assert.deepEqual(ladder([row(['Live', 'Compilation'])]), ['Live or compilation records', SELECTED], 'no release type: records');
  assert.deepEqual(ladder([row(['Album', 'EP', 'Classical'])]), ['Classical', SELECTED], 'with Classical, no noun');
  assert.deepEqual(ladder([row(['Album', 'Live'])]), ['Live albums']);
  assert.deepEqual(ladder([row(['Live'])]), ['Live']);
  assert.deepEqual(ladder([]), ['Records']);
  // What a list cannot say: a Not row of two layers leaves out only what has both; all of, the same; nothing spelled out.
  assert.deepEqual(ladder([row(['Album']), row(['Live', 'Classical'], true)]), ['Albums excl.']);
  assert.deepEqual(ladder([row(['Album']), { axis: 'type', not: true, value: { kind: 'all_of' as const, values: ['Live', 'Compilation'] } }]), ['Albums excl.']);
  // Rows the picker does not make: Selected types, as before.
  assert.deepEqual(ladder([row(['Album']), row(['Live'])]), [SELECTED]);
  assert.deepEqual(ladder([row(['Album']), row(['Live']), row(['EP'], true)]), [`${SELECTED} excl.`]);
  assert.deepEqual(typesLadder([row(['Album', 'EP'])], layerIn(null)), [SELECTED], 'the layers not known yet');
  // The short label is the ladder's last rung.
  for (const on of [[row(['Album', 'EP']), row(['Live'], true)], [row(['Album', 'Live'])], [row(['EP'], true)]]) assert.equal(shown(on), ladder(on).at(-1));
});
