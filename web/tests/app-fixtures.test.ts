// Guardrail for protocol/fixtures: one fixture per live kind, and no fixture that lies.
//
// Sibling of app-protocol.test.ts, which checks the *page* against the spec. This one checks the
// fixtures that the Kotlin and Swift conformance tests decode: if a kind gains a sender, or a
// message gains a key, this goes red before either app can drift.
//
//   1. every live kind has a fixture          (app.json senders say that side sends it)
//   2. no fixture exists for a dead kind       (a shape nobody sends would pin a lie)
//   3. every fixture parses, and its `kind` matches where it is filed
//   4. `message.type` is the type it is filed under
//   5. every key in `message` is listed in app.json's fields for that type
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const spec = JSON.parse(readFileSync(join(repo, 'protocol', 'app.json'), 'utf8'));
const fixturesRoot = join(repo, 'protocol', 'fixtures');

const dirs = { 'page→app': 'page-to-app', 'app→page': 'app-to-page' };

// The sending side of a direction, by the name app.json uses in `senders`.
const sender = (direction) => (direction === 'page→app' ? 'page' : 'android');

function liveKinds() {
	const live = [];
	const dead = [];
	for (const [type, info] of Object.entries(spec.types)) {
		for (const direction of info.directions) {
			const entry = { type, direction };
			if (info.senders?.[sender(direction)]) live.push(entry);
			else dead.push(entry);
		}
	}
	return { live, dead };
}

function readFixtures() {
	const found = [];
	for (const [direction, folder] of Object.entries(dirs)) {
		const dir = join(fixturesRoot, folder);
		if (!existsSync(dir)) continue;
		for (const name of readdirSync(dir)) {
			if (!name.endsWith('.json')) continue;
			const path = join(dir, name);
			found.push({
				type: name.slice(0, -'.json'.length),
				direction,
				path: join('protocol', 'fixtures', folder, name),
				text: readFileSync(path, 'utf8')
			});
		}
	}
	return found;
}

const { live, dead } = liveKinds();
const fixtures = readFixtures();
const byKind = new Map(fixtures.map((f) => [`${f.direction} ${f.type}`, f]));

test('every live kind has a fixture', () => {
	const missing = live
		.filter((k) => !byKind.has(`${k.direction} ${k.type}`))
		.map((k) => `${dirs[k.direction]}/${k.type}.json`);
	assert.deepEqual(missing, [], `live kinds without a fixture:\n  ${missing.join('\n  ')}`);
});

test('no fixture exists for a kind nobody sends', () => {
	const liveSet = new Set(live.map((k) => `${k.direction} ${k.type}`));
	const orphans = fixtures
		.filter((f) => !liveSet.has(`${f.direction} ${f.type}`))
		.map((f) => f.path);
	assert.deepEqual(orphans, [], `fixtures for dead or unknown kinds:\n  ${orphans.join('\n  ')}`);
	assert.ok(dead.length > 0, 'sanity: app.json still lists the dead kinds');
});

test('every fixture parses and declares the kind it is filed under', () => {
	const problems = [];
	for (const fixture of fixtures) {
		let parsed;
		try {
			parsed = JSON.parse(fixture.text);
		} catch (error) {
			problems.push(`${fixture.path}: does not parse (${error.message})`);
			continue;
		}
		if (parsed.kind?.type !== fixture.type) {
			problems.push(`${fixture.path}: kind.type is ${JSON.stringify(parsed.kind?.type)}, filed as ${fixture.type}`);
		}
		if (parsed.kind?.direction !== fixture.direction) {
			problems.push(`${fixture.path}: kind.direction is ${JSON.stringify(parsed.kind?.direction)}`);
		}
		if (!parsed.message || typeof parsed.message !== 'object') {
			problems.push(`${fixture.path}: has no message object`);
		}
	}
	assert.deepEqual(problems, [], problems.join('\n'));
});

test('every message carries its own type', () => {
	const problems = fixtures
		.filter((fixture) => {
			try {
				return JSON.parse(fixture.text).message?.type !== fixture.type;
			} catch {
				return false; // parsing is the previous test's business
			}
		})
		.map((fixture) => fixture.path);
	assert.deepEqual(problems, [], `message.type does not match the file:\n  ${problems.join('\n  ')}`);
});

test('every key in a message is listed in the spec for that type', () => {
	const problems = [];
	for (const fixture of fixtures) {
		let parsed;
		try {
			parsed = JSON.parse(fixture.text);
		} catch {
			continue;
		}
		const listed = new Set(spec.types[fixture.type]?.fields ?? []);
		// `type` is how the message says what it is; app.json lists it per type as the kind, not a field.
		const extra = Object.keys(parsed.message ?? {}).filter((key) => key !== 'type' && !listed.has(key));
		if (extra.length) problems.push(`${fixture.path}: ${extra.join(', ')}`);
	}
	assert.deepEqual(problems, [], `keys the spec does not list (fix app.json, not the fixture):\n  ${problems.join('\n  ')}`);
});
