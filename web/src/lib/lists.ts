// Each kind's list, declared once (SCENARIOS-DC1b LK1; DOMAIN-CORE §9): cratarr-rules' lists.rs writes shared/lists.json, and this is its
// kinds and places as the page reads them (tests/sheets-dc1b.test.ts holds the two equal, as activityRows' WORDS and shared/states.json).
// The page's switches and orders are made from it (lib/pageView), never written again. Pure.

export type ListSwitchRow = { key: string; word: string; section?: string; invert?: boolean; device?: boolean; hides?: boolean };
export type ListOrderRow = { key: string; word: string; down: boolean; reads?: 'use' | 'facts' };
export type ListColumnRow = { id: string; word: string; width: number; end?: boolean; grow?: boolean; order?: string };
export type ListKind = {
  kind: string;
  conditions: boolean;
  switches: ListSwitchRow[];
  orders: ListOrderRow[];
  views: string[];
  columns?: { saved_as: string; list: ListColumnRow[] };
};
export type ListPlace = { place: string; kind: string; own?: ListOrderRow; offers?: string[]; searched?: ListOrderRow };

export const LISTS: { kinds: ListKind[]; places: ListPlace[] } = {
  "kinds": [
    {
      "kind": "record",
      "conditions": true,
      "switches": [
        {
          "key": "favourites",
          "word": "Favourites only"
        },
        {
          "key": "unplayed",
          "word": "Unplayed only"
        },
        {
          "key": "topRated",
          "word": "4 stars and up"
        },
        {
          "key": "here",
          "word": "Available offline",
          "device": true
        }
      ],
      "orders": [
        {
          "key": "artist",
          "word": "Artist",
          "down": false
        },
        {
          "key": "title",
          "word": "Title",
          "down": false
        },
        {
          "key": "year",
          "word": "Year",
          "down": false
        },
        {
          "key": "added",
          "word": "Added",
          "down": false
        },
        {
          "key": "plays",
          "word": "Plays",
          "down": true,
          "reads": "use"
        },
        {
          "key": "played",
          "word": "Last played",
          "down": true,
          "reads": "use"
        },
        {
          "key": "rating",
          "word": "Rating",
          "down": true,
          "reads": "use"
        },
        {
          "key": "quality",
          "word": "Quality",
          "down": true
        },
        {
          "key": "tracks",
          "word": "Tracks",
          "down": true
        },
        {
          "key": "length",
          "word": "Length",
          "down": true
        }
      ],
      "views": [
        "rows",
        "grid",
        "table",
        "flow"
      ],
      "columns": {
        "saved_as": "albums",
        "list": [
          {
            "id": "year",
            "word": "Year",
            "width": 48,
            "end": true,
            "order": "year"
          },
          {
            "id": "tracks",
            "word": "Tracks",
            "width": 52,
            "end": true,
            "order": "tracks"
          },
          {
            "id": "length",
            "word": "Length",
            "width": 64,
            "end": true,
            "order": "length"
          },
          {
            "id": "added",
            "word": "Added",
            "width": 96,
            "order": "added"
          },
          {
            "id": "plays",
            "word": "Plays",
            "width": 52,
            "end": true,
            "order": "plays"
          },
          {
            "id": "lastPlayed",
            "word": "Last played",
            "width": 96,
            "order": "played"
          },
          {
            "id": "quality",
            "word": "Quality",
            "width": 120,
            "order": "quality"
          },
          {
            "id": "rating",
            "word": "Rating",
            "width": 76,
            "order": "rating"
          }
        ]
      }
    },
    {
      "kind": "track",
      "conditions": true,
      "switches": [
        {
          "key": "favourites",
          "word": "Favourites only"
        },
        {
          "key": "unplayed",
          "word": "Unplayed only"
        },
        {
          "key": "missing",
          "word": "Hide missing tracks",
          "hides": true
        },
        {
          "key": "here",
          "word": "Available offline",
          "device": true
        }
      ],
      "orders": [
        {
          "key": "title",
          "word": "Title",
          "down": false
        },
        {
          "key": "artist",
          "word": "Artist",
          "down": false
        },
        {
          "key": "albumArtist",
          "word": "Album artist",
          "down": false
        },
        {
          "key": "album",
          "word": "Album",
          "down": false
        },
        {
          "key": "year",
          "word": "Year",
          "down": false
        },
        {
          "key": "track",
          "word": "Track number",
          "down": false
        },
        {
          "key": "length",
          "word": "Length",
          "down": true
        },
        {
          "key": "tempo",
          "word": "Tempo",
          "down": false
        },
        {
          "key": "plays",
          "word": "Plays",
          "down": true
        },
        {
          "key": "lastPlayed",
          "word": "Last played",
          "down": true
        },
        {
          "key": "added",
          "word": "Added",
          "down": true
        }
      ],
      "views": [
        "rows",
        "columns"
      ],
      "columns": {
        "saved_as": "tracks",
        "list": [
          {
            "id": "album",
            "word": "Album",
            "width": 200,
            "grow": true,
            "order": "album"
          },
          {
            "id": "tempo",
            "word": "Tempo",
            "width": 56,
            "end": true,
            "order": "tempo"
          },
          {
            "id": "plays",
            "word": "Plays",
            "width": 52,
            "end": true,
            "order": "plays"
          },
          {
            "id": "lastPlayed",
            "word": "Last played",
            "width": 96,
            "order": "lastPlayed"
          },
          {
            "id": "added",
            "word": "Added",
            "width": 96,
            "order": "added"
          },
          {
            "id": "year",
            "word": "Year",
            "width": 48,
            "end": true,
            "order": "year"
          },
          {
            "id": "albumArtist",
            "word": "Album artist",
            "width": 160,
            "grow": true,
            "order": "albumArtist"
          }
        ]
      }
    },
    {
      "kind": "playlist",
      "conditions": true,
      "switches": [
        {
          "key": "favourites",
          "word": "Favourites only"
        },
        {
          "key": "mine",
          "word": "Mine only"
        }
      ],
      "orders": [
        {
          "key": "name",
          "word": "Name",
          "down": false
        },
        {
          "key": "tracks",
          "word": "Tracks",
          "down": true
        },
        {
          "key": "length",
          "word": "Length",
          "down": true,
          "reads": "facts"
        },
        {
          "key": "lastPlayed",
          "word": "Last played",
          "down": true,
          "reads": "facts"
        },
        {
          "key": "missing",
          "word": "Missing",
          "down": true
        }
      ],
      "views": [
        "chips",
        "table"
      ],
      "columns": {
        "saved_as": "playlists",
        "list": [
          {
            "id": "length",
            "word": "Length",
            "width": 72,
            "end": true,
            "order": "length"
          },
          {
            "id": "genres",
            "word": "Genres",
            "width": 180,
            "grow": true
          },
          {
            "id": "lastPlayed",
            "word": "Last played",
            "width": 96,
            "order": "lastPlayed"
          },
          {
            "id": "changed",
            "word": "Changed",
            "width": 96
          },
          {
            "id": "unplayed",
            "word": "Unplayed",
            "width": 72,
            "end": true
          },
          {
            "id": "missing",
            "word": "Missing",
            "width": 64,
            "end": true,
            "order": "missing"
          }
        ]
      }
    },
    {
      "kind": "crate",
      "conditions": true,
      "switches": [
        {
          "key": "no-built-in",
          "word": "Hide built-in crates",
          "hides": true
        }
      ],
      "orders": [
        {
          "key": "name",
          "word": "Name",
          "down": false
        },
        {
          "key": "tracks",
          "word": "Tracks",
          "down": true
        },
        {
          "key": "length",
          "word": "Length",
          "down": true
        },
        {
          "key": "unplayed",
          "word": "Unplayed",
          "down": true
        },
        {
          "key": "newWeek",
          "word": "New this week",
          "down": true
        }
      ],
      "views": [
        "chips",
        "table"
      ]
    },
    {
      "kind": "artist",
      "conditions": false,
      "switches": [
        {
          "key": "favourites",
          "word": "Favourites only"
        },
        {
          "key": "unplayed",
          "word": "Unplayed only"
        },
        {
          "key": "topRated",
          "word": "4 stars and up"
        }
      ],
      "orders": [
        {
          "key": "name",
          "word": "Name",
          "down": false
        },
        {
          "key": "records",
          "word": "Records",
          "down": true
        }
      ],
      "views": [
        "cards",
        "rows"
      ],
      "columns": {
        "saved_as": "composers",
        "list": [
          {
            "id": "records",
            "word": "Records",
            "width": 64,
            "end": true,
            "order": "records"
          }
        ]
      }
    },
    {
      "kind": "discover",
      "conditions": false,
      "switches": [
        {
          "key": "no-source:ListenBrainz",
          "word": "ListenBrainz",
          "section": "Sources",
          "invert": true,
          "hides": true
        },
        {
          "key": "no-source:Last.fm",
          "word": "Last.fm",
          "section": "Sources",
          "invert": true,
          "hides": true
        },
        {
          "key": "no-source:MusicBrainz",
          "word": "MusicBrainz",
          "section": "Sources",
          "invert": true,
          "hides": true
        },
        {
          "key": "no-favourite-artists",
          "word": "Favourite artists",
          "section": "Leave out",
          "hides": true
        },
        {
          "key": "no-library-artists",
          "word": "In your library",
          "section": "Leave out",
          "hides": true
        },
        {
          "key": "no-unplayable",
          "word": "Unplayable",
          "section": "Leave out",
          "hides": true
        },
        {
          "key": "no-monitored",
          "word": "Requested",
          "section": "Leave out",
          "hides": true
        }
      ],
      "orders": [],
      "views": []
    },
    {
      "kind": "spotify",
      "conditions": false,
      "switches": [
        {
          "key": "no-in",
          "word": "In your library",
          "section": "Leave out",
          "hides": true
        },
        {
          "key": "no-partly",
          "word": "Partly there",
          "section": "Leave out",
          "hides": true
        },
        {
          "key": "no-requested",
          "word": "Requested",
          "section": "Leave out",
          "hides": true
        }
      ],
      "orders": [],
      "views": []
    }
  ],
  "places": [
    {
      "place": "library",
      "kind": "record",
      "searched": {
        "key": "bestMatch",
        "word": "Best match",
        "down": false
      }
    },
    {
      "place": "artist_records",
      "kind": "record"
    },
    {
      "place": "label",
      "kind": "record"
    },
    {
      "place": "downloads",
      "kind": "record"
    },
    {
      "place": "playlist",
      "kind": "track",
      "own": {
        "key": "own",
        "word": "Playlist order",
        "down": false
      }
    },
    {
      "place": "album",
      "kind": "track",
      "own": {
        "key": "own",
        "word": "Track number",
        "down": false
      }
    },
    {
      "place": "artist_tracks",
      "kind": "track",
      "own": {
        "key": "own",
        "word": "Newest album first",
        "down": false
      }
    },
    {
      "place": "crate",
      "kind": "track",
      "own": {
        "key": "bestMatch",
        "word": "Best match",
        "down": false
      }
    },
    {
      "place": "playlists",
      "kind": "playlist"
    },
    {
      "place": "add_to_playlist",
      "kind": "playlist",
      "own": {
        "key": "playing",
        "word": "Ticked first",
        "down": false
      },
      "offers": [
        "name",
        "tracks",
        "playing"
      ]
    },
    {
      "place": "crates",
      "kind": "crate",
      "own": {
        "key": "own",
        "word": "As made",
        "down": false
      }
    },
    {
      "place": "artists",
      "kind": "artist"
    },
    {
      "place": "composers",
      "kind": "artist"
    },
    {
      "place": "discover",
      "kind": "discover"
    },
    {
      "place": "spotify",
      "kind": "spotify"
    }
  ]
};




