// What every menu holds, in what order (decision 0058, amended 2026-10-30: "overall consistency of our context menu
// population rules"): the table is this code. Each menu renders its cards from `cardsOf` and sorts its large actions
// with `inOrder`; what is true of the object (in the app, an administrator's, has tracks) decides which entries show,
// never where. No runes, so the tests take it as it is (tests/menu-table.test.ts holds every menu to it).

import { recordWord } from './recordTypeRules';

export type MenuKind = 'track' | 'album' | 'artist' | 'label' | 'playlist' | 'crate' | 'queue' | 'selection' | 'bandcamp';

/** 0058's groups, B to H; A is the large actions. `library` is Change's second card (an album's library's own),
 *  `discover` Discover's own card (Want, Not interested; decisions 0070 and 0071), `extra` what a list's own items
 *  add to a selection's menu (several albums' Keep, Delete…), last. */
export type MenuGroupId = 'go' | 'discover' | 'feel' | 'collect' | 'take' | 'know' | 'change' | 'library' | 'remove' | 'extra';

export type EntryId =
  | 'view'
  | 'goAlbum'
  | 'goArtist'
  | 'goLabel'
  | 'goGenre'
  | 'soundsLike'
  | 'otherVersions'
  | 'discover'
  | 'favourite'
  | 'rating'
  | 'excludeEverywhere'
  | 'excludeArtist'
  | 'excludeLabel'
  | 'notInCrate'
  | 'addToPlaylist'
  | 'pin'
  | 'copyToMine'
  | 'saveAsPlaylist'
  | 'startCrate'
  | 'grabCrate'
  | 'download'
  | 'keep'
  | 'removeFromDevice'
  | 'share'
  | 'sharedWithUsers'
  | 'openOnBandcamp'
  | 'artistOnBandcamp'
  | 'info'
  | 'webSearch'
  | 'geniusSearch'
  | 'rename'
  | 'renameWord'
  | 'mergeWord'
  | 'spokenAs'
  | 'edit'
  | 'changeCover'
  | 'missingTracks'
  | 'deviceCover'
  | 'serverCover'
  | 'devicePicture'
  | 'albumPicture'
  | 'betterCopy'
  | 'alwaysAccept'
  | 'repair'
  | 'sync'
  | 'queues'
  | 'playFrom'
  | 'cancelConversion'
  | 'moveTo'
  | 'replaceIn'
  | 'removeFromQueue'
  | 'removeFromList'
  | 'removeWord'
  | 'removeResume'
  | 'clearQueue'
  | 'deleteAlbum'
  | 'deletePlaylist'
  | 'deleteCrate'
  | 'goPlaylist'
  | 'extra';

export type MenuCard = { group: MenuGroupId; entries: readonly EntryId[]; label?: string };
type Kind = { actions: readonly string[]; cards: readonly MenuCard[] };

/** The large actions' names in their order (0058's A): a menu shows the ones that apply. */
/** Resume's name (decision 0030): the page's own large action beside Play, a record's too until the server sends it. */
export const RESUME = 'Resume';
const PLAY = ['Play', RESUME, 'Shuffle', 'Play next', 'Add to queue', 'Ask to play next', 'Ask to add to queue', 'Start radio'];

