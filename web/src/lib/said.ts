// What a failure says on screen (docs/ui-conventions.md → Feedback: errors say what failed in plain words, never a bare status
// code; the repository audit of 2026-12-10, item 7): the words written for the user where an error carries them, else the
// caller's words for what failed. A bare status, a request held back and a script's error stay off the screen; a log line
// keeps them whole.

/** A failure in words written for the user: the server's (lib/api's ApiError), another service's as the page says it (a music
 *  server's, a scrobbling service's, the guest page's), or the page's own ("That album has no tracks."). `generic`: it carries
 *  no such words, only what happened ("Server returned 500", "Asked too often"), and its caller says what failed. */
export class Said extends Error {
  readonly generic: boolean;
  constructor(message: string, generic = false) {
    super(message);
    this.generic = generic;
  }
}

/** What the screen says of `e`: its words where they were written for the user, else `failed`, the caller's words for what
 *  failed ("The users couldn't be read."). */
export const errorWords = (e: unknown, failed: string): string => (e instanceof Said && !e.generic ? e.message : failed);

/** What a log line keeps of `e`: all of it, a script's error too. Not for the screen, but where a view's crash says what it
 *  was, for its report (lib/PanelBoundary). */
export const errorDetail = (e: unknown): string => (e instanceof Error ? e.message : String(e));
