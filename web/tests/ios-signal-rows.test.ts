// The ledger gate: a signal the UI log carries becomes a row in `ios/SPEC.md`'s `## Logged signals`
// table, or the check fails.
//
// Why this lives here: `ios/CratarrTests` runs inside the app on a simulator and cannot read the repository
// (the reason `ios-docs.test.ts` gives). This runner reads the tree from disk, and it is the runner
// `ios/check.sh` already invokes, so the guard is the same one command.
//
// Everything here is hermetic: temp dirs and a temp SPEC copy under `tmpdir()`. Nothing reads or writes
// a machine path, and nothing touches the simulator.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const tool = join(repo, 'ios', 'signal-to-row.py');
const classesPath = join(repo, 'ios', 'signal_classes.json');
const realSpec = readFileSync(join(repo, 'ios', 'SPEC.md'), 'utf8');

const run = (args) =>
	spawnSync('python3', [tool, ...args], { encoding: 'utf8', cwd: repo });

// The predicate under test: which `## Logged signals` rows carry `noise — …` on a class signature
// (`"class": true` in signal_classes.json)? The class rule must hold with no log at all, so this
// reads only the spec text and the classes table.
const classNoiseOffences = (specText, classes) => {
	const section = specText.match(/## Logged signals\n([\s\S]*?)(?:\n## |\n$|$)/)?.[1] ?? '';
	const rows = [
		...section.matchAll(/^\| (NM-\d+) \| `([^`]*)` \| `([^`]*)` \| `([^`]*)` \| (\S+) \| `([^`]*)` \|/gm),
	].map((m) => ({ id: m[1], label: m[2], mark: m[6] }));
	const classLabels = new Set(classes.signals.filter((s) => s.class).map((s) => s.label));
	return rows.filter((r) => r.mark.startsWith('noise — ') && classLabels.has(r.label));
};

// A temp case: one `uitest-*.log` plus a copy of the real SPEC.md with an empty Logged signals table.
// The real table is removed from the copy first: two sections with the same heading would make the
// tool file into whichever comes first, and a filed row in the real table would then be invisible to
// this case's own assertions.
const realSection = /## Logged signals\n[\s\S]*?(?=\n## |\n$|$)/;
const caseDir = (logText, name = 'uitest-1234.log') => {
	const dir = mkdtempSync(join(tmpdir(), 'signal-rows-'));
	writeFileSync(join(dir, name), logText);
	const specPath = join(dir, 'SPEC.md');
	writeFileSync(
		specPath,
		realSpec.replace(realSection, '') +
			'\n## Logged signals\n\nA logged signal is a defect with a home.\n\n' +
			'| id | signature | the line the log carried | log | filed | mark |\n' +
			'|---|---|---|---|---|---|\n',
	);
	return { dir, specPath, logPath: join(dir, name) };
};

test('an unfiled signal fails the check, naming the log and the signature', () => {
	const c = caseDir('TypeError: undefined is not a function\nsomething else\n');
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `expected exit 1, got ${r.status}: ${r.stderr}`);
	assert.ok(r.stdout.includes('uitest-1234.log'), `stdout does not name the log: ${r.stdout}`);
	assert.ok(r.stdout.includes('TypeError-js'), `stdout does not name the signature: ${r.stdout}`);
});

test('a page error is a signal, not only TypeError', () => {
	// PageConsole.swift writes every page error as `[Cratarr page] error: <text>`, so any page
	// error must match a signature — measured 2026-12-28, a UI suite whose log carried 36 such
	// lines scanned clean because only the one TypeError message was a signature.
	const c = caseDir(
		"[Cratarr page] error: TypeError: cannot read properties of null (reading 'id') at http://x.example/#/home:0:0\n",
	);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `expected exit 1, got ${r.status}: ${r.stderr}`);
	assert.ok(r.stdout.includes('uitest-1234.log'), `stdout does not name the log: ${r.stdout}`);
	assert.ok(r.stdout.includes('page-error'), `stdout does not name the signature: ${r.stdout}`);
});

