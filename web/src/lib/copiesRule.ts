// A record and its copies, the page's rules, pure (docs/explanation/records-and-copies.md, "On the page"): whether a record shows,
// the dots on its card, which copy plays, the lines in its panel, and what each copy allows. `on` says whether a library is switched on (lib/sources: `shownIn`), the
// switches being the page's: one changed reaches the server later, and the list is not read again for it.
//
// A list says `copies`, or until the server folds its records (and for a server of another kind) the one `library`, or
// neither: a list with no libraries (the device's, a server's in its mode, Discover).
import type { AlbumCopy, AlbumsSource, KeepPreview, LibraryInfo, ListedAlbum, MoveTo, ReplaceBody, ReplacePreview } from './api';
import { ENTRY_WORDS } from './menuTable';

/** The formats that lose nothing, as the catalogue names them; an MP4 by its bitrate (`isLossless`). */
const LOSSLESS = new Set(['FLAC', 'WAV', 'AIFF', 'APE', 'WAVPACK']);
/** Whether a file or a record loses nothing, the server's one rule (`words::lossless`, shared/quality.json): FLAC, WAV, AIFF,
 *  APE and WavPack, and an MP4 at 500 kbps or more, which is ALAC. */
export const isLossless = (format: string | null | undefined, kbps: number | null = null) => {
  const f = format?.toUpperCase();
  return !!f && (LOSSLESS.has(f) || (f === 'MP4' && kbps !== null && kbps >= 500));
};
/** A record's or a copy's quality as every line says it, the server's one wording (`words::quality`, shared/quality.json):
 *  "FLAC", "MP3 320 kbps"; "Mixed formats" where its files differ, with no bitrate, as none is the whole record's. */
export const quality = (a: { format: string | null; bitrate_kbps: number | null }) =>
  !a.format ? 'Mixed formats' : isLossless(a.format, a.bitrate_kbps) || !a.bitrate_kbps ? a.format : `${a.format} ${a.bitrate_kbps} kbps`;

export type Held = { library?: string | null; copies?: AlbumCopy[]; tracks?: number };
export type Dot = { id: string; colour: string; name: string };
type On = (library: string) => boolean;

/** The libraries holding a record, each once: two folders of one library are two copies, and one place to name. */
export const librariesOf = (a: Held): string[] => [...new Set(a.copies?.map((c) => c.library) ?? (a.library ? [a.library] : []))];

/** Whether a record shows: any of its copies in a library switched on. An Incoming copy counts: with the kept library
 *  off, the Library is where it is found. A list with no libraries has nothing to switch off; a record with no copies
 *  (`copies: []`, one not had) is in none. */
export function recordOn(a: Held, on: On): boolean {
  if (!a.copies && !a.library) return true;
  return librariesOf(a).some(on);
}

/** The dots on a record's card, in the list's order: one for each library foreign to home (the owner, 2026-11-06). Home
 *  is the first kept library in the libraries' order, main or own music alike, and a switch does not change what it
 *  means. It goes without saying, so it has a dot only beside another kept library, and a duplicate shows both. Any other
 *  kept library has its dot, as a record only there says where it lies, and so has every Incoming one, beside a kept copy
 *  too. Copies in libraries switched off say nothing while another is on, and a card reached with all of them off (Home's
 *  crates, a search) names where it lies, home too. A server of one library has none: nothing there is foreign. */
export function dotsOf(a: Held, info: LibraryInfo[] | undefined, on: On): Dot[] {
  if (!info || info.length < 2) return [];
  const held = librariesOf(a);
  const allOff = !held.some(on);
  const shown = (allOff ? held : held.filter(on)).flatMap((id) => info.find((l) => l.id === id) ?? []);
  const home = info.find((l) => l.kind !== 'incoming')?.id;
  const keptElsewhere = shown.some((l) => l.kind !== 'incoming' && l.id !== home);
  return shown.flatMap(({ id, colour, name }) => (colour && (id !== home || keptElsewhere || allOff) ? { id, colour, name } : []));
}

/** What one copy of a record allows (decision 0034): moves into the server's other used libraries, Replace for an
 *  upgrade, Delete; each only when Cratarr can write its folder, and with a job in the conversion queue only Cancel. */
