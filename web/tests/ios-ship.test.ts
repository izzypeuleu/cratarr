// Ship gate: the three facts that "it ships" means, in one file so none of them can drift alone.
//
// Three `Done:` rows landed green once while the app had no icon at all, no single command that ran
// the whole check, and a plan that still advertised a sprint that had already landed. Each of those
// is a claim about the tree, and none of them had a check — so each is asserted here:
//   1. the icon is a real 1024×1024 opaque RGB PNG (iOS rejects an alpha icon);
//   2. the asset catalog points at it, and the build setting names it;
//   3. `ios/check.sh` exists, is executable, and the README tells a person it is there;
//   4. `ios/PLAN.md` is a plan, not a log: a landed sprint is deleted, not left advertising itself.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
	copyFileSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	statSync,
	writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { execFileSync, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const read = (path) => readFileSync(join(repo, path), 'utf8');

test('the app icon is a real 1024x1024 opaque RGB PNG', () => {
	const path = 'ios/Cratarr/Assets.xcassets/AppIcon.appiconset/AppIcon.png';
	assert.ok(existsSync(join(repo, path)), `${path} does not exist — the app ships with no icon`);
	const png = readFileSync(join(repo, path));
	// The 8-byte PNG signature, then the IHDR chunk: width, height, bit depth, colour type.
	assert.deepEqual(
		[...png.subarray(0, 8)],
		[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a],
		`${path} is not a PNG (no 8-byte signature)`,
	);
	assert.equal(png.toString('latin1', 12, 16), 'IHDR', `${path}'s first chunk is not IHDR`);
	const width = png.readUInt32BE(16);
	const height = png.readUInt32BE(20);
	const bitDepth = png[24];
	const colourType = png[25];
	assert.equal(width, 1024, `the icon is ${width}px wide, not the 1024 the catalog entry declares`);
	assert.equal(height, 1024, `the icon is ${height}px tall, not the 1024 the catalog entry declares`);
	assert.equal(bitDepth, 8, `the icon's bit depth is ${bitDepth}, not 8`);
	// Colour type 2 = truecolour RGB. 6 (RGBA) carries alpha and iOS rejects an alpha icon.
	assert.equal(
		colourType,
		2,
		`the icon's colour type is ${colourType}, not 2 (RGB) — an icon with alpha is rejected by iOS`,
	);
});

test('the appiconset points at the icon with one universal ios entry', () => {
	const path = 'ios/Cratarr/Assets.xcassets/AppIcon.appiconset/Contents.json';
	assert.ok(existsSync(join(repo, path)), `${path} does not exist`);
	const catalog = JSON.parse(read(path));
	const entry = (catalog.images ?? []).find(
		(image) =>
			image.filename === 'AppIcon.png' &&
			image.idiom === 'universal' &&
			image.platform === 'ios' &&
			image.size === '1024x1024',
	);
	assert.ok(
		entry,
		`${path} has no entry with filename AppIcon.png, idiom universal, platform ios, size 1024x1024; `
			+ `its images are: ${JSON.stringify(catalog.images ?? null)}`,
	);
});

test('the asset catalog itself parses, and the build setting names the icon', () => {
	const root = 'ios/Cratarr/Assets.xcassets/Contents.json';
	assert.ok(existsSync(join(repo, root)), `${root} does not exist — the directory is not a catalog`);
	JSON.parse(read(root));

	const project = read('ios/project.yml');
	assert.ok(
		/^\s*ASSETCATALOG_COMPILER_APPICON_NAME:\s*AppIcon\s*$/m.test(project),
		'ios/project.yml does not set ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon — '
			+ 'the catalog ships but the build never compiles the icon into the app',
	);
});

test('ios/check.sh exists, is executable, and the README names it', () => {
	const path = join(repo, 'ios', 'check.sh');
	assert.ok(existsSync(path), 'ios/check.sh does not exist — there is no one command for the whole check');
	const mode = statSync(path).mode & 0o111;
	assert.ok(mode === 0o111, `ios/check.sh is not executable (mode ${mode.toString(8)}) — bash ios/check.sh works, ./ios/check.sh does not`);
	const readme = read('ios/README.md');
	assert.ok(
		readme.includes('ios/check.sh'),
		'ios/README.md never names ios/check.sh — a person reading the README cannot find the one command',
	);
});

test('ios/PLAN.md no longer advertises the landed ship sprint', () => {
	const plan = read('ios/PLAN.md');
	assert.ok(
		!/^### S9 —/m.test(plan),
		'ios/PLAN.md still has a `### S9 —` section: the file is a plan, not a log — a landed sprint is deleted',
	);
	const row = plan.split('\n').filter((line) => /^\|\s*\*\*S9\*\*/.test(line));
	assert.deepEqual(
		row,
		[],
		`ios/PLAN.md's Order table still has an S9 row: ${row.join(' | ')}`,
	);
});

// --- the test-edit guard covers the iOS suites -----------------------------------------------
// The iOS suites are the proof of the whole iOS effort (445 unit bodies, 22 UI bodies), and the
// guard that stops an agent weakening the tests it is judged by did not list them. These cases run
// the real scripts inside a throwaway repository, so they prove the logic that ships, not a copy.
function guardRepo(t) {
	const dir = mkdtempSync(join(tmpdir(), 'ios-suite-guard-'));
	t.after(() => rmSync(dir, { recursive: true, force: true }));
	const git = (...args) => execFileSync('git', ['-C', dir, ...args], { encoding: 'utf8' });
	git('init', '-q');
	git('config', 'user.name', 'probe');
	git('config', 'user.email', 'probe@example.invalid');
	git('config', 'commit.gpgsign', 'false');
	mkdirSync(join(dir, 'scripts', 'hooks'), { recursive: true });
	copyFileSync(join(repo, 'scripts', 'deny-test-edits.sh'), join(dir, 'scripts', 'deny-test-edits.sh'));
	copyFileSync(join(repo, 'scripts', 'hooks', 'commit-msg'), join(dir, 'scripts', 'hooks', 'commit-msg'));
	writeFileSync(join(dir, 'README.md'), 'nothing to see\n');
	git('add', '-A');
	git('commit', '-qm', 'base');
	git('switch', '-q', '-c', 'lane');
	return { dir, git };
}

function put(dir, path, body) {
	mkdirSync(dirname(join(dir, path)), { recursive: true });
	writeFileSync(join(dir, path), body);
}

test('the test-edit guard refuses an unauthorised change to an iOS UI test', (t) => {
	const { dir, git } = guardRepo(t);
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrUITests/PlayerBarUITests.swift', 'func testAPlayFromThePageLeavesTheAppRunning() { XCTAssertTrue(true) }\n');
	git('add', '-A');
	git('commit', '-qm', 'a lane edits the UI suite');
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 1, `the guard let an iOS UI test edit through (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	assert.match(run.stderr, /ios\/CratarrUITests\/PlayerBarUITests\.swift/, 'the guard refused, but did not name the iOS file');
});

test('the test-edit guard accepts an iOS UI test change that carries the trailer', (t) => {
	const { dir, git } = guardRepo(t);
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrUITests/PlayerBarUITests.swift', 'func testAPlayFromThePageLeavesTheAppRunning() { XCTAssertTrue(true) }\n');
	git('add', '-A');
	git('commit', '-qm', 'a lane edits the UI suite', '-m', "Test-Authored: the probe's own edit, to prove the guard allows an authored one");
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 0, `the guard refused an authored edit (exit ${run.status}):\n${run.stdout}${run.stderr}`);
});

test('the commit-msg hook refuses an unauthorised change to an iOS unit test', (t) => {
	const { dir, git } = guardRepo(t);
	put(dir, 'ios/CratarrTests/GaplessQueuePlayerTests.swift', 'func testTheLengthIsHeld() { XCTAssertEqual(1, 1) }\n');
	git('add', '-A');
	const message = join(dir, 'message.txt');
	writeFileSync(message, 'a lane edits the unit suite\n');
	const run = spawnSync('sh', ['scripts/hooks/commit-msg', message], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 1, `the hook let an iOS unit-test edit through (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	writeFileSync(message, "a lane edits the unit suite\n\nTest-Authored: the probe's own edit, to prove the hook allows an authored one\n");
	const allowed = spawnSync('sh', ['scripts/hooks/commit-msg', message], { cwd: dir, encoding: 'utf8' });
	assert.equal(allowed.status, 0, `the hook refused an authored edit (exit ${allowed.status}):\n${allowed.stdout}${allowed.stderr}`);
});

test('the guard counts a Swift failure-path check, so removing one is not neutral', (t) => {
	const { dir, git } = guardRepo(t);
	// The iOS suites state a failure as `guard ... else { XCTFail(...); return }`, so a counter that reads only
	// `XCTAssert` calls the removal of a failure-path check a no-op. This is the counter the guard's evidence line
	// is read from, so it is pinned here rather than trusted.
	put(dir, 'ios/CratarrTests/HeldTests.swift', 'func testTheLengthIsHeld() {\n	guard let length = player.length else { XCTFail("no length"); return }\n	XCTAssertEqual(length, 3)\n}\n');
	git('add', '-A');
	git('commit', '-qm', 'the suite as it stands', '-m', "Test-Authored: the probe's own edit");
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrTests/HeldTests.swift', 'func testTheLengthIsHeld() {\n	let length = player.length ?? 0\n	XCTAssertEqual(length, 3)\n}\n');
	git('add', '-A');
	git('commit', '-qm', 'the failure-path check goes', '-m', "Test-Authored: the probe's own weakening edit, to read the guard's count");
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 0, `an authored edit is allowed (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	assert.match(
		run.stdout,
		/ios\/CratarrTests\/HeldTests\.swift: 3 -> 2 assertions/,
		`the guard's evidence line does not count the removed XCTFail:\n${run.stdout}${run.stderr}`,
	);
});

test('the guard counts a Swift unwrap, so removing one is not neutral', (t) => {
	const { dir, git } = guardRepo(t);
	// The iOS suites unwrap optionals as `let n = try XCTUnwrap(...)`, and `try XCTUnwrap` matches none of the
	// counted patterns, so deleting one reads as `N -> N`. This is the counter the guard's evidence line is read
	// from, so it is pinned here rather than trusted.
	put(dir, 'ios/CratarrTests/UnwrapTests.swift', 'func testTheLengthIsHeld() throws {\n	let n = try XCTUnwrap(player.length)\n	XCTAssertEqual(n, 3)\n}\n');
	git('add', '-A');
	git('commit', '-qm', 'the suite as it stands', '-m', "Test-Authored: the probe's own edit");
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrTests/UnwrapTests.swift', 'func testTheLengthIsHeld() throws {\n	let n = player.length ?? 3\n	XCTAssertEqual(n, 3)\n}\n');
	git('add', '-A');
	git('commit', '-qm', 'the unwrap goes', '-m', "Test-Authored: the probe's own weakening edit, to read the guard's count");
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 0, `an authored edit is allowed (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	assert.match(
		run.stdout,
		/ios\/CratarrTests\/UnwrapTests\.swift: 3 -> 2 assertions/,
		`the guard's evidence line does not count the removed XCTUnwrap:\n${run.stdout}${run.stderr}`,
	);
});

