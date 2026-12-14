// An artist's About reads Discogs' real name by one pure rule (0.19.1, the owner, 2026-12-08, Klein Volk on 0.19.0's staging: Real
// name "Marie Beke, Timo Bonheure & Wesley Buijze" above Members holding the same three). Its names (split on "&", "and" and
// commas) all among the artist's members: not shown, Members says it. A group (it has members, or MusicBrainz' type Group)
// otherwise: shown as Full name (an abbreviation spelled out). One person: Real name, as before.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const { realNameRow, relationRows } = await import('../src/lib/relationChips.ts');
const fact = (value: Record<string, unknown>) => ({ value: { past: false, had: false, ...value }, by: ['discogs'], versions: [] }) as any;

const vectors: [what: string, realName: string | null, name: string, members: string[], group: boolean, want: string | null][] = [
  ['its members, joined with commas and &', 'Marie Beke, Timo Bonheure & Wesley Buijze', 'Klein Volk', ['Marie Beke', 'Timo Bonheure', 'Wesley Buijze'], false, null],
  ['its members joined with "and", in another order and case', 'wesley buijze and Marie Beke', 'Klein Volk', ['Marie Beke', 'Wesley Buijze'], false, null],
  ['some of its members only', 'Marie Beke & Someone Else', 'Klein Volk', ['Marie Beke', 'Timo Bonheure'], false, 'Full name'],
  ['an abbreviation spelled out, a group with members', 'The Kopyright Liberation Front', 'The KLF', ['Bill Drummond', 'Jimmy Cauty'], false, 'Full name'],
  ["a group MusicBrainz types so, its members not known", 'The Kopyright Liberation Front', 'The KLF', [], true, 'Full name'],
  ['one person', 'Susumu Yokota', 'Ringo', [], false, 'Real name'],
  ['the same as the name', 'Klein Volk', 'Klein Volk', ['Marie Beke'], false, null],
  ['none', null, 'Klein Volk', ['Marie Beke'], false, null],
];

for (const [what, realName, name, members, group, want] of vectors) {
  test(`real name: ${what}`, () => {
    assert.equal(realNameRow(realName, name, members, group)?.label ?? null, want);
  });
}

test("the rows: Klein Volk's real name is its members, so only Members shows", () => {
  const rows = relationRows(
    [fact({ kind: 'member', artist: 'ar-1', name: 'Marie Beke' }), fact({ kind: 'member', artist: 'ar-2', name: 'Timo Bonheure' }), fact({ kind: 'member', artist: 'ar-3', name: 'Wesley Buijze' })],
    'Marie Beke, Timo Bonheure & Wesley Buijze',
    'Klein Volk',
  );
  assert.deepEqual(rows.map((r) => r.label), ['Members']);
});
