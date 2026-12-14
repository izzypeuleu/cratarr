// What the crate editor's axes are counted over (the owner, 2026-12-08: disjunctive facets): its conditions that judge each track,
// sent with the axes' ask; the axes asked again when they change (a condition, its switch, its Not), never for an edit that judges
// nothing yet. Pure.
import type { Condition } from './api';
import { complete } from './filterRow';

/** The conditions the axes are counted over: on, asking something, and judging each track (a Sounds like or a moment picks among
 *  them instead). */
export function axesAsked(conditions: readonly Condition[]): Condition[] {
  return conditions.filter((c) => c.enabled !== false && complete(c) && c.value.kind !== 'like' && c.value.kind !== 'moment');
}
