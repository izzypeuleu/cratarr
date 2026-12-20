// A Play over tracks added by hand still to come asks what to do with them (decision 0033, amended 2026-12-14; SCENARIOS-PB
// PB.8, PB.9): a sheet (lib/AddedSheet, App's) with Keep, Clear and "Always do this". Nothing plays until it is answered;
// closed without an answer, nothing does.

/** The question waiting for its answer: how many tracks wait, and the way on once answered. */
export const addedAsk = $state({ value: null as { count: number; choose: (keep: boolean, always: boolean) => void } | null });

/** Asks about the `count` tracks waiting; `go` once answered: keep them or clear them, and whether always. */
export function askAdded(count: number, go: (keep: boolean, always: boolean) => void) {
  addedAsk.value = {
    count,
    choose(keep, always) {
      addedAsk.value = null;
      go(keep, always);
    },
  };
}