test('the loop notice is measured noise and a different page error beside it still fails', () => {
	// The one page message measured to be the engine's own (one per page load, 1.19–1.93 s after
	// it, 21 of 21 launches) is excluded by its exact sentence in `signal_classes.json`'s noise
	// list. The exclusion is per message, never per label: rows are keyed by label, so a `noise`
	// mark on `page-error` would silence every page error for good. A second, different page
	// error in the same log must therefore still be unfiled and red.
	const notice =
		'2026-12-28 02:23:42.311 Df Cratarr[1:2] (Foundation) [Cratarr page] error: ResizeObserver loop completed with undelivered notifications. at http://x.example/#/home:0:0\n';
	const only = caseDir(notice, 'uitest-1234.log');
	const green = run(['--check', '--logs', only.dir, '--spec', only.specPath]);
	assert.equal(green.status, 0, `the measured notice alone must be green, got ${green.status}: ${green.stdout}`);
	const scan = spawnSync('python3', [join(repo, 'ios', 'signal_scan.py'), only.logPath], { encoding: 'utf8' });
	assert.ok(scan.stdout.includes('0 signal(s)'), `the notice is not noise to the scanner: ${scan.stdout}`);
	const both = caseDir(
		`${notice}[Cratarr page] error: ReferenceError: shown is not defined at http://x.example/#/home:0:0\n`,
		'uitest-1235.log',
	);
	const red = run(['--check', '--logs', both.dir, '--spec', both.specPath]);
	assert.equal(red.status, 1, `a second page error must still be red, got ${red.status}: ${red.stdout}`);
	assert.ok(red.stdout.includes('page-error'), `the second page error is not named: ${red.stdout}`);
	assert.equal(scan.status, 0, `the scanner must exit 0 on the measured notice alone: ${scan.stderr}`);
	assert.ok(scan.stdout.includes('1 noise line(s)'), `the scanner does not count the notice as noise: ${scan.stdout}`);
});

test('a noise row for a class signature is refused', () => {
	// `page-error` carries `"class": true`: the ledger keys rows by label, so a `noise — …` row for
	// the class would silence every page error for good. The verdict must refuse the mark and stay
	// red, naming the label and the refusal.
	const c = caseDir(
		"[Cratarr page] error: TypeError: cannot read properties of null (reading 'id') at http://x.example/#/home:0:0\n",
	);
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	const spec = readFileSync(c.specPath, 'utf8').replace(
		/`uitest-1234\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'`uitest-1234.log` | 2026-12-27 | `noise — measured, not really` |',
	);
	assert.notEqual(spec, readFileSync(c.specPath, 'utf8'), 'the row carried no open mark to rewrite');
	writeFileSync(c.specPath, spec);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `a noise row on a class signature must be refused, got ${r.status}: ${r.stdout}`);
	assert.ok(r.stdout.includes('page-error'), `the refused label is not named: ${r.stdout}`);
	assert.ok(r.stdout.includes('class'), `the report does not say the label is a class signature: ${r.stdout}`);
});

test('a loop notice with any other source location is a signal, not noise', () => {
	// The noise regex is anchored to the measured location (`:0:0` at end of line). A notice whose
	// tail carries another location must not be swallowed: it stays a `page-error` signal.
	const c = caseDir(
		'[Cratarr page] error: ResizeObserver loop completed with undelivered notifications. at http://x.example/#/home:1:5\n',
	);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `a notice at another location must be red, got ${r.status}: ${r.stdout}`);
	assert.ok(r.stdout.includes('page-error'), `the notice is not named as page-error: ${r.stdout}`);
});

test('filing writes exactly one row and does not silence the signal', () => {
	const c = caseDir('TypeError: undefined is not a function\n');
	const before = readFileSync(c.specPath, 'utf8');
	const filed = run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(filed.status, 0, `--file exited ${filed.status}: ${filed.stderr}`);
	const after = readFileSync(c.specPath, 'utf8');
	const rows = [...after.matchAll(/^\| (NM-\d+) \| `(TypeError-js)` \|/gm)].map((m) => m[1]);
	assert.equal(rows.length, 1, `expected exactly one filed row, got ${rows.length}`);
	// The filed id is one past the highest NM id the spec already carried — no hardcoded number, so the
	// case does not assume what the real tables hold today.
	const beforeIds = [...before.matchAll(/\| NM-(\d+) \|/g)].map((m) => Number(m[1]));
	const highest = beforeIds.length > 0 ? Math.max(...beforeIds) : 0;
	assert.equal(rows[0], `NM-${highest + 1}`, `expected NM-${highest + 1}, filed ${rows[0]}`);
	const recheck = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(recheck.status, 1, `a filed-but-unfixed signal must still fail --check: ${recheck.stdout}`);
	assert.ok(recheck.stdout.includes(rows[0]), `the re-check does not name the row id ${rows[0]}: ${recheck.stdout}`);
	assert.ok(recheck.stdout.includes('open'), `the re-check does not say the row is open: ${recheck.stdout}`);
});

test('an unrecognised mark is red, not green', () => {
	// The verdict must accept exactly `open`, `noise — …` and `fixed in <sha>`: a typo like `Open`
	// must fall red and say so, never ride the `fixed in <sha>` path to green by accident.
	const c = caseDir('TypeError: undefined is not a function\n');
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	const spec = readFileSync(c.specPath, 'utf8').replace(
		/uitest-1234\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'uitest-1234.log` | 2026-12-27 | `Open` |',
	);
	assert.notEqual(spec, readFileSync(c.specPath, 'utf8'), 'the row carried no open mark to mistype');
	writeFileSync(c.specPath, spec);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 1, `an unrecognised mark must be red, got ${r.status}: ${r.stdout}`);
	assert.ok(r.stdout.includes('unrecognised'), `the report does not say the mark is unrecognised: ${r.stdout}`);
});

