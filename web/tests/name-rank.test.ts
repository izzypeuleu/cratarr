// A record's name ranked against the words typed (0.19.8, Best match): the rules' matcher's `matcher_rank`, as the server's
// search ranks the Library's records; case and accents aside, as search folds them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
await import('./with-matcher.ts');

const { nameRank, words } = await import('../src/lib/search.ts');

test('the name that matches the words better ranks higher', () => {
  const typed = words('blue');
  const ranks = ['Blue', 'Blue Train', 'Kind of Blue', 'Bluesette', 'Train'].map((name) => nameRank(name, typed));
  assert.deepEqual([...ranks].sort((a, b) => b - a), ranks);
  assert.equal(new Set(ranks).size, ranks.length);
  assert.ok(nameRank('Blue Train', words('blue train')) > nameRank('Blue Train', typed));
});

test('case and accents aside', () => {
  assert.equal(nameRank('BLÜE', words('blue')), nameRank('blue', words('blue')));
  assert.equal(nameRank('blue', words('Blüe')), nameRank('blue', words('blue')));
});
