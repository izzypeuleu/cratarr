// The one page cache's record kind (DOMAIN-CORE §13; SCENARIOS-DC1 LV2, LV4–LV7, LV9, RS18–RS22): every record the page shows is
// one entry under ['record', id, epoch], the record's one entity as GET /api/records/{id} answers it. lib/entityCache holds the
// cache's logic for every kind; here what a record's answer says beside itself:
// - **A record merged** answers as the one it went into (RV3, RS18): its sheet follows. **One gone** (RV4) answers 404 in the
//   server's words, and its entry goes.
import type { Entity } from './generated/Entity';
import type { RecordProperties } from './generated/RecordProperties';
import { entityKey, EntityCache, type Ask as AskOf, type KindRules, type Shown as ShownOf, type Told } from './entityCache';

export { KEEP_MS, look, onChanged, placeKey } from './entityCache';
export type { Changed, Place, Told, ToldId } from './entityCache';

export type RecordEntity = Entity<RecordProperties>;
/** Whether a told change names this record (its id among the changed). */
export const namesRecord = (c: Told, id: string): boolean => !!c.ids?.some((x) => x.id === id);
/** The server asked for one record from one place. */
export type Ask = AskOf<RecordEntity>;
/** What a sheet or a page shows of a record now. */
export type Shown = ShownOf<RecordEntity>;

/** A record's key in the cache: its id and the epoch it was read under. */
export const recordKey = (id: string, epoch: string) => entityKey('record', id, epoch);

/** A record's answer: one merged answers as the one it went into; a record has no tombstone of its own (one gone is a 404). */
export const recordRules: KindRules<RecordEntity> = {
  wentOf: (asked, e) => (e.id !== asked ? e.id : null),
  tombstoneOf: () => null,
};

/** The page's records: `goneOf` the server's words where an answer says the record is gone (a 404), else null. */
export class RecordCache extends EntityCache<RecordEntity> {
  constructor(ask: Ask, goneOf: (e: unknown) => string | null) {
    super('record', ask, goneOf, recordRules);
  }
}
