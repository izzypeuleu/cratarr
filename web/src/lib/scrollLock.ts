// One rule for every layer in front of the page (the owner, 2026-12-04, live on the phone: a finger moved up on a menu sheet's
// entry scrolled the page behind): while any sheet, menu or full-screen layer is open, the document doesn't scroll. touch-action
// stops at the nearest scroll container, and a sheet's list with nothing to scroll chains its pan to the document; so the
// document itself is held. Counted: nested layers each take a hold, and the document is let go when the last one lets go.

let holds = 0;
let was: { overflow: string; overscroll: string } | null = null;

/** Holds the document still until the returned function is called (once; again, nothing). */
export function lockScroll(): () => void {
  if (holds++ === 0) {
    const s = document.documentElement.style;
    was = { overflow: s.overflow, overscroll: s.overscrollBehavior };
    s.overflow = 'hidden';
    s.overscrollBehavior = 'none';
  }
  let done = false;
  return () => {
    if (done) return;
    done = true;
    if (--holds === 0 && was) {
      const s = document.documentElement.style;
      s.overflow = was.overflow;
      s.overscrollBehavior = was.overscroll;
      was = null;
    }
  };
}

/** How many holds there are now (for tests). */
export const scrollHolds = () => holds;
