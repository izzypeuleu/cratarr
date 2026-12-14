// The complexity ratchet (0.19, decision 0114): every function's cognitive complexity, as the three tools score it (the
// server's by Clippy, the page's by ESLint's sonarjs, Android's by detekt; the Dockerfile's complexity-report stage and
// `pnpm complexity` write their reports), read against complexity.txt. A function over the limit that the list does not
// name fails, as does a listed one scoring higher than its line; a listed one scoring lower or no longer over fails too,
// until the list is shrunk to it, so the list only shrinks and never keeps room to grow back into.
//
//   node scripts/gate/complexity.mjs check|start|shrink <reports folder> [list, complexity.txt]
//
// check: the answer above. start: writes the list from the reports, once, while it names nothing (its starting list is the
// tools', never typed). shrink: writes the list's lines at their scores now, dropping those no longer over; it refuses while
// anything is new or worse. Run from the repository's root: a function is its codebase, its file from the root, its name
// (the tool's own word for it; `name#2` for a file's second of that name, in line order) and its score.

import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, relative } from 'node:path';

const LIMIT = 15;
const [mode, reports, list = 'complexity.txt'] = process.argv.slice(2);
if (!['check', 'start', 'shrink'].includes(mode) || !reports) {
  console.error('check|start|shrink <reports folder> [list]');
  process.exit(2);
}

const failures = [];
const read = (name) => readFileSync(join(reports, name), 'utf8');
const status = (name) => (existsSync(join(reports, name)) ? read(name).trim() : 'missing');
const slash = (path) => path.replaceAll('\\', '/');

