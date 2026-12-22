// This browser's name as a Play On player (lib/playOnTarget): the name it is known by, and the numbers it is given when
// that name is taken. It lives here, apart from the page's own module, so the rule can be tried on its own, without a
// browser and without the page's runes.

/** The longest name the server takes: a player's name is 1 to 64 characters, without a control character (the server's
 *  `valid_name`, server/crates/playing/src/app/playon.rs). */
export const NAME_MOST = 64;

/** A name without the numbers a free name was given ("Edge on Windows 3 2 2" is "Edge on Windows"). */
export const unnumbered = (name: string) => name.replace(/( \d+)+$/, '') || name;

/** The first of `base`, "`base` 2", … that none of `players` has; counted from the name without its numbers, so a
 *  name renumbered again never grows ("… 3 2 2", the owner's player list, 2026-10-24). */
export function freeName(base: string, players: { name: string }[]): string {
  const taken = new Set(players.map((p) => p.name));
  const root = unnumbered(base);
  let name = base;
  for (let n = 2; taken.has(name); n++) name = `${root} ${n}`;
  return name;
}

/** A name as the device it is about: without the account suffixes a page added and without the numbers ("Safari on iOS
 *  (ilse) (Ismael) (ilse) 2" is "Safari on iOS"; the owner's iPhone, 2026-12-22: every account that took the device
 *  added one, and they stay). A name that is nothing but suffixes is kept as it is, trimmed. */
export function rootName(name: string): string {
  const root = unnumbered(name).replace(/(\s+\([^()]*\))+$/, '').trim();
  return root || name.trim();
}

/** Whether the server would take a name: not empty once trimmed, at most NAME_MOST characters (counted as the server
 *  counts them, a character and not one of a surrogate pair's halves), and no control character anywhere (its own test
 *  has " " and "a\nb" refused). */
export function fitsName(name: string): boolean {
  return name.trim() !== '' && [...name].length <= NAME_MOST && !/\p{Cc}/u.test(name);
}

/** `name` as the server takes it: without control characters, at most `most` characters (a character, not a surrogate
 *  pair's halves: the name is cut between characters, never inside one), trimmed. What a stored or typed name is kept
 *  to, so it is never one the server refuses. */
export function cutName(name: string, most: number): string {
  return [...name.replace(/\p{Cc}/gu, '')].slice(0, most).join('').trim();
}

/** The first of `base`, "`base` 2", … that none of `players` has and that the server takes: `base` cut as far as the
 *  number it is given needs, so its answer always fits (a name past the cap is refused on every connect, and an
 *  EventSource says nothing of why). Where nothing of `base` is left to cut - it is blank, or numbers only - there is no
 *  name to number, so the answer is the number alone ("1", "2", …): a name the server takes, which invents no word and
 *  is never a suffix of nothing (" 2"). */
export function freeFitting(base: string, players: { name: string }[]): string {
  const taken = new Set(players.map((p) => p.name));
  const root = cutName(unnumbered(base), NAME_MOST);
  if (root === '') {
    let n = 1;
    while (taken.has(`${n}`)) n++;
    return `${n}`;
  }
  for (let n = 1; ; n++) {
    const suffix = n === 1 ? '' : ` ${n}`;
    const name = cutName(root, NAME_MOST - [...suffix].length) + suffix;
    if (!taken.has(name)) return name;
  }
}

/** In place of another user's player's name (the server refuses it with 409 and says so): this user's own added
 *  ("Chrome on Android (anna)"), else the next number. `account` is this user's name (lib/me), null while it is not
 *  known; `players` are Cratarr's players, so a name made free is one none of them has.
 *
 *  A name is not grown past what the server takes (the owner's Safari on iOS, 2026-12-22: 'Safari on iOS' 13
 *  characters, then 20, 29, 36 and 45 as two accounts took the device, each switch adding " (account)" for good; past
 *  64 every connect is refused - 148 of them in one evening, and every command sent to the page failed with "is not
 *  connected" - and an EventSource says nothing of why, so the page tried again for ever). Where adding this account's
 *  name would not fit, the name goes back to the device it is about, cut to leave room for the number it is given, and
 *  the first free one after it. The refused name counts as taken there, so the answer is never the name that was just
 *  refused: the page would connect with it again and be refused again, for ever. */
export function ownName(n: string, account: string | null, players: { name: string }[]): string {
  const own = account && !n.endsWith(` (${account})`) ? `${n} (${account})` : freeName(n, [{ name: n }]);
  return fitsName(own) ? own : freeFitting(rootName(n), [...players, { name: n }]);
}