export type AlbumOffer = {
  /** The copy's library, as an action names it (`from`): none for an album of a list with no libraries. */
  library?: string;
  from: LibraryInfo | null;
  /** How a menu names the copy. */
  name: string;
  /** The libraries it can move into. */
  targets: LibraryInfo[];
  /** The main libraries it can Replace a copy in (decision 0101 point 2; from someone's own music, RY01). */
  replaceInto: LibraryInfo[];
  deletable: boolean;
  job: number | null;
};

/** Its move into `to` as the menus say it (the owner, 2026-11-04): an Incoming record, or one into someone's own music,
 *  is added to it ("Add to Your music", "Add to Music"); one between main libraries moves. */
export const adds = (from: LibraryInfo | null, to: LibraryInfo) => from?.kind === 'incoming' || to.kind === 'own';

/** Whether its move into `to` is a copy (C40, the owner 2026-11-04): a kept record into or out of someone's own music stays where
 *  it is, and a copy of it goes ("Copy to Your music"). Out of Incoming it is added, between main libraries moved. A departed
 *  user's music (its owner gone: `owner` null) goes into a main library whole, as the server moves it (T3). */
export const copies = (from: LibraryInfo | null, to: LibraryInfo) =>
  from?.kind !== 'incoming' && (from?.kind === 'own' || to.kind === 'own') && !(from?.kind === 'own' && from.owner === null && to.kind === 'main');

/** A move's words (C40, T3): a copy's, an add's, a move's. One place for the record's menu and Several albums. */
export const moveWords = (copying: boolean, adding: boolean) =>
  copying
    ? { verb: 'Save', none: 'saved to', past: 'Saved', not: 'Not saved', act: 'save' }
    : adding
      ? { verb: 'Add', none: 'added to', past: 'Added', not: 'Not added', act: 'add' }
      : { verb: 'Move', none: 'moved to', past: 'Moved', not: 'Not moved', act: 'move' };

/** The record menu's sentences for a move of `title` from `from` into `to`, as its preview says it (T3: `copy` is the server's
 *  word, so what the server moves says Move): the question (`lead`, the folder, `tail`; `ask` whole), its button, the toast,
 *  and the Undo's toast. A copy leaves the album where it is, and its Undo takes the copy away. `layout`: the one the plan names
 *  where `to` neither saved nor follows one (SCENARIOS-DC2 PL1, the preview's), which the tap saves as its Names: said after the
 *  question (`names`: its words and the layout apart, so the sheet can set the layout off). */
export function moveSentences(p: { title: string; from: string; to: string; folder: string; files: number; copy: boolean; adding: boolean; layout?: string | null }) {
  const w = moveWords(p.copy, p.adding);
  const lead = `${w.verb} ${p.title} ${p.copy || p.adding ? 'to' : 'into'} ${p.to} as `;
  const tail = ` (${p.files} ${p.files === 1 ? 'file' : 'files'})?${p.copy ? ` The album stays in ${p.from}.` : ''}`;
  const names = p.layout ? { lead: 'This saves ', layout: p.layout, tail: ` as ${p.to}'s Names.` } : null;
  return {
    lead,
    tail,
    names,
    ask: `${lead}${p.folder}${tail}${names ? ` ${names.lead}${names.layout}${names.tail}` : ''}`,
    button: `${w.verb} to ${p.to}`,
    done: `${w.past} ${p.title} to ${p.to}.`,
    undone: p.copy ? `${p.title} is no longer in ${p.to}.` : `${p.title} is back in ${p.from}.`,
  };
}

type Offered = Pick<AlbumsSource, 'library_info'>;
type Listed = Pick<ListedAlbum, 'id' | 'library' | 'copies'>;
type Rights = Pick<AlbumCopy, 'deletable' | 'keepable' | 'keep_to' | 'against' | 'replace_into'> & { library?: string };

/** Each library's copy of a record, once: of two folders of one library `from` names the first. Another server's album comes
 *  with its one copy (C36). A list with no libraries (the device's, Discover's) names no copy and allows nothing. */
function copiesIn(a: Listed): Rights[] {
  if (!a.copies) return [{ library: a.library ?? undefined, deletable: false, keepable: false, keep_to: null }];
  return a.copies.filter((c, i) => a.copies!.findIndex((x) => x.library === c.library) === i);
}

