// Drift gate: the page (web/src) and protocol/app.json must agree.
// Follows scripts/generated-types.sh --check and ProtocolContractTest.kt:
// one test per rule, each failing with a readable list of offending names.
//
//   1. every type the page sends via toApp(...) is listed with senders.page
//   2. every type the page handles via onApp(...) (plus the six types
//      special-cased inside port.onmessage) is listed with handlers.page
//   3. every type listed with senders.page is actually still sent by the page
//   4. every type name is lowercase-with-hyphens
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
	// Block comments, then line comments. `(?<!:)` keeps https:// URLs intact.
	return text
		.replace(/\/\*[\s\S]*?\*\//g, '')
		.replace(/(?<!:)\b\/\/[^\n]*/g, '');
}

function collect(pageSrc) {
	const sent = new Set();
	const handled = new Set();
	// Literal type: toApp({ type: 'name', ... }) — both arms of a ternary match.
	const literal = /toApp\(\s*\{\s*type\s*:\s*['"]([\w-]+)['"]/g;
	// Generic forms — toApp({ type: someVar }) or toApp({ type, ... }) — are
	// deliberately excluded: the type is computed, not a spec-relevant literal.
	const generic = /toApp\(\s*\{\s*type\s*:\s*[A-Za-z_$][\w$.]*\s*[,}]/;
	const shorthand = /toApp\(\s*\{\s*type\s*[,}]/;
	const onApp = /onApp\(\s*['"]([\w-]+)['"]/g;

	function scan(rel, text) {
		for (const m of text.matchAll(literal)) sent.add(m[1]);
		for (const m of text.matchAll(onApp)) handled.add(m[1]);
		if (generic.test(text) || shorthand.test(text)) {
			console.warn(`note: ${rel} sends via a computed toApp type; not checked by this gate`);
		}
	}

	function walk(dir) {
		for (const entry of readdirSync(dir, { withFileTypes: true })) {
			const full = join(dir, entry.name);
			if (entry.isDirectory()) {
				walk(full);
				continue;
			}
			if (!/\.(svelte|ts|js)$/.test(entry.name)) continue;
			const text = stripComments(readFileSync(full, 'utf8'));
			const rel = full.slice(repo.length + 1);
			// Plain regex over the whole file (markup sends in .svelte count too).
			scan(rel, text);
		}
	}
	walk(pageSrc);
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

test('every type name in protocol/app.json is lowercase-with-hyphens', () => {
	const bad = Object.keys(spec.types).filter((n) => !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(n)).sort();
	assert.deepEqual(bad, [], `type names are not lowercase-with-hyphens:\n  ${bad.join('\n  ')}`);
});