export const MENUS: Record<MenuKind, Kind> = {
  track: {
    // A queue row's own: Play now, and Play next moving it (or "Play again next", a copy, where it cannot move). From a list:
    // Play from here, the list from that track (a row's tap plays the track alone, decision 0033 amended).
    actions: ['Play now', 'Play from here', 'Play next', 'Play again next', 'Add to queue', 'Ask to play next', 'Ask to add to queue', 'Start radio'],
    cards: [
      { group: 'go', entries: ['goAlbum', 'goArtist', 'goLabel', 'goGenre', 'soundsLike', 'otherVersions'] },
      { group: 'discover', entries: ['discover'] },
      // Its artists too (0.10, decision 0083): each credited one out everywhere, or out of the crate it is opened in.
      { group: 'feel', entries: ['favourite', 'excludeEverywhere', 'excludeArtist', 'notInCrate'] },
      { group: 'collect', entries: ['addToPlaylist'] },
      { group: 'take', entries: ['download', 'share'] },
      { group: 'know', entries: ['info', 'webSearch', 'geniusSearch'] },
      // A track asked for of one's own player (0.10): whoever asked, accepted at once from now on or not.
      // Its own words (decision 0097; administrators'), where they differ from its record's.
      // A line with no playable file: its playlist's Repair… (SCENARIOS-DC1b TK8), where the server offers it.
      { group: 'change', entries: ['edit', 'betterCopy', 'repair', 'alwaysAccept'] },
      { group: 'remove', entries: ['removeFromQueue', 'removeFromList'] },
    ],
  },
  // Another server's album and this device's own music (AlbumMenu); a Cratarr record's entries are the server's (RS01: its
  // words table and when-table, shared/entries.json; SCENARIOS-DC1 RS23).
  album: {
    actions: PLAY,
    cards: [
      { group: 'go', entries: ['view', 'goArtist', 'goGenre'] },
      { group: 'feel', entries: ['favourite', 'rating'] },
      { group: 'collect', entries: ['addToPlaylist'] },
      // Remove from this device beside what put it there (the owner, 2026-10-26: last in the menu it was out of sight).
      { group: 'take', entries: ['download', 'keep', 'removeFromDevice', 'share'] },
      { group: 'know', entries: ['webSearch', 'geniusSearch'] },
      { group: 'change', entries: ['deviceCover', 'serverCover'] },
      { group: 'remove', entries: ['removeResume'] },
    ],
  },
  artist: {
    actions: ['Play', 'Shuffle', 'Play next', 'Add to queue', 'Start radio'],
    cards: [
      // Sounds like them: the crate search's sentence with the artist as its "like" term (0.12, one way to make a crate).
      { group: 'go', entries: ['soundsLike'] },
      // Out everywhere, or out of the crate it is opened from (0.10, decision 0083).
      { group: 'feel', entries: ['favourite', 'excludeArtist', 'notInCrate'] },
      { group: 'collect', entries: ['addToPlaylist'] },
      { group: 'take', entries: ['download', 'keep', 'removeFromDevice', 'share'] },
      { group: 'know', entries: ['webSearch'] },
      { group: 'change', entries: ['devicePicture', 'albumPicture'] },
    ],
  },
  // A label's sheet (SCENARIOS-DC3 LBL.2, OQ-DC3-2 (b)): the artist sheet's rows that need no new store, a heart, Out everywhere (or
  // Take back) and Go to label where it is opened from elsewhere; each drawn where the server's answer offers it (lib/LabelMenu).
  label: {
    actions: ['Play', 'Shuffle', 'Add to queue', 'Start radio'],
    cards: [
      { group: 'go', entries: ['goLabel'] },
      { group: 'feel', entries: ['favourite', 'excludeLabel'] },
      { group: 'collect', entries: ['addToPlaylist'] },
      { group: 'take', entries: ['share'] },
      { group: 'know', entries: ['webSearch'] },
    ],
  },
  // Play next and Add to queue are not a playlist's, a crate's or a genre's (the owner, 2026-10-23).
  playlist: {
    actions: ['Play', 'Shuffle', 'Start radio'],
    cards: [
      { group: 'go', entries: ['view'] },
      { group: 'feel', entries: ['favourite'] },
      { group: 'collect', entries: ['pin', 'copyToMine'] },
      { group: 'take', entries: ['download', 'keep', 'share', 'sharedWithUsers'] },
      { group: 'know', entries: ['info'] },
      { group: 'change', entries: ['edit', 'rename', 'spokenAs', 'repair', 'sync'] },
      { group: 'remove', entries: ['deletePlaylist'] },
    ],
  },
  crate: {
    actions: ['Play', 'Shuffle', 'Start radio'],
    cards: [
      { group: 'go', entries: ['view'] },
      // A crate of one's own is saved as a playlist; what sounds like something starts a crate of its own; a word's crate
      // (a style, a mood, a tag, a label) grabs a crate of that word to refine (0.12).
      { group: 'collect', entries: ['saveAsPlaylist', 'startCrate', 'grabCrate'] },
      { group: 'take', entries: ['download', 'keep', 'share'] },
      // A word's (decision 0097; administrators'): its spelling everywhere, and out of the record it is opened from.
      { group: 'change', entries: ['edit', 'renameWord', 'mergeWord'] },
      { group: 'remove', entries: ['removeWord', 'deleteCrate'] },
    ],
  },
  // A genre's crate is a crate (SCENARIOS-DC1b CT1): no kind of its own, its entries as its entity sends them.
  // A queue's Shuffle and Repeat are at its header's end, not large actions.
  queue: {
    actions: [],
    cards: [
      { group: 'collect', entries: ['saveAsPlaylist'] },
      { group: 'take', entries: ['download'] },
      { group: 'change', entries: ['queues'] },
      { group: 'remove', entries: ['clearQueue'] },
    ],
  },
  selection: {
    actions: ['Play', 'Shuffle', 'Play next', 'Add to queue', 'Start radio'],
    cards: [
      // A record's tracks in a list: its album (the owner, 2026-11-02: Go to album and the crate's Excludes came last,
      // apart from Exclude everywhere; every exclusion is one card).
      { group: 'go', entries: ['goAlbum'] },
      { group: 'feel', entries: ['excludeEverywhere', 'notInCrate'] },
      { group: 'collect', entries: ['addToPlaylist'] },
      { group: 'take', entries: ['download'] },
      { group: 'extra', entries: ['extra'] },
    ],
  },
  // Bandcamp's previews (decision 0071): queued like any track, never downloaded, kept or in a playlist; bought there.
  bandcamp: {
    actions: ['Play', 'Shuffle', 'Play next', 'Add to queue'],
    cards: [
      { group: 'go', entries: ['goArtist'] },
      { group: 'discover', entries: ['discover'] },
      { group: 'take', entries: ['openOnBandcamp', 'artistOnBandcamp', 'share'] },
    ],
  },
};

