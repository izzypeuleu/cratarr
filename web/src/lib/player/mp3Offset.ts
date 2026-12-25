// Where a sequence-mode MP3 goes in its stream (lib/localPlayer): the offset its first decoded sample is placed at,
// `offset` being start + made - skip/rate. Below 0 that is the audio just before the place asked (a frame or two, and
// the encoder's own silence before it). A managed stream — the iPhone's ManagedMediaSource — holds nothing at an offset
// below 0 in sequence mode: the append is taken and the buffer stays empty (measured 2026-12 on the iPhone: 101 such
// appends and not one of them played, where every one at 0 or above did). So where the sent audio does begin at the
// place asked, a managed stream is placed at 0 instead and those frames play untrimmed — tens of milliseconds, more at
// lower sample rates — with the clock that much ahead of the sound. Everywhere else the offset is left as it was: a
// whole file the server could not start at the place asked, and a seek into the first few tens of milliseconds of a
// track (mp3_from answers that one with `x-start-ms` 0, so nothing here can tell it from a whole file). Pure.

/** The offset (s) a sequence-mode MP3's first decoded sample is placed at in a stream that reaches `start` in the track
 *  (below 0 where the track started before the stream did), its sent audio beginning `made` s into the track: at least 0
 *  on a managed stream whose audio does begin there (`made` above 0), which appends nothing below 0; the offset itself,
 *  never below `start + made`, everywhere else. */
export function mp3Offset(offset: number, start: number, made: number, managed: boolean): number {
  return managed && made > 0 ? Math.max(0, offset) : Math.max(Math.min(0, start + made), offset);
}
