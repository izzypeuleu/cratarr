// Drift gate: the iOS docs may not claim something the code contradicts.
//
// Why this lives here and not in the iOS suite: `ios/CratarrTests` runs inside the app on a simulator and has no path
// to the repository (fixtures are bundled, and a host path read from there hangs). This runner is the one that already
// reads the repository from disk — `app-protocol.test.ts` does the same for `protocol/app.json` — so the docs are held
// against the tree here.
//
// Each case is a claim that was WRONG on `main` once, and the point of writing them down is that none of them can go
// wrong again quietly:
//   1. `ios/README.md` said "the app does not play audio" for two slices after it did (S1, S2).
//   2. `ios/ROADMAP.md` greps `ios/QA.md` in its own P3 gate, and the file did not exist.
//   3. `scripts/rules-ios.sh` said "unstripped HOST build" over a `cargo build --release`.
//   4. A merge SHA written into the roadmap is a fact; a typo in one is a lie nobody checks by hand.
//   5. Both docs said "197 tests on `main`" for two PRs after the suite had 202: a count nobody recounts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import { execFileSync } from 'node:child_process';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const read = (path) => readFileSync(join(repo, path), 'utf8');

test('the README does not say the app plays nothing while the app wires the audio', () => {
	// The claim is checked against the code, not against a phrase list: while `PlaybackModel` builds the real output
	// and holds the app's one instance, "the app does not play audio" is false by construction.
	const model = read('ios/Cratarr/App/PlaybackModel.swift');
	const wires = model.includes('GaplessAudioOutput()') && model.includes('static let shared');
	assert.ok(wires, 'PlaybackModel must still be the wiring; if it moved, update this guard rather than deleting it');

	const readme = read('ios/README.md');
	const stale = /does not play audio|does not work yet \| the app does not/i.test(readme);
	assert.ok(!stale, 'ios/README.md still says the app does not play audio, while PlaybackModel wires it');
});

test('ios/QA.md exists, because the roadmap gates on it', () => {
	const roadmap = read('ios/ROADMAP.md');
	// `grep -n "seeks:" ios/QA.md` is one of the roadmap's own gate commands; a gate naming a file that is not there
	// is a check nobody can run.
	assert.ok(roadmap.includes('ios/QA.md'), 'the roadmap should still name ios/QA.md; if it no longer does, drop this case');
	assert.ok(existsSync(join(repo, 'ios', 'QA.md')), 'ios/ROADMAP.md gates on ios/QA.md, which does not exist');
});

test('scripts/rules-ios.sh describes the build it actually runs', () => {
	const script = read('scripts/rules-ios.sh').split('\n');
	const build = script.findIndex((line) => /^\s*cargo build --release --lib\s*$/.test(line));
	assert.ok(build > 0, 'the bindings build (`cargo build --release --lib`) is gone; update this guard');

	// The comment block directly above the command, up to the last blank line.
	let from = build - 1;
	while (from > 0 && script[from - 1].trim().startsWith('#')) from -= 1;
	const comment = script.slice(from, build).join('\n');
	assert.ok(
		!/unstripped/i.test(comment),
		'scripts/rules-ios.sh calls a `cargo build --release` "unstripped": release is what runs, so the comment is wrong',
	);
});

test('the roadmap\'s own grep gates find their anchor in ios/QA.md', () => {
	// `ios/ROADMAP.md` literally gates on `grep -n "seeks:" ios/QA.md`. A gate whose anchor nobody wrote is a check
	// that cannot pass, so every anchor the roadmap greps for has to be in the file it greps.
	const roadmap = read('ios/ROADMAP.md');
	const anchors = [...roadmap.matchAll(/grep -n "([^"]+)"\s+ios\/QA\.md/g)].map((m) => m[1]);
	assert.ok(anchors.length > 0, 'the roadmap should still grep ios/QA.md for an anchor; if not, drop this case');

	const qa = read('ios/QA.md');
	const missing = anchors.filter((anchor) => !qa.includes(anchor));
	assert.deepEqual(missing, [], `ios/QA.md does not carry these anchors the roadmap greps for: ${missing.join(', ')}`);
});

test('the test count the iOS docs claim is the count the suite has', () => {
	// `ios/QA.md` and `ios/ROADMAP.md` both say "<n> tests on `main`". #63 and #64 each added tests and neither
	// number moved, which is the drift this case exists to stop: the count is a fact about the tree.
	const files = ['ios/QA.md', 'ios/ROADMAP.md'];
	const claimed = [];
	for (const path of files) {
		for (const match of read(path).matchAll(/(\d+) tests on `main`/g)) {
			claimed.push({ path, count: Number(match[1]) });
		}
	}
	assert.ok(claimed.length >= 2, 'both iOS docs should still state the count; if that changed, update this guard');

	// Every test body in the suite, the way the suite counts them: one `func test…` per case.
	const suite = readdirSync(join(repo, 'ios', 'CratarrTests'))
		.filter((name) => name.endsWith('.swift'))
		.map((name) => read(join('ios', 'CratarrTests', name)))
		.join('\n');
	const actual = [...suite.matchAll(/^\s*func test\w+/gm)].length;
	assert.ok(actual > 100, `the suite should still have well over a hundred tests; counted ${actual}`);

	const wrong = claimed.filter(({ count }) => count !== actual);
	assert.deepEqual(
		wrong,
		[],
		`these say a number the suite does not have (the suite has ${actual}): `
			+ wrong.map(({ path, count }) => `${path} says ${count}`).join('; '),
	);
});

test('every merge SHA written into ios/ROADMAP.md is a commit in this repository', () => {
	const roadmap = read('ios/ROADMAP.md');
	// The shape the roadmap writes them in: a PR number and its merge commit, `#57 (`d2880144`)`.
	const pairs = [...roadmap.matchAll(/#(\d+) \(`([0-9a-f]{7,40})`\)/g)].map((m) => ({ pr: m[1], sha: m[2] }));
	assert.ok(pairs.length > 0, 'the roadmap should name its merges with (pr, sha) pairs; none were found');

	// A shallow clone cannot answer, and the answer would look like a wrong roadmap. Say which it is.
	let shallow = false;
	try {
		shallow = execFileSync('git', ['rev-parse', '--is-shallow-repository'], { cwd: repo, encoding: 'utf8' }).trim() === 'true';
	} catch {
		// Not a git checkout at all: the SHAs cannot be resolved either way.
	}
	assert.ok(
		!shallow,
		'this clone is shallow, so none of the roadmap\'s merge SHAs can be resolved: `git fetch --unshallow` (CI checks out with fetch-depth: 0)',
	);

	const wrong = [];
	for (const { pr, sha } of pairs) {
		try {
			execFileSync('git', ['cat-file', '-e', `${sha}^{commit}`], { cwd: repo, stdio: 'ignore' });
		} catch {
			wrong.push(`#${pr} -> ${sha}`);
		}
	}
	assert.deepEqual(wrong, [], `these merge SHAs do not resolve: ${wrong.join(', ')}`);
});