/** The groups' order, 0058's B to H with Discover's after Go to and a selection's extra last. */
export const GROUP_ORDER: readonly MenuGroupId[] = ['go', 'discover', 'feel', 'collect', 'take', 'know', 'change', 'library', 'remove', 'extra'];

/** Entries that render a card of their own (lib/DiscoverEntries, a selection's `extra`): not wrapped in another. */
export const OWN_CARD: readonly EntryId[] = ['discover', 'extra'];

/** The names that are the same everywhere (0058: Info not Details, View for the object, Go to for another); the
 *  entries named by what they are about ("Go to Bonobo", "Delete 3 playlists", "Delete EP": a record by its type,
 *  lib/recordTypeRules) are left out. */
export const ENTRY_NAME: Partial<Record<EntryId, string>> = {
  renameWord: 'Rename everywhere',
  mergeWord: 'Merge into…',
  removeWord: 'Remove from this record',
  goPlaylist: 'Go to playlist',
  soundsLike: 'Sounds like this',
  otherVersions: 'Other versions',
  favourite: 'Favourite',
  addToPlaylist: 'Add to playlist',
  copyToMine: 'Copy to my playlists',
  saveAsPlaylist: 'Save as playlist',
  startCrate: 'Start a crate from it',
  grabCrate: 'Grab a crate',
  download: 'Download…',
  keep: 'Sync to this device',
  removeFromDevice: 'Remove from this device',
  share: 'Share',
  sharedWithUsers: 'Shared with other users',
  openOnBandcamp: 'Open on Bandcamp',
  info: 'Info',
  webSearch: 'Web search',
  geniusSearch: 'Genius search',
  rename: 'Rename',
  spokenAs: 'Spoken as…',
  edit: 'Edit',
  changeCover: 'Change cover',
  missingTracks: 'Missing tracks…',
  deviceCover: 'Change cover on this device',
  serverCover: "Use the server's cover",
  devicePicture: 'Change picture on this device',
  albumPicture: 'Use their album cover',
  betterCopy: 'Find a better copy…',
  repair: 'Repair…',
  sync: 'Sync…',
  queues: 'Queues…',
  cancelConversion: 'Cancel conversion',
  removeFromQueue: 'Remove from queue',
  removeResume: 'Remove resume point',
  clearQueue: 'Clear the queue',
  deleteCrate: 'Delete crate',
};

/** The verbs of entries named by what they are about, and the link sheet's own (F19): one place for each word. Go to, View and
 *  Delete name a record by its type (F31, F35, GOTO); a copy is saved, an Incoming one added, between main libraries moved (F33). */
export const ENTRY_WORDS = {
  openEdition: 'Open the edition',
  references: 'References…',
  goTo: 'Go to',
  view: 'View',
  saveTo: 'Save to',
  addTo: 'Add to',
  moveTo: 'Move to',
} as const;

/** The one map of a destination's icon (F32), the owner's choices: an album the disc, an artist the user, a playlist, a crate, a
 *  genre the swatch, Sounds like this the notes, View the arrow out, outside sites the external link, Requests the inbox; Save to,
 *  Add to, Move to their own (F33); Other versions the stack (OQ-F32), a work the beamed notes. */
export const ICON_OF = {
  album: 'disc',
  artist: 'user',
  label: 'disc',
  playlist: 'playlists',
  crate: 'crates',
  genre: 'swatch',
  soundsLike: 'music',
  view: 'squareArrowOutUpRight',
  outside: 'externalLink',
  requests: 'inbox',
  saveTo: 'save',
  addTo: 'plus',
  moveTo: 'intoBox',
  versions: 'stack',
  work: 'notes',
} as const;

