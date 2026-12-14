// What Home shows (one offline mode, plans.md decision 0112's point-release item): out of reach, its line says "Home needs Cratarr."
// where none of its sections shows anything, else "The rest of Home needs Cratarr.". Decided from each section's answer, not from what
// is drawn. Pure: Home gives each section's state, in its order.

/** A section's state: its answer has rows to show (`rows`), answered with none (`empty`, a device's answer among them: it shows
 *  nothing, though it didn't fail), failed (`failed`), or not its turn yet (`waiting`). */
export type SectionState = 'rows' | 'empty' | 'failed' | 'waiting';

/** Whether any of Home's sections shows something: one whose answer has rows. An empty answer shows nothing, as a failed one. */
export function homeShows(states: readonly SectionState[]): 'none' | 'some' {
  return states.some((s) => s === 'rows') ? 'some' : 'none';
}
