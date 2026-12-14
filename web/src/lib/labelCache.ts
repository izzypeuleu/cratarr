// The one page cache's label kind (SCENARIOS-DC3 D1, LBL.1, LVA.1, LVA.3; DOMAIN-CORE §13): every label the page shows by its id is
// one entry under ['label', id, epoch], its one answer as GET /api/labels/la-<n>?from= gives it (the generated `LabelEntity`), read
// under the place's set (`from`: its own page, search, a record's About, a track's menu). lib/entityCache holds the cache's logic;
// here what a label's answer says beside itself. Pure.
import type { LabelEntity } from './generated/LabelEntity';
import { entityKey, EntityCache, type Ask, type KindRules, type Place } from './entityCache';

export type { LabelEntity };

/** A label on its own page: Go to is none there (LBL.2). */
export const LABEL_PLACE: Place = { from: 'label' };

/** A label's key in the cache: its id and the epoch it was read under. */
export const labelKey = (id: string, epoch: string) => entityKey('label', id, epoch);

/** A label's answer (LBL.9, MATCH.8 (e)): one joined into another names it (`{ is: "merged", into }`), and what shows it re-keys to
 *  that one (LVA.3's label row), never showing it as current; one forgotten is its tombstone, its words shown where it is open. */
export const labelRules: KindRules<LabelEntity> = {
  wentOf: (_asked, e) => (e.state.is === 'merged' && e.state.into ? e.state.into : null),
  tombstoneOf: (e) => (e.state.is === 'forgotten' ? e.state.words : null),
};

/** The page's labels: `goneOf` the server's words where an answer says no label has the id (a 404), else null. */
export class LabelCache extends EntityCache<LabelEntity> {
  constructor(ask: Ask<LabelEntity>, goneOf: (e: unknown) => string | null) {
    super('label', ask, goneOf, labelRules);
  }
}
