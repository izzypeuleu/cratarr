// SE1b (SCENARIOS-S3 (f); the owner 12-02: a stuck step shown in Health, still tried, for a person to retry it or drop its change):
// a stuck change's row offers Try again and, while it is still being taken on, Drop in red, asked once more; both an
// administrator's; one waiting behind it, only its line. Which items offer them is the when-table's (lib/healthTools), the rule
// test; the pages are read. Red first: none of it was there at 1eaeb32c.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { itemTools } from '../src/lib/healthTools.ts';

const src = (f: string) => readFileSync(new URL(`../src/lib/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const item = (o: object) => ({ title: 'A request taken back', line: 'Lidarr told · Lidarr is away.', ...o }) as never;

test('a stuck change offers Try again and Drop to an administrator; a dropped one Try again; one behind, its line alone', () => {
  assert.deepEqual(itemTools('changes:stuck', item({ retry: 'c-7', drop: 'c-7' }), { admin: true }), ['retryChange', 'dropChange', 'fileLine']);
  assert.deepEqual(itemTools('changes:stuck', item({ retry: 'c-7', drop: 'c-7' }), { admin: false }), ['fileLine'], "an administrator's word");
  assert.deepEqual(itemTools('changes:stuck', item({ retry: 'c-8' }), { admin: true }), ['retryChange', 'fileLine'], 'its undo stuck: tried again');
  assert.deepEqual(itemTools('changes:stuck', item({ line: 'Waits behind A request taken back' }), { admin: true }), ['fileLine']);
  assert.ok(!itemTools('library:missing', item({ retry: 'c-7', drop: 'c-7' }), { admin: true }).includes('retryChange'), 'only a stuck change');
});

test('Try again at once; Drop asked by ConfirmSheet in red; Health groups them under Changes, in Activity', () => {
  const tools = src('HealthItemTools.svelte');
  assert.ok(tools.includes(`{#if has('retryChange')}<Item name="Try again" onclick={() => void take(false)} />{/if}`));
  assert.ok(tools.includes(`{#if has('dropChange')}<Item name="Drop" kind="danger" onclick={() => (dropAsk = true)} />{/if}`));
  assert.ok(tools.includes('label="Drop" onconfirm={() => void take(true)}'));
  assert.match(tools, /await \(drop \? changeDrop\(x\.drop!\) : changeRetry\(x\.retry!\)\);/);
  const health = src('health.ts');
  assert.ok(health.includes("changes: { name: 'Changes', icon: 'resume' },"));
  assert.ok(health.includes("  changes: 'Activity',"));
});

test("it asks the server, by the change's token", () => {
  const api = src('api.ts');
  assert.ok(api.includes("post<unknown>(`/api/changes/${encodeURIComponent(token)}/retry`, {})"));
  assert.ok(api.includes("post<unknown>(`/api/changes/${encodeURIComponent(token)}/drop`, {})"));
});
