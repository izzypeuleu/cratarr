// A record's artist by hand (SCENARIOS-DC3 MATCH.11, MATCH.12; their page halves): from a record's artist chip (its long-press, an
// administrator's), "Split into artists" proposes the parts at "&", each editable, each resolved before Confirm (an artist here by
// the picker's alike names, a namesake picked by hand, else a new one), with the other records credited the same way offered, each
// ticked; "Change artist" picks another artist (the picker: alike names first, then the search) or a new one by its name, with the
// same offer. Both on the one path with one Undo; Reset gives a record back its sources' credit. Every body and answer is the
// server's generated type (`ByHand`, `CreditPart`, `CreditOffer`, `ArtistPicks`, `HandCredited`).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { ArtistPick } from '../src/lib/generated/ArtistPick';

async function tryImport<T>(path: string): Promise<T | null> {
  try {
    return (await import(path)) as T;
  } catch {
    return null;
  }
}
const hand = await tryImport<Record<string, any>>('../src/lib/handCredit.ts');
const source = (file: string) => readFileSync(new URL(`../src/lib/${file}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const fn = (name: string) => {
  assert.equal(typeof hand?.[name], 'function', `lib/handCredit.${name}`);
  return hand![name];
};
const pick = (id: string, name: string, why: ArtistPick['why'] = 'alike'): ArtistPick => ({ id, name, why });

test('MATCH.11: the parts proposed at "&", each trimmed; "x" proposes none but stays editable; whether a split is offered is the server\'s', () => {
  const parts = fn('proposedParts');
  assert.deepEqual(parts('Commodo & Alfa Mist'), ['Commodo', 'Alfa Mist']);
  assert.deepEqual(parts('Commodo x Alfa Mist'), ['Commodo x Alfa Mist'], 'no part at "x": the one, to edit');
  assert.deepEqual(parts('A & B & C'), ['A', 'B', 'C']);
  // A "feat." credit is never offered a split: the record entity's actions say so (domain record::artist_actions, CRED.24), not the page.
  assert.equal(hand?.splitOffered, undefined, 'the page decides no offer of its own');
});

test("MATCH.11: each part's resolution before Confirm: the one artist of its name here, a namesake picked by hand, else a new artist", () => {
  const resolve = fn('partResolution');
  assert.deepEqual(resolve('Alfa Mist', [pick('ar-515', 'Alfa Mist'), pick('ar-520', 'Alfa Mist Trio', 'search')]), { artist: 'ar-515' });
  assert.deepEqual(resolve('alfa mist', [pick('ar-515', 'Alfa Mist')]), { artist: 'ar-515' }, 'by the name as folded');
  assert.deepEqual(resolve('Alfa Mist', [pick('ar-515', 'Alfa Mist'), pick('ar-517', 'Alfa Mist')]), { choose: ['ar-515', 'ar-517'] }, 'namesakes: picked by hand, never the first');
  assert.deepEqual(resolve('Commodo', [pick('ar-521', 'Commodore', 'search')]), { new: true });
  const ready = fn('confirmable');
  assert.equal(ready([{ name: 'Commodo', artist: null, new: true }, { name: 'Alfa Mist', artist: 'ar-515' }]), true);
  assert.equal(ready([{ name: 'Commodo', artist: null, new: true }, { name: 'Alfa Mist', artist: null }]), false, 'a namesake not picked yet');
  assert.equal(ready([{ name: 'Commodo & Alfa Mist', artist: null, new: true }]), false, 'one part is no split');
  assert.equal(ready([{ name: '  ', artist: null, new: true }, { name: 'Alfa Mist', artist: 'ar-515' }]), false, 'a part with no name');
});

test("MATCH.11, MATCH.12: the bodies sent are the server's `ByHand`: the record, the parts or the one artist, the records ticked", () => {
  const split = fn('splitBody');
  const change = fn('changeBody');
  assert.deepEqual(split('al-511', [{ name: 'Commodo', artist: null, new: true }, { name: ' Alfa Mist ', artist: 'ar-515' }], ['al-512', 'al-513']), {
    record: 'al-511',
    parts: [{ name: 'Commodo' }, { name: 'Alfa Mist', artist: 'ar-515' }],
    also: ['al-512', 'al-513'],
  });
  assert.deepEqual(change('al-401', { artist: 'ar-402' }, []), { record: 'al-401', into: 'ar-402', also: [] });
  assert.deepEqual(change('al-401', { name: ' Upgrayedd ' }, ['al-403']), { record: 'al-401', name: 'Upgrayedd', also: ['al-403'] });
  assert.match(source('handCredit.ts'), /import type \{ ByHand \} from '\.\/generated\/ByHand';/);
  assert.match(source('handCredit.ts'), /import type \{ CreditPart \} from '\.\/generated\/CreditPart';/);
});

test("MATCH.12: the picker's suggestions in its order, alike names first; a guess is never offered (the server's list as sent)", () => {
  const rows = fn('pickerRows');
  const picks = { artists: [pick('ar-402', 'Upgrayedd Smurphy'), pick('ar-409', 'Smurphy Jr', 'search')] };
  assert.deepEqual(rows(picks, 'ar-401'), [
    { id: 'ar-402', name: 'Upgrayedd Smurphy', alike: true },
    { id: 'ar-409', name: 'Smurphy Jr', alike: false },
  ]);
  assert.deepEqual(rows({ artists: [pick('ar-401', 'Smurphy'), pick('ar-402', 'Upgrayedd Smurphy')] }, 'ar-401').map((r: { id: string }) => r.id), ['ar-402'], 'never the artist itself');
});

test('MATCH.11, MATCH.12: api.ts asks the offer, the picker and the commands in the generated types', () => {
  const api = source('api.ts');
  assert.match(api, /export const artistOffer = \(id: string, record: string\) =>\s*quietly<CreditOffer>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\/offer\?\$\{new URLSearchParams\(\{ record \}\)\}`\);/);
  assert.match(api, /export const artistPicker = \(id: string, q: string\) =>\s*quietly<ArtistPicks>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\/picker\?\$\{new URLSearchParams\(\{ q \}\)\}`\);/);
  assert.match(api, /export const splitArtist = \(id: string, b: ByHand\) => post<Answer<HandCredited>>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\/split`, b\);/);
  assert.match(api, /export const changeArtist = \(id: string, b: ByHand\) => post<Answer<HandCredited>>\(`\/api\/artists\/\$\{encodeURIComponent\(id\)\}\/change`, b\);/);
  assert.match(api, /export const resetRecordArtists = \(record: string\) =>\s*request<Answer<HandCredited>>\(`\/api\/records\/\$\{encodeURIComponent\(record\)\}\/artists`, \{ method: 'DELETE' \}\);/);
  for (const t of ['ByHand', 'CreditOffer', 'ArtistPicks', 'HandCredited']) assert.match(api, new RegExp(`import type \\{ ${t} \\} from '\\./generated/${t}';`), t);
});

