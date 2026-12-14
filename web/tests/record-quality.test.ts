// One quality rule and wording, the server's and the page's (shared/quality.json; lib/copiesRule's `isLossless` and `quality`,
// the server's `cratarr_domain::words`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { isLossless, quality } = await import('../src/lib/copiesRule.ts');

type Case = { format: string | null; kbps: number | null; lossless: boolean; quality: string };
const { cases } = JSON.parse(readFileSync(new URL('../../shared/quality.json', import.meta.url), 'utf8')) as { cases: Case[] };

test('one lossless rule with the server', () => {
  for (const c of cases) assert.equal(isLossless(c.format, c.kbps), c.lossless, JSON.stringify(c));
});

test("one quality wording with the server's", () => {
  for (const c of cases) assert.equal(quality({ format: c.format, bitrate_kbps: c.kbps }), c.quality, JSON.stringify(c));
});
