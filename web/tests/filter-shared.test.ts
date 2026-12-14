// S4.16 (SCENARIOS-S4, red first): the page asks a filter once. The same ask while one is on its way gets that one's answer, not
// a second request: the Library's Type axis (lib/recordTypes) and the filter sheet's axes (lib/FilterSheet) ask the same body, and
// on speed-8's gate each waited its turn behind the other. Once it has answered (or failed) the next ask goes out anew.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const api = (await import('../src/lib/asksShared.ts')) as Record<string, unknown>;

type Shared = <T>(out: Map<string, Promise<T>>, key: string, ask: () => Promise<T>) => Promise<T>;
function shared(): Shared {
  assert.equal(typeof api.shared, 'function', 'lib/asksShared.shared');
  return api.shared as Shared;
}

test('the same ask on its way is shared, and asked anew once it answered', async () => {
  const out = new Map<string, Promise<string>>();
  let asked = 0;
  let answer: (v: string) => void = () => {};
  const ask = () => {
    asked += 1;
    return new Promise<string>((r) => (answer = r));
  };
  const a = shared()(out, 'library', ask);
  const b = shared()(out, 'library', ask);
  assert.equal(asked, 1, 'one request for both');
  answer('axes');
  assert.deepEqual(await Promise.all([a, b]), ['axes', 'axes']);
  await Promise.resolve();
  assert.equal(out.size, 0, 'gone once answered');
  void shared()(out, 'library', ask);
  assert.equal(asked, 2, 'asked anew after');
});

test('another ask goes on its own, and a failure is not kept', async () => {
  const out = new Map<string, Promise<string>>();
  let asked = 0;
  const failing = () => {
    asked += 1;
    return Promise.reject(new Error('refused'));
  };
  await assert.rejects(shared()(out, 'crate', failing));
  await Promise.resolve();
  await assert.rejects(shared()(out, 'crate', failing));
  assert.equal(asked, 2, 'a failure is asked again');
  let other = 0;
  void shared()(out, 'a', () => (other++, new Promise<string>(() => {})));
  void shared()(out, 'b', () => (other++, new Promise<string>(() => {})));
  assert.equal(other, 2, 'two different asks, two requests');
});
