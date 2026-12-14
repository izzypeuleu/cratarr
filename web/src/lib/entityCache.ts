// The one page cache, per kind (DOMAIN-CORE §13; SCENARIOS-DC1 LV2, LV4–LV7, LV9, RS18–RS22; SCENARIOS-DC3 LVA.2, LVA.3): every
// entity the page shows is one entry of @tanstack/query-core's cache under [kind, id, epoch], the entity as its GET answers it. A
// card, a row, a chip, a page and a sheet that read one entity under one epoch read one entry, so they change together and one
// request goes for it (LV5). An id's kind is its prefix, as the server gives ids (serve/ids.rs): `al-` a record, `ar-` an artist,
// `la-` a label.
// No runes here, so the tests take it as it is; lib/cache.svelte.ts is its thin binding, lib/recordCache, lib/artistCache and
// lib/labelCache its kinds.
// - **The key's epoch is the server's** (LV4): what the answer was read under that is no row (the place's libraries, the viewer's
//   role and permissions). A place is asked by what its opener sends (`from`, the switch's `without`, the page's `opener`); the
//   epoch it answered under is kept for it, so the next entity asked from there finds its key at once.
// - **Stale by the server's word:** `changed { store?, rev, ids }` (the live channel), the change log's kinds (lib/changes), a
//   burst's "<kind> stale", an account's rights changed. Each id goes to its own kind's cache. An entry read below the rev told is
//   stale (LV2: revs only grow, so a late answer never passes for current, LV6); what is on screen is read again at once, the rest
//   when it shows.
// - **One merged** answers as the one it went into (RV3, RS18) or names it (ENT.4's `into`), and is told so (`merged`, `into`):
//   what shows it follows, and those listening (`onMove`) re-key what they hold (LVA.3). **One gone** answers 404 in the server's
//   words (RV4), or its tombstone's (an artist forgotten, ENT.4): those words show in its place, never it as current.
import { QueryClient, QueryObserver, type QueryObserverResult } from '@tanstack/query-core';

/** The kinds the page caches, each by its ids' prefix (D1: a label's, `la-`, with its generated types). */
export type Kind = 'record' | 'artist' | 'label';
const PREFIXES: readonly (readonly [string, Kind])[] = [
  ['al-', 'record'],
  ['ar-', 'artist'],
  ['la-', 'label'],
];
/** An id's kind, by its prefix; null for an id of a kind the page doesn't cache. */
export function kindOf(id: string): Kind | null {
  return PREFIXES.find(([p]) => id.startsWith(p))?.[1] ?? null;
}

/** What every entity carries for the cache: its id, the change log's rev it was read at, the epoch it was read under. */
export type Base = { id: string; rev: number; epoch: string };
/** Where an entity is shown from (the when-table's `from`), with what its opener sends: the libraries switched off, and the
 *  record's own page's opener. */
export type Place = { from: string; without?: readonly string[]; opener?: string };
/** An id told changed (`changed { rev, ids }`, decision 0087's ops): changed, merged (`into` the one it went into), forgotten. */
export type ToldId = { id: string; op: string; into?: string | null };
/** What the live channel and the change log say: ids at a rev, or all of a kind stale (a burst, LV12, LVA.5). */
export type Told = { rev?: number; ids?: ToldId[]; stale?: string };
/** A `changed` as the page hears it: ids told (from the catalogue's or an account's own store, `store`), the log's reset of a
 *  kind, or an account's rights changed (CN10, M13). */
export type Changed = Told & { area?: string; reset?: string; store?: string };

/** Each id to its own kind, in the order told; an id of no kind the page caches passed over. */
export function byKind(ids: readonly ToldId[]): Map<Kind, ToldId[]> {
  const out = new Map<Kind, ToldId[]>();
  for (const x of ids) {
    const k = kindOf(x.id);
    if (k) out.set(k, [...(out.get(k) ?? []), x]);
  }
  return out;
}

