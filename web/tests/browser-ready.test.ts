// 0.19.4 (the owner, 2026-12-11): before the browser tests run, the page must reach Cratarr through its proxy, asked as the
// tests will meet it: /api/me with no session, answered by Cratarr's sign-in (a 401 with its realm). A proxy that cannot reach
// the server (its 502), a refused connection, or an answer that is no sign-in is not ready, and said in one line.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';

const { notReady } = await import('../e2e/ready.mjs');

const REALM = 'Cookie realm="Cratarr", form-action="/signin", cookie-name="__Host-cratarr-session"';

/** A stand-in page answering /api/me with `status` (and Cratarr's realm where `realm`); its address. */
async function page(status: number, realm = false): Promise<{ at: string; server: Server }> {
  const server = createServer((req, res) => {
    const headers: Record<string, string> = { 'content-type': 'application/json' };
    if (realm) headers['www-authenticate'] = REALM;
    res.writeHead(req.url === '/api/me' ? status : 404, headers).end('{}');
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  return { at: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, server };
}

const quick = { seconds: 1, every: 100 };

test('Cratarr asking for its sign-in through the page: ready', async () => {
  const p = await page(401, true);
  try {
    assert.equal(await notReady(p.at, quick), null);
  } finally {
    p.server.close();
  }
});

test("a proxy that cannot reach the server (its 502): not ready, and said", async () => {
  const p = await page(502);
  try {
    assert.match(String(await notReady(p.at, quick)), /502/);
  } finally {
    p.server.close();
  }
});

test('a 401 without Cratarr\'s realm, or a 200: not Cratarr asking for its sign-in', async () => {
  for (const [status, realm] of [[401, false], [200, false], [200, true]] as const) {
    const p = await page(status, realm);
    try {
      assert.match(String(await notReady(p.at, quick)), new RegExp(String(status)), `${status}, realm ${realm}`);
    } finally {
      p.server.close();
    }
  }
});

test('nothing listening at the page: not ready, and said', async () => {
  const p = await page(401, true);
  p.server.close();
  await new Promise((r) => p.server.once('close', r));
  const why = await notReady(p.at, quick);
  assert.ok(why && why.length > 0, 'a reason');
});

test('a page that comes up within the time: ready', async () => {
  const p = await page(502);
  const later = setTimeout(() => p.server.removeAllListeners('request').on('request', (_q, res) => res.writeHead(401, { 'www-authenticate': REALM }).end()), 300);
  try {
    assert.equal(await notReady(p.at, { seconds: 3, every: 100 }), null);
  } finally {
    clearTimeout(later);
    p.server.close();
  }
});