/** One offer per copy, in the list's order. A library already holding a copy is no target: that is Replace, not Move.
 *  An Incoming copy's Add to goes first where it goes by default (`keep_to`: the requester's own music, else the first
 *  main library), the others after it in the list's order. A better copy's Replace (C37a: its `against` says it replaces,
 *  better than the record's copy in a main library) takes the place of the record's copy in any main library holding one.
 *  Someone's own copy is copied into a main library's place where the server says it beats that library's copy (RY01's
 *  `replace_into`, one per library: OQ-N), by an administrator alone, whoever's it is and whether or not it is theirs to delete
 *  (RY02). `jobOf`: the conversion at work on a library's copy. */
export function offersOf(s: Offered, a: Listed, admin: boolean, jobOf: (library?: string) => number | null): AlbumOffer[] {
  const info = (id?: string) => s.library_info.find((l) => l.id === id) ?? null;
  const held = librariesOf(a);
  const mains = held.flatMap((id) => (info(id)?.kind === 'main' ? [info(id)!] : []));
  const others = s.library_info.filter((l) => !held.includes(l.id));
  return copiesIn(a).map((c) => {
    const from = info(c.library);
    const keepTo = c.keep_to;
    // An Incoming copy is added where it goes by default; by an administrator also to a main library or their own music
    // (decision 0101 point 2). A kept one goes between an administrator's libraries: into or out of own music as a copy (C40,
    // `copies`), never out of it into Incoming; between the others moved.
    const targets = !c.deletable
      ? []
      : from?.kind === 'incoming'
        ? others.filter((l) => c.keepable && (l.id === keepTo || (admin && (l.kind === 'main' || l.mine))))
        : admin
          ? // F34 (the owner, 2026-11-19): an Incoming library is filled by its fetcher alone, never a kept copy's target.
            others.filter((l) => l.kind !== 'incoming')
          : [];
    const kept = from?.kind === 'main' || from?.kind === 'own';
    return {
      library: c.library,
      from,
      name: from?.name ?? c.library ?? 'Incoming',
      targets: [...targets.filter((l) => l.id === keepTo), ...targets.filter((l) => l.id !== keepTo)],
      replaceInto:
        c.deletable && !kept && c.against?.replaces
          ? mains
          : admin && from?.kind === 'own'
            ? mains.filter((l) => c.replace_into?.some((s) => s.library === l.id && s.better && s.replaces))
            : [],
      deletable: c.deletable,
      job: jobOf(c.library),
    };
  });
}

/** One offer per copy, from the server's own actions for the record (SCENARIOS-SR: its Move to, Save to, Add to, Delete, Cancel
 *  conversion, each naming its copy's library in `from` and its target in `to`), with the libraries `info` names: what the
 *  several records' menu offers, nothing from the list's own fields. */