/** The server asked for one entity from one place. */
export type Ask<E> = (id: string, place: Place) => Promise<E>;
/** What a kind's answers say beside themselves. */
export type KindRules<E> = {
  /** Where the id asked went, from its answer (a merge): the record it answers as, the artist its state names; null if none. */
  wentOf(asked: string, e: E): string | null;
  /** The tombstone's words where the answer is one (an artist forgotten), else null. */
  tombstoneOf(e: E): string | null;
};

/** What a sheet or a page shows of an entity now: the entity (null while none is known, or gone, or merged), whether it is
 *  current, and the words where it is gone. `id` is the entity it is now (another after a merge). */
export type Shown<E> = { id: string; entity: E | null; current: boolean; fetching: boolean; gone: string | null; error: unknown };

/** An entity's key in the cache: its kind, its id and the epoch it was read under. */
export const entityKey = <K extends Kind>(kind: K, id: string, epoch: string) => [kind, id, epoch] as const;
type Key = readonly [Kind, string, string];
/** A place as its opener asks it: the same words, the same place. */
export const placeKey = (p: Place) => [p.from, p.opener ?? '', [...(p.without ?? [])].sort().join(',')].join('|');
/** The key of a place not answered yet: its own until the server names the epoch. */
const unknown = (place: string) => `?${place}`;
const same = (a: readonly unknown[], b: readonly unknown[]) => a.length === b.length && a.every((x, i) => x === b[i]);

type Watcher<E> = { asked: string; place: Place; key: Key; observer: QueryObserver<E, Error, E, E, Key>; onchange: (s: Shown<E>) => void };

export class EntityCache<E extends Base> {
  readonly kind: Kind;
  readonly client: QueryClient;
  /** The epoch each place was answered under (LV4). */
  readonly #epochs = new Map<string, string>();
  /** Where an id went (RV3, RS18, ENT.4). */
  readonly #went = new Map<string, string>();
  /** Ids gone, with the server's words (RV4) or their tombstone's (ENT.4). */
  readonly #gone = new Map<string, string>();
  /** The newest rev each id was told changed at (LV2, LV6). */
  readonly #told = new Map<string, number>();
  /** The rev each id was read again for after a late answer: once per rev, never a loop. */
  readonly #again = new Map<string, number>();
  readonly #watchers = new Set<Watcher<E>>();
  readonly #moves = new Set<(from: string, to: string) => void>();
  readonly ask: Ask<E>;
  readonly goneOf: (e: unknown) => string | null;
  readonly rules: KindRules<E>;