// Measured 2026-12-28: with no label set (GUARD_ALLOW empty), the guard walked the trailer path and still printed
// a green line crediting "the label says so" -- a path it never took and cannot see. The label branch prints its own
// line and exits earlier, so a green run that did not use the label must not mention it.
test('the guard green line names the trailer path when no label was set', (t) => {
	const { dir, git } = guardRepo(t);
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrUITests/PlayerBarUITests.swift', 'func testAPlayFromThePageLeavesTheAppRunning() { XCTAssertTrue(true) }\n');
	git('add', '-A');
	git('commit', '-qm', "the probe's own edit, to read the guard's green line", '-m', "Test-Authored: the probe's own edit, to read the guard's green line");
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], {
		cwd: dir,
		encoding: 'utf8',
		env: { ...process.env, GUARD_ALLOW: '' },
	});
	assert.equal(run.status, 0, `an authored edit is allowed (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	assert.doesNotMatch(
		run.stdout,
		/label/i,
		`the label path prints its own line and exits earlier, so a green run that did not use the label `
			+ `must not mention it:\n${run.stdout}${run.stderr}`,
	);
});

// Measured 2026-12-28 on PR #160: `gh pr edit --add-label test-authored` succeeded for a glm child agent -- the same
// `gh` identity a lane already uses, so no script can tell a child from a parent. The script's header must not claim
// a boundary nothing enforces, and it must state the honest property: the label authorises the whole range at once.
test('the guard does not claim a lane cannot set the label', () => {
	const src = read('scripts/deny-test-edits.sh');
	assert.doesNotMatch(
		src,
		/a child agent cannot set/i,
		'the script still claims a child agent cannot set the label, but `gh pr edit --add-label` works for the '
			+ 'same identity a lane already uses (a glm child did it on PR #160)',
	);
	assert.doesNotMatch(
		src,
		/cannot label a pull request/i,
		'the script still claims a lane cannot label a pull request, but `gh pr edit --add-label` works for the '
			+ 'same identity a lane already uses (a glm child did it on PR #160)',
	);
	assert.match(
		src,
		/whole range/,
		'the script never states what the label really authorises -- the whole range at once',
	);
});

// The refusal is the text a lane reads when it has done nothing wrong, so it must describe the label truthfully:
// it authorises the whole range at once and is only as trustworthy as whoever set it -- not a control the lane
// cannot exercise (it can; see PR #160).
test('the refusal says what the label really authorises', (t) => {
	const { dir, git } = guardRepo(t);
	const base = git('rev-parse', 'HEAD').trim();
	put(dir, 'ios/CratarrUITests/PlayerBarUITests.swift', 'func testAPlayFromThePageLeavesTheAppRunning() { XCTAssertTrue(true) }\n');
	git('add', '-A');
	git('commit', '-qm', 'a lane edits the UI suite');
	const run = spawnSync('sh', ['scripts/deny-test-edits.sh', base], { cwd: dir, encoding: 'utf8' });
	assert.equal(run.status, 1, `an unauthorised edit is refused (exit ${run.status}):\n${run.stdout}${run.stderr}`);
	assert.match(run.stderr, /whole range/, `the refusal does not say what the label authorises:\n${run.stderr}`);
	assert.doesNotMatch(
		run.stderr,
		/cannot set/i,
		`the refusal still claims the label cannot be set by a lane, but \`gh pr edit --add-label\` works for `
			+ `the same identity a lane already uses (a glm child did it on PR #160):\n${run.stderr}`,
	);
});