const kindOf = (kind: string) => LISTS.kinds.find((k) => k.kind === kind);

/** A kind's switches, in the table's order; `device` false: without those only the device answers. */
export const switchRowsOf = (kind: string, device = true): ListSwitchRow[] => (kindOf(kind)?.switches ?? []).filter((s) => device || !s.device);

/** A kind's orders, in the table's order. */
export const orderRowsOf = (kind: string): ListOrderRow[] => kindOf(kind)?.orders ?? [];

/** A list's order field (decision 0060: one name per fact). `most`: it starts most (or newest, or best) first when
 *  chosen, a count or a date of how it was used; the list's arrow still turns it round. */
export type OrderField<K extends string = string> = { value: K; label: string; most?: true };

const fieldOf = <K extends string>(o: ListOrderRow): OrderField<K> => ({ value: o.key as K, label: o.word, ...(o.down ? { most: true as const } : {}) });

/** A kind's orders as the one table declares them (SCENARIOS-DC1b LK1): its word, and whether it starts most first. */
export const ordersOf = <K extends string>(kind: string): OrderField<K>[] => orderRowsOf(kind).map((o) => fieldOf<K>(o));

/** A kind's order keys that read `reads` beside the list's rows: how the account used an item, or facts read after the list. */
export const orderKeysReading = <K extends string>(kind: string, reads: 'use' | 'facts'): readonly K[] =>
  orderRowsOf(kind).filter((o) => o.reads === reads).map((o) => o.key as K);

