// The guest page's search shows what its words find (the repository audit of 2026-12-10, item 12): a search asked for
// words since changed or cleared has its answer and its failure dropped, as the page's own search does (lib/globalSearch's
// `gone`). Only the wait before asking was cleared, so an answer asked for "beat" landed under an empty field or newer words.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const guest = readFileSync(new URL('../src/guest/Guest.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('a search asked for words since changed or cleared shows neither its answer nor its failure', () => {
  const at = guest.indexOf('// Found as the words settle');
  assert.ok(at >= 0, 'the guest search');
  const effect = guest.slice(at, guest.indexOf('\n  });\n', at));
  assert.match(effect, /let gone = false;/, 'no mark for words since changed');
  assert.match(effect, /\(r\) => \{\s*if \(gone\) return;\s*found = r\.tracks;\s*\}/, 'a late answer shown');
  assert.match(effect, /\(e\) => \{\s*if \(gone\) return;\s*failed\(e\);\s*\}/, 'a late failure shown');
  assert.match(effect, /return \(\) => \{\s*gone = true;\s*clearTimeout\(t\);\s*\};/, 'the words changed: the search asked stays');
});