/** A record's Go to, named by its type (GOTO.1, F31.3): "Go to EP", "Go to compilation"; "Go to record" where none is known. */
export const goToName = (type?: string | null, secondary?: readonly string[] | null) => `${ENTRY_WORDS.goTo} ${recordWord(type, secondary)}`;

/** A thing's View (F35): a record's by its type ("View EP", "View record"), a crate's, a genre's, a playlist's by its kind. */
export function viewName(kind: 'album' | 'crate' | 'genre' | 'playlist', type?: string | null, secondary?: readonly string[] | null): string {
  return `${ENTRY_WORDS.view} ${kind === 'album' ? recordWord(type, secondary) : kind}`;
}

/** Names no menu uses any more: what 0058 and its amendment renamed, Delete album (a record by its type, 2026-11-01), and a bare
 *  View (F35: named by what it is about; "View album" is back as a record's). */
export const RETIRED_NAMES = ['Details', 'View', 'Keep on this device', 'Download once', 'Export…', 'Delete album'];

/** What a sheet the device draws itself offers out of reach (decision 0085: don't offer what can't be upheld; the owner,
 *  2026-10-30): DOMAIN-CORE §14's (the device's own music, another server's mode, a Bandcamp preview) and the sheets not drawn from
 *  an entity yet. A navigation reads the service worker's last copy (lib/away), a heart, a rating, a playlist's membership or name
 *  and an exclusion are kept on the device and sent later (lib/later), the queue and what is on this device are the device's own,
 *  and a web search needs the internet, not Cratarr. A sheet drawn from its entity offers what the server marked `away` instead
 *  (SCENARIOS-DC1b TK12: no away set of the page's own for it), and the device's own entries beside it (`DEVICE_OWN`). */
export const DEVICE_AWAY: ReadonlySet<EntryId> = new Set<EntryId>([
  'view',
  'goAlbum',
  'goArtist',
  'goGenre',
  'favourite',
  'rating',
  'excludeEverywhere',
  'excludeArtist',
  'notInCrate',
  'addToPlaylist',
  'rename',
  'removeFromDevice',
  'webSearch',
  'geniusSearch',
  'openOnBandcamp',
  'artistOnBandcamp',
  'queues',
  'removeFromQueue',
  'removeFromList',
  'removeResume',
  'clearQueue',
  'extra',
]);

/** The large actions that need Cratarr itself (Play and the queue's play what is on this device out of reach, lib/play). */
export const ACTIONS_NEED_SERVER: ReadonlySet<string> = new Set(['Start radio', 'Ask to play next', 'Ask to add to queue']);

/** The entries the device draws beside an entity's (the player's 0.19 entries, what is on this device, a selection's own): its own,
 *  so they work away whatever the server sent. */
export const DEVICE_OWN: ReadonlySet<EntryId> = new Set<EntryId>(['queues', 'removeFromQueue', 'clearQueue', 'removeFromDevice', 'removeResume', 'extra']);

/** Whether a menu shows entry `e` (`away`: Cratarr out of reach): a sheet drawn from its entity by the server's `away` marks
 *  (`marks`, TK12), the device's own beside them; one the device draws itself by `DEVICE_AWAY`. */
export const offeredAway = (e: EntryId, away: boolean, marks?: (e: EntryId) => boolean) =>
  !away || (marks ? marks(e) || DEVICE_OWN.has(e) : DEVICE_AWAY.has(e));

/** Whether a menu shows the large action named `label`. */
export const actionAway = (label: string, away: boolean) => !away || !ACTIONS_NEED_SERVER.has(label);

/** A kind's cards, in the table's order. */
export const cardsOf = (kind: MenuKind): readonly MenuCard[] => MENUS[kind].cards;

/** The large actions a menu offers, in the table's order (equals as given; one the table does not name, last). */
export function inOrder<T extends { label: string }>(kind: MenuKind, actions: readonly T[]): T[] {
  const order = MENUS[kind].actions;
  const at = (a: T) => {
    const i = order.indexOf(a.label);
    return i < 0 ? order.length : i;
  };
  return actions
    .map((a, i) => ({ a, i }))
    .sort((x, y) => at(x.a) - at(y.a) || x.i - y.i)
    .map((x) => x.a);
}

/** The entries that keep music: Download… (to this device, or as files) and Sync to this device, each needing the "Offline"
 *  right (SCENARIOS-DC1b RI3: every door that keeps music refuses without it; playback never does). */
const KEEPS_MUSIC: ReadonlySet<EntryId> = new Set<EntryId>(['download', 'keep']);

/** Whether a menu offers entry `e` to the viewer's rights (RI3): one that keeps music only with "Offline". */
export const offeredTo = (e: EntryId, p: { offline: boolean }) => p.offline || !KEEPS_MUSIC.has(e);
