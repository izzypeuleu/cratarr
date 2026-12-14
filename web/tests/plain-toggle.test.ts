// SCENARIOS-PLAIN (the owner, 2026-10-27, brought back 2026-12-05): switching devices bypasses every play effect. Where the
// page pauses what plays as it takes up another player (Where it plays › Don't take over), the toggle is a plain one: at once,
// here and on the player it drives. An ordinary pause or play (the button, a key, the media session, the sleep timer, a
// preview) never is.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative, sep } from 'node:path';

const SRC = fileURLToPath(new URL('../src/', import.meta.url));
const read = (f: string) => readFileSync(join(SRC, f), 'utf8').replace(/\r\n/g, '\n');
const files = (dir: string): string[] =>
  readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return n === 'generated' ? [] : files(p);
    return /\.(ts|svelte)$/.test(n) ? [p] : [];
  });

test("joining another player pauses what plays here plainly", () => {
  const port = read('lib/player/port.svelte.ts');
  const join = port.slice(port.indexOf('pauseToJoin() {'), port.indexOf('},', port.indexOf('pauseToJoin() {')));
  assert.ok(join.length > 0, 'the page port has its pauseToJoin');
  assert.match(join, /togglePlay\(true\)/);
  // The one way to it: Don't take over (lib/output's joinTo).
  assert.match(read('lib/output.svelte.ts'), /export async function joinTo[\s\S]*?await port\(\)\.pauseToJoin\(\);/);
});

// The page's own player taking a plain toggle sent to it (`plainToggle(m)`, P3) receives one; it sends none.
test('no other page path toggles plainly', () => {
  const calls: string[] = [];
  for (const f of files(SRC)) {
    const s = readFileSync(f, 'utf8');
    for (const m of s.matchAll(/\btogglePlay\(([^)]*)\)/g)) if (m[1].trim() && !/plain = false|plainToggle\(m\b/.test(m[1])) calls.push(`${relative(SRC, f).split(sep).join('/')}: ${m[0]}`);
  }
  assert.deepEqual(calls, ['lib/player/port.svelte.ts: togglePlay(true)']);
});

// A page that is the player driven (Play On's browser player): a plain toggle there plays or pauses at once, as the app's
// player does (PlayerCommands.kt, Play On's toggle); an ordinary one keeps its ramp (SCENARIOS-PLAIN P3).
test('a plain toggle is told from an ordinary one', async () => {
  const c = await import('../src/lib/player/commands.ts');
  const plainToggle = (c as Record<string, unknown>).plainToggle as ((m: Record<string, unknown>) => boolean) | undefined;
  assert.equal(typeof plainToggle, 'function', 'lib/player/commands reads `plain` from a command');
  assert.equal(plainToggle!({ command: 'toggle', plain: true }), true);
  assert.equal(plainToggle!({ command: 'toggle' }), false);
  assert.equal(plainToggle!({ command: 'toggle', plain: 'true' }), false);
  assert.equal(plainToggle!({ command: 'pause', plain: true }), false);
});

test("the page's own player plays a plain toggle at once", () => {
  const p = read('lib/localPlayer.svelte.ts');
  const at = p.indexOf('export function playOnCommand(');
  const toggle = p.slice(p.indexOf("case 'toggle':", at), p.indexOf("case 'stop':", at));
  assert.ok(at > 0 && toggle.length > 0, "playOnCommand has its toggle");
  assert.match(toggle, /togglePlay\(plainToggle\(m\)\)/);
});

// T1: the server's Toggle carries `plain` (SCENARIOS-PLAIN P1), so the page sends the generated PlayerCommand itself; no
// hand-written stand-in for its toggle is left.
test('the page sends the generated PlayerCommand, its toggle with plain', () => {
  const gen = read('lib/generated/PlayerCommand.ts');
  assert.match(gen, /\{ "command": "toggle", plain\?: boolean, \}/, 'the generated toggle says plain');
  const c = read('lib/player/commands.ts');
  assert.doesNotMatch(c, /\b(?:SentCommand|ToggleCommand)\b/, 'no stand-in for the toggle in lib/player/commands');
  assert.match(c, /export function commandOf\(op: string, args: Args = \{\}\): PlayerCommand \| null/);
  const api = read('lib/api.ts');
  assert.doesNotMatch(api, /\bSentCommand\b/);
  assert.match(api, /export const playerCommand = \(name: string, command: PlayerCommand\) =>/);
});
