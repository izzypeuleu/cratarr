// One artist page by id (W10, C55): Cratarr's own artist is asked for by their id for life (`ar-<n>`), so two artists of one
// name are two pages. Go to artist opens by name where only a name is known; the server says who that is, and the panel moves to
// their id. Bandcamp's previews and Discover's suggestions go to Cratarr's page; another server's artist (server mode) and the
// device's own music (local mode) stay by name, as they have no Cratarr ids. Pure.

/** Cratarr's own artist's id for life, as the server serves it. */
export const isArtistId = (s: string) => /^ar-\d{1,15}$/.test(s);

/** Whom a list's row of an artist stands for (W10, SCENARIOS-DC3 LVA.2's row): Cratarr's own artist by their id for life, where the
 *  server gives one; none for another server's artist (its mode), one found by name alone, or a row of another kind. */
export function ownArtistId(hit: { kind: string; subject: string; id?: string | null }): string | null {
  return hit.kind === 'artist' && hit.subject.startsWith('artist:cratarr/') && !!hit.id && isArtistId(hit.id) ? hit.id : null;
}

/** How an artist page asks the server: by id where its subject is one, else by name. */
export const artistAsk = (nameOrId: string): { id: string } | { name: string } => (isArtistId(nameOrId) ? { id: nameOrId } : { name: nameOrId });

/** Whose page Go to artist opens: Bandcamp's preview and a Discover suggestion are Cratarr's; any other source stays its own. */
export const artistSource = (source: string) => (source === 'bandcamp' || source === 'discover' ? 'cratarr' : source);

/** Where an artist page opened by name moves once the server says who it is: to their id, on Cratarr's own page only; none where it
 *  was opened by id already, or the server knows nobody of the name. */
export function movedTo(source: string, asked: string, answered: { id?: string | null }): string | null {
  if (source !== 'cratarr' || isArtistId(asked) || !answered.id || !isArtistId(answered.id)) return null;
  return answered.id;
}

/** The page's title: the name the server answers, else the one asked (an id, not a name, says nothing until then). Plain, even
 *  where namesakes share it (the owner, 2026-11-06: a number only where a view shows two). */
export const artistTitle = (asked: string, answered: string | null | undefined) =>
  answered && !isArtistId(answered) ? answered : isArtistId(asked) ? '' : asked;

/** "Rone (2)": an artist's number, only where the list shown holds another of the same name, and the server gave them one. */
export function artistLabel(name: string, number: number | null | undefined, shown: readonly string[]): string {
  const same = (x: string) => x.trim().toLowerCase() === name.trim().toLowerCase();
  return number && shown.filter(same).length > 1 ? `${name} (${number})` : name;
}

/** How a related or Beyond artist opens (W10): by their id where Cratarr has them, else by their MusicBrainz id (the server opens
 *  them, `POST /api/artists/open`), else by name. Never a Bandcamp album or MusicBrainz's page. */
export type ArtistOpen = { id: string } | { mbid: string; name: string } | { name: string };
export function artistOpen(a: { id?: string | null; mbid?: string | null; name: string }): ArtistOpen {
  if (a.id && isArtistId(a.id)) return { id: a.id };
  if (a.mbid) return { mbid: a.mbid, name: a.name };
  return { name: a.name };
}

/** An artist a record credits, as its view names them: by their id for life (`ar-<n>`) where Cratarr has them. */
export type ArtistOf = { name: string; id?: string | null };
/** An album's artist chip: whom it asks for and opens (an id, else a name; none where nobody can be), and its words. */
export type AlbumChip = { ask: string | null; label: string };
/** An album's artist chips (F38, F39): one per credited artist, in the credit's order, each by their name; one alone the same,
 *  never the credit's `line` (a sort form or a "feat." is no artist's name; the owner, 2026-12-20: "Always the artist's name").
 *  The `line` only where the chip opens no one.
 *  The record's own credit first, with ids (the review of 1.2: M8, a record not had has no row in the library list, and a record
 *  opened before the list has loaded showed one chip, then two; M9, a chip asked by a name showed the first of two of one name).
 *  Without it, the library list's artists (`listed`, with their ids since 3a-3), else the main artist of the line (`main`), by name.
 *  Cratarr's own record (`byIdOnly`, SCENARIOS-CI CI.3) asks by id alone: one known only by a name is shown, unable. */
