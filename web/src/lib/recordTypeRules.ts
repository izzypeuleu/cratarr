// The Library's release types (0.13; the owner, 2026-10-31: three layers), pure so the tests take them as they are.
// A record has one release type (Album, EP, Single, Broadcast, Other), any number of extra ones (Compilation, Live,
// Soundtrack…) and may be Classical; it counts under every type it has, and the server reads the filter's Type rows
// "or within a layer, and across" ([Album, Live]: live albums). The picker beside back lists the Type axis as the
// server gives it (every value with records, most records first), so no list of types is kept here to fall out of
// step with it; its label reads the Type rows only.
import type { FilterCondition } from './prefs.svelte';

export const ALL = 'all';
export const CLASSICAL = 'Classical';
/** The label of Type rows no one type names (two values, Not, two rows). */
export const SELECTED = 'Selected types';

/** A type as the picker names what shows: in the plural ("Albums", "EPs"), or as it is where that reads better ("Live",
 *  "Classical", "Spoken word"). */
const PLURAL: Record<string, string> = {
  album: 'Albums',
  ep: 'EPs',
  single: 'Singles',
  broadcast: 'Broadcasts',
  compilation: 'Compilations',
  soundtrack: 'Soundtracks',
  remix: 'Remixes',
  'dj-mix': 'DJ-mixes',
  'mixtape/street': 'Mixtapes',
  demo: 'Demos',
  spokenword: 'Spoken word',
  interview: 'Interviews',
  audiobook: 'Audiobooks',
  'audio drama': 'Audio dramas',
  'field recording': 'Field recordings',
};
export const typeLabel = (value: string) => PLURAL[value.toLowerCase()] ?? value;

/** A record as its release type names it (the owner, 2026-11-01: "When it's a single type, we can use that type"):
 *  album, EP, single, broadcast; a record where it has none or is Other. */
const ONE: Record<string, string> = { album: 'album', ep: 'EP', single: 'single', broadcast: 'broadcast' };
/** A compilation is said so whatever its primary type (OQ-F35: "View compilation", "Delete compilation"). */
export const recordWord = (type?: string | null, secondary?: readonly string[] | null) =>
  secondary?.some((s) => s.toLowerCase() === 'compilation') ? 'compilation' : (ONE[type?.toLowerCase() ?? ''] ?? 'record');
/** Several records' word: their one release type where they all have it ("3 EPs"), else record ("12 records"). */
export function recordsWord(types: readonly (string | null | undefined)[]): string {
  const words = new Set(types.map((t) => recordWord(t)));
  return words.size === 1 ? [...words][0] : 'record';
}
/** An artist page's header (SB5): what it has, each count above 0 alone, the records in their one type's word ("3 EPs", else
 *  "5 records", as the section's heading reads them), then the tracks and their length; none where it has nothing. `types`: its
 *  had records' types (none: a tracks view, no records count). */
export function artistLine(types: readonly (string | null | undefined)[] | null, tracks: number, length: string | null): string {
  const n = types?.length ?? 0;
  const word = recordsWord(types ?? []);
  const records = n ? `${n.toLocaleString()} ${n === 1 ? word : `${word}s`}` : null;
  return [records, tracks ? `${tracks.toLocaleString()} ${tracks === 1 ? 'track' : 'tracks'}` : null, tracks ? length : null].filter(Boolean).join(' • ');
}

/** Whether an artist page says "Nothing by X on this server." (SB5.2): only where it has nothing anywhere, Not in your library
 *  read with none among it (`missing`: its answer, null until the first; `rows`: what it shows), never beside rows or a loader,
 *  nor before the section's first answer. */
export function nothingBy(v: { had: number; appears: number; top: boolean; missing: { looking?: boolean } | null; rows: number }): boolean {
  return !v.had && !v.appears && !v.top && !!v.missing && !v.missing.looking && !v.rows;
}

/** As a heading: Albums, EPs, Singles, Broadcasts, Records. */
export const recordsTitle = (types: readonly (string | null | undefined)[]) => {
  const w = recordsWord(types);
  return `${w[0].toUpperCase()}${w.slice(1)}s`;
};

export type TypeOption = { id: string; label: string; count?: number; apart?: string; layer?: number };
/** The Type axis as the filter answers it (lib/api Axis): its values, most records first, and their counts. */
export type TypeAxis = { values: readonly string[]; counts?: readonly number[]; layers?: readonly number[] };

/** What the picker offers: Records, then every type with records, in the axis's order; with its layers, grouped by layer (0.18.6),
 *  each type carrying its layer so the picker draws a line between groups. */
