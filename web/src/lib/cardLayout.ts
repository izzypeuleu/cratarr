// A record's card placed by hand (APP-2, its 0.18.12 cut: Basic and Advanced; the owner, 2026-12-03 and 2026-12-07): the Library's
// row and tile each have their own card, its chips in places: beside the title, after the artist, lines of their own, and on the
// cover, in one of its zones (#9, 0.19.6); a chip in no place is in the tray, hidden. The title, the artist, the cover and the menu are no chips. The defaults are
// today's look. Pure: the View sheet's editor (lib/CardEditor) and the shelf (lib/AlbumShelf) read it.

/** Every chip, each what a record's row draws today or what its data carries already (no field of the server's added). */
export const CHIPS = ['dots', 'year', 'playing', 'heart', 'tracks', 'quality', 'added', 'genres', 'length', 'type', 'plays', 'lastPlayed', 'rating', 'play'] as const;
export type ChipId = (typeof CHIPS)[number];
export type CardLayout = 'rows' | 'grid';

/** The cover's zones (#9, 0.19.6; the owner, by question, 2026-12-14: "Why do we need an order? The 5 zones are self
 *  explanatory"): its four corners and its middle, one chip each. The middle draws a larger button; while it holds one, the corners
 *  keep theirs, not drawn (`drawn`). */
export const SPOTS = ['upperLeft', 'upperRight', 'lowerLeft', 'lowerRight', 'middle'] as const;
export type Spot = (typeof SPOTS)[number];
/** What the cover's zones hold. */
export type CoverZones = Partial<Record<Spot, ChipId>>;
/** A card: its chips beside the title, after the artist, on lines of their own, and in the cover's zones. */
export type Card = { title: ChipId[]; artist: ChipId[]; lines: ChipId[][]; cover: CoverZones };
/** A place a chip goes: `line` an existing line, `newLine` a new one at that place among them, `cover` one of the cover's zones,
 *  `tray` none (hidden). */
export type Zone = 'title' | 'artist' | 'tray' | { line: number } | { newLine: number } | { cover: Spot };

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

/** Today's row and tile: Play in the cover's upper right corner. */
export const DEFAULTS: Record<CardLayout, Card> = {
  rows: { title: ['dots', 'year'], artist: ['playing'], lines: [['tracks', 'quality', 'added', 'genres']], cover: { upperRight: 'play' } },
  grid: { title: ['dots'], artist: [], lines: [], cover: { upperRight: 'play' } },
};

/** What the cover holds: what acts on the record (its play button, its heart). */
const ON_COVER: readonly ChipId[] = ['play', 'heart'];
/** Where the cover's old ordered row put each of them (before its zones): today's places, whatever the row's order, which the cover
 *  never followed (#9). */
const TODAYS: Partial<Record<ChipId, Spot>> = { play: 'upperRight', heart: 'lowerLeft' };
const isChip = (x: unknown): x is ChipId => typeof x === 'string' && (CHIPS as readonly string[]).includes(x);
const onCover = (zone: Zone): zone is { cover: Spot } => typeof zone === 'object' && 'cover' in zone;

/** Whether a chip may go there: the play button on the cover only; the cover only what acts on the record; a tile's title its
 *  dots only (a tile draws nothing else beside its title); the tray anything. */
export function fits(layout: CardLayout, zone: Zone, chip: ChipId): boolean {
  if (zone === 'tray') return true;
  if (onCover(zone)) return ON_COVER.includes(chip);
  if (chip === 'play') return false;
  if (zone === 'title' && layout === 'grid') return chip === 'dots';
  return true;
}

/** The cover's zones that hold a chip, in the zones' order. */
const held = (cover: CoverZones): [Spot, ChipId][] => SPOTS.flatMap((s) => (cover[s] ? [[s, cover[s]] as [Spot, ChipId]] : []));
const placed = (card: Card): ChipId[] => [...card.title, ...card.artist, ...card.lines.flat(), ...held(card.cover).map(([, x]) => x)];
/** The cover's zones without `gone`. */
const coverWithout = (cover: CoverZones, gone: (x: ChipId) => boolean): CoverZones => Object.fromEntries(held(cover).filter(([, x]) => !gone(x)));

