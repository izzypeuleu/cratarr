// A Bandcamp album's Want (decision 0071, the owner 2026-10-25: "the Discover buttons need their own section or group"; "When
// playing any Bandcamp release, its context menu should offer the Want option"; 2026-12-07: and its page's action row): the one
// source of it, for its sheet's Discover group (lib/DiscoverEntries) and its page's action row (lib/PlaylistView). The Discover
// suggestion its album page is: Want (or Requested) and Not interested, as on Discover's own menu. Not a suggestion: Want for it
// (or Requested), as for any missing album: by the record that holds its page, else by the release group it was found by and its
// page, with the album's own names (W12, lib/wantPath; a track is wanted as its album, by the album's artist). Requested comes
// from the server: the account's requests of that record, else that group, never names.
import { albumView, getDiscover, getRequests, notDiscover, wantAlbum, wantDiscover, type DiscoverAlbum } from './api';
import { sayWantFailed } from './albums.svelte';
import { albumIdOf, BANDCAMP, samePage } from './bandcampPreview';
import { on } from './events.svelte';
import { requestOpen } from './requestState';
import { toast } from './toast.svelte';
import { withUndo } from './undo.svelte';
import { askedFor, wantEntry, wantOf, type Wantable } from './wantPath';

/** What it is about: its album page, and its names where its album's own can't be read (Bandcamp switched off or holding). */
export type WantAbout = { page: string | null; artist: string | null; album: string | null };

/** What is known of one album's Want: `suggestion` and `other` as read. */
type Known = {
  suggestion: { album: DiscoverAlbum; asked: boolean; may: boolean } | null;
  /** Not a suggestion: what its Want sends, whether the account has asked for it, may ask. */
  other: { want: Wantable; asked: boolean; may: boolean } | null;
};

/** One state per album (0.19.4, the owner 2026-12-11: its sheet said Requested while its page's action row still offered Want):
 *  every view of it reads this, keyed as `key` below, and a Want or Not interested through any of them reads it again for all. */
const known = $state<Record<string, Known>>({});
/** The views showing each album now, and the latest reading of it (an answer to an earlier one is dropped). */
const held = new Map<string, { views: number; reading: number }>();

/** Reads the album `k` names again: a Discover suggestion of its page, else its album as Cratarr names it, else its names as given. */
function read(k: string) {
  const h = held.get(k);
  if (!h) return;
  const reading = ++h.reading;
  const current = () => held.get(k)?.reading === reading;
  const [p, ar, al] = JSON.parse(k) as [string, string | null, string | null];
  const set = (v: Partial<Known>) => current() && (known[k] = { suggestion: null, other: null, ...v });
  getDiscover().then(
    (v) => {
      if (!current()) return;
      const found = v.found?.albums.find((a) => a.bandcamp && samePage(a.bandcamp, p));
      const r = found ? v.requests?.[found.key] : undefined;
      if (found) return void set({ suggestion: { album: found, asked: requestOpen(r), may: !!v.may_request } });
      const may = !!v.may_request;
      // Its album as Bandcamp's page and Cratarr name it: the record that holds the page, else the group it was found by, and
      // the album's own artist and title, with where the viewer's request of it stands (G3). Not read: its names as given, by
      // its page, whose request the Requests list says.
      albumView(BANDCAMP, albumIdOf(p))
        .then(
          (b): { want: Wantable; asked: boolean } | null =>
            b.artist ? { want: { record: b.record, release_group: b.release_group, page: p, artist: b.artist, album: b.title }, asked: requestOpen(b.request) } : null,
          () => null,
        )
        .then((viewed) => {
          if (!current()) return;
          if (viewed) return void set({ other: { want: viewed.want, asked: viewed.asked, may } });
          const w: Wantable | null = ar && al ? { page: p, artist: ar, album: al } : null;
          if (!w) return void set({});
          set({ other: { want: w, asked: false, may } });
          getRequests().then(
            (q) => void set({ other: { want: w, may, asked: askedFor(q.mine, w) } }),
            () => {},
          );
        });
    },
    () => void set({}),
  );
}

/** The account's requests changed, by any way and on any device (0.19.4: Cratarr's `changed { area: 'requests' }`): every album
 *  shown now is read again, once for all its views. */
on<{ area?: string }>('changed', ({ area }) => {
  if (area === 'requests') for (const k of held.keys()) read(k);
});

/** `k` shown by one more view: read when it is the first; the returned function lets it go, and with the last its state. */
function hold(k: string): () => void {
  const h = held.get(k);
  if (h) h.views++;
  else {
    held.set(k, { views: 1, reading: 0 });
    read(k);
  }
  return () => {
    const now = held.get(k);
    if (!now || --now.views > 0) return;
    held.delete(k);
    delete known[k];
  };
}

/** The Want of what `about` gives (none: nothing), read while the component that asks shows: `suggestion` and `other` as read,
 *  `entry` the one Want or Requested to offer (wantPath's wantEntry) with what runs it, and the three actions. Every view of one
 *  album reads its one state. */
export function bandcampWant(about: () => WantAbout | null) {
  // Asked again only when what it is about changes (the owner, 2026-10-30: Want and Not interested blinked in and out of the
  // player's menu). Its names are read through the playing track, a new object at each report of its player, so an effect on them
  // alone ran, and cleared both, every few seconds.
  const key = $derived.by(() => {
    const a = about();
    return a?.page ? JSON.stringify([a.page, a.artist, a.album]) : null;
  });
  $effect(() => {
    const k = key;
    if (k) return hold(k);
  });
  const s = $derived<Known>((key && known[key]) || { suggestion: null, other: null });
  /** Read again for every view, once what was done is done (its answer said by Cratarr, never assumed). */
  const again = () => key && read(key);
  async function wantOther() {
    const w = s.other?.want;
    if (!w) return;
    try {
      const { request } = await wantAlbum(wantOf(w));
      if (request.fetched?.startsWith('Not handed over')) toast.show({ text: request.fetched, tone: 'error' });
      again();
    } catch (e) {
      sayWantFailed(e);
    }
  }
  async function want() {
    const a = s.suggestion?.album;
    if (!a) return;
    try {
      const { request } = await wantDiscover(a.key);
      if (request.fetched?.startsWith('Not handed over')) toast.show({ text: request.fetched, tone: 'error' });
      again();
    } catch (e) {
      sayWantFailed(e);
    }
  }
  async function no() {
    const a = s.suggestion?.album;
    if (!a) return;
    try {
      const { undo } = await notDiscover(a.key);
      withUndo('Not interested.', [undo]);
      again();
    } catch (e) {
      toast.fail(e, 'Could not leave it out');
    }
  }
  return {
    get suggestion() {
      return s.suggestion;
    },
    get other() {
      return s.other;
    },
    /** The one Want or Requested to offer, and what its Want runs; none while neither is known. */
    get entry() {
      const e = wantEntry(s.suggestion, s.other);
      return e && { ...e, run: e.of === 'suggestion' ? want : wantOther };
    },
    want,
    wantOther,
    no,
  };
}
