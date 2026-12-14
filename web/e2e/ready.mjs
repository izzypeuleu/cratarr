// Whether the page reaches Cratarr through its proxy, as the browser tests will (scripts/browser-e2e.sh, before they run): the
// page's own address asked for /api/me with no session, answered by Cratarr asking for its sign-in (a 401 with its realm, as
// lib/reach's asksSignIn reads it). Anything else, a proxy's 502 when it cannot reach the server among them, is the page out of
// reach, which every test signing in would meet as a timeout far from the cause (2026-12-11: 95 of them, one cause).
//
//   node e2e/ready.mjs <page> [seconds]   exits 0 once ready; else 1, with one line saying what it last heard

/** What the page last answered, while not ready: null once Cratarr asks for its sign-in through it. */
export async function notReady(page, { seconds = 30, every = 500 } = {}) {
  const until = Date.now() + seconds * 1000;
  for (;;) {
    const why = await heard(page);
    if (!why || Date.now() >= until) return why;
    await new Promise((r) => setTimeout(r, every));
  }
}

/** One ask of the page: null where Cratarr asks for its sign-in; else what it answered, or why nothing came. */
async function heard(page) {
  try {
    const res = await fetch(`${page}/api/me`, { redirect: 'manual', signal: AbortSignal.timeout(3000) });
    await res.body?.cancel();
    const realm = res.headers.get('www-authenticate') ?? '';
    // As lib/reach's asksSignIn reads Cratarr's answer.
    if (res.status === 401 && /^Cookie\b.*realm="Cratarr"/i.test(realm)) return null;
    return `GET /api/me answered ${res.status}${realm ? ` (${realm})` : ' with no sign-in asked'}`;
  } catch (e) {
    return `GET /api/me: ${e?.cause?.code ?? e?.message ?? e}`;
  }
}

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith('ready.mjs')) {
  const [page, seconds] = process.argv.slice(2);
  if (page) {
    const why = await notReady(page, { seconds: Number(seconds) || 30 });
    if (why) {
      console.log(`the page cannot reach Cratarr through its proxy: ${why}`);
      process.exit(1);
    }
  }
}
