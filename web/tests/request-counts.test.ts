// The Requests page's counts are the server's totals, never a list's length (0.19.8): the lists it sends are the newest 200
// (`totals` beside them), and Soulseek's wanted are its items not yet placed (`wanted`); the rest of a list comes as it
// scrolls, older than the last one shown (`GET /api/requests/more?list=…&before=<id>`), an empty page its end.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { keptUnder, mineLine, soulseekLine, withOlder } = await import('../src/lib/requestLists.ts');

// The page writes a count in the reader's own locale (1,234 or 1.234), as everywhere: the expected text is written by it too.
test("your requests: the server's totals, not the list's length", () => {
  assert.equal(mineLine({ mine: 0, mine_waiting: 0, waiting: null }), 'None yet');
  assert.equal(mineLine({ mine: 1, mine_waiting: 0, waiting: null }), '1 request');
  assert.equal(mineLine({ mine: 1234, mine_waiting: 5, waiting: 9 }), `${(1234).toLocaleString()} requests · 5 waiting`);
});

test("Soulseek's wanted: the server's count of those not yet placed; found and fetching from its items", () => {
  const item = (state: string) => ({ state });
  const items = [item('found'), item('fetching'), item('checking'), item('placed'), item('placed'), item('searching')];
  assert.equal(soulseekLine({ wanted: 4, items } as never), '1 found · 2 fetching · 4 wanted');
  assert.equal(soulseekLine({ wanted: 1200, items: [item('searching')] } as never), `${(1200).toLocaleString()} wanted`);
});

test('an older page goes under the list, nothing twice; an empty one is the end', () => {
  const r = (id: number) => ({ id });
  const shown = [r(9), r(8), r(7)];
  assert.deepEqual(withOlder(shown, [r(7), r(6), r(5)]), { list: [r(9), r(8), r(7), r(6), r(5)], end: false });
  assert.deepEqual(withOlder(shown, []), { list: shown, end: true });
});

test("read again, the newest keep the older pages under them by the server's order, not by id", () => {
  const r = (id: number) => ({ id });
  // Ids out of time order (an import's own, a clock stepped back): the list as the server ordered it.
  const had = [r(5), r(9), r(2), r(7), r(3)];
  // A new request came in; the newest page now ends at 2: what came after it is kept, minus what the new page holds.
  assert.deepEqual(keptUnder(had, [r(11), r(5), r(9), r(2)]), [r(11), r(5), r(9), r(2), r(7), r(3)]);
  assert.deepEqual(keptUnder(had, [r(7), r(2)]), [r(7), r(2), r(3)]);
  // Its last one not among those read: the older pages go, read again as the list scrolls.
  assert.deepEqual(keptUnder(had, [r(12), r(13)]), [r(12), r(13)]);
  assert.deepEqual(keptUnder([], [r(1)]), [r(1)]);
});