/** What the cover draws, zone by zone: the middle alone while it holds one, else the corners. */
export function drawn(cover: CoverZones): [Spot, ChipId][] {
  return cover.middle ? [['middle', cover.middle]] : held(cover);
}

/** The chips in no place: the tray, in the chips' own order. */
export function tray(card: Card): ChipId[] {
  const on = new Set(placed(card));
  return CHIPS.filter((x) => !on.has(x));
}

/** The card with `zone` holding `ids`, in that order: each taken from wherever it was; one that may not go there stays where it
 *  was; a line left empty goes. */
export function withZone(card: Card, layout: CardLayout, zone: Zone, ids: readonly string[]): Card {
  if (onCover(zone)) return withSpot(card, layout, zone.cover, ids);
  const going = ids.filter(isChip).filter((x, i, all) => all.indexOf(x) === i && fits(layout, zone, x));
  const moved = new Set(going);
  const out = (xs: ChipId[]) => xs.filter((x) => !moved.has(x));
  // Every other place without them; the zone's own as given (a chip that may not go there kept in it, where it was).
  const keep = (xs: ChipId[], mine: boolean) => (mine ? [...going, ...xs.filter((x) => !moved.has(x) && !ids.includes(x))] : out(xs));
  const next: Card = {
    title: keep(card.title, zone === 'title'),
    artist: keep(card.artist, zone === 'artist'),
    cover: coverWithout(card.cover, (x) => moved.has(x)),
    lines: card.lines.map((l, i) => keep(l, typeof zone === 'object' && 'line' in zone && zone.line === i)),
  };
  if (typeof zone === 'object' && 'newLine' in zone && going.length) {
    next.lines.splice(Math.max(0, Math.min(zone.newLine, next.lines.length)), 0, going);
  }
  next.lines = next.lines.filter((l) => l.length);
  return next;
}

/** The card with a chip in the cover's zone `spot`, which holds one: of `ids` (the drop's list, the one there before among them, in
 *  either order), the one not there yet, taken from wherever it was. The one there before goes where that one came from, if it was
 *  another of the cover's zones (the two change places), else to the tray. */
function withSpot(card: Card, layout: CardLayout, spot: Spot, ids: readonly string[]): Card {
  const there = card.cover[spot];
  const coming = ids.filter(isChip).find((x) => x !== there && fits(layout, { cover: spot }, x));
  if (!coming) return card;
  const from = SPOTS.find((s) => card.cover[s] === coming);
  const gone = (x: ChipId) => x === coming || x === there;
  const lines = card.lines.map((l) => l.filter((x) => !gone(x))).filter((l) => l.length);
  const cover: CoverZones = { ...coverWithout(card.cover, gone), [spot]: coming };
  if (there && from) cover[from] = there;
  return { title: card.title.filter((x) => !gone(x)), artist: card.artist.filter((x) => !gone(x)), lines, cover };
}

/** A card as kept (prefs), made sound: none or not a card, the default; unknown chips, a chip twice and a chip where it may not go
 *  left out; empty lines gone. A cover kept as the old ordered row (before its zones) in today's places (`TODAYS`). */
export function cardOf(saved: unknown, layout: CardLayout): Card {
  if (!saved || typeof saved !== 'object') return DEFAULTS[layout];
  const v = saved as Record<string, unknown>;
  const seen = new Set<ChipId>();
  const take = (xs: unknown, zone: Zone): ChipId[] =>
    (Array.isArray(xs) ? xs : []).filter((x): x is ChipId => isChip(x) && !seen.has(x) && fits(layout, zone, x) && !!seen.add(x));
  const title = take(v.title, 'title');
  const artist = take(v.artist, 'artist');
  const lines = (Array.isArray(v.lines) ? v.lines : []).map((l, i) => take(l, { line: i })).filter((l) => l.length);
  const cover: CoverZones = {};
  const one = (x: unknown, spot: Spot | undefined) => {
    if (!spot || !isChip(x) || seen.has(x) || !fits(layout, { cover: spot }, x) || cover[spot] !== undefined) return;
    seen.add(x);
    cover[spot] = x;
  };
  if (Array.isArray(v.cover)) for (const x of v.cover) one(x, isChip(x) ? TODAYS[x] : undefined);
  else if (v.cover && typeof v.cover === 'object') for (const s of SPOTS) one((v.cover as Record<string, unknown>)[s], s);
  return { title, artist, lines, cover };
}
