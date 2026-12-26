// The iOS spec, held to the contract and to the suite.
//
// Why this lives here and not in the iOS suite: `ios/CratarrTests` runs inside the app on a simulator and has no
// path to the repository — `ios-docs.test.ts` gives the same reason for the same choice, and `app-protocol.test.ts`
// already reads `protocol/app.json` from disk here.
//
// What it holds, and why each one is worth a case:
//   1. the population — every kind the page can send or the app must send has a row in `ios/SPEC.md`. The contract
//      is enumerated, so "is the app finished?" is a count; a kind nobody wrote down is the count going wrong
//      quietly, which is how the app reached 202 green tests with 30 of 32 incoming kinds unanswered.
//   2. the marks — one per row, `Done:` naming a test body the suite really has, `Planned:` naming a sprint
//      `ios/PLAN.md` really lists. A `Done:` over a test that does not exist is a lie with a number in front of it.
//   3. the ops — `player`'s 23 `op` values are not message kinds and would otherwise fall between the two lists.
//   4. the numbers — the counts `SPEC.md` states in prose are the counts its own rows give. That is the drift
//      `ios-docs.test.ts` case 5 was written for (both docs said 197 for two PRs after the suite had 202), applied
//      to the one file whose whole job is a number.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, '..', '..');
const read = (path) => readFileSync(join(repo, path), 'utf8');

const contract = JSON.parse(read('protocol/app.json'));
const kinds = contract.types;

/** A row of `SPEC.md`: `| ID | →/← | `kind` | what | mark |`. Ops carry underscores (`skip_favourites`). */
const ROW = /^\| ([A-Z]+-\d+) \| ([→←]) \| `([a-z0-9_-]+)` \|(.*)\|\s*$/gm;

/** A `player` op row names an op, not a message kind; the kind has a row of its own (`PB-25`). */
const isOpRow = (row) => /^PB-\d+$/.test(row.id) && contract.ops.player.includes(row.name);

/** Whether this kind can travel that way at all: the page for page→app, the app for app→page. */
const isLive = (row) =>
	row.direction === 'page→app' ? kinds[row.name]?.senders.page : kinds[row.name]?.senders.android;

function rows(spec) {
	return [...spec.matchAll(ROW)].map(([, id, arrow, name, middle]) => ({
		id,
		direction: arrow === '→' ? 'page→app' : 'app→page',
		name,
		mark: markOf(middle),
		line: `${id} ${name}`,
	}));
}

/** The mark a row carries: exactly one, and it must be one of the five. */
function markOf(middle) {
	const done = middle.match(/`Done: ([^`]+)`/);
	if (done) return { kind: 'done', proof: done[1] };
	const planned = middle.match(/`Planned: (S\d+)`/);
	if (planned) return { kind: 'planned', sprint: planned[1] };
	if (/`parked`/.test(middle)) return { kind: 'parked' };
	if (/`na`/.test(middle)) return { kind: 'na' };
	return { kind: 'unknown' };
}

const markCount = (middle) =>
	[/`Done: [^`]+`/, /`Planned: S\d+`/, /`parked`/, /`na`/].filter((r) => r.test(middle)).length;

/**
 * The proof problems a `Done:` row carries: every name in the span must be a test body the suite has, and
 * nothing may stray outside it — the whole proof list lives inside the one `Done:` span, so a name written
 * as a separate backticked token is a proof the guard cannot see (and would silently stop checking).
 */
function proofProblems(id, name, middle, bodies) {
	const problems = [];
	// `middle` spans the "what" and "proof" columns; only the proof column (after the last `|`) may carry marks.
	const column = middle.slice(middle.lastIndexOf('|') + 1);
	const span = column.match(/`Done: [^`]*`/)?.[0] ?? '';
	// A row marked Done: whose span is not in the last column would otherwise check nothing at all.
	if (!span) {
		problems.push(`${id} ${name} is marked Done: and no \`Done: a, b, c\` span sits in the proof column`);
	}
	for (const proof of span.replace(/^`Done: |`$/g, '').split(',').map((s) => s.trim())) {
		if (proof && !bodies.has(proof)) problems.push(`${id} ${name} says Done: ${proof}, and no such test body exists`);
	}
	const rest = column.replace(span, '');
	const stray = rest.match(/`([^`]+)`/);
	if (stray) problems.push(`${id} ${name} has a proof token outside the Done span: ${stray[0]} (put every proof name inside the one \`Done: a, b, c\` span)`);
	return problems;
}

