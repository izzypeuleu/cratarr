// 0.18.4: a page never shows another record's cover, nor leaves out what Discogs keeps of a record not had.
// (1) The owner 2026-12-02 13:47: "Electric Love" opened from "Another Place"'s page showed Another Place's cover for the 21 s
//     its own took; at 14:13 a label page's rows kept their first covers under new titles after the list was read again. A
//     reused <img> keeps its picture until a new address loads: a cover's image is new with each address (Cover), and a list's
//     rows are keyed by what they are, never by their place.
// (2) About asks Discogs' facts (genres, styles, credits) for any record of Cratarr's, had or not (the record's open reads them
//     as its job), and again as the page reads the record again while that read runs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = (p: string) => readFileSync(new URL(`../src/lib/${p}`, import.meta.url), 'utf8');

test("a cover's image is made anew for each address: the old picture never stays under a new one", () => {
  const cover = src('Cover.svelte');
  const key = cover.indexOf('{#key asked}');
  const img = cover.indexOf('<img');
  assert.ok(key >= 0 && key < img && cover.indexOf('{/key}', img) > img, 'the <img> sits inside {#key asked}');
});

test("a label's rows are keyed by the record they are, not by their place", () => {
  const body = src('LabelBody.svelte');
  assert.doesNotMatch(body, /\{#each (had|notHad) as r, i \(i\)\}/);
  assert.match(body, /\{#each had as r \(rowKey\(r\)\)\}/);
  assert.match(body, /\{#each notHad as r \(rowKey\(r\)\)\}/);
});

test("a row's key: its record, else its release group, else its Discogs master or release, else its names", async () => {
  const { rowKey } = await import('../src/lib/missingRows.ts');
  assert.equal(rowKey({ id: 'al-1', release_group: 'g', title: 'T', credit: 'C', year: 2020 }), 'al-1');
  assert.equal(rowKey({ release_group: 'g', title: 'T', credit: 'C' }), 'g');
  assert.equal(rowKey({ discogs_master: 7, title: 'T', credit: 'C' }), 'd7');
  assert.equal(rowKey({ discogs_release: 9, title: 'T', credit: 'C' }), 'r9');
  assert.equal(rowKey({ title: 'T', credit: 'C', year: 2020 }), 'C/T/2020');
});

test("About asks Discogs for every record of Cratarr's, had or not, and asks again when the page reads it again", async () => {
  const { asksDiscogs } = await import('../src/lib/recordPage.ts');
  assert.equal(asksDiscogs('cratarr'), true, 'a record, had or not');
  assert.equal(asksDiscogs('bandcamp'), false, "a Bandcamp album's page: no record, nothing kept");
  assert.equal(asksDiscogs('jellyfin'), false, "another server's album: Cratarr keeps nothing of it");
  const about = src('AlbumAbout.svelte');
  assert.doesNotMatch(about, /discogs = null;\s*if \(more\) return;/, "a record not had is no longer left out");
  assert.match(about, /if \(!asksDiscogs\(s\)\) return;/);
  assert.match(about, /void again;/, 'asked again as the page reads the record again');
  const page = src('PlaylistView.svelte');
  assert.equal((page.match(/<AlbumAbout [^>]*again=\{saved\}/g) ?? []).length, 2, "both of the record page's Abouts");
});
