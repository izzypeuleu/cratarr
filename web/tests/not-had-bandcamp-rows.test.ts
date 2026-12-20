// Rows play Bandcamp (0.19.9; the owner's report: "When Discogs is the tracklist provider, the tracklist cannot be used to queue
// the Bandcamp tracks, even though Bandcamp has these tracks"). On a record not had, a row its Bandcamp page has comes with the
// preview's track id and `source: "bandcamp"`; it plays through Bandcamp wherever a row plays (a tap, Play from here, Play next,
// the ticked ones), never added to a playlist (as the preview's Play), and the rows the page lacks stay missing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { rowTracks } = await import('../src/lib/rowTracks.ts');

const row = (over: Record<string, unknown>) => ({ entry: 'e', file: 'f', name: 'Slow Water', artist: 'Rowan Fell', album: 'Quiet Lanes', duration_secs: 200, ...over });

test("a row's own source plays it, Bandcamp's never addable; the others play through the view's", () => {
  const [bc, own] = rowTracks([row({ id: 'bc.abc.1', source: 'bandcamp', missing: false }), row({ id: 'tr-1', album_id: 'al-9' })] as never, 'cratarr', 'al-42');
  assert.equal(bc.source, 'bandcamp');
  assert.equal(bc.id, 'bc.abc.1');
  assert.equal(bc.addable, false, 'never added to a playlist');
  assert.equal(bc.album_id, null, "not the record's own id: Bandcamp's covers are its page's");
  assert.equal(own.source, 'cratarr');
  assert.equal(own.album_id, 'al-42', "an album's tracks carry its id");
  assert.equal('addable' in own, false);
  const [viewBc] = rowTracks([row({ id: 'bc.abc.2' })] as never, 'bandcamp', 'bc.abc.0');
  assert.equal(viewBc.addable, false, "the Bandcamp album view's rows as before");
});

test("the view plays its rows through rowTracks, a record not had from the rows it shows, a tap by the row's own source", () => {
  const view = readFileSync(new URL('../src/lib/PlaylistView.svelte', import.meta.url), 'utf8');
  assert.match(view, /const tracksOf = \(list: PlaylistRow\[\], src = source\): LocalTrack\[\] => rowTracks\(list, src, album\?\.id \?\? null\);/);
  assert.match(view, /if \(offServer \|\| notHad\) return await playPlaylistFrom\(name, src, tracksOf\(ok, src\), ok\.indexOf\(r\)\);/);
  assert.match(view, /const t = tracksOf\(\[r\], src\)\[0\];\n\s*try \{\n\s*await port\(\)\.playTracks\(\[t\], 'now', name, t\.source\);/);
});
