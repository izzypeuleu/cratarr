// Best match (0.19.8; the owner: the Library's records only): while words are typed, the records found stand in how well
// their name matches them (the rules' matcher's rank, `matcher_rank`), the list's own order between equals; with the words
// cleared, the order chosen again. Pure.

/** `list` in best match first for `words`, `chosen` between equals; with no words, in `chosen`. `rank`: how well one
 *  matches, each record asked once (a bad rank, below 0, last). A new list; the one given is left alone. */
export function bestFirst<T>(list: readonly T[], words: readonly string[], rank: (item: T) => number, chosen: (a: T, b: T) => number): T[] {
  if (!words.length) return [...list].sort(chosen);
  const ranks = new Map(list.map((item) => [item, rank(item)] as const));
  return [...list].sort((a, b) => ranks.get(b)! - ranks.get(a)! || chosen(a, b));
}
