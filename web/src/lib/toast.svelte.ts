// The app's one toast (docs/ui-conventions.md → Feedback): what an action did, or why it failed. Any page or component
// calls `toast.show` or `toast.fail`; App.svelte renders it (lib/Toasts.svelte), outside the page layout. An action's
// toast with Undo goes through lib/undo.svelte.ts (decision 0026).
import { shown } from './pageLog';
import { errorWords, Said } from './said';

/** `act`: its one button (Undo, Redo): tapping it closes the toast and runs it. */
/** `logged`: the error is in the log already, by whoever saw it first (a player's own line, RD1.4): not sent again. */
export type Toast = { text: string; tone?: 'done' | 'warn' | 'error'; act?: { label: string; run: () => void }; logged?: true };

/** An error whose line is on screen already (lib/didNotStart): a caller's own `fail` shows nothing over it. Its words are
 *  written for the user (lib/said). */
export class Shown extends Said {}

class Toasts {
  /** The one shown; a new one replaces it. `id` restarts its timer, also when the same text comes again. */
  current = $state<(Toast & { id: number }) | null>(null);
  #seq = 0;

  show(t: Toast) {
    this.current = { ...t, id: ++this.#seq };
    // Into the server's log where no answer of its own stands behind it (LOG.2, lib/pageLog).
    if (t.tone === 'error' && !t.logged) shown(t.text, 'Toast');
  }

  /** An action failed: the words written for the user where it carries them (lib/said), else `fallback`, what failed (never a
   *  bare status code, never a script's error). */
  fail(e: unknown, fallback: string) {
    if (e instanceof Shown) return;
    this.show({ text: errorWords(e, fallback), tone: 'error' });
  }

  dismiss() {
    this.current = null;
  }
}

export const toast = new Toasts();