export function albumChips(
  line: string | null | undefined,
  main: string | null,
  credited?: readonly ArtistOf[] | null,
  listed?: readonly ArtistOf[] | null,
  byIdOnly = false,
): AlbumChip[] {
  const askOf = (a: ArtistOf) => (a.id && isArtistId(a.id) ? a.id : byIdOnly ? null : a.name);
  const each = (credited?.length ? credited : (listed ?? [])).map((a) => ({ ask: askOf(a), name: a.name }));
  if (each.length > 1) return each.map(({ ask, name }) => ({ ask, label: name }));
  const ask = each.length ? each[0].ask : byIdOnly ? null : main;
  const label = ask ? (each[0]?.name ?? ask) : line || each[0]?.name;
  return label ? [{ ask, label }] : [];
}

/** A Discover card's credited artist as the server sends it (CI.1): their MusicBrainz id, and the artist here holding it. */
export type CardCredited = { mbid: string; id?: string | null; name?: string | null };
/** A Discover card's Go to entry: its words and how it opens. */
export type CardArtist = { label: string; open: ArtistOpen };
/** A Discover card's Go to (SCENARIOS-CI CI.2, CI.3): each credited artist here, by their id; else the one artist the card names
 *  by their MusicBrainz id (a credit theirs alone, or G7's), by it; never a name. A shared credit's artists not here are reached
 *  through the record, whose panel names them. */
export function cardArtists(a: { artist: string; artist_mbid?: string | null; credited?: readonly CardCredited[] | null }): CardArtist[] {
  const credited = a.credited ?? [];
  const here = credited.flatMap((c) => (c.id && isArtistId(c.id) ? [{ label: c.name ?? a.artist, open: { id: c.id } }] : []));
  if (here.length) return here;
  const alone = credited.length ? (credited.length === 1 ? credited[0].mbid : null) : a.artist_mbid;
  return alone ? [{ label: a.artist, open: { mbid: alone, name: a.artist } }] : [];
}

/** A Bandcamp credit's candidate as its sheet names them (BCA.5): name, disambiguation, type, country and years, as known. */
export function candidateLine(c: import('./generated/BandcampCandidate').BandcampCandidate): string {
  return [c.name, c.disambiguation, c.kind, c.country, c.years].filter((x) => x && x.trim()).join(' · ');
}

/** A Bandcamp album view's artist chip (BCA.5, BCA.9): its words, whom it opens (never a name alone), the candidates its sheet
 *  offers, and why it is unable where it is. */
export type BandcampChip = {
  label: string;
  open: ArtistOpen | null;
  candidates: readonly import('./generated/BandcampCandidate').BandcampCandidate[] | null;
  why: string | null;
};
/** A Bandcamp album view's chips: the artists the card that opened it named by id (BCA.9), each opening; else its credit's one
 *  chip by who the server found it is (BCA.5): found, opening them by their MusicBrainz id; candidates, a sheet of them; none
 *  found, being asked or failed, unable, saying why. */
export function bandcampChips(credit: import('./generated/BandcampCredit').BandcampCredit | null | undefined, line: string, given?: readonly CardArtist[] | null): BandcampChip[] {
  const byId = (o: ArtistOpen) => 'id' in o || 'mbid' in o;
  const handed = (given ?? []).filter((g) => byId(g.open)).map((g) => ({ label: g.label, open: g.open, candidates: null, why: null }));
  if (handed.length) return handed;
  const one = (x: Partial<BandcampChip>): BandcampChip[] => [{ label: line, open: null, candidates: null, why: null, ...x }];
  switch (credit?.state) {
    case 'found':
      return one({ open: { mbid: credit.mbid, name: credit.name } });
    case 'candidates':
      return one({ candidates: credit.candidates });
    case 'none':
      return one({ why: 'Not on MusicBrainz' });
    case 'asking':
      return one({ why: 'Looking it up…' });
    case 'failed':
      return one({ why: 'MusicBrainz could not be asked' });
    default:
      return one({});
  }
}
