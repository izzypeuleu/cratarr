// What a label's sheet does with each action the server offers (SCENARIOS-DC3 LBL.2, LBL.6, LBL.7, LBL.8; TP13): the label's entity
// carries its `actions` from decide() (domain label.rs `actions`), by name; each does one thing here, the page deciding no right.
// Play, Shuffle and Add to queue play the label's records in the viewer's set (`Collection::Label`); Start radio stays within the
// label (`Within::Label`, L6); Add to playlist adds its records; Favourite sets the viewer's heart; Out everywhere and Take back are
// the commands on the one path, each saying so with its Undo. Pure.
import type { Collection } from './api';

/** What one offered action does: plays (as `play`, `shuffle` or at the queue's end), starts a radio, adds to a playlist, sets the
 *  heart to `heart`, or puts the label out everywhere (`out` true) or takes it back. */
export type LabelDoes = { play: 'play' | 'shuffle' | 'last' } | { radio: true } | { playlist: true } | { heart: boolean } | { out: boolean };

/** The action named `name` (its `ActionView.name`), the viewer's heart now being `favorite`; null for one the sheet doesn't take. */
export function labelActionOf(name: string, favorite: boolean): LabelDoes | null {
  switch (name) {
    case 'play':
      return { play: 'play' };
    case 'shuffle':
      return { play: 'shuffle' };
    case 'add_to_queue':
      return { play: 'last' };
    case 'start_radio':
      return { radio: true };
    case 'add_to_playlist':
      return { playlist: true };
    case 'favourite':
      return { heart: !favorite };
    case 'out_everywhere':
      return { out: true };
    case 'take_back':
      return { out: false };
    default:
      return null;
  }
}

/** A label's records as what plays, and what a radio from it stays within. */
export const labelCollection = (id: string): Collection => ({ kind: 'label', id });

/** What Out everywhere and Take back say, beside their Undo (as an artist's do). */
export const labelOutWords = (title: string, out: boolean) => (out ? `${title} out everywhere.` : `${title} back everywhere.`);
