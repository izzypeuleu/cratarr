// Labels left out everywhere (SCENARIOS-DC3 LBL.7, LBL.8): the account's one list beside its artists, read when Settings shows it;
// each Out and Take back a command on the one path (`PUT`/`DELETE /api/me/excluded-labels/la-<n>`), said with its Undo.
import { excludeLabel, getExcludedLabels, includeLabel, type LabelOuted } from './api';
import { labels } from './cache.svelte';
import { labelOutWords } from './labelActions';
import { toast } from './toast.svelte';
import { withUndo } from './undo.svelte';

export const excludedLabels = $state({
  /** The account's, everywhere, the newest first; null until read. */
  everywhere: null as LabelOuted[] | null,
});

let asked = false;
/** Read once (again after a change). */
export function loadExcludedLabels(again = false) {
  if (asked && !again) return;
  asked = true;
  getExcludedLabels().then(
    (l) => (excludedLabels.everywhere = l ?? []),
    () => {},
  );
}

/** Out everywhere (`on`), or taken back: said with its Undo; the label's sheet then offers the other (its entity read again). */
export async function setLabelOut(id: string, title: string, on: boolean) {
  try {
    const { result, undo, rev } = on ? await excludeLabel(id) : await includeLabel(id);
    excludedLabels.everywhere = on ? [result, ...(excludedLabels.everywhere ?? []).filter((l) => l.label !== id)] : (excludedLabels.everywhere ?? []).filter((l) => l.label !== id);
    labels.after(id, rev);
    withUndo(labelOutWords(title, on), [undo], { after: () => (loadExcludedLabels(true), labels.refused(id)) });
  } catch (e) {
    toast.fail(e, on ? `Could not put ${title} out` : `Could not take ${title} back`);
  }
}
