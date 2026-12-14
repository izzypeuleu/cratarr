// Where lib/Hold's loading sign goes, pure (0.19.1, the owner, 2026-12-08): in what can be seen of the place, and with a
// backdrop held from the step before, below it, where the next step's content comes; never over the held backdrop. Held all
// but a sliver (a short window), the sign keeps its room at the window's foot, where the held layer's fade has ended.

/** The least height the sign is given (the large loader and its line, lib/loader). */
export const SIGN_ROOM = 160;

type Rect = { left: number; right: number; top: number; bottom: number };
export type SignBox = { left: number; width: number; top: number; height: number };

/** `frame`: the place's rect; `heldBottom`: the held backdrop's foot as seen (clipped to the place and the window), or null;
 *  `innerHeight`: the window's. Null when nothing of the place can be seen. */
export function signBox(frame: Rect, heldBottom: number | null, innerHeight: number): SignBox | null {
  const width = frame.right - frame.left;
  const seenTop = Math.max(frame.top, 0);
  const seenBottom = Math.min(frame.bottom, innerHeight);
  if (width <= 0 || seenBottom <= seenTop) return null;
  let top = seenTop;
  if (heldBottom !== null && heldBottom > seenTop) top = Math.min(heldBottom, Math.max(seenTop, seenBottom - SIGN_ROOM));
  return { left: frame.left, width, top, height: seenBottom - top };
}