  /** `goneOf`: the server's words where an answer says the entity is gone (a 404), else null. */
  constructor(kind: Kind, ask: Ask<E>, goneOf: (e: unknown) => string | null, rules: KindRules<E>) {
    this.kind = kind;
    this.ask = ask;
    this.goneOf = goneOf;
    this.rules = rules;
    // Kept current by what the server tells, not by time: fresh until told otherwise; a refusal is no reason to ask again.
    this.client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity, gcTime: 5 * 60_000, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false } } });
  }

  /** The entity an id is now: the one a merge took it into (RV3, ENT.4). */
  resolve(id: string): string {
    for (let i = 0; i < 20 && this.#went.has(id); i++) id = this.#went.get(id)!;
    return id;
  }

  /** `f(from, to)` each time an id is learnt to have gone into another (told, or answered so), until the returned function. */
  onMove(f: (from: string, to: string) => void): () => void {
    this.#moves.add(f);
    return () => void this.#moves.delete(f);
  }

  #went_(from: string, to: string) {
    if (this.#went.get(from) === to) return;
    this.#went.set(from, to);
    for (const f of this.#moves) f(from, to);
  }

  #keyOf(asked: string, place: Place): Key {
    const pk = placeKey(place);
    return entityKey(this.kind, this.resolve(asked), this.#epochs.get(pk) ?? unknown(pk));
  }

  #options(w: Pick<Watcher<E>, 'key' | 'place'>) {
    return { queryKey: w.key, queryFn: () => this.#read(w.key, w.place), enabled: !this.#gone.has(w.key[1]) };
  }

  /** Shows entity `id` from `place`: `onchange` with what it shows, now and on every change, until the returned function. Read
   *  where nothing current is cached. */
  watch(id: string, place: Place, onchange: (s: Shown<E>) => void): () => void {
    const key = this.#keyOf(id, place);
    const w = { asked: id, place, key, onchange } as Watcher<E>;
    w.observer = new QueryObserver(this.client, this.#options(w));
    this.#watchers.add(w);
    const stop = w.observer.subscribe((r) => {
      this.#readAgainIfLate(w, r);
      onchange(this.#shown(w, r));
    });
    onchange(this.#shown(w, w.observer.getCurrentResult()));
    return () => {
      stop();
      this.#watchers.delete(w);
      const id = this.resolve(w.asked);
      if (this.#gone.has(id)) this.client.removeQueries({ queryKey: [this.kind, id] });
    };
  }

  #shown(w: Watcher<E>, r: QueryObserverResult<E, Error>): Shown<E> {
    const id = this.resolve(w.asked);
    const gone = this.#gone.get(id) ?? null;
    // Never one merged shown as current (LVA.3): it waits for the one it went into.
    const e = gone || (r.data && this.rules.wentOf(id, r.data)) ? null : (r.data ?? null);
    const current = !!e && !r.isStale && e.rev >= (this.#told.get(e.id) ?? 0);
    return { id, entity: e, current, fetching: r.isFetching, gone, error: r.error };
  }

  /** An answer read below a rev told since (LV6): read once more for that rev, while it is on screen. */
  #readAgainIfLate(w: Watcher<E>, r: QueryObserverResult<E, Error>) {
    const e = r.data;
    // Marked stale already: its own read is on the way.
    if (!e || r.isFetching || r.isStale || w.observer.getCurrentQuery().state.fetchStatus !== 'idle') return;
    const told = this.#told.get(e.id) ?? 0;
    if (e.rev >= told || this.#again.get(e.id) === told) return;
    this.#again.set(e.id, told);
    void w.observer.refetch();
  }

  async #read(key: Key, place: Place): Promise<E> {
    const asked = key[1];
    try {
      const e = await this.ask(asked, place);
      this.#learn(asked, place, key, e);
      return e;
    } catch (err) {
      const words = this.goneOf(err);
      if (words !== null) {
        this.#gone.set(asked, words);
        queueMicrotask(() => this.client.removeQueries({ queryKey: [this.kind, asked], type: 'inactive' }));
      }
      throw err;
    }
  }

  /** What an answer says beside itself: the epoch its place reads under, where an id went, whether it is a tombstone. Its entity
   *  goes under its own key, and every watcher that now has one moves to it. */
  #learn(asked: string, place: Place, key: Key, e: E) {
    this.#epochs.set(placeKey(place), e.epoch);
    const tomb = this.rules.tombstoneOf(e);
    if (tomb !== null) this.#gone.set(e.id, tomb);
    else this.#gone.delete(e.id);
    const went = this.rules.wentOf(asked, e);
    if (went && went !== asked) this.#went_(asked, went);
    const own = entityKey(this.kind, e.id, e.epoch);
    if (!same(own, key)) this.client.setQueryData(own, e);
    if (went || !same(own, key)) this.#move();
  }

  /** Each watcher onto its entity's key, where its place's epoch is known or its entity is another now. */
  #move() {
    for (const w of this.#watchers) {
      const key = this.#keyOf(w.asked, w.place);
      if (same(key, w.key)) continue;
      if (!this.#epochs.has(placeKey(w.place)) && key[1] === w.key[1]) continue;
      w.key = key;
      w.observer.setOptions(this.#options(w));
    }
  }

  /** Ids told changed (the live channel's `changed { rev, ids }`, the change log's kind), or all of this kind stale (a burst). */
  told(t: Told) {
    if (t.stale === this.kind) return void this.client.invalidateQueries({ queryKey: [this.kind] });
    let moved = false;
    for (const c of t.ids ?? []) {
      if (t.rev !== undefined) this.#told.set(c.id, Math.max(this.#told.get(c.id) ?? 0, t.rev));
      if (c.op === 'merged' && c.into) {
        this.#went_(c.id, c.into);
        moved = true;
        continue;
      }
      // Changed, or forgotten: what is on screen asks again (a 404 or a tombstone then says it is gone), the rest is marked.
      void this.client.invalidateQueries({ queryKey: [this.kind, c.id], predicate: (q) => !q.state.data || t.rev === undefined || (q.state.data as E).rev < t.rev });
    }
    if (!moved) return;
    this.#move();
    for (const c of t.ids ?? []) if (c.op === 'merged') this.client.removeQueries({ queryKey: [this.kind, c.id] });
  }

  /** The change log can't say what changed (a `since` before its floor, LV9): every entity on screen is read again, the rest dropped. */
  reset() {
    this.client.removeQueries({ queryKey: [this.kind], type: 'inactive' });
    void this.client.invalidateQueries({ queryKey: [this.kind] });
  }

  /** The viewer's role, rights or settings changed (LV4, CN10): every epoch anew, every entity on screen read again. */
  account() {
    this.#epochs.clear();
    void this.client.invalidateQueries({ queryKey: [this.kind] });
  }

  /** An action on an entity was refused (CN10, RS19): what it offered may no longer hold, so it is read again. */
  refused(id: string) {
    void this.client.invalidateQueries({ queryKey: [this.kind, this.resolve(id)] });
  }

  /** An action on an entity answered: read again at once, at or after the rev its answer names where it names one (RS22, GF's
   *  `{ result, undo?, rev }`). */
  after(id: string, rev?: number | null) {
    const now = this.resolve(id);
    if (typeof rev === 'number') this.told({ rev, ids: [{ id: now, op: 'changed' }] });
    else this.refused(now);
  }
}

/** The page's caches by kind. */
export type Caches = { readonly [K in Kind]?: EntityCache<any> };

/** A `changed` heard (the live channel's, or the change log's told the same way): an account's rights read again with `/api/me`
 *  (`readMe`), each id to its own kind's cache, a kind stale or reset. Another area's is not the caches'. One cache alone is the
 *  caches of its kind. */
export function onChanged(caches: EntityCache<any> | Caches, c: Changed, readMe: () => void) {
  const by: Caches = caches instanceof EntityCache ? { [caches.kind]: caches } : caches;
  const all = Object.values(by).filter((x) => !!x);
  if (c.area === 'account') {
    readMe();
    for (const x of all) x.account();
    return;
  }
  if (c.area) return;
  if (c.reset) return void by[c.reset as Kind]?.reset();
  if (c.stale) return void by[c.stale as Kind]?.told({ rev: c.rev, stale: c.stale });
  for (const [kind, ids] of byKind(c.ids ?? [])) by[kind]?.told({ rev: c.rev, ids });
}

/** How long what was shown stays while its next read is under way, before the standard loader (LV7). */
export const KEEP_MS = 300;
/** The one loading rule (LV7, M5), `ms` after the sheet asked: the entity as it is when current; a stale one kept up to 300 ms,
 *  then the loader; nothing before 300 ms where nothing is cached; the existing notice where it is gone or failed. */
export function look<E>(s: Shown<E>, ms: number): 'entity' | 'kept' | 'loader' | 'none' | 'gone' | 'error' {
  if (s.gone) return 'gone';
  if (s.entity && s.current) return 'entity';
  if (s.error && !s.fetching) return 'error';
  if (ms < KEEP_MS) return s.entity ? 'kept' : 'none';
  return 'loader';
}
