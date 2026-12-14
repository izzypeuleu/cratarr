// The Library's release types (0.13; the owner, 2026-10-31), picked beside back (lib/RecordsPicker) or from the
// sidebar's links under Library. One filter, shown both ways: a pick is the Library filter's Type rows, which the Filter
// sheet shows and the funnel counts. What is offered is the Type axis as the server counts it over the Library (lib/api
// filterList, the libraries switched on), so the page keeps no list of types of its own. Its rules are
// lib/recordTypeRules'.
import { filterList } from './api';
import { library } from './albums.svelte';
import { can } from './capabilities.svelte';
import { ownMode } from './serverMode.svelte';
import { complete } from './filterRow';
import { askAtOnce, filterOf, filterStep, hiddenLibraries, setConditions } from './listFilter.svelte';
import { prefs, type FilterCondition } from './prefs.svelte';
import { ALL, layerIn, rowsOfType, tapTakes, typeGesture, typesLeftOut, typeState, typeOfRows, typeOptions, typesLadder, typesShown, typesTicked, type TypeAxis, type TypeOption } from './recordTypeRules';

const KIND = 'library';

/** Whether the server says which records are classical (0.10: its albums carry `classical`). */
export const classicalListed = () => can('classical') ?? !!library.view?.sources.some((s) => s.albums.some((a) => a.classical !== undefined));

const types = $state<{ axis: TypeAxis | null }>({ axis: null });
let askedFor: unknown[] = [];
/** The Type axis, asked for again when the Library, its server or the libraries switched on change. Read in an effect
 *  (App: the picker and the sidebar's links show it). */
export function loadTypes() {
  if (ownMode()) return;
  const now = [library.view, prefs.source, prefs.hiddenLibraries.join('\n')];
  if (now.every((x, i) => x === askedFor[i])) return;
  askedFor = now;
  filterList({ kind: KIND }, [], prefs.source || undefined, hiddenLibraries()).then(
    (f) => {
      if (askedFor === now) types.axis = f.axes.find((a) => a.key === 'type') ?? null;
    },
    () => {
      /* the picker offers Records and what is chosen; the Library says what went wrong */
    },
  );
}

/** The Library filter's Type rows that apply. */
const typeRows = () => filterOf(KIND).conditions.filter((c) => c.axis === 'type' && c.enabled !== false && complete(c));

/** The one type the rows are (Records: none); null where they are more (Selected types). */
export const typeNow = () => typeOfRows(typeRows());
/** The types ticked in the picker: every one the rows select. */
export const typesTickedNow = () => typesTicked(typeRows());
/** The types the Type rows leave out, struck through in the picker (APP-1). */
export const typesLeftOutNow = () => typesLeftOut(typeRows());
/** Whether a tap on the picker's row `id` keeps the menu open (APP-1): while several are ticked (0.18.6), or on a type taken in
 *  or left out (it turns off); Records and a pick alone fold it. */
export const tapStays = (id: string) => id !== ALL && (typeState(typeRows(), id) !== 'off' || tapTakes(id, typesTickedNow()) === 'toggle');
/** What the picker reads. */
/** The picker's label, its forms longest first (APP-1: the picker shows the first that fits). */
export const typesLabel = () => typesLadder(typeRows(), layerIn(types.axis));

/** What the picker offers: Records and every type with records, the one chosen among them while the axis comes. */
export function typesOffered(): TypeOption[] {
  const options = typeOptions(types.axis);
  const t = typeNow();
  return t && !options.some((o) => o.id === t) ? [...options, { id: t, label: typesShown(typeRows(), layerIn(types.axis)) }] : options;
}

/** The filter's Type rows replaced by the pick's (none for Records): one step of the history (`step`: on the Library;
 *  a sidebar link elsewhere goes there instead). */
export function chooseType(id: string, step = true) {
  setTypeRows(rowsOfType(id), step);
}

/** A tap or a long-press on the picker's row `id` (APP-1, lib/recordTypeRules `typeGesture`), one step of the history as a pick. */
export const typeGestured = (id: string, gesture: 'tap' | 'hold') => setTypeRows(typeGesture(typeRows(), id, gesture, layerIn(types.axis)), true);

function setTypeRows(rows: FilterCondition[], step: boolean) {
  const set = () => {
    const was = JSON.stringify(filterOf(KIND).conditions);
    setConditions(KIND, [...filterOf(KIND).conditions.filter((c) => c.axis !== 'type'), ...rows]);
    if (JSON.stringify(filterOf(KIND).conditions) !== was) askAtOnce(KIND);
  };
  if (step) filterStep(KIND, set);
  else set();
}

export { ALL };