test('a --logs directory that does not exist exits 2, not green', () => {
	const r = run(['--check', '--logs', '/tmp/does-not-exist-signal-rows']);
	assert.equal(r.status, 2, `a missing log dir must exit 2, got ${r.status}: ${r.stdout}`);
	assert.ok(
		r.stderr.includes(`no such log dir: /tmp/does-not-exist-signal-rows`),
		`stderr does not name the missing dir: ${r.stderr}`,
	);
});

test('a --log path that does not exist exits 2 with a clear message', () => {
	const r = run(['--check', '--log', '/tmp/does-not-exist-signal-rows/uitest-1.log']);
	assert.equal(r.status, 2, `a missing log must exit 2, got ${r.status}: ${r.stdout}`);
	assert.ok(
		r.stderr.includes('no such log: /tmp/does-not-exist-signal-rows/uitest-1.log'),
		`stderr does not name the missing log: ${r.stderr}`,
	);
	assert.ok(!r.stderr.includes('Traceback'), `a missing log raised a traceback: ${r.stderr}`);
});

test('a spec naming one signature twice is a spec error (exit 2)', () => {
	// parse_rows keys by label, so a table carrying one signature on two rows silently let the later
	// row win. Two rows for one signature is a spec error, not a verdict.
	const c = caseDir('TypeError: undefined is not a function\n');
	const spec =
		readFileSync(c.specPath, 'utf8') +
		'| NM-4 | `TypeError-js` | `TypeError: undefined is not a function` | `uitest-1234.log` | 2026-12-26 | `open` |\n' +
		'| NM-5 | `TypeError-js` | `TypeError: undefined is not a function` | `uitest-1234.log` | 2026-12-27 | `fixed in c0fce83` |\n';
	writeFileSync(c.specPath, spec);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 2, `a duplicated signature must exit 2, got ${r.status}: ${r.stdout}`);
	assert.ok(
		r.stderr.includes('TypeError-js') && r.stderr.includes('twice in Logged signals'),
		`stderr does not name the duplicated signature: ${r.stderr}`,
	);
});

