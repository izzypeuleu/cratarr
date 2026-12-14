// An artist's page's sections as the server answers them (SCENARIOS-LOOKUPS LK.D4; SCENARIOS-DC3 ENT.2, ENT.14): "Not in your
// library" reads what is stored, its lists read by the artist's open's job. A page asked by a name no artist here has is answered
// 404 `{ known: false }` with the server's words (a lookup, never a birth); by an id, a 404 is the artist's tombstone or the server's
// gone words, which the page says in its own place. Pure.
import { ApiError } from './api';

/** What Not in your library says where its read was refused: by a name (`byName`) no artist here has, the server's words; anything
 *  else is no line of the section's. */
export function missingRefused(e: unknown, byName: boolean): { line: string } | null {
  return byName && e instanceof ApiError && e.status === 404 && !e.generic ? { line: e.message } : null;
}
