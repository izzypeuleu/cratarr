// UPG.6 (SCENARIOS-DC3.md UPG.6, "Device-kept items"): after the upgrade the server answers each artist kept by name with the id it
// resolves to, and the device rewrites its item by id (the app, Kotlin); the page then asks and sets an artist's Sync to this
// device by the artist's id where it knows it (UPG-REPORT: kept.svelte.ts `isKept`, "the artist page asks by the artist's id once
// the app re-keys"). One the page knows only by name stays by name. Red first: the artist's menu asked by its name.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { keptKey } = await import('../src/lib/keptKeys.ts').catch(() => ({ keptKey: undefined as unknown }));

test("UPG.6: an artist is kept on this device by its id where the page knows it, else by its name", async () => {
  const { keptArtist } = (await import('../src/lib/keptKeys.ts').catch(() => ({}))) as { keptArtist?: (name: string, id?: string | null) => string };
  assert.equal(typeof keptArtist, 'function', 'keptKeys.keptArtist');
  assert.equal(keptArtist!('Jimi Hendrix', 'ar-201'), 'ar-201');
  assert.equal(keptArtist!('Low Tide Choir', null), 'Low Tide Choir', 'none known: by its name, kept, syncing nothing');
  assert.equal((keptKey as (k: string, s: string, i: string) => string)('artist', 'cratarr', 'ar-201'), 'artist:cratarr/ar-201', "the app's key");
  const menu = readFileSync(new URL('../src/lib/ArtistMenu.svelte', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  assert.ok(menu.includes("{@const on = isKept('artist', source, keptArtist(name, id))}"), 'asked by id');
  assert.ok(menu.includes("onclick={() => setKept('artist', source, keptArtist(name, id), !on, name)}"), 'set by id, named by its name');
});
