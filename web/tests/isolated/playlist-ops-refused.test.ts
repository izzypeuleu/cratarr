// A playlist's refused operations are said (SCENARIOS-RO; TYPED-CONTRACT-CLIENTS A4): the real lib/api with Cratarr stood in, and
// lib/playlistOps' words for what it refused.
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';
import '../harness/fakeIdb.ts';

const g = globalThis as Record<string, unknown>;
g.window = globalThis;
const every = setInterval;
g.setInterval = (...args: Parameters<typeof setInterval>) => every(...args).unref();
g.matchMedia = () => ({ matches: false, addEventListener() {} });
g.screen = { width: 1000, height: 800 };
g.MediaSource = { isTypeSupported: () => true };
Object.defineProperty(globalThis, 'navigator', { value: { onLine: true, serviceWorker: { addEventListener() {} } }, configurable: true });

let answer: () => Promise<Response> = async () => Response.json({ rev: 7, entries: [], refused: [] });
globalThis.fetch = ((_: string) => answer()) as typeof fetch;

const { accountLearnt } = await import('../../src/lib/account.ts');
accountLearnt('ann');
const { playlistOps } = await import('../../src/lib/api.ts');
const { refusedSaid } = await import('../../src/lib/playlistOps.ts');

const remove = { op_id: 'o1', at: 1, op: 'remove' as const, entry: 'e1' };

beforeEach(() => {
  answer = async () => Response.json({ rev: 7, entries: [], refused: [] });
});

test("RO1: what Cratarr refused is said, each reason once, in its order", async () => {
  answer = async () =>
    Response.json({
      rev: 7,
      entries: [{ entry: 'e2', track: null }],
      refused: [
        { op_id: 'o1', why: 'not found' },
        { op_id: 'o2', why: 'not yours' },
        { op_id: 'o3', why: 'not found' },
      ],
    });
  const got = await playlistOps('pl-1', [remove]);
  assert.equal(got.refused.length, 3, "the answer's refused, as the server's type has it");
  assert.equal(got.entries?.[0].track, null, 'a line that is no track there');
  assert.equal(refusedSaid(got.refused), 'Not done: not found, not yours.');
});

test('RO1: none refused, nothing said', async () => {
  const got = await playlistOps('pl-1', [remove]);
  assert.deepEqual(got.refused, []);
  assert.equal(refusedSaid(got.refused), null);
});

test('RO2: kept in the outbox meanwhile, nothing refused that Cratarr has not said', async () => {
  answer = async () => {
    throw new TypeError('Failed to fetch');
  };
  const got = await playlistOps('pl-1', [remove]);
  assert.deepEqual(got, { rev: null, entries: null, refused: [] });
});