/** Where a list shows as a table (decision 0042), the key the owner's own order of its columns is kept under (the table's
 *  `saved_as`). */
export type ColumnKind = 'tracks' | 'albums' | 'playlists' | 'composers';
/** A column: `width` is the least it needs (px); a number is set to the end (`end`); a name takes a share of the room a row
 *  has left (`grow`); `order`, the order a tap on it orders the list by. */
export type Column = { id: string; label: string; width: number; end?: boolean; grow?: boolean; order?: string };

/** Each list's columns in their first order, by the key they are saved as: the table's kinds' (`columns`). */
const columnsSavedAs = (saved: ColumnKind): readonly Column[] => {
  const columns = LISTS.kinds.find((k) => k.columns?.saved_as === saved)?.columns;
  if (!columns) throw new Error(`no kind's columns are saved as ${saved}`);
  return columns.list.map((c): Column => ({ id: c.id, label: c.word, width: c.width, ...(c.end ? { end: true } : {}), ...(c.grow ? { grow: true } : {}), ...(c.order ? { order: c.order } : {}) }));
};
export const COLUMNS: Record<ColumnKind, readonly Column[]> = {
  tracks: columnsSavedAs('tracks'),
  albums: columnsSavedAs('albums'),
  playlists: columnsSavedAs('playlists'),
  composers: columnsSavedAs('composers'),
};

