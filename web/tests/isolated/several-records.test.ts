// SCENARIOS-SR (the owner, 2026-12-06: with several cards ticked, the selection's menu offers every move one record's menu
// offers, from the server's answer for them): the page asks `POST /api/records/several` in chunks of 500 and merges the answers in
// the order asked (RS15); each record's actions become its copies' offers, grouped as today's several-records menu groups them
// (copiesRule's moveGroups and deleteGroups), the count per target. Red first: nothing asked, nothing offered.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../harness/pageGlobals.ts';
import type { ActionView } from '../../src/lib/generated/ActionView.ts';
import type { LibraryInfo } from '../../src/lib/api.ts';

const asked: string[][] = [];
globalThis.fetch = (async (input: string, init?: RequestInit) => {
  const url = String(input);
  if (url.endsWith('/api/records/several') && init?.method === 'POST') {
    const { ids } = JSON.parse(String(init.body)) as { ids: string[] };
    asked.push(ids);
    if (ids.length > 500) return new Response(JSON.stringify({ error: 'At most 500 records at once.' }), { status: 422, headers: { 'content-type': 'application/json' } });
    // An id ending in 7 names no record: left out.
    const records = ids.filter((id) => !id.endsWith('7')).map((id) => ({ id, title: `Title ${id}`, actions: [] }));
    return new Response(JSON.stringify({ records }), { headers: { 'content-type': 'application/json' } });
  }
  return new Response('{}', { status: 404 });
}) as typeof fetch;

const { recordsSeveral } = await import('../../src/lib/api.ts');
const { offersFromActions, moveGroups, deleteGroups } = await import('../../src/lib/copiesRule.ts');

test('a big selection is asked 500 at a time, its answers merged in the order asked, an unknown id left out', async () => {
  const ids = Array.from({ length: 1201 }, (_, i) => `al-${i + 1}`);
  const got = await recordsSeveral(ids);
  assert.deepEqual(asked.map((a) => a.length), [500, 500, 201]);
  assert.deepEqual(asked.flat(), ids, 'each id once, in order');
  assert.deepEqual(got.map((r) => r.id), ids.filter((id) => !id.endsWith('7')));
  assert.equal(got[0].title, 'Title al-1');
});

const lib = (id: string, name: string, kind: LibraryInfo['kind']) => ({ id, name, kind }) as LibraryInfo;
const INFO = [lib('/music/MUSIC', 'Music', 'main'), lib('/music/MORE', 'More', 'main'), lib('/music/IN', 'Incoming', 'incoming')];
const act = (name: string, href: string, fields: { from?: string; to?: string }, section: 'library' | 'arrival' = 'library') =>
  ({ name, title: name, icon: '', group: 'library', section, method: 'POST', href, fields, away: false }) as unknown as ActionView;

test("each record's own actions are its offers, grouped as the several-records menu groups them: Move into Music for the two that may", () => {
  // In More (may move into Music), in Incoming (may be added to Music), only in Music (nothing to move; may be deleted).
  const more = [act('move_to', '/api/albums/cratarr/al-1/move', { from: '/music/MORE', to: '/music/MUSIC' }), act('delete', '/api/albums/cratarr/al-1/delete', { from: '/music/MORE' })];
  const arrival = [
    act('add_to', '/api/albums/cratarr/al-2/move', { from: '/music/IN', to: '/music/MUSIC' }, 'arrival'),
    act('delete_arrival', '/api/albums/cratarr/al-2/delete', { from: '/music/IN' }, 'arrival'),
  ];
  const music = [act('delete', '/api/albums/cratarr/al-3/delete', { from: '/music/MUSIC' })];
  const items = [more, arrival, music].map((actions, i) => ({ id: `al-${i + 1}`, offers: offersFromActions(actions, INFO) }));
  assert.deepEqual(items.map((x) => x.offers.map((o) => o.library)), [['/music/MORE'], ['/music/IN'], ['/music/MUSIC']], 'one offer per copy');
  const moves = moveGroups(items);
  assert.deepEqual(moves.map((g) => [g.name, g.them.map((x) => x.item.id)]), [['Music', ['al-1', 'al-2']]], 'Music, for the two');
  assert.deepEqual(deleteGroups(items)[0].them.map((x) => x.item.id), ['al-1', 'al-2', 'al-3'], 'Delete as today');
});

test('a copy being converted offers only Cancel conversion, its job from the action; a viewer given nothing is offered nothing', () => {
  const converting = offersFromActions([act('cancel_conversion', '/api/incoming/jobs/41/cancel', {})], INFO);
  assert.deepEqual(converting.map((o) => [o.job, o.deletable, o.targets.length]), [[41, false, 0]]);
  assert.deepEqual(offersFromActions([], INFO), []);
});
