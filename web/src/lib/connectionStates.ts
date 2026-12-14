// Settings › Connections' state words (SCENARIOS-HS01 HL.1's One state, T-HS01-10): `GET /api/settings/connections/state` answers
// each service Cratarr asks by itself with Health's own word for its row ("not answering", "failing", "can't be reached"; none where
// Health holds no row). The page shows that word and works none out: no failing rule of its own. Pure, so the tests take it.

/** One service as the route answers it. */
export type ConnectionState = {
  name: string;
  label: string;
  last_ok: number | null;
  last_error: { at: number; message: string } | null;
  /** Health's word for its row; none where Health holds none. */
  state: string | null;
};
export type ConnectionStates = { connections: ConnectionState[] };

/** The word the server says for service `name`; none until it is read, or where it says none. */
export const stateWord = (answer: ConnectionStates | null, name: string): string | null =>
  answer?.connections.find((c) => c.name === name)?.state ?? null;

/** A row's line with the server's word leading it, as Health's row says it ("Failing · releases 4 of 10"). */
export function connectionLine(word: string | null, rest: string | null): string | null {
  const said = word ? word[0].toUpperCase() + word.slice(1) : null;
  return [said, rest].filter(Boolean).join(' · ') || null;
}

/** A row's tone: Health's Warning and above (failing, can't be reached) are bad; not answering is Info, no tone. */
export const stateTone = (word: string | null): 'bad' | null => (word && word !== 'not answering' ? 'bad' : null);
