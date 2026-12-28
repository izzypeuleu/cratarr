// Tree hygiene: facts about the tree that git must not offer a lane to commit.
//
// A run of the iOS signal tools (`ios/signal_scan.py`, `ios/signal-to-row.py`) leaves an
// `ios/__pycache__/` directory behind, and nothing in the tree ignored it — so a lane's
// `git add -A` could sweep a .pyc into a commit. Each of these is asserted here:
//   1. the .pyc the Python signal tools leave in `ios/__pycache__/` is ignored by git;
//   2. a stray .pyc anywhere in the tree (e.g. `web/tests/__pycache__/`) is ignored too.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');

test('a run of the iOS tools leaves a __pycache__ that git refuses to offer', () => {
	const run = spawnSync('git', ['check-ignore', '-q', '--no-index', 'ios/__pycache__/signal_scan.cpython-312.pyc'], { cwd: repo });
	assert.equal(
		run.status,
		0,
		`git check-ignore exited ${run.status}: ios/__pycache__/ (left behind by a run of the iOS signal `
			+ 'tools, signal_scan.py and signal-to-row.py) is not ignored — a lane staging with `git add -A` can commit a .pyc',
	);
});

test('a stray .pyc anywhere in the tree is ignored too', () => {
	const run = spawnSync('git', ['check-ignore', '-q', '--no-index', 'web/tests/__pycache__/x.pyc'], { cwd: repo });
	assert.equal(
		run.status,
		0,
		`git check-ignore exited ${run.status}: a stray .pyc under web/tests/__pycache__/ is not ignored — `
			+ 'bytecode anywhere in the tree can be swept into a commit',
	);
});