const spec = () => {
	const path = 'ios/SPEC.md';
	assert.ok(existsSync(join(repo, path)), `${path} does not exist; the app's contract is unwritten`);
	return read(path);
};

/** Every test body the suite has, by name — the way `ios-docs.test.ts` counts them. */
function testBodies() {
	const suite = readdirSync(join(repo, 'ios', 'CratarrTests'))
		.filter((name) => name.endsWith('.swift'))
		.map((name) => read(join('ios', 'CratarrTests', name)))
		.join('\n');
	return new Set([...suite.matchAll(/^\s*func (test\w+)/gm)].map((m) => m[1]));
}

/** The sprints `ios/PLAN.md` lists, by id (`A`, `S0`, … `S9`). */
function sprints() {
	const plan = read('ios/PLAN.md');
	return new Set([...plan.matchAll(/^### (A|S\d+) —/gm)].map((m) => m[1]));
}

test('every live kind has a row, and every row is a live kind', () => {
	const all = rows(spec());
	const listed = new Map(
		all.filter((r) => !isOpRow(r)).map((r) => [`${r.direction} ${r.name}`, r]),
	);

	const missing = [];
	for (const [name, type] of Object.entries(kinds)) {
		// A kind is live when someone can send it: the page for page→app, the app for app→page.
		if (type.senders.page) missing.push(`page→app ${name}`);
		if (type.senders.android) missing.push(`app→page ${name}`);
	}
	const absent = missing.filter((key) => !listed.has(key));
	assert.deepEqual(
		absent,
		[],
		`ios/SPEC.md has no row for ${absent.length} live kind(s): ${absent.join(', ')}`,
	);

	// The Map above silently overwrites a duplicate (direction, name) row; say so instead of guessing which one wins.
	const firstOf = new Map();
	const dupes = [];
	for (const r of all) {
		if (isOpRow(r)) continue;
		const key = `${r.direction} ${r.name}`;
		if (firstOf.has(key)) dupes.push(`${key} has two rows: ${firstOf.get(key)} and ${r.id}`);
		else firstOf.set(key, r.id);
	}
	assert.deepEqual(dupes, [], `ios/SPEC.md rows a kind twice: ${dupes.join('; ')}`);

	const idCount = new Map();
	for (const r of all) idCount.set(r.id, (idCount.get(r.id) ?? 0) + 1);
	const dupIds = [...idCount].filter(([, n]) => n > 1).map(([id]) => id);
	assert.deepEqual(dupIds, [], `ios/SPEC.md repeats row id(s): ${dupIds.join(', ')}`);

	// And the other way: a row for something the contract does not have, or for the wrong direction, is a rule
	// nobody can keep.
	const wrong = all
		.filter((r) => !isOpRow(r))
		.filter((r) => !kinds[r.name] || !kinds[r.name].directions.includes(r.direction))
		.map((r) => `${r.line} (${r.direction}; the contract says ${kinds[r.name]?.directions ?? 'it does not exist'})`);
	assert.deepEqual(wrong, [], `ios/SPEC.md rows the contract does not support: ${wrong.join('; ')}`);
});

test('every row carries exactly one mark, and a Done names a test the suite has', () => {
	const bodies = testBodies();
	const problems = [];
	for (const match of spec().matchAll(ROW)) {
		const [, id, , name, middle] = match;
		if (markCount(middle) !== 1) {
			problems.push(`${id} ${name} carries ${markCount(middle)} marks; a row carries exactly one`);
			continue;
		}
		const mark = markOf(middle);
		if (mark.kind === 'unknown') {
			problems.push(`${id} ${name} has no mark (Done:, Planned: S<n>, parked, or na)`);
			continue;
		}
		if (mark.kind === 'done') problems.push(...proofProblems(id, name, middle, bodies));
		if (mark.kind === 'planned' && !sprints().has(mark.sprint)) {
			problems.push(`${id} ${name} says Planned: ${mark.sprint}, and ios/PLAN.md lists no such sprint`);
		}
	}
	assert.deepEqual(problems, [], `ios/SPEC.md:\n  ${problems.join('\n  ')}`);
});

test('a fake second test name fails the guard', () => {
	// The proof list lives inside one `Done:` span; a name after the first used to sit outside every match.
	const bodies = testBodies();
	const middle = ' | `Done: testPlayResumes`, `testNoSuchTestAnywhere` ';
	const problems = proofProblems('X-0', 'fake', middle, bodies);
	assert.ok(
		problems.some((p) => p.includes('testNoSuchTestAnywhere')),
		`a fake second test name went unchecked (problems: ${JSON.stringify(problems)})`,
	);
});

test('every player op has a row', () => {
	const listed = new Set(rows(spec()).filter((r) => r.id.startsWith('PB-')).map((r) => r.name));
	const absent = contract.ops.player.filter((op) => !listed.has(op));
	assert.deepEqual(absent, [], `ios/SPEC.md has no PB row for these ops: ${absent.join(', ')}`);
});

test('the counts the spec states are the counts its rows give', () => {
	const text = read('ios/SPEC.md');
	// Kind rows only: an op row is a `player` obligation, and a kind the contract says cannot travel this way is
	// not one of the 32 or the 23 the header counts.
	const all = rows(text).filter((r) => !isOpRow(r) && isLive(r));
	const by = (direction, kind) => all.filter((r) => r.direction === direction && r.mark.kind === kind).length;

	const declared = {
		'page→app': Object.values(kinds).filter((t) => t.directions.includes('page→app')).length,
		'app→page': Object.values(kinds).filter((t) => t.directions.includes('app→page')).length,
	};
	const live = {
		'page→app': Object.entries(kinds).filter(([, t]) => t.senders.page).length,
		'app→page': Object.entries(kinds).filter(([, t]) => t.senders.android).length,
	};

	// The header's own table: `| kinds, page → app | 36 | 32 |`.
	for (const [direction, label] of [['page→app', 'page → app'], ['app→page', 'app → page']]) {
		const row = text.match(new RegExp(`\\| kinds, ${label} \\| (\\d+) \\| (\\d+) \\|`));
		assert.ok(row, `the header table still states ${label}'s declared and live counts; if that changed, update this guard`);
		assert.deepEqual(
			[Number(row[1]), Number(row[2])],
			[declared[direction], live[direction]],
			`the header says ${label} has ${row[1]} declared / ${row[2]} live`,
		);
	}

	// The tally block, against the rows that give it: a stated count is a fact like any other.
	for (const [direction, label] of [['page→app', 'page → app'], ['app→page', 'app → page']]) {
		const line = text.match(
			new RegExp(`${label}\\s+(\\d+) declared, (\\d+) live:\\s+done (\\d+) · planned (\\d+) · parked (\\d+) · na (\\d+)`),
		);
		assert.ok(line, `${label}'s tally line is still written the way this guard reads it`);
		const [saidDeclared, saidLive, saidDone, saidPlanned, saidParked, saidNa] = line.slice(1).map(Number);
		assert.deepEqual(
			{ declared: saidDeclared, live: saidLive, done: saidDone, planned: saidPlanned, parked: saidParked, na: saidNa },
			{
				declared: declared[direction],
				live: live[direction],
				done: by(direction, 'done'),
				planned: by(direction, 'planned'),
				parked: by(direction, 'parked'),
				na: by(direction, 'na'),
			},
			`ios/SPEC.md's tally for ${label} does not match its own rows`,
		);
	}
});