/** The order a column stands for, where a tap on it orders its list. */
export const columnOrder = <K extends string>(kind: ColumnKind, id: string): K | undefined => COLUMNS[kind].find((c) => c.id === id)?.order as K | undefined;

/** A place's orders as it offers them: those it names (`offers`), in its order; else its own first, then its kind's. */
export const placeOrdersOf = <K extends string>(place: string): OrderField<K>[] => {
  const at = LISTS.places.find((p) => p.place === place);
  if (!at) return [];
  const rows = [...(at.own ? [at.own] : []), ...orderRowsOf(at.kind)];
  const offered = at.offers ? at.offers.map((key) => rows.find((r) => r.key === key)).filter((r) => r !== undefined) : rows;
  return offered.map((o) => fieldOf<K>(o));
};

/** A place's order keys, as its type names them (generated from the table's): what a saved order is checked against. */
export const placeKeysOf = <K extends string>(place: string): readonly K[] => placeOrdersOf<K>(place).map((o) => o.value);

/** A place's order while words are typed (0.19.8, `searched`; the owner: the Library's records, Best match), none where
 *  it has none: offered then, chosen at once, the order chosen again once the words are cleared. */
export const placeSearchedOrder = <K extends string>(place: string): OrderField<K> | null => {
  const row = LISTS.places.find((p) => p.place === place)?.searched;
  return row ? fieldOf<K>(row) : null;
};

/** A place's own order, first where it has one. */
export const placeOwnOrder = (place: string): ListOrderRow | null => LISTS.places.find((p) => p.place === place)?.own ?? null;
