// A module of Svelte's runes compiled for a test, run as a browser runs it (SCENARIOS-0181): npm test runs on Node, where `svelte` is
// its server build (no effect ever runs) and the tests' loader compiles no runes. Here the module's `$state`, `$derived` and
// `$effect` are Svelte's own, its effects run by `flushSync`. Its imports of other runes modules (`./x.svelte`) are compiled the same
// way; its type-only imports are stripped; any other import is loaded as it is.
import { compileModule } from 'svelte/compiler';
import { stripTypeScriptTypes } from 'node:module';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const client = import.meta.resolve('svelte/internal/client');
/** Svelte's entry as a browser loads it, over the same runtime as the compiled modules'. */
const entry = client.replace(/internal\/client\/index\.js$/, 'index-client.js');

/** Runs the effects due now, as Svelte does after a change. */
export const { flushSync } = (await import(entry)) as { flushSync: () => void };

const dir = mkdtempSync(join(tmpdir(), 'cratarr-runes-'));
const made = new Map<string, string>();

/** The compiled module's address for the source at `path`, compiled once. */
function compiled(path: URL): string {
  const known = made.get(path.href);
  if (known) return known;
  // Its address taken first, so a cycle of runes modules (one importing another that imports it) compiles each once.
  const file = join(dir, `${made.size}.mjs`);
  const url = pathToFileURL(file).href;
  made.set(path.href, url);
  const js = stripTypeScriptTypes(readFileSync(path, 'utf8'), { mode: 'strip' });
  const code = compileModule(js, { generate: 'client', filename: fileURLToPath(path).replace(/\.ts$/, '.js') })
    .js.code.replace(/(from |import )'([^']+)'/g, (_, kw: string, spec: string) => {
      if (spec === 'svelte') return `${kw}${JSON.stringify(entry)}`;
      if (spec.startsWith('svelte/')) return `${kw}${JSON.stringify(import.meta.resolve(spec))}`;
      if (!spec.startsWith('.')) return `${kw}'${spec}'`;
      // A module named without its extension (`./api`) is its `.ts`, as Vite and the tests' loader find it.
      const bare = /\.svelte$/.test(spec) ? `${spec}.ts` : /\.[cm]?[jt]s$/.test(spec) || existsSync(new URL(spec, path)) ? spec : `${spec}.ts`;
      const target = new URL(bare, path);
      return `${kw}${JSON.stringify(/\.svelte\.ts$/.test(target.pathname) ? compiled(target) : target.href)}`;
    });
  writeFileSync(file, code);
  return url;
}

/** The runes module at `path` (a `.svelte.ts`), compiled for the client and loaded. */
export async function runes<T>(path: URL): Promise<T> {
  return (await import(compiled(path))) as T;
}
