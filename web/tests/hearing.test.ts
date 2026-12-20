// A card's thirty seconds (the owner, 2026-12-20): the two things a tap races — the card tapped after it, and a stop — and the
// address Deezer signed, which is good ten minutes and no more. The page's own state is runes (lib/deezerPreview), which need
// Svelte's compiler; the tokens and the keep are lib/hearing's, plain TypeScript, and tested here.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { Hearing, KEEP_MS } = await import('../src/lib/hearing.ts');

test('the card tapped last is the one that plays: the look begun before it is dropped', () => {
  const h = new Hearing();
  const a = h.begin();
  const b = h.begin();
  assert.equal(h.current(a), false, "A's answer, late, plays nothing: B's tap took the corner");
  assert.equal(h.current(b), true);
});

test('a stop while a card is still being resolved drops it too', () => {
  const h = new Hearing();
  const a = h.begin();
  h.stop();
  assert.equal(h.current(a), false);
  assert.equal(h.current(h.begin()), true, 'a tap after the stop counts again');
});

test('an address is kept ten minutes, and no longer', () => {
  const h = new Hearing();
  h.keepUrl('k', 'https://cdnt-preview.dzcdn.net/x.mp3', 1_000);
  assert.equal(h.url('k', 1_000 + KEEP_MS - 1), 'https://cdnt-preview.dzcdn.net/x.mp3', 'a second tap within its keep plays at once');
  assert.equal(h.url('k', 1_000 + KEEP_MS), null, "past its keep it is forgotten: Deezer's signature is spent by then");
  assert.equal(h.url('k', 1_001), null, 'and the next tap asks the server again');
});

test('a play that failed forgets its address, so the next tap asks again', () => {
  const h = new Hearing();
  h.keepUrl('k', 'u', 5_000);
  h.forget('k');
  assert.equal(h.url('k', 5_000), null);
});

test('only the play that counts forgets an address: a tap a newer one stopped evicts nothing', () => {
  const h = new Hearing();
  const first = h.begin();
  h.keepUrl('k', 'u', 1_000);
  const second = h.begin();
  assert.equal(h.forgetIf(first, 'k'), false, 'the play the newer tap stopped: its rejection says nothing of the address');
  assert.equal(h.url('k', 1_001), 'u', 'the address kept is still good for the card tapped now');
  assert.equal(h.forgetIf(second, 'k'), true, 'the play that counts evicts it');
  assert.equal(h.url('k', 1_002), null, 'a spent signature: the next tap asks the server again');
});
