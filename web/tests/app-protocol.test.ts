// Drift gate: the page (web/src) and protocol/app.json must agree.
// Follows scripts/generated-types.sh --check and ProtocolContractTest.kt:
// one test per rule, each failing with a readable list of offending names.
//
//   1. every type the page sends (literal, ternary, or computed via a
//      one-hop wrapper like tellApp(type)) is listed with senders.page
//   2. every type the page handles via onApp(...) (plus the six types
//      special-cased inside port.onmessage) is listed with handlers.page
//   3. every senders.page entry is actually still sent by the page
//   4. every handlers.page entry is actually still handled by the page
//   5. every type name (and ops key) is lowercase-with-hyphens
//   6. comment stripping really removes commented-out sends
// Both directions are checked on purpose: the first review round shipped
// senders.page:false for download-remove / index-look / index-again because
// the page sends them through a ternary and a variable, and a gate that only
// checked page-sends ⊆ spec never noticed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const spec = JSON.parse(readFileSync(join(repo, 'protocol', 'app.json'), 'utf8'));

// Types handled directly in app.svelte.ts's port.onmessage instead of onApp.
const specialHandlers = ['app', 'downloads', 'network-test', 'ramp', 'snippet', 'target'];

function stripComments(text) {
	// Block comments, then line comments. The lookbehind on `:` keeps https:// URLs
	// intact (the `//` in a URL is preceded by `:`); a line-leading or
	// whitespace-preceded `//` has no word boundary before it, so the old
	// `\b\/\/` form silently kept commented-out code — do NOT reintroduce it.
	return text
		.replace(/\/\*[\s\S]*?\*\//g, '')
		.replace(/(?<!:)\/\/[^\n]*/g, '');
}

// Balanced-argument slice of `name(...)` at position i of the text.
function callArg(text, start) {
	let depth = 1;
	let i = start;
	while (depth && i < text.length) {
		const c = text[i++];
		if (c === '(') depth++;
		if (c === ')') depth--;
	}
	return text.slice(start, i - 1);
}

function collect(pageSrc) {
	const sent = new Set();
	const handled = new Set();
	const files = [];
	const sources = new Map(); // rel -> comment-stripped text

	function walk(dir) {
		for (const entry of readdirSync(dir, { withFileTypes: true })) {
			const full = join(dir, entry.name);
			if (entry.isDirectory()) {
				walk(full);
				continue;
			}
			if (!/\.(svelte|ts|js)$/.test(entry.name)) continue;
			const rel = full.slice(repo.length + 1);
			const text = stripComments(readFileSync(full, 'utf8'));
			sources.set(rel, text);
			files.push(rel);
		}
	}
	walk(pageSrc);

	// Pass 1: literal types — every `type: 'name'` inside a toApp({...}) call.
	// Matching the whole balanced argument (not the object) is what makes both
	// arms of a ternary count: toApp(ids === 'all' ? { type: 'download-remove',
	// all: true } : { type: 'download-remove', ids }).
	// Wrappers that send a computed type — toApp({ type, ... }) or
	// toApp({ type: someVar }) — are resolved in pass 2 through the function
	// that owns the call, one hop: tellApp(type) called as tellApp('index-look').
	const wrappers = new Map(); // wrapper fn name -> set of param names it forwards
	for (const rel of files) {
		const text = sources.get(rel);
		for (const m of text.matchAll(/toApp\s*\(/g)) {
			const arg = callArg(text, m.index + m[0].length);
			for (const t of arg.matchAll(/type\s*:\s*['"]([\w-]+)['"]/g)) sent.add(t[1]);
			// computed: shorthand `{ type, ... }` or `{ type: ident ,}` — record
			// the enclosing function so its call sites can resolve the type.
			const computed = arg.match(/\{\s*type\s*[,}]/) || arg.match(/type\s*:\s*([A-Za-z_$][\w$]*)\s*[,}](?!\s*['"])/);
			if (computed) {
				const ident = computed[1] ?? 'type';
				const before = text.slice(0, m.index);
				const fnDecl = [...before.matchAll(/(?:function\s+(\w+)\s*\(([^)]*)\)|(?:const|let)\s+(\w+)\s*=\s*(?:async\s*)?\(([^)]*)\)\s*(?::[^=]*)?=>)/g)].pop();
				if (fnDecl) {
					const name = fnDecl[1] ?? fnDecl[3];
					const params = fnDecl[2] ?? fnDecl[4];
					if (params.split(',').some((p) => p.trim().split(/[:\s)]/)[0] === ident)) {
						if (!wrappers.has(name)) wrappers.set(name, new Set());
					}
				} else {
					console.warn(`note: ${rel} sends via a computed toApp type whose wrapper could not be resolved`);
				}
			}
		}
	}

	// Pass 2: resolve wrapper call sites — NAME('literal') adds that literal.
	for (const [name] of wrappers) {
		for (const rel of files) {
			const text = sources.get(rel);
			for (const m of text.matchAll(new RegExp(`\\b${name}\\s*\\(\\s*['"]([\\w-]+)['"]`, 'g'))) {
				sent.add(m[1]);
			}
			for (const m of text.matchAll(new RegExp(`\\b${name}\\s*\\(`, 'g'))) {
				// skip the wrapper's own declaration (`function NAME(`)
				if (text.slice(Math.max(0, m.index - 9), m.index) === 'function ') continue;
				const arg = callArg(text, m.index + m[0].length).trim();
				if (arg && !/^['"]/.test(arg)) {
					console.warn(`note: ${rel} calls ${name}(${arg.slice(0, 40)}) with a computed type; not resolved`);
				}
			}
		}
	}

	// Handlers: literal onApp(...) plus the six port.onmessage special cases.
	for (const rel of files) {
		for (const m of sources.get(rel).matchAll(/onApp\s*\(\s*['"]([\w-]+)['"]/g)) handled.add(m[1]);
	}
	for (const s of specialHandlers) handled.add(s);
	return { sent, handled };
}

const { sent, handled } = collect(join(repo, 'web', 'src'));

const pageSenders = new Set(
	Object.entries(spec.types)
		.filter(([, v]) => v.senders?.page === true)
		.map(([k]) => k),
);
const pageHandlers = new Set(
	Object.entries(spec.types)
		.filter(([, v]) => v.handlers?.page === true)
		.map(([k]) => k),
);

test('every type the page sends is listed in protocol/app.json with senders.page', () => {
	const missing = [...sent].filter((n) => !pageSenders.has(n)).sort();
	assert.deepEqual(missing, [], `page sends types app.json does not list with senders.page: true:\n  ${missing.join('\n  ')}`);
});

test('every type the page handles is listed in protocol/app.json with handlers.page', () => {
	const missing = [...handled].filter((n) => !pageHandlers.has(n)).sort();
	assert.deepEqual(missing, [], `page handles types app.json does not list with handlers.page: true:\n  ${missing.join('\n  ')}`);
});

test('no dead senders.page entries: every page sender is still sent by the page', () => {
	const dead = [...pageSenders].filter((n) => !sent.has(n)).sort();
	assert.deepEqual(dead, [], `app.json claims senders.page: true but the page never sends:\n  ${dead.join('\n  ')}`);
});

test('no dead handlers.page entries: every page handler is still handled by the page', () => {
	const dead = [...pageHandlers].filter((n) => !handled.has(n)).sort();
	assert.deepEqual(dead, [], `app.json claims handlers.page: true but the page never handles:\n  ${dead.join('\n  ')}`);
});

test('every type name in protocol/app.json is lowercase-with-hyphens', () => {
	const bad = Object.keys(spec.types).filter((n) => !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(n)).sort();
	assert.deepEqual(bad, [], `type names are not lowercase-with-hyphens:\n  ${bad.join('\n  ')}`);
});

test('ops keys in protocol/app.json are real message kinds and lowercase-with-hyphens', () => {
	const unknown = Object.keys(spec.ops ?? {}).filter((n) => !(n in spec.types)).sort();
	const bad = Object.keys(spec.ops ?? {}).filter((n) => !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(n)).sort();
	assert.deepEqual(
		[...unknown, ...bad],
		[],
		`ops keys must be lowercase-with-hyphens and real message kinds in types:\n  ${[...unknown, ...bad].join('\n  ')}`,
	);
});

test('comment stripping removes commented-out sends and keeps URLs', () => {
	const hidden = stripComments('  // toApp({ type: \'x\' })');
	assert.ok(!/toApp\s*\(/.test(hidden), `a line-leading // comment survived stripping: ${JSON.stringify(hidden)}`);
	const trailing = stripComments("toApp({ type: 'a' }); // trailing");
	assert.ok(!/trailing/.test(trailing) && /type: 'a'/.test(trailing), `a trailing // comment survived stripping: ${JSON.stringify(trailing)}`);
	const url = stripComments("fetch('https://example.com/x') // probe");
	assert.ok(/https:\/\/example\.com\/x/.test(url), 'a // inside a URL was stripped');
	const block = stripComments('toApp(/* { type: "block" } */({ type: \'a\' }));');
	assert.ok(!/block/.test(block), 'a /* */ block comment survived stripping');
});