export function offersFromActions(actions: import('./generated/ActionView').ActionView[], info: LibraryInfo[]): AlbumOffer[] {
  const named = (id?: string) => info.find((l) => l.id === id) ?? null;
  // One per copy, by its library, in the order the server names them; Cancel conversion names its job, not its copy.
  const by = new Map<string, AlbumOffer>();
  const of = (key: string, library?: string) => {
    let o = by.get(key);
    if (!o) {
      const from = named(library);
      o = { library, from, name: from?.name ?? library ?? 'Incoming', targets: [], replaceInto: [], deletable: false, job: null };
      by.set(key, o);
    }
    return o;
  };
  for (const a of actions) {
    const { from, to } = a.fields ?? {};
    const target = named(to);
    if (a.name === 'cancel_conversion') {
      const job = Number(/\/jobs\/(\d+)\//.exec(a.href)?.[1]);
      if (Number.isFinite(job)) of(`job:${job}`).job = job;
    } else if ((a.name === 'move_to' || a.name === 'save_to' || a.name === 'add_to') && target) {
      const o = of(`copy:${from}`, from);
      if (!o.targets.includes(target)) o.targets.push(target);
    } else if (a.name === 'replace_in' && target) {
      of(`copy:${from}`, from).replaceInto.push(target);
    } else if (a.name === 'delete' || a.name === 'delete_from' || a.name === 'delete_arrival') {
      of(`copy:${from}`, from).deletable = true;
    }
  }
  return [...by.values()];
}

/** An entry of a record's menu that takes a copy somewhere: saved (a copy), added, or moved (F33), its icon by that. */
export type CopyEntry = { key: string; offer: AlbumOffer; to: LibraryInfo; label: string; verb: 'save' | 'add' | 'move' };

const free = (offers: AlbumOffer[]) => offers.filter((o) => o.job === null);

/** A move's verb into `to` (F33): a copy is saved, an Incoming one or one into own music added, between main libraries moved. */
export const verbOf = (from: LibraryInfo | null, to: LibraryInfo): CopyEntry['verb'] => (copies(from, to) ? 'save' : adds(from, to) ? 'add' : 'move');
const VERB_WORD = { save: ENTRY_WORDS.saveTo, add: ENTRY_WORDS.addTo, move: ENTRY_WORDS.moveTo } as const;
/** A move's entry as the menus say it: "Save to OWN", "Add to Music", "Move to MORE", from the table. */
export const moveLabel = (verb: CopyEntry['verb'], to: string) => `${VERB_WORD[verb]} ${to}`;

/** Replace's sheet for a copy from a library of `kind` (OQ-A, the owner 2026-11-17: "No, copy as it is"). From Incoming as ever:
 *  a cover to choose (`cover`), and Lidarr named where it may fetch the album
 *  again as it leaves Incoming (`lidarr`). From someone's own music (RY01) the copy goes in as it is and stays where it is: none of
 *  these, and the tap says what the sheet showed (`shown`, OQ-G). */
/** What a move's or Copy to's tap carries of its sheet (RF10, the owner's "writes nothing the sheet doesn't show"): the folder where
 *  the copy goes, how many files, and the copy's own folder, as its preview showed them; none without a preview that names both. */
export function moveSheet(p: Pick<KeepPreview, 'folder' | 'files' | 'from_dir'> | null | undefined): Pick<MoveTo, 'folder' | 'files' | 'from_dir'> | undefined {
  return p?.folder && p.from_dir ? { folder: p.folder, files: p.files, from_dir: p.from_dir } : undefined;
}

/** What a Replace from someone's own music carries of its sheet (RY01, OQ-G; RF10): its folder, tracks, added and files, and the own
 *  copy's folder, so the tap takes the copy shown; none without a preview that names its folder. */
export function replaceShown(p: Pick<ReplacePreview, 'folder' | 'tracks' | 'added' | 'files' | 'from_dir'> | null | undefined): Pick<ReplaceBody, 'folder' | 'tracks' | 'added' | 'files' | 'from_dir'> | undefined {
  if (!p?.folder) return undefined;
  return { folder: p.folder, tracks: p.tracks, added: p.added, files: p.files, ...(p.from_dir ? { from_dir: p.from_dir } : {}) };
}

export function replaceSheet(kind: LibraryInfo['kind'] | undefined) {
  const own = kind === 'own';
  return { cover: !own, lidarr: !own, shown: own };
}

/** A Replace's toast and its Undo's (RY02.4): of `title` into `to` (a library's name) from `fromName`. From Incoming the copy took
 *  the other's place, and its Undo puts it back in Incoming; from someone's own music it was copied and stays, and its Undo brings
 *  back what `to` had. */
export function replacedWords(title: string, to: string, fromName: string, kind: LibraryInfo['kind'] | undefined) {
  return { done: `Replaced ${title} in ${to}.`, undone: kind === 'own' ? `${to}'s copy of ${title} is back.` : `${title} is back in ${fromName}.` };
}

/** A ticked record with what each of its copies allows. */
type Ticked = { offers: AlbumOffer[] };

/** Several ticked records' Delete, what one has several have. While none of them has two copies, one entry: each its one
 *  copy. Else one per library by its name (`name`), as Move's are, so what goes is said and a record of two copies never
 *  loses both. */
export function deleteGroups<T extends Ticked>(items: T[]) {
  const able = items.flatMap((item) => free(item.offers).flatMap((offer) => (offer.deletable ? { item, offer } : [])));
  if (!able.length) return [];
  if (!items.some((x) => x.offers.length > 1)) return [{ name: null as string | null, them: able }];
  return [...new Set(able.map((x) => x.offer.name))].map((name) => ({ name: name as string | null, them: able.filter((x) => x.offer.name === name) }));
}

/** Each library they can move into, by its name (whichever server's), with what would go. A record goes once: the first
 *  of its copies that can, in the order they would play, as one entry cannot say which. */
export function moveGroups<T extends Ticked>(items: T[]) {
  const by = new Map<string, { item: T; offer: AlbumOffer; to: LibraryInfo; add: boolean; copy: boolean }[]>();
  for (const item of items)
    for (const offer of free(item.offers))
      for (const to of offer.targets) {
        const them = by.get(to.name) ?? [];
        if (!them.some((x) => x.item === item)) by.set(to.name, [...them, { item, offer, to, add: adds(offer.from, to), copy: copies(offer.from, to) }]);
      }
  // Copied where every one of them is (`copies`), else added where every one is (`adds`), else moved.
  return [...by].map(([name, them]) => ({ name, them, adding: them.every((x) => x.add), copying: them.every((x) => x.copy) }));
}

type Copied = Pick<ListedAlbum, 'library' | 'copies' | 'format' | 'bitrate_kbps'>;

/** A record as these copies leave it: the card's facts are the one that plays, the next in the list's order if that went. */
function led<A extends Copied>(a: A, copies: AlbumCopy[]): A {
  const lead = copies.find((c) => c.plays) ?? copies[0];
  return { ...a, copies: copies.map((c) => ({ ...c, plays: c === lead })), library: lead.library, format: lead.format, bitrate_kbps: lead.kbps };
}

/** A record once its copy in `library` went (of two folders the first, as `from` names it): null with its last. A record
 *  stays while one copy does. An album of a list naming no copies is its one library's. */
export function withoutCopy<A extends Copied>(a: A, library?: string): A | null {
  if (!a.copies) return null;
  const at = a.copies.findIndex((c) => c.library === library);
  const rest = a.copies.filter((_, i) => i !== at);
  return rest.length ? led(a, rest) : null;
}

/** A record once a Replace from its copy in `from` (a library of `kind`) took the place of a main library's copy (RY02.4): from
 *  Incoming that copy went into it, so it leaves; from someone's own music it was copied (RY01), and every copy stays. The main
 *  library's copy is listed still either way, what it is now coming with the next read. */
export function afterReplace<A extends Copied>(a: A, from: string | undefined, kind: LibraryInfo['kind'] | undefined): A | null {
  return kind === 'own' ? a : withoutCopy(a, from);
}

/** A record once its copy in `from` was copied into `to` (C40, T3): every copy stays as it was, and the new one is added, not
 *  playing. An album of a list naming no copies is as it was. */
export function withCopyAdded<A extends Copied>(a: A, from: string | undefined, to: string): A {
  const c = a.copies?.find((x) => x.library === from);
  return c ? { ...a, copies: [...a.copies!, { ...c, library: to, plays: false }] } : a;
}

/** A record once its copy in `from` moved into `to`: nothing leaves, the copy lies elsewhere. */
export function withCopyMoved<A extends Copied>(a: A, from: string | undefined, to: string): A {
  if (!a.copies) return { ...a, library: to };
  const at = a.copies.findIndex((c) => c.library === from);
  return led(a, a.copies.map((c, i) => (i === at ? { ...c, library: to } : c)));
}

/** The copy that plays as the switches stand now, for a card's format (`heardAs`) until the lists move (§9; DL2 took it off the
 *  record's page): the first on in the server's order, an Incoming copy never by itself beside a kept one. */
function copyPlaying(a: Held, info: LibraryInfo[] | undefined, on: On): AlbumCopy | null {
  const incoming = (c: AlbumCopy) => info?.find((l) => l.id === c.library)?.kind === 'incoming';
  return a.copies?.find((c) => on(c.library) && (c.plays || !incoming(c))) ?? null;
}

/** A record's card as the switches stand now: its format and bitrate are the copy that plays, and a switch thrown on the
 *  page moves that with no new list. */
export function heardAs<A extends Copied>(a: A, info: LibraryInfo[] | undefined, on: On): A {
  const c = (a.copies?.length ?? 0) > 1 ? copyPlaying(a, info, on) : null;
  return c && (c.format !== a.format || c.kbps !== a.bitrate_kbps) ? { ...a, format: c.format, bitrate_kbps: c.kbps } : a;
}
