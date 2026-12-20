// Where a sequence-mode MP3 goes in its stream (lib/localPlayer): the offset its first decoded sample is placed at,
// `offset` being start + made - skip/rate. Below 0 that is the audio just before the place asked (a frame or two, and
// the encoder's own silence before it), and it stays that way here. Pure.

/** The offset (s) a sequence-mode MP3's first decoded sample is placed at in a stream that reaches `start` in the track
 *  (below 0 where the track started before the stream did), its sent audio beginning `made` s into the track: the
 *  offset itself, never below `start + made`. */
export function mp3Offset(offset: number, start: number, made: number): number {
  return Math.max(Math.min(0, start + made), offset);
}
