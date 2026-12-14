// A record's card placed by hand (APP-2, its 0.18.12 cut: Basic and Advanced; the owner, 2026-12-03 and 2026-12-07): the Library's
// row and tile each have their own card, its chips in places: beside the title, after the artist, lines of their own, and on the
// cover; a chip in no place is in the tray, hidden. The title, the artist, the cover and the menu are no chips. The defaults are
// today's look. Pure: the View sheet's editor (lib/CardEditor) and the shelf (lib/AlbumShelf) read it.

/** Every chip, each what a record's row draws today or what its data carries already (no field of the server's added). */
export const CHIPS = ['dots', 'year', 'playing', 'heart', 'tracks', 'quality', 'added', 'genres', 'length', 'type', 'plays', 'lastPlayed', 'rating', 'play'] as const;
export type ChipId = (typeof CHIPS)[number];
export type CardLayout = 'rows' | 'grid';

/** A card: its chips beside the title, after the artist, on lines of their own, and on the cover. */
export type Card = { title: ChipId[]; artist: ChipId[]; lines: ChipId[][]; cover: ChipId[] };
/** A place a chip goes: `line` an existing line, `newLine` a new one at that place among them, `tray` none (hidden). */
export type Zone = 'title' | 'artist' | 'cover' | 'tray' | { line: number } | { newLine: number };

export const CHIP_NAMES: Record<ChipId, string> = {
  dots: 'Library dots',
  year: 'Year',
  playing: 'Playing',
  heart: 'Heart',
  tracks: 'Tracks',
  quality: 'Quality and format',
  added: 'Added',
  genres: 'Genres',
  length: 'Length',
  type: 'Release type',
  plays: 'Plays',
  lastPlayed: 'Last played',
  rating: 'Rating',
  play: 'Play button',
};

/** Today's row and tile. */
export const DEFAULTS: Record<CardLayout, Card> = {
  rows: { title: ['dots', 'year'], artist: ['playing'], lines: [['tracks', 'quality', 'added', 'genres']], cover: ['play'] },
  grid: { title: ['dots'], artist: [], lines: [], cover: ['play'] },
};

/** What the cover holds: what acts on the record (its play button, its heart). */
const ON_COVER: readonly ChipId[] = ['play', 'heart'];
const isChip = (x: unknown): x is ChipId => typeof x === 'string' && (CHIPS as readonly string[]).includes(x);

/** Whether a chip may go there: the play button on the cover only; the cover only what acts on the record; a tile's title its
 *  dots only (a tile draws nothing else beside its title); the tray anything. */
export function fits(layout: CardLayout, zone: Zone, chip: ChipId): boolean {
  if (zone === 'tray') return true;
  if (zone === 'cover') return ON_COVER.includes(chip);
  if (chip === 'play') return false;
  if (zone === 'title' && layout === 'grid') return chip === 'dots';
  return true;
}

const placed = (card: Card): ChipId[] => [...card.title, ...card.artist, ...card.lines.flat(), ...card.cover];

/** The chips in no place: the tray, in the chips' own order. */
export function tray(card: Card): ChipId[] {
  const on = new Set(placed(card));
  return CHIPS.filter((x) => !on.has(x));
}

/** The card with `zone` holding `ids`, in that order: each taken from wherever it was; one that may not go there stays where it
 *  was; a line left empty goes. */
export function withZone(card: Card, layout: CardLayout, zone: Zone, ids: readonly string[]): Card {
  const going = ids.filter(isChip).filter((x, i, all) => all.indexOf(x) === i && fits(layout, zone, x));
  const moved = new Set(going);
  const out = (xs: ChipId[]) => xs.filter((x) => !moved.has(x));
  // Every other place without them; the zone's own as given (a chip that may not go there kept in it, where it was).
  const keep = (xs: ChipId[], mine: boolean) => (mine ? [...going, ...xs.filter((x) => !moved.has(x) && !ids.includes(x))] : out(xs));
  const next: Card = {
    title: keep(card.title, zone === 'title'),
    artist: keep(card.artist, zone === 'artist'),
    cover: keep(card.cover, zone === 'cover'),
    lines: card.lines.map((l, i) => keep(l, typeof zone === 'object' && 'line' in zone && zone.line === i)),
  };
  if (typeof zone === 'object' && 'newLine' in zone && going.length) {
    next.lines.splice(Math.max(0, Math.min(zone.newLine, next.lines.length)), 0, going);
  }
  next.lines = next.lines.filter((l) => l.length);
  return next;
}

/** A card as kept (prefs), made sound: none or not a card, the default; unknown chips, a chip twice and a chip where it may not go
 *  left out; empty lines gone. */
export function cardOf(saved: unknown, layout: CardLayout): Card {
  if (!saved || typeof saved !== 'object') return DEFAULTS[layout];
  const v = saved as Record<string, unknown>;
  const seen = new Set<ChipId>();
  const take = (xs: unknown, zone: Zone): ChipId[] =>
    (Array.isArray(xs) ? xs : []).filter((x): x is ChipId => isChip(x) && !seen.has(x) && fits(layout, zone, x) && !!seen.add(x));
  const title = take(v.title, 'title');
  const artist = take(v.artist, 'artist');
  const lines = (Array.isArray(v.lines) ? v.lines : []).map((l, i) => take(l, { line: i })).filter((l) => l.length);
  const cover = take(v.cover, 'cover');
  return { title, artist, lines, cover };
}