test('a noise-marked row turns the signal green', () => {
	const c = caseDir('TypeError: undefined is not a function\n');
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	const spec = readFileSync(c.specPath, 'utf8').replace(
		/\| `uitest-1234\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'| `uitest-1234.log` | 2026-12-27 | `noise — measured, simulator telemetry` |',
	);
	assert.notEqual(spec, readFileSync(c.specPath, 'utf8'), 'the row carried no open mark to rewrite');
	writeFileSync(c.specPath, spec);
	const r = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(r.status, 0, `a noise-marked row must be green, got ${r.status}: ${r.stdout}`);
});

test('a clean log files nothing and leaves the spec byte-identical', () => {
	const c = caseDir('Message send exceeds rate-limit threshold and will be dropped.\n');
	const before = readFileSync(c.specPath, 'utf8');
	const filed = run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(filed.status, 0, `--file on a clean log exited ${filed.status}: ${filed.stderr}`);
	assert.equal(readFileSync(c.specPath, 'utf8'), before, '--file touched the spec for a log with no signal');
	const check = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(check.status, 0, `--check on a clean log exited ${check.status}: ${check.stdout}`);
	assert.equal(readFileSync(c.specPath, 'utf8'), before, '--check touched the spec');
});

test('a fixed row is green for the log that found it and red when the signal comes back', () => {
	// A row closed with `fixed in <sha>` must not keep the check red forever: the log it was filed
	// from is history. A later log carrying the same signature is a recurrence, and that is red.
	// The row names its own log, so the comparison needs no clock and no date arithmetic.
	const c = caseDir('TypeError: undefined is not a function\n', 'uitest-1000000000.log');
	run(['--file', '--logs', c.dir, '--spec', c.specPath]);
	// Anchor on the filed row's own log and date cells: the spec's NA-4 row also carries `open` in a
	// kind cell, and a bare replace would close that one instead.
	const filed = readFileSync(c.specPath, 'utf8').replace(
		/uitest-1000000000\.log` \| \d{4}-\d{2}-\d{2} \| `open` \|/,
		'uitest-1000000000.log` | 2026-12-27 | `fixed in c0fce835` |',
	);
	assert.notEqual(filed, readFileSync(c.specPath, 'utf8'), 'the filed row carried no open mark to close');
	writeFileSync(c.specPath, filed);
	const history = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(history.status, 0, `the log that found a fixed signal is history, got ${history.status}: ${history.stdout}`);
	writeFileSync(join(c.dir, 'uitest-1000000001.log'), 'TypeError: undefined is not a function\n');
	const again = run(['--check', '--logs', c.dir, '--spec', c.specPath]);
	assert.equal(again.status, 1, `a signal in a newer log must fail the check, got ${again.status}: ${again.stdout}`);
	assert.ok(again.stdout.includes('TypeError-js'), `the recurrence is not named: ${again.stdout}`);
});

test('the tool finds the spec from a working directory that is not the repo', () => {
	// `ios/check.sh` runs from `ios/` and `uitest.sh` from anywhere: a default spec path resolved against
	// the caller's cwd would read `ios/ios/SPEC.md` and fail with a clear message about the wrong file.
	// With no --spec the tool must find `ios/SPEC.md` beside itself and run: not exit 2 with an
	// unreadable-spec error. The status against the real table is live state, so only the property
	// under test is asserted — the spec was found and read, whatever the verdict turns out to be.
	const c = caseDir('TypeError: undefined is not a function\n');
	const r = spawnSync('python3', [tool, '--check', '--logs', c.dir], {
		encoding: 'utf8',
		cwd: c.dir,
	});
	assert.notEqual(r.status, 2, `the tool failed to read its default spec: ${r.stderr}`);
	assert.ok(
		!r.stderr.includes('cannot read the spec'),
		`the tool complained about the spec it should find beside itself: ${r.stderr}`,
	);
	assert.ok(r.stdout.includes('unfiled'), `the run does not report the unfiled signal: ${r.stdout}`);
});

