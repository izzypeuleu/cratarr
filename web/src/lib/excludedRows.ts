// An artist's row of an Out list (everywhere's, a crate's; decision 0083). After the step (UPG.2, UPG.4) the server keys every row by
// the artist's id, and shows a namesake numbered ("Salamanda (1)"): the row of the artist opened is found by its id where the page
// knows it. A row this device made by a name, out of reach before the server's answer, keeps that name's key. Pure.
import { artistKey } from './artistCredits';

const BY_ID = /^ar-\d+$/;

/** `name`'s row of `rows`: by `id` where known (or a row kept by that name, not by an id); else by its name or its key. */
export function rowOf<R extends { key: string; name: string }>(rows: readonly R[] | null | undefined, name: string, id?: string | null): R | undefined {
  if (!rows) return undefined;
  const key = artistKey(name);
  if (id) return rows.find((a) => a.key === id || (!BY_ID.test(a.key) && a.key === key));
  return rows.find((a) => a.key === key || artistKey(a.name) === key);
}