export function typeOptions(axis: TypeAxis | null): TypeOption[] {
  const types = (axis?.values ?? [])
    .map((v, i) => ({ id: v, label: typeLabel(v), count: axis?.counts?.[i], ...(axis?.layers ? { layer: axis.layers[i] } : {}) }))
    .filter((o) => o.count === undefined || o.count > 0)
    .map((o, i) => ({ o, i }))
    .sort((a, b) => (a.o.layer ?? 0) - (b.o.layer ?? 0) || a.i - b.i)
    .map(({ o }) => o);
  // Records is no type among the others but all of them (0.18.6; the owner, 2026-12-02): "All" where they say how many, its mark round.
  return [{ id: ALL, label: 'Records', apart: 'All' }, ...types];
}

/** The type the Type rows (`on`: those that apply) are: Records for none, the one value of one plain "any of" row;
 *  null for anything else, which reads as Selected types and ticks nothing. */
export function typeOfRows(on: readonly FilterCondition[]): string | null {
  if (!on.length) return ALL;
  const [row] = on;
  if (on.length === 1 && !row.not && row.value.kind === 'any_of' && row.value.values.length === 1) return row.value.values[0];
  return null;
}

/** The types the Type rows select, one tick each in the picker (the owner, 2026-11-02: "it could very well show one
 *  check per selected type"): Records for none; the values of every row that takes them in (not those a Not row
 *  leaves out). */
export function typesTicked(on: readonly FilterCondition[]): string[] {
  if (!on.length) return [ALL];
  return [...new Set(on.flatMap((c) => (!c.not && (c.value.kind === 'any_of' || c.value.kind === 'all_of') ? c.value.values : [])))];
}

/** Whether a Type row lists values (any of, all of). */
const listing = (c: FilterCondition) => c.value.kind === 'any_of' || c.value.kind === 'all_of';
const valuesOf = (c: FilterCondition): readonly string[] => (c.value.kind === 'any_of' || c.value.kind === 'all_of' ? c.value.values : []);

/** The types the Type rows leave out (APP-1): the values of every Not row, struck through in the picker. */
export function typesLeftOut(on: readonly FilterCondition[]): string[] {
  return [...new Set(on.flatMap((c) => (c.not && listing(c) ? valuesOf(c) : [])))];
}

/** A type's state in the picker (APP-1): taken in (ticked), left out (struck through), or off. */
export function typeState(on: readonly FilterCondition[], id: string): 'in' | 'out' | 'off' {
  if (typesLeftOut(on).includes(id)) return 'out';
  return on.length && typesTicked(on).includes(id) ? 'in' : 'off';
}

/** The Type rows after a gesture on the picker's row `id` (APP-1; the owner, 2026-12-03): on a type taken in or left out,
 *  either gesture turns it off (taken from every row that lists it, a row left empty going); from off, a long-press leaves
 *  it out (into the first Not row of any of whose values are all of its layer, else a new one: a Not row of two layers leaves
 *  out only what has both, never each) and a tap takes it in: alone while one or none is ticked (replacing the rows that take
 *  types in, at the first one's place), beside them while several are (0.18.6, `tapTakes`). Records: none. Every other row as it
 *  was. `layerOf`: a value's layer, as the Type axis says it (`layerIn`); one it does not know gets a row of its own. Pure. */
export function typeGesture(on: readonly FilterCondition[], id: string, gesture: 'tap' | 'hold', layerOf: (v: string) => number | undefined): FilterCondition[] {
  if (id === ALL) return [];
  if (typeState(on, id) !== 'off') {
    return on.flatMap((c) => {
      if (!listing(c) || !valuesOf(c).includes(id)) return [c];
      const rest = valuesOf(c).filter((v) => v !== id);
      return rest.length ? [{ ...c, value: { ...c.value, values: rest } as FilterCondition['value'] }] : [];
    });
  }
  const anyOf = (not: boolean) => on.findIndex((c) => c.not === not && c.value.kind === 'any_of');
  const added = (i: number, not: boolean): FilterCondition[] =>
    i >= 0
      ? on.map((c, j) => (j === i ? { ...c, value: { kind: 'any_of', values: [...valuesOf(c), id] } } : c))
      : [...on, { axis: 'type', not, value: { kind: 'any_of', values: [id] } }];
  if (gesture === 'hold') {
    const layer = layerOf(id);
    const ofItsLayer = layer === undefined ? -1 : on.findIndex((c) => c.not && c.value.kind === 'any_of' && valuesOf(c).every((v) => layerOf(v) === layer));
    return added(ofItsLayer, true);
  }
  if (tapTakes(id, typesTicked(on)) === 'toggle') return added(anyOf(false), false);
  const first = on.findIndex((c) => !c.not && listing(c));
  const kept = on.filter((c) => c.not || !listing(c));
  const alone = rowsOfType(id);
  return first < 0 ? [...kept, ...alone] : [...kept.slice(0, first), ...alone, ...kept.slice(first)];
}

