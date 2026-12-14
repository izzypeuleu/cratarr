// DL2: the page's record rules go with the sheets that drew them. What a record not had shows, its editions' lines and a copy's
// rights and plays are the server's (RV9, RS4, CN12); the list-place helpers move unchanged to lib/recordPage.ts with their tests.
// Red first: recordNotHad.ts and editions.ts stood, copiesRule.ts held the rights and plays.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const exported = (text: string, name: string) => new RegExp(`export (?:async )?(?:function|const|type) ${name}\\b`).test(text);

test("a record not had's page and its editions' lines are the server's: their modules went", () => {
  for (const f of ['lib/recordNotHad.ts', 'lib/editions.ts']) assert.ok(!existsSync(new URL(f, SRC)), `${f} is still on the page`);
});

test("a copy's rights and plays left copiesRule; its dots stay until the lists move (§9), offersOf until RS15", () => {
  const rule = read('lib/copiesRule.ts');
  for (const f of ['mayEdit', 'copyPlaying', 'copyLines', 'playFromEntries', 'moveEntries', 'replaceEntries', 'deleteEntries']) assert.ok(!exported(rule, f), `copiesRule.ts still exports ${f}`);
  for (const f of ['dotsOf', 'recordOn', 'librariesOf', 'offersOf']) assert.ok(exported(rule, f), `copiesRule.ts lost ${f}`);
});

test('the list-place helpers and the list words live in lib/recordPage.ts', () => {
  const page = read('lib/recordPage.ts');
  for (const f of ['emptyLine', 'emptyPlace', 'keptRows', 'sectionPlace', 'listCount', 'lookAgainAfter', 'albumRowSub', 'editionsMark', 'withEditions']) assert.ok(exported(page, f), `recordPage.ts lacks ${f}`);
});