test("MATCH.11, MATCH.12: the sheet opens from a record's artist chip (the right the server's: CN13), says its Change with its Undo, and Reset where the credit is the hand's", () => {
  const view = source('PlaylistView.svelte');
  assert.match(view, /use:longpress=\{\(\) => album\.source === 'cratarr' && chip\.ask && isArtistId\(chip\.ask\) && \(creditSheet = \{ record: album\.id, artist: chip\.ask, credit: chip\.label \}\)\}/);
  assert.match(view, /<HandCreditSheet \{\.\.\.creditSheet\} onclose=\{\(\) => \(creditSheet = null\)\} \/>/);
  const sheet = source('HandCreditSheet.svelte');
  // Its entries are what the record's entity offers on this artist (MATCH.11, MATCH.12; CN13: the right is the server's), in the
  // server's words and icons: none written here, no rule of the page's own (no "feat." test, no hand test).
  assert.match(sheet, /const offers = \(name: string\) =>/);
  for (const [name, go] of [['split_artist', 'startSplit'], ['change_artist', 'startChange'], ['reset_artists', 'reset']]) {
    assert.match(sheet, new RegExp(`\\{@render entry\\(offers\\('${name}'\\), ${go}\\)\\}`), name);
  }
  assert.doesNotMatch(sheet, /label="Split into artists"|label="Change artist"|label="Reset"|splitOffered|byHand/);
  assert.match(sheet, /if \(recordShown\.shown\?\.entity && step === 'menu' && !OFFERS\.some\(\(n\) => offers\(n\)\)\) onclose\(\);/, 'nothing offered: no sheet');
  assert.match(sheet, /withUndo\(handWords\(how\), \[undo\]/);
  assert.match(sheet, /for \(const r of result\.records\) records\.after\(r, rev\);/);
  assert.match(sheet, /`Also on the other \$\{plural\(offer\.length, 'record'\)\} credited '\$\{credit\}'`/);
});

test("MATCH.11, MATCH.12: the record sheet's Split into artists and Change artist open the hand credit sheet at that step, for the artist the entry names", () => {
  const record = source('sheet/Record.svelte');
  assert.match(record, /case 'split_artist':\n\s*case 'change_artist':\n\s*creditOpen = \{ artist: a\.fields\?\.artist \?\? '', start: a\.name === 'split_artist' \? 'split' : 'change' \};/);
  assert.match(record, /<HandCreditSheet record=\{rid\} artist=\{creditOpen\.artist\} credit=\{artistNamed\(creditOpen\.artist\)\} start=\{creditOpen\.start\} onclose=\{\(\) => \(creditOpen = null\)\} \/>/);
  assert.match(source('HandCreditSheet.svelte'), /if \(start === 'split'\) startSplit\(\);\n\s*else if \(start === 'change'\) startChange\(\);/);
});