/** The picker's label for the Type rows: Records, one type's name, or Selected types; with types left out (APP-1, the owner's
 *  choice) beside Records or the one type taken in, that and "excl." ("Albums excl.", "Records excl."). `layerOf`: a value's
 *  layer, as the Type axis says it (`layerIn`). */
export function typesShown(on: readonly FilterCondition[], layerOf: (v: string) => number | undefined): string {
  return typesLadder(on, layerOf).at(-1) ?? SELECTED;
}

/** The picker's label as a ladder, longest first (APP-1, the owner's choice): the picker shows the first that fits its glass, the
 *  ellipsis past the last. What is left out collapses first, then what is taken in; "excl." stays to the end:
 *  "Albums and EPs excluding live, compilations" → "Albums and EPs excl." → "Selected types excl.". A single type, Records or a
 *  single narrowing never becomes Selected types: "Live albums excluding EPs" → "Live albums excl.". The last is the short
 *  label (`typesShown`). */
export function typesLadder(on: readonly FilterCondition[], layerOf: (v: string) => number | undefined): string[] {
  const out = on.filter((c) => c.not);
  if (out.length && !out.every(listing)) return [SELECTED];
  const takenRows = on.filter((c) => !c.not);
  const full = takenSpelled(takenRows, layerOf);
  const short = takenNamed(takenRows, layerOf);
  if (!out.length) return [...new Set([full ?? SELECTED, short ?? SELECTED])];
  const left = leftOutSpelled(out, layerOf);
  const rungs = full === null ? [] : [...(left === null ? [] : [`${full} excluding ${left}`]), `${full} excl.`];
  return [...new Set([...rungs, short === null ? `${SELECTED} excl.` : `${short} excl.`])];
}

/** What is left out, spelled: each value in lowercase plural, joined by commas ("live, compilations", "EPs, singles"). Only where
 *  each Not row leaves each of its values out: one value, or values of one layer (the server reads "or" within a layer); a row
 *  of several layers, or of all of, leaves out only what has them together, which a list cannot say: null. */
function leftOutSpelled(out: readonly FilterCondition[], layerOf: (v: string) => number | undefined): string | null {
  const values: string[] = [];
  for (const row of out) {
    if (row.value.kind !== 'any_of' && !(row.value.kind === 'all_of' && row.value.values.length === 1)) return null;
    const vs = row.value.values;
    if (vs.length > 1 && (layerOf(vs[0]) === undefined || vs.some((v) => layerOf(v) !== layerOf(vs[0])))) return null;
    values.push(...vs);
  }
  return values.length ? values.map((v) => inLine(typeLabel(v))).join(', ') : null;
}

/** What the rows that take types in are, spelled out (the ladder's longest): as `takenNamed`, but any number of each layer, release
 *  types joined by "and", one layer's narrowing types by "or" in front ("Live or compilation albums and EPs"); with Classical no
 *  noun, with no release type "records". Null for a row the picker does not make or a layer not known. */
function takenSpelled(taken: readonly FilterCondition[], layerOf: (v: string) => number | undefined): string | null {
  const one = typeOfRows(taken);
  if (one !== null) return one === ALL ? 'Records' : typeLabel(one);
  const [row] = taken;
  if (taken.length !== 1 || row.value.kind !== 'any_of') return null;
  const of = (layer: number) => (row.value.kind === 'any_of' ? row.value.values.filter((v) => layerOf(v) === layer) : []);
  const [release, extra, classical] = [of(1), of(2), of(3)];
  if (release.length + extra.length + classical.length !== row.value.values.length) return null;
  const nouns = classical.length ? '' : release.length ? release.map((r) => inLine(typeLabel(r))).join(' and ') : 'records';
  const said = [extra.map(narrowingWord).join(' or '), classical.map(narrowingWord).join(' or '), nouns].filter(Boolean).join(' ');
  return said[0].toUpperCase() + said.slice(1);
}

/** A narrowing type as it reads before its records ("live albums"); its own spelling where it has capitals. */
const NARROWING: Record<string, string> = { 'mixtape/street': 'mixtape', spokenword: 'spoken word' };
const narrowingWord = (v: string) => NARROWING[v.toLowerCase()] ?? (v === v.toUpperCase() || /[A-Z]/.test(v.slice(1)) ? v : v.toLowerCase());
/** A plural as it reads after other words: "albums", but "EPs" as it is. */
const inLine = (w: string) => (w.length > 1 && w[1] === w[1].toLowerCase() ? w[0].toLowerCase() + w.slice(1) : w);

