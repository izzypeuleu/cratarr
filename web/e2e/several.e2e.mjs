// SCENARIOS-SR SR1 and SR3 in a real browser (e2e/standin.mjs; the stand-in has no records, so the Library's list and the
// server's answer for them are stubbed): three ticked records, the selection's ⋮ offers the move into Music for the two that may
// go there, by the server's answer (`POST /api/records/several`, asked once with the three ids); the menu closed without an
// action, the three stay ticked. Red first: the menu offers no move (the list's sources carry no `deletable`), and closing it
// ends the selection.
import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { device, PAGE, signIn } from './browser.mjs';

const lib = (id, name, kind) => ({ id, name, kind, fetcher: kind === 'incoming' ? 'lidarr' : null, owner: null, mine: false, colour: null, quality: null, seen: true });
const INFO = [lib('/music/MUSIC', 'Music', 'main'), lib('/music/MORE', 'More', 'main'), lib('/music/IN', 'Incoming', 'incoming')];
const album = (id, title, library) => ({
  id, title, artist: 'Glass Harbour', year: 2020, added: 1, path: null, tracks: 3, format: 'FLAC', bitrate_kbps: 900, tags: [], library,
  copies: [{ library, format: 'FLAC', kbps: 900, bits: 16, rate: 44100, deletable: true, keepable: true, keep_to: null, lacks: [], plays: true, added: 1, size: 1, tracks: 3, job: null }],
});
const ALBUMS = [album('al-1', 'Night Ferry', '/music/MORE'), album('al-2', 'Signal', '/music/IN'), album('al-3', 'Two Rooms', '/music/MUSIC')];
const act = (name, id, fields, section = 'library') => ({ name, title: name, icon: 'move', group: 'library', section, method: 'POST', href: `/api/albums/cratarr/${id}/${name.startsWith('delete') ? 'delete' : 'move'}`, fields, away: false });
const ACTIONS = {
  'al-1': [act('move_to', 'al-1', { from: '/music/MORE', to: '/music/MUSIC' }), act('delete', 'al-1', { from: '/music/MORE' })],
  'al-2': [act('add_to', 'al-2', { from: '/music/IN', to: '/music/MUSIC' }, 'arrival'), act('delete_arrival', 'al-2', { from: '/music/IN' }, 'arrival')],
  'al-3': [act('delete', 'al-3', { from: '/music/MUSIC' })],
};

let d;
before(async () => (d = await device()));
after(() => d.browser.close());

test('three ticked records: their menu offers the move into Music by the server; closed, the three stay ticked', async () => {
  const context = await d.browser.newContext({ serviceWorkers: 'block' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  const asked = [];
  await page.route('**/api/albums*', (r) =>
    r.fulfill({ json: { whose: 'ann', trash_days: 14, music: null, sources: [{ id: 'cratarr', label: 'Cratarr', supported: true, albums: ALBUMS, error: null, as_of: 1, libraries: INFO.map((l) => l.id), library_info: INFO }] } }),
  );
  // A server that reads several records' tracks in one ask (`batches`), as Cratarr's own does.
  await page.route('**/api/capabilities', (r) => r.fulfill({ json: { capabilities: ['changes', 'batches'], version: '0.18.11' } }));
  // Their tracks, which the selection's menu holds (one ask for them all).
  await page.route('**/api/albums/tracks', (r) =>
    r.fulfill({ json: { tracks: ALBUMS.map((a) => ({ source: 'cratarr', id: `tr-${a.id}`, name: 'Track 1', artist: a.artist, album: a.title, album_id: a.id, duration_secs: 60 })) } }),
  );
  await page.route('**/api/records/several', (r) => {
    const { ids } = r.request().postDataJSON();
    asked.push(ids);
    return r.fulfill({ json: { records: ids.map((id) => ({ id, title: ALBUMS.find((a) => a.id === id)?.title ?? id, actions: ACTIONS[id] ?? [] })) } });
  });
  await signIn(page, 'ann');
  // The Library itself, loaded on its own address (a hash change alone keeps the page it signed in on).
  await page.goto(`${PAGE}/#/library`);
  await page.reload();
  await page.getByRole('button', { name: 'Start multi-select' }).click();
  for (const a of ALBUMS) await page.getByRole('checkbox', { name: `Select ${a.title}` }).first().click();
  await page.getByRole('button', { name: 'Menu of the ticked albums' }).click();
  const menu = page.getByRole('dialog').last();
  await menu.waitFor();
  // Its moves come when the server answers.
  await menu.getByText('Move to Music').waitFor({ timeout: 15_000 }).catch(() => {});
  assert.equal(await menu.getByText('Move to Music').count(), 1, `the move into Music offered: ${await menu.innerText()}`);
  assert.deepEqual(asked.map((ids) => [...ids].sort()), [['al-1', 'al-2', 'al-3']], 'asked once, with the three');

  // Closed without an action: the three stay ticked.
  await page.keyboard.press('Escape');
  await menu.waitFor({ state: 'detached' });
  for (const a of ALBUMS) assert.equal(await page.getByRole('checkbox', { name: `Select ${a.title}` }).first().getAttribute('aria-checked'), 'true', `${a.title} still ticked`);
  assert.deepEqual(errors, [], 'the page threw nothing');
  await context.close();
});
