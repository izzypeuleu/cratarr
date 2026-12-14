// What Back brings of a search kept on the step it reaches (lib/globalSearch's popstate; rememberSearch keeps it there). Pure.

/** A search kept with a step of the history: its words and where they search. */
export type KeptSearch = { q: string; scope: 'page' | 'everywhere' };

/** Back reaching a step with `kept` on it: `all` its words and scope again, `scope` its scope alone over the same words, `none`
 *  nothing of it. `same`: the step is on the page Back came from (a step over this same one, as the full player's: closing it
 *  never brings back the search a record was opened from, over the record, the owner testing 0.16.0). `globe`: the step the
 *  globe made. `words`: the words the search holds now. On the same page (0.19.4, the owner 2026-12-11): the globe's step all
 *  of it (a result it opened, in the panel over the page, left the words); another, its scope alone while the words are its
 *  own (back right after the globe: the page's results again); else nothing. */
export function backTo(kept: KeptSearch | undefined, same: boolean, globe: boolean, words: string): 'all' | 'scope' | 'none' {
  if (!kept) return 'none';
  if (!same || globe) return 'all';
  return words === kept.q ? 'scope' : 'none';
}
