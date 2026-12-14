// LOG.2's page half (SCENARIOS-LOG.md LOG.2, "An error the page makes itself reaches the server's log"): words a page shows with no
// server answer behind them ("Cratarr can't be reached" while the server restarts, a rule in index.wasm failing, an exception)
// pass through one function, which sends each once, as soon as the server can be reached: `POST /api/log/page {words, where, at}`.
// Never a loop when the route itself fails, never a path in `where` (a page name and a component, no more), never an outside
// request. The server's own words are its line already (LOG.1, LOG.3), so they are not sent again. Red first: the page sent nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import '../harness/pageGlobals.ts';

const { ApiError, UNREACHED, getAlbumCovers } = await import('../../src/lib/api.ts');
const { toast } = await import('../../src/lib/toast.svelte.ts');
const { reached, unreached } = await import('../../src/lib/reach.svelte.ts');
const source = (f: string) => readFileSync(new URL(`../../src/${f}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
type Sent = { words: string; where: string; at: number };

/** The server stood in for: what the page sends to the log (answered `logged`), and the routes a test names. */
function server(routes: Record<string, () => Response> = {}, logged: () => Response = () => new Response(null, { status: 204 })) {
  const sent: Sent[] = [];
  const asked: string[] = [];
  (globalThis as { fetch: unknown }).fetch = async (path: string, init?: { method?: string; body?: string }) => {
    const key = `${init?.method ?? 'GET'} ${path}`;
    asked.push(key);
    if (key === 'POST /api/log/page') {
      sent.push(JSON.parse(init!.body!));
      return logged();
    }
    const r = routes[key];
    if (r) return r();
    throw new Error(`nothing stood in for ${key}`);
  };
  return { sent, asked };
}
const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
};

test("Cratarr can't be reached while the server restarts: said once, as soon as it is reached again", async () => {
  const { sent, asked } = server();
  unreached();
  toast.fail(new ApiError(UNREACHED), 'Could not play');
  toast.fail(new ApiError(UNREACHED), 'Could not play');
  await settle();
  assert.deepEqual(sent, [], 'nothing is sent while the server is out of reach');
  reached();
  await settle();
  assert.equal(sent.length, 1, `once: ${JSON.stringify(sent)}`);
  assert.equal(sent[0].words, UNREACHED);
  assert.equal(sent[0].where, 'home · Toast');
  assert.equal(typeof sent[0].at, 'number');
  assert.ok(asked.every((a) => a.startsWith('POST /api/log/page')), `no other request: ${asked}`);
  toast.dismiss();
});

test("a page's own words go; the server's own words are its line already and are not sent again", async () => {
  const { sent } = server({
    'GET /api/albums/cratarr/al-1/covers': () => json(409, { error: "That image is not one of the album's covers to choose from" }),
    'GET /api/albums/cratarr/al-2/covers': () => new Response(null, { status: 500 }),
  });
  reached();
  for (const album of ['al-1', 'al-2']) {
    await getAlbumCovers('cratarr', album).catch((e) => toast.fail(e, 'Could not find covers'));
  }
  await settle();
  assert.deepEqual(
    sent.map((s) => s.words),
    ['Could not find covers'],
    "the 409's words are the server's own (LOG.1 logged them); the bare 500's are the page's",
  );
  toast.dismiss();
});

test("the route itself failing is never reported, and nothing loops", async () => {
  const { sent } = server({}, () => json(500, { error: 'the log is full' }));
  reached();
  toast.show({ text: 'index.wasm: 500', tone: 'error' });
  await settle();
  assert.equal(sent.length, 1, 'tried once');
  assert.equal(toast.current?.text, 'index.wasm: 500', 'no toast of its own');
  reached();
  await settle();
  assert.equal(sent.length, 1, 'not again: a refusal is not tried again');
  toast.show({ text: 'Done', tone: 'done' });
  await settle();
  assert.equal(sent.length, 1, 'only errors');
  toast.dismiss();
});

test("the one function: every error a page shows passes through it (the toast's, a Notice's), and Diagnostics names the page's area", async () => {
  // Every error toast but one a player logged already (`logged`, RD1.4's no_rules: never logged twice).
  assert.match(source('lib/toast.svelte.ts'), /if \(t\.tone === 'error' && !t\.logged\) shown\(t\.text, 'Toast'\);/);
  assert.match(source('lib/Notice.svelte'), /\$effect\(\(\) => \{\n    if \(shows === 'notice' && tone === 'error'\) shown\(text, 'Notice'\);\n  \}\);/);
  assert.match(source('lib/settings/DiagnosticsPart.svelte'), /\n    page: 'Page',\n/);
});

test("where: a page name and a component, no more; the server's words, once heard, are not the page's (the rule's table)", async () => {
  const { partOf, queued, heard } = await import('../../src/lib/pageErrors.ts');
  const rows: [string, string][] = [
    ['home · Toast', 'home · Toast'],
    ['library · Notice', 'library · Notice'],
    ['settings · /media/Music/Air/01.flac · Notice', 'settings · Notice'],
    ['find · https://example.org/x?key=1', 'find'],
    ['C:\\Users\\x · Toast', 'Toast'],
    [`${'x'.repeat(150)}`, 'x'.repeat(100)],
  ];
  for (const [given, want] of rows) assert.equal(partOf(given), want, given);
  const e = (words: string, where = 'home · Toast') => ({ words, where, at: 1 });
  assert.deepEqual(queued([], [], e('Cannot reach the Cratarr server')), [e('Cannot reach the Cratarr server')]);
  assert.deepEqual(queued([e('a')], [], e('a')), [e('a')], 'the same words from the same part, waiting: once');
  assert.deepEqual(queued([e('a')], [], e('a', 'library · Notice')), [e('a'), e('a', 'library · Notice')]);
  assert.deepEqual(queued([], ['No such composer.'], e('No such composer.')), [], "the server's own words");
  assert.deepEqual(queued([], [], e('  ')), [], 'no words, nothing shown');
  let said: string[] = [];
  for (let n = 0; n < 60; n++) said = heard(said, `w${n}`);
  assert.equal(said.length, 50, 'the last fifty kept');
  assert.deepEqual(heard(['a', 'b'], 'a'), ['b', 'a'], 'heard again: the newest');
});
