// The app's own log gate: `ios/applog.py` resolves the booted simulator and captures the app's
// unified-log stream for a window, and `ios/check.sh` scans what it captured — not only what
// `xcodebuild` printed. That is how 56 launch `TypeError`s sat under green suites for days: the
// page's `[Cratarr page] error:` lines land in the simulator's unified log, and nothing read them.
//
// Everything here is hermetic: the device list comes from a `--devices-json` fixture under
// `tmpdir()`, so no simulator is touched and no machine path is read. Body 4 is a tree fact about
// `ios/check.sh` — the wiring must invoke the capture, scan the captured file, and let the ledger
// refuse a signal in it — asserted on the file's text, the way `ios-signal-rows.test.ts` reads the tree.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const applog = join(repo, 'ios', 'applog.py');
const checkSh = readFileSync(join(repo, 'ios', 'check.sh'), 'utf8');

const run = (args) =>
	spawnSync('python3', [applog, ...args], { encoding: 'utf8', cwd: repo });

// A `simctl list devices --json` fixture: `devices` maps a runtime id to a list of device dicts.
const devicesJson = (devices) => {
	const dir = mkdtempSync(join(tmpdir(), 'applog-'));
	const path = join(dir, 'devices.json');
	writeFileSync(path, JSON.stringify({ devices: { 'r1': devices } }));
	return path;
};

const booted = (name, udid) => ({ name, udid, state: 'Booted' });
const shutdown = (name, udid) => ({ name, udid, state: 'Shutdown' });

test('the one booted device is the one captured', () => {
	const path = devicesJson([
		booted('iPhone 17', '11111111-2222-3333-4444-555555555555'),
		shutdown('iPhone 17e', 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'),
	]);
	const r = run(['resolve', '--dest', 'iPhone 17', '--devices-json', path]);
	assert.equal(r.status, 0, `resolve exited ${r.status}: ${r.stderr}`);
	assert.ok(
		r.stdout.includes('11111111-2222-3333-4444-555555555555'),
		`stdout does not print the booted UDID: ${r.stdout}`,
	);
});

test('two booted devices are refused, not guessed', () => {
	const path = devicesJson([
		booted('iPhone 17', '11111111-2222-3333-4444-555555555555'),
		booted('iPhone 17e', 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'),
	]);
	const r = run(['resolve', '--dest', 'booted', '--devices-json', path]);
	assert.equal(r.status, 3, `two booted devices must exit 3, got ${r.status}: ${r.stdout}`);
	const said = r.stdout + r.stderr;
	assert.ok(said.includes('2'), `the message does not name the count: ${said}`);
	assert.ok(said.includes('iPhone 17'), `the message does not name the first device: ${said}`);
	assert.ok(said.includes('iPhone 17e'), `the message does not name the second device: ${said}`);
});

test('a name that matches two booted devices is refused, not guessed', () => {
	const path = devicesJson([
		booted('iPhone 17', '11111111-2222-3333-4444-555555555555'),
		booted('iPhone 17', 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'),
	]);
	const r = run(['resolve', '--dest', 'iPhone 17', '--devices-json', path]);
	assert.equal(r.status, 3, `a named dest matching two booted devices must exit 3, got ${r.status}: ${r.stdout}`);
	const said = r.stdout + r.stderr;
	assert.ok(said.includes('2'), `the message does not name the count: ${said}`);
	assert.ok(
		said.includes('11111111-2222-3333-4444-555555555555'),
		`the message does not name the first UDID: ${said}`,
	);
	assert.ok(
		said.includes('aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'),
		`the message does not name the second UDID: ${said}`,
	);
});

test('a device that is not booted is refused', () => {
	const path = devicesJson([
		shutdown('iPhone 17 mini', '99999999-8888-7777-6666-555555555555'),
		booted('iPhone 17', '11111111-2222-3333-4444-555555555555'),
	]);
	const r = run(['resolve', '--dest', 'iPhone 17 mini', '--devices-json', path]);
	assert.equal(r.status, 3, `an unbooted dest must exit 3, got ${r.status}: ${r.stdout}`);
	const said = r.stdout + r.stderr;
	assert.ok(said.includes('iPhone 17 mini'), `the message does not name the asked-for device: ${said}`);
	assert.ok(
		said.includes('iPhone 17') && !said.includes('iPhone 17 mini, iPhone 17'),
		`the message does not say what is booted: ${said}`,
	);
});

test('the window is the simulator clock, not UTC', () => {
	// `log show --start` parses the string in the simulator's own local time, not UTC. Measured 2026-12-28 on
	// this Mac (CET, UTC+01:00): the same command asked for `2026-12-28 01:22:05 .. 01:22:17` returned the app
	// log of the launch that happened then (pid 13321), and asked for `00:22:05 .. 00:22:17` returned a
	// different run's lines an hour earlier — still readable, still scannable, and about the wrong window. A
	// clean scan of the wrong window is the failure this body pins.
	const windows = [...checkSh.matchAll(/^[ 	]*t[01]=\$?\(?date[^\n]*$/gm)].map((m) => m[0]);
	assert.equal(
		windows.length,
		2,
		`expected the two window assignments in ios/check.sh, found ${windows.length}: ${windows.join(' | ')}`,
	);
	for (const line of windows) {
		assert.ok(
			!/\bdate\b[^\n]*\s-u\b|\bdate\b[^\n]*-u\s/.test(line),
			`the window is recorded in UTC and log show parses local time, so the capture reads an hour off: ${line}`,
		);
	}
});

test('the check reads the app own log, and a signal in it fails the check', () => {
	// Three invocations, one file: check.sh captures the app's log for the suite's own window with
	// `applog.py capture`, scans that captured file with `signal_scan.py`, and hands the same file to
	// `signal-to-row.py --check`, whose refusal fails the check. The capture path is built once and
	// used in all three places — a scan of a different file than the capture wrote would prove nothing.
	assert.match(
		checkSh,
		/applog\.py capture/,
		'ios/check.sh never runs `applog.py capture` — the app own unified log is not read',
	);
	assert.match(
		checkSh,
		/signal_scan\.py/,
		'ios/check.sh never scans the captured app log with signal_scan.py',
	);
	assert.match(
		checkSh,
		/signal-to-row\.py --check --log/,
		'ios/check.sh never asks signal-to-row.py --check to refuse a signal in the app log',
	);
	const paths = [...checkSh.matchAll(/applog\.py capture[\s\S]{0,400}?([^\s]+\.app\.log)/g)].map((m) => m[1]);
	assert.ok(paths.length >= 1, 'no captured app-log path found in ios/check.sh');
	for (const p of paths) {
		const uses = (checkSh.match(new RegExp(p.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'g')) ?? []).length;
		assert.ok(
			uses >= 3,
			`the captured path ${p} appears ${uses} time(s); capture, scan and ledger must share one file`,
		);
	}
});
