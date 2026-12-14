// Health's many-at-once review list (0.13, mockup D; "Bulk search, you approve"): each track's line by where it
// stands, only found ones tickable, Add sending the ticked ones each with its copy (picked, else chosen), when the
// list is asked again, and ticks kept only where they still can be.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { approvePayload, anyOver, copyOf, foundIds, itemEnd, itemLine, itemTone, keptTicks, lookedFor, tickable, underWay } = await import('../src/lib/trackIntake.ts');

const copy = (id: number, lossless = true) => ({
  id,
  user: 'someone',
  file: `Music\\${id}.flac`,
  format: lossless ? 'FLAC' : 'MP3',
  lossless,
  bitrate: lossless ? null : 320,
  sampleRate: lossless ? 44100 : null,
  bitDepth: lossless ? 16 : null,
  size: 31457280,
  lengthMs: 252000,
  freeSlot: true,
  queue: null,
  speed: null,
});
type State = 'queued' | 'searching' | 'found' | 'none' | 'failed' | 'approved' | 'fetching' | 'checking' | 'added' | 'refused';
const item = (id: string, state: State, extra: Record<string, unknown> = {}) => ({
  id,
  album: { source: 'cratarr', id: 'a1', title: 'Late Set', artist: 'M. Rivers' },
  disc: 1,
  position: 4,
  title: 'Harbour Lights',
  recording: 'r1',
  state,
  candidates: state === 'found' ? [copy(0), copy(1, false)] : [],
  chosen: state === 'found' ? 0 : null,
  ...extra,
});

test('each state says where it stands; a found one its chosen copy, or the one picked', () => {
  assert.equal(itemLine(item('1', 'queued')), 'Waiting to be looked for');
  assert.equal(itemLine(item('1', 'searching')), 'Looking for it');
  assert.equal(itemLine(item('1', 'found')), 'FLAC 16/44.1 · 30 MB · free slot · someone');
  assert.equal(itemLine(item('1', 'found'), 1), 'MP3 320 kbps · 30 MB · free slot · someone');
  assert.equal(itemLine(item('1', 'none')), 'Not found');
  assert.equal(itemLine(item('1', 'none', { misses: 3, due: 1_000 + 4 * 3600 }), undefined, 1_000), 'Not found · 3 times · again in 4 hours');
  assert.equal(itemLine(item('1', 'none', { misses: 4, due: 1_000 + 7 * 86_400 }), undefined, 1_000), 'Not found · 4 times · again in 7 days');
  assert.equal(itemLine(item('1', 'refused', { why: 'Too short', set_aside: ['a', 'b'] })), 'Too short · 2 set aside');
  assert.equal(itemLine(item('1', 'failed')), 'The search did not finish');
  assert.equal(itemLine(item('1', 'approved')), 'To be added');
  assert.equal(itemLine(item('1', 'fetching')), 'Downloading');
  assert.equal(itemLine(item('1', 'checking')), 'Checking it');
  assert.equal(itemLine(item('1', 'added')), 'Added');
  assert.equal(itemLine(item('1', 'refused', { why: 'It is 14 s longer than the recording' })), 'It is 14 s longer than the recording');
  assert.equal(itemEnd(item('1', 'refused', { why: 'x' })), 'Refused');
  assert.equal(itemEnd(item('1', 'failed')), 'Failed');
  assert.equal(itemEnd(item('1', 'found')), null);
  assert.equal(itemTone(item('1', 'refused')), 'bad');
  assert.equal(itemTone(item('1', 'none')), 'warn');
  assert.equal(itemTone(item('1', 'found')), null);
});

test('only a found track with a copy can be ticked; Tick all found takes those', () => {
  assert.equal(tickable(item('1', 'found')), true);
  assert.equal(tickable(item('1', 'found', { candidates: [] })), false);
  assert.equal(tickable(item('1', 'added')), false);
  const items = [item('1', 'found'), item('2', 'none'), item('3', 'found'), item('4', 'searching')];
  assert.deepEqual(foundIds(items), ['1', '3']);
});

test('Add sends only the ticked found ones, each with its picked copy, else its chosen one', () => {
  const items = [item('1', 'found'), item('2', 'found'), item('3', 'none'), item('4', 'found')];
  const ticked = new Set(['1', '2', '3']);
  assert.deepEqual(approvePayload(items, ticked, { 2: 1 }), [
    { id: '1', candidate: 0 },
    { id: '2', candidate: 1 },
  ]);
  // Nothing ticked, nothing sent.
  assert.deepEqual(approvePayload(items, new Set(), {}), []);
  // A pick no longer among its copies falls back to the chosen one.
  assert.equal(copyOf(item('1', 'found'), 7)?.id, 0);
});

test("the server numbers a track's copies from 0 and chooses the first: that copy shows, and Add sends it", () => {
  const found = item('1', 'found', { candidates: [copy(0), copy(1, false)], chosen: 0 });
  assert.equal(copyOf(found, undefined)?.id, 0);
  assert.notEqual(itemLine(found, undefined, 0), 'Not found');
  assert.deepEqual(approvePayload([found], new Set(['1']), {}), [{ id: '1', candidate: 0 }]);
  // Picking the first again, after another: it is the one sent.
  const second = item('2', 'found', { candidates: [copy(0), copy(1, false)], chosen: 1 });
  assert.deepEqual(approvePayload([second], new Set(['2']), { 2: 0 }), [{ id: '2', candidate: 0 }]);
});

test("the server numbers a track's copies from 0 and chooses the first: that copy shows, and Add sends it", () => {
  const found = item('1', 'found', { candidates: [{ ...copy('c1'), id: 0 }, { ...copy('c2', false), id: 1 }], chosen: 0 });
  assert.equal(copyOf(found, undefined)?.id, 0);
  assert.notEqual(itemLine(found, undefined, 0), 'Not found');
  assert.deepEqual(approvePayload([found], new Set(['1']), {}), [{ id: '1', candidate: 0 }]);
  // Picking the first again, after another: it is the one sent.
  const second = item('2', 'found', { candidates: [{ ...copy('c1'), id: 0 }, { ...copy('c2', false), id: 1 }], chosen: 1 });
  assert.deepEqual(approvePayload([second], new Set(['2']), { 2: 0 }), [{ id: '2', candidate: 0 }]);
});

test('asked again while it runs or a track is on its way in; Clear finished where any is over', () => {
  assert.equal(underWay(null), false);
  assert.equal(underWay({ running: true, items: [] }), true);
  assert.equal(underWay({ running: false, items: [item('1', 'found'), item('2', 'added')] }), false);
  assert.equal(underWay({ running: false, items: [item('1', 'checking')] }), true);
  assert.equal(anyOver([item('1', 'found')]), false);
  assert.equal(anyOver([item('1', 'found'), item('2', 'refused')]), true);
  assert.equal(anyOver([item('1', 'none')]), false, 'not found is looked for again later: not over');
  assert.deepEqual(lookedFor([item('1', 'found'), item('2', 'searching'), item('3', 'queued'), item('4', 'none')]), { done: 2, total: 4 });
});

test('a tick is kept only while its track can still be ticked', () => {
  const items = [item('1', 'found'), item('2', 'approved')];
  assert.deepEqual([...keptTicks(new Set(['1', '2', '9']), items)], ['1']);
});