/** What the rows that take types in are, said: Records for none, one type's name, or a narrowing (APP-1, the owner's answer: one
 *  release type or none, narrowed by one type of each other layer at most, an extra type before Classical: "Live albums"; with
 *  Classical no noun, "Live classical"). Null for anything else: two of one layer, a row the picker does not make, a layer not
 *  known. */
function takenNamed(taken: readonly FilterCondition[], layerOf: (v: string) => number | undefined): string | null {
  const one = typeOfRows(taken);
  if (one !== null) return one === ALL ? 'Records' : typeLabel(one);
  const [row] = taken;
  if (taken.length !== 1 || row.value.kind !== 'any_of' || row.value.values.length < 2) return null;
  const of = (layer: number) => row.value.kind === 'any_of' ? row.value.values.filter((v) => layerOf(v) === layer) : [];
  const [release, extra, classical] = [of(1), of(2), of(3)];
  if (release.length + extra.length + classical.length !== row.value.values.length) return null;
  if ([release, extra, classical].some((l) => l.length > 1)) return null;
  // With Classical the noun goes; without it a narrowing has its one release type (two values, two layers).
  const nouns = classical.length ? [] : release.map((r) => inLine(typeLabel(r)));
  const said = [...[...extra, ...classical].map(narrowingWord), ...nouns].join(' ');
  return said[0].toUpperCase() + said.slice(1);
}

/** A Type row's values as the Filter sheet's card says them (the owner, 2026-10-31, mockup A), as the server reads
 *  them: "or" within a layer, "and" across, the layers in order ("Album or EP and Live and Classical"); a Not row means
 *  the same, left out. `layerOf`: a value's layer (the axis's `layers`); one it does not know is its own. */
export function typesSaid(values: readonly string[], layerOf: (v: string) => number | undefined, shown: (v: string) => string = (v) => v): string {
  const groups = new Map<number | string, string[]>();
  for (const v of values) {
    const l = layerOf(v) ?? `own:${v}`;
    groups.set(l, [...(groups.get(l) ?? []), shown(v)]);
  }
  const order = (k: number | string) => (typeof k === 'number' ? k : 99);
  return [...groups.entries()].sort(([a], [b]) => order(a) - order(b)).map(([, vs]) => vs.join(' or ')).join(' and ');
}

/** A value's layer, as the Type axis says it. */
export const layerIn = (axis: { values: readonly string[]; layers?: readonly number[] } | null | undefined) => (v: string) => {
  const i = axis?.values.indexOf(v) ?? -1;
  return i >= 0 ? axis?.layers?.[i] : undefined;
};

/** The Type rows a pick is: none for Records, else that type's one. */
export const rowsOfType = (id: string): FilterCondition[] => (id === ALL ? [] : [{ axis: 'type', not: false, value: { kind: 'any_of', values: [id] } }]);

const NAMED_BEFORE = ['album', 'ep', 'single', 'compilation'];
/** Type rows saved before the layers, read once as the layers have them: Incomplete is no type now (a record missing
 *  tracks is its full release's type), so it leaves the rows (a row of it alone goes); the old Other, "not any of" the
 *  kinds named then, becomes "any of Other". */
export function layeredRows(conditions: readonly FilterCondition[]): FilterCondition[] {
  return conditions.flatMap((c): FilterCondition[] => {
    if (c.axis !== 'type' || (c.value.kind !== 'any_of' && c.value.kind !== 'all_of')) return [c];
    const values = c.value.values;
    if (c.not && NAMED_BEFORE.every((n) => values.some((v) => v.toLowerCase() === n))) return [{ ...c, not: false, value: { kind: 'any_of', values: ['Other'] } }];
    const kept = values.filter((v) => v.toLowerCase() !== 'incomplete');
    if (kept.length === values.length) return [c];
    return kept.length ? [{ ...c, value: { ...c.value, values: kept } }] : [];
  });
}

/** What a tap on the picker's row `id` does (0.18.6; the owner, 2026-12-02): while several types are ticked (`ticked`, Selected
 *  types) it takes the type in or out, as a long-press does; with one or none it picks one alone; Records always picks Records. */
export const tapTakes = (id: string, ticked: readonly string[]): 'toggle' | 'choose' => (id !== ALL && ticked.length > 1 ? 'toggle' : 'choose');
