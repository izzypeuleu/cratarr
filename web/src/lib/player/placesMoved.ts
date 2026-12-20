// How many places before the playing track a new queue order let go (0.19.9 fix 16). The stream's parts know a track only by
// its place in the queue: where places before the playing one went, every place after moved up by as many, and no part of
// the stream is the track its place now holds. Then the stream starts afresh; else it goes on as it was.

/** Of places 0 to `current` (the playing track's), those `order` (a rules order, each kept place by `from`) no longer has. */
export function placesMoved(order: readonly { from: number }[], current: number): number {
  if (current < 0) return 0;
  const kept = new Set(order.map((o) => o.from));
  let gone = 0;
  for (let i = 0; i <= current; i++) if (!kept.has(i)) gone++;
  return gone;
}