// The server's: Clippy's JSON lines, cognitive_complexity's alone; the span is the function's name. The status is cargo's:
// anything but 0 is a failed type check, its errors shown.
function server() {
  const found = [];
  for (const line of read('server.json').split('\n')) {
    if (!line.startsWith('{')) continue;
    const { reason, message } = JSON.parse(line);
    if (reason !== 'compiler-message') continue;
    if (message.level === 'error') failures.push(message.rendered.trimEnd());
    if (message.code?.code !== 'clippy::cognitive_complexity') continue;
    const span = message.spans.find((s) => s.is_primary) ?? message.spans[0];
    // A vendored dependency's own code (vendor/*/VENDORED.md) is not the server's to score: Clippy lints path
    // dependencies too.
    if (/(^|\/)vendor\//.test(slash(span.file_name))) continue;
    const text = span.text[0];
    const name = text ? text.text.slice(text.highlight_start - 1, text.highlight_end - 1) : `line ${span.line_start}`;
    const score = Number(/\((\d+)\/\d+\)/.exec(message.message)?.[1]);
    found.push({ codebase: 'server', file: `server/${slash(span.file_name)}`, line: span.line_start, name, score });
  }
  if (status('server-status') !== '0') failures.push(`the server's type check: cargo clippy's status ${status('server-status')}`);
  return found;
}

// The page's: ESLint's JSON, sonarjs/cognitive-complexity's alone; the function's name is the source the finding marks.
function page() {
  const found = [];
  for (const file of JSON.parse(read('page.json'))) {
    const path = slash(relative(process.cwd(), file.filePath));
    const lines = readFileSync(file.filePath, 'utf8').split('\n');
    for (const m of file.messages) {
      if (m.fatal) failures.push(`${path}:${m.line}: ${m.message}`);
      if (m.ruleId !== 'sonarjs/cognitive-complexity') continue;
      const text = lines[m.line - 1] ?? '';
      const name = m.endLine === m.line ? text.slice(m.column - 1, m.endColumn - 1).trim() : text.trim();
      const score = Number(/from (\d+)/.exec(m.message)?.[1]);
      found.push({ codebase: 'page', file: path, line: m.line, name, score });
    }
  }
  return found;
}

// Android's: detekt's SARIF, CognitiveComplexMethod's alone; the function's name is in its message. Exit 2 is detekt's
// "findings over the limit", an answer; anything else but 0 is its failure.
function android() {
  const found = [];
  for (const run of JSON.parse(read('android.sarif')).runs) {
    for (const r of run.results ?? []) {
      if (!r.ruleId?.endsWith('CognitiveComplexMethod')) continue;
      const at = r.locations[0].physicalLocation;
      const uri = slash(decodeURIComponent(at.artifactLocation.uri));
      const file = uri.slice(uri.indexOf('android/'));
      const name = /function (\S+)/.exec(r.message.text)?.[1] ?? `line ${at.region.startLine}`;
      const score = Number(/complexity:? \(?(\d+)/i.exec(r.message.text)?.[1]);
      found.push({ codebase: 'android', file, line: at.region.startLine, name, score });
    }
  }
  if (!['0', '2'].includes(status('android-status'))) failures.push(`detekt's status ${status('android-status')}`);
  return found;
}

// One line a function: a tool scoring a file twice (Clippy's library and its tests) keeps one, the second of a name in a
// file is `name#2`.
function functions(found) {
  const once = new Map();
  for (const f of found) {
    if (!Number.isFinite(f.score)) throw new Error(`no score read for ${f.file}:${f.line} ${f.name}`);
    const at = `${f.codebase}\t${f.file}\t${f.line}\t${f.name}`;
    if ((once.get(at)?.score ?? -1) < f.score) once.set(at, f);
  }
  const seen = new Map();
  const named = new Map();
  for (const f of [...once.values()].sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line)) {
    const base = `${f.codebase}\t${f.file}\t${f.name}`;
    const n = (seen.get(base) ?? 0) + 1;
    seen.set(base, n);
    named.set(n === 1 ? base : `${base}#${n}`, f.score);
  }
  return named;
}

const now = functions([...server(), ...page(), ...android()].filter((f) => f.score > LIMIT));
const text = readFileSync(list, 'utf8').replaceAll('\r', '');
const header = text.split('\n').filter((l) => l.startsWith('#'));
const listed = new Map(
  text.split('\n').filter((l) => l.trim() && !l.startsWith('#')).map((l) => {
    const at = l.lastIndexOf('\t');
    return [l.slice(0, at), Number(l.slice(at + 1))];
  }),
);
const write = (entries) =>
  writeFileSync(list, [...header, ...[...entries].sort(([a], [b]) => a.localeCompare(b)).map(([k, s]) => `${k}\t${s}`)].join('\n') + '\n');

const grown = [];
for (const [key, score] of now) {
  if (!listed.has(key)) grown.push(`new over ${LIMIT}: ${key.replaceAll('\t', ' ')} scores ${score}`);
  else if (score > listed.get(key)) grown.push(`worse: ${key.replaceAll('\t', ' ')} scores ${score}, listed at ${listed.get(key)}`);
}
const fallen = [...listed].filter(([key, score]) => (now.get(key) ?? 0) < score);

if (failures.length) {
  console.error(failures.join('\n'));
  process.exit(1);
}
if (mode === 'start') {
  if (listed.size) {
    console.error(`${list} names ${listed.size} functions already: start writes a list only while it is empty`);
    process.exit(1);
  }
  write(now);
  console.log(`${list}: ${now.size} functions over ${LIMIT}, as the tools score them`);
  process.exit(0);
}
if (grown.length) {
  console.error(grown.join('\n'));
  process.exit(1);
}
if (mode === 'shrink') {
  write([...listed].filter(([key]) => now.has(key)).map(([key]) => [key, now.get(key)]));
  console.log(`${list}: ${fallen.length} lines lowered or gone, ${now.size} functions over ${LIMIT}`);
  process.exit(0);
}
if (fallen.length) {
  for (const [key, score] of fallen) console.error(`better: ${key.replaceAll('\t', ' ')} scores ${now.get(key) ?? `${LIMIT} or less`}, listed at ${score}`);
  console.error(`the list only shrinks: \`scripts/gate.sh ratchet shrink\` writes it`);
  process.exit(1);
}
console.log(`complexity: ${now.size} functions over ${LIMIT}, none new, none worse`);