test('the real Logged signals table is well formed', () => {
	const section = realSpec.match(/## Logged signals\n([\s\S]*?)(?:\n## |\n$|$)/)?.[1] ?? '';
	assert.ok(section.includes('| id | signature |'), 'ios/SPEC.md has no Logged signals table');
	const rows = [
		...section.matchAll(/^\| (NM-\d+) \| `([^`]*)` \| `([^`]*)` \| `([^`]*)` \| (\S+) \| `([^`]*)` \|/gm),
	].map((m) => ({ id: m[1], label: m[2], log: m[4], date: m[5], mark: m[6] }));
	const ids = rows.map((r) => r.id);
	assert.equal(new Set(ids).size, ids.length, `duplicate row ids: ${ids.join(', ')}`);
	const classes = JSON.parse(readFileSync(classesPath, 'utf8'));
	const labels = new Set(classes.signals.map((s) => s.label));
	for (const r of rows) {
		assert.ok(labels.has(r.label), `${r.id} names signature ${r.label}, which ios/signal_classes.json has no signal for`);
		assert.match(r.log, /^uitest-\d+\.log$/, `${r.id}'s log cell is not a bare uitest log filename: ${r.log}`);
		assert.match(r.date, /^\d{4}-\d{2}-\d{2}$/, `${r.id}'s filed date is not YYYY-MM-DD: ${r.date}`);
		const marks = [
			/^open$/,
			/^fixed in [0-9a-f]{7,40}$/,
			/^noise — .+/,
		].filter((p) => p.test(r.mark));
		assert.equal(marks.length, 1, `${r.id} carries ${marks.length} recognisable marks: ${r.mark}`);
	}
});

test('no row for a class signature may be marked noise, even with no log', () => {
	// The class rule must hold without any log at all: the predicate reads only the spec text and
	// signal_classes.json, so it is exactly what a guard over the real table needs. The real table
	// must be clean today, and the predicate must notice a violating row if one ever appears —
	// otherwise the guard would pass while the class went silently noise-marked.
	const classes = JSON.parse(readFileSync(classesPath, 'utf8'));
	assert.deepEqual(classNoiseOffences(realSpec, classes), [], 'the real Logged signals table marks a class signature noise');
	assert.ok(
		classes.signals.some((s) => s.class),
		'the fixture assumes at least one class signature in signal_classes.json',
	);
	const dir = mkdtempSync(join(tmpdir(), 'signal-rows-guard-'));
	const specPath = join(dir, 'SPEC.md');
	writeFileSync(
		specPath,
		realSpec.replace(
			/(## Logged signals\n[\s\S]*?\n\|---\|---\|---\|---\|---\|---\|\n)/,
			`$1| NM-9 | \`page-error\` | \`x\` | \`uitest-1.log\` | 2026-12-28 | \`noise — measured\` |\n`,
		),
	);
	const offences = classNoiseOffences(readFileSync(specPath, 'utf8'), classes);
	assert.deepEqual(
		offences,
		[{ id: 'NM-9', label: 'page-error', mark: 'noise — measured' }],
		'the predicate did not notice the offending NM-9 row',
	);
});

test('every signature regex compiles and every label is unique', () => {
	const classes = JSON.parse(readFileSync(classesPath, 'utf8'));
	const labels = classes.signals.map((s) => s.label);
	assert.equal(new Set(labels).size, labels.length, `duplicate signature labels: ${labels.join(', ')}`);
	for (const s of classes.signals) new RegExp(s.regex);
	for (const n of classes.noise) new RegExp(n.regex);
});

test('the Logged signals section carries no machine material', () => {
	const section = realSpec.match(/## Logged signals\n([\s\S]*?)(?:\n## |\n$|$)/)?.[1] ?? '';
	for (const bad of ['/Users/', '~', '192.168', '.ts.net']) {
		assert.ok(!section.includes(bad), `the Logged signals section carries machine material: ${bad}`);
	}
});
