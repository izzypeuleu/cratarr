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
//   5. the classification — every kind sits on exactly one of the visible/invisible lists, and a visible row
//      marked `Done:` also names a UI test body: a unit test does not prove a row a person can see (three
//      `Done:` rows shipped broken that way — no seek, no play/pause, one track queued twice).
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
 * A visible row needs the screen proven too: its column carries a `UI:` span with a body from the UI suite,
 * and an invisible row — one no screen can show — must not claim one.
 */
function proofProblems(id, name, middle, visible, bodies, uiTests) {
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
	// The UI half: a visible row is only proven when a person can see it, so its column names a body the UI
	// suite really has; an invisible row shows nothing on a screen and must not claim one.
	const uiSpan = column.match(/`UI: [^`]*`/)?.[0] ?? '';
	if (visible && !uiSpan) {
		problems.push(`${id} ${name} is visible and marked Done:, and names no \`UI: a\` body — no screen is proven`);
	}
	if (uiSpan) {
		const ui = uiSpan.replace(/^`UI: /, '').replace(/`$/, '').split(',').map((s) => s.trim()).filter(Boolean);
		// An empty span matches the regex above like any other, so it would otherwise pass as a proof that
		// names nothing at all — the exact lie the rule exists to stop, written in the shape the check expects.
		if (ui.length === 0) {
			problems.push(`${id} ${name} carries an empty \`UI:\` span; name the UI test body or drop the span`);
		}
		for (const proof of ui) {
			if (!uiTests.has(proof)) problems.push(`${id} ${name} says UI: ${proof}, and no such UI test body exists in ios/CratarrUITests`);
		}
		if (!visible) problems.push(`${id} ${name} is invisible and claims a \`UI:\` body; an invisible kind shows nothing on a screen`);
	}
	const rest = column.replace(span, '').replace(uiSpan, '');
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

/** Every UI test body `ios/CratarrUITests` has, by name — the proof a visible row must name. */
function uiBodies() {
	const suite = readdirSync(join(repo, 'ios', 'CratarrUITests'))
		.filter((name) => name.endsWith('.swift'))
		.map((name) => read(join('ios', 'CratarrUITests', name)))
		.join('\n');
	return new Set([...suite.matchAll(/^\s*func (test\w+)/gm)].map((m) => m[1]));
}

/**
 * The two classification lists `SPEC.md` keeps: which kinds a person can see without leaving the screen
 * they are on, and which only move data between the page and the app's own stores.
 */
function classification(text) {
	const names = (label) =>
		[...text.matchAll(new RegExp(`\\| \\*\\*${label}\\*\\* \\|([^|]*)\\|`, 'g'))]
			.flatMap((m) => [...m[1].matchAll(/`([a-z0-9_-]+)`/g)].map((n) => n[1]));
	const visible = names('visible');
	const invisible = names('invisible');
	// One row of a visible kind can still show nothing: a kind that travels both ways may have a dead direction
	// (KPT-12's app→page `export-save`, which the page has no handler for). The third list names those rows by id.
	const cell = text.match(/\| \*\*invisible rows of a visible kind\*\* \|([^|]*)\|/)?.[1] ?? '';
	const overrides = [...cell.matchAll(/`([A-Z]+-\d+)`/g)].map((m) => m[1]);
	return {
		visible: new Set(visible),
		invisible: new Set(invisible),
		overrides: new Set(overrides),
		// The raw lists too: a name repeated inside one list is invisible once it is a Set.
		raw: { visible, invisible, overrides },
	};
}

/** The sprints `ios/PLAN.md` lists, by id (`S0`, … `S9`). */
function sprints() {
	const plan = read('ios/PLAN.md');
	return new Set([...plan.matchAll(/^### (S\d+) —/gm)].map((m) => m[1]));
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
	const ui = uiBodies();
	const classLists = classification(spec());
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
		// The classification decides what a `Done:` is worth: visible needs a screen proven, invisible cannot
		// claim one, and a kind on neither list is a proof the guard cannot weigh at all. A `player` op row
		// names an op, not a kind; it inherits `player`'s classification, the way `isOpRow` maps it.
		const kind = contract.ops.player.includes(name) ? 'player' : name;
		// A named exception beats the kind: no screen reads that row, whatever the kind's other direction does.
		const visible = classLists.overrides.has(id)
			? false
			: classLists.visible.has(kind)
				? true
				: classLists.invisible.has(kind)
					? false
					: null;
		if (visible === null) {
			problems.push(`${id} ${kind} is on neither the visible nor the invisible list; the classification covers every kind`);
			continue;
		}
		if (mark.kind === 'done') problems.push(...proofProblems(id, name, middle, visible, bodies, ui));
		if (mark.kind === 'planned' && !sprints().has(mark.sprint)) {
			problems.push(`${id} ${name} says Planned: ${mark.sprint}, and ios/PLAN.md lists no such sprint`);
		}
	}
	assert.deepEqual(problems, [], `ios/SPEC.md:\n  ${problems.join('\n  ')}`);
});

test('every kind is classified visible or invisible, exactly once', () => {
	const text = spec();
	const { visible, invisible, raw } = classification(text);
	const both = Object.keys(kinds).filter((name) => visible.has(name) && invisible.has(name));
	const neither = Object.keys(kinds).filter((name) => !visible.has(name) && !invisible.has(name));
	assert.deepEqual(
		both,
		[],
		`the classification lists name these kinds both ways: ${both.join(', ')}`,
	);
	assert.deepEqual(
		neither,
		[],
		`the classification lists miss ${neither.length} kind(s): ${neither.join(', ')}`,
	);
	// A listed name the contract does not have is a kind nobody can send; the lists classify the contract.
	const unknown = [...visible, ...invisible].filter((name) => !kinds[name]);
	assert.deepEqual(unknown, [], `the classification lists ${unknown.join(', ')}, and the contract has no such kind`);
	// A name twice inside one list is hidden by the Set above; the row it would confuse is not.
	const repeated = ['visible', 'invisible', 'overrides'].filter(
		(label) => new Set(raw[label]).size !== raw[label].length,
	);
	assert.deepEqual(repeated, [], `the classification lists a name twice: ${repeated.join(', ')}`);
});

test('an invisible-row exception names a real row of a visible kind', () => {
	// The exception exists so a dead direction of a visible kind is not handed a screen it cannot reach. It is
	// only meaningful on such a row: elsewhere it would quietly take a screen away from a kind that shows one.
	const byId = new Map(rows(spec()).map((r) => [r.id, r]));
	const { visible, invisible, overrides } = classification(spec());
	const problems = [];
	for (const id of overrides) {
		const row = byId.get(id);
		if (!row) {
			problems.push(`${id} is named as an invisible row, and ios/SPEC.md has no such row`);
			continue;
		}
		const kind = contract.ops.player.includes(row.name) ? 'player' : row.name;
		if (!visible.has(kind) || invisible.has(kind)) {
			problems.push(`${id} (${row.name}) is named as an invisible row, and its kind is not a visible one`);
		}
	}
	assert.deepEqual(problems, [], `ios/SPEC.md:\n  ${problems.join('\n  ')}`);
});

test('an empty UI span is reported, not counted as a proof', () => {
	// `UI: ` with no name matches the span regex; treating it as present would let a visible row be `Done:`
	// with a proof that names nothing.
	const problems = proofProblems('X-0', 'fake', ' | `Done: testPlayResumes` `UI: ` ', true, testBodies(), uiBodies());
	assert.ok(
		problems.some((p) => p.includes('empty') && p.includes('UI')),
		`an empty UI span went unchecked (problems: ${JSON.stringify(problems)})`,
	);
});

test('a fake second test name fails the guard', () => {
	// The proof list lives inside one `Done:` span; a name after the first used to sit outside every match.
	// The row is invisible, so only the unit half is under test here.
	const bodies = testBodies();
	const middle = ' | `Done: testPlayResumes`, `testNoSuchTestAnywhere` ';
	const problems = proofProblems('X-0', 'fake', middle, false, bodies, uiBodies());
	assert.ok(
		problems.some((p) => p.includes('testNoSuchTestAnywhere')),
		`a fake second test name went unchecked (problems: ${JSON.stringify(problems)})`,
	);
});

test('a fake UI test name fails the guard', () => {
	// A visible row's `UI:` span is checked the same way as its `Done:` span: a name the UI suite does not
	// have is a proof nobody made, whatever the unit suite says.
	const bodies = testBodies();
	const middle = ' | `Done: testPlayResumes` `UI: testNoSuchUITestAnywhere` ';
	const problems = proofProblems('X-0', 'fake', middle, true, bodies, uiBodies());
	assert.ok(
		problems.some((p) => p.includes('testNoSuchUITestAnywhere')),
		`a fake UI test name went unchecked (problems: ${JSON.stringify(problems)})`,
	);
	assert.ok(
		!problems.some((p) => p.includes('no screen is proven')),
		`a visible row with a \`UI:\` span was asked for one it already carries (problems: ${JSON.stringify(problems)})`,
	);
});

test('every "not a message" obligation carries a mark, and a Planned names a real sprint', () => {
	// Some of the app's obligations never travel over `window.CratarrApp` — the tile it publishes, the page it
	// loads, the string it announces itself with — so `protocol/app.json` cannot list them and the row guard above
	// cannot see them. `ios/SPEC.md` gives them a table of their own, and the same rule: exactly one mark each, and
	// a `Planned:` naming a sprint `ios/PLAN.md` lists. A silent obligation is the defect that section exists for.
	const text = read('ios/SPEC.md');
	const section = text.match(/## Not a message — still the app's\n([\s\S]*?)\n## /)?.[1] ?? '';
	assert.ok(
		section.length > 0,
		"ios/SPEC.md has no 'Not a message — still the app's' section; the app's obligations outside the contract have no home",
	);
	const tableRows = [...section.matchAll(/^\| (NM-\d+) \|(.*)\|\s*$/gm)].map(([, id, rest]) => ({ id, rest }));
	assert.ok(tableRows.length > 0, 'the "Not a message" table has no rows');

	const marks = [/`Done: [^`]+`/, /`Planned: (S\d+)`/, /`parked`/, /`na`/];
	const bodies = testBodies();
	const uiTests = uiBodies();
	const problems = [];
	const idCount = new Map();
	for (const { id, rest } of tableRows) {
		idCount.set(id, (idCount.get(id) ?? 0) + 1);
		// `rest` spans three columns (what the app owes | why it waits | mark); only the last one carries a mark.
		const column = rest.slice(rest.lastIndexOf('|') + 1);
		const carried = marks.filter((pattern) => pattern.test(column));
		if (carried.length !== 1) {
			problems.push(
				`${id} carries ${carried.length} marks; a row carries exactly one (Done:, Planned: S<n>, parked, or na)`,
			);
			continue;
		}
		const done = column.match(/`Done: ([^`]*)`/);
		if (done) {
			const names = done[1].split(',').map((s) => s.trim()).filter(Boolean);
			if (names.length === 0) problems.push(`${id} carries an empty \`Done:\` span; name the test body or drop the span`);
			// A name from either suite is accepted on purpose: this table has no visible/invisible classification,
			// so a UI body cannot be told apart from a unit body here.
			for (const name of names) {
				if (!bodies.has(name) && !uiTests.has(name)) problems.push(`${id} says Done: ${name}, and no such test body exists`);
			}
		}
		const planned = column.match(/`Planned: (S\d+)`/);
		if (planned && !sprints().has(planned[1])) {
			problems.push(`${id} says Planned: ${planned[1]}, and ios/PLAN.md lists no such sprint`);
		}
	}
	const dupIds = [...idCount].filter(([, n]) => n > 1).map(([id]) => id);
	assert.deepEqual(dupIds, [], `ios/SPEC.md repeats "Not a message" row id(s): ${dupIds.join(', ')}`);
	assert.deepEqual(problems, [], `ios/SPEC.md:\n  ${problems.join('\n  ')}`);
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

	// The `player ops` line and the sentence that recounts the whole block: both state numbers of their own, and
	// both drifted while only the two direction lines were checked (`PB-1`/`PB-11` went `Done:` and the block still
	// said `done 0 · planned 23`). A stated count is a fact like any other, so a third of the block cannot be free
	// to rot.
	const ops = rows(text).filter(isOpRow);
	const opLine = text.match(/player ops\s+(\d+):\s+done (\d+) · planned (\d+)/);
	assert.ok(opLine, 'the tally block still states the player ops line, in the shape this guard reads');
	const opDone = ops.filter((r) => r.mark.kind === 'done').length;
	assert.deepEqual(
		{ rows: Number(opLine[1]), done: Number(opLine[2]), planned: Number(opLine[3]) },
		{ rows: ops.length, done: opDone, planned: ops.length - opDone },
		`ios/SPEC.md's player-ops tally does not match its own op rows (${ops.length} rows)`,
	);

	// `Counted from this file's own rows: 32 = 18 done + 9 planned + 2 parked + 3 na, and 24 = 10 + 6 + 4 + 4.`
	const counted = text.match(
		/Counted from this file's own rows: (\d+) = (\d+) done \+ (\d+) planned \+ (\d+) parked \+ (\d+) na, and (\d+) = (\d+) \+ (\d+) \+ (\d+) \+ (\d+)\./,
	);
	assert.ok(counted, 'the sentence that recounts the block is still written the way this guard reads it');
	const said = counted.slice(1).map(Number);
	const countedRows = (direction) => all.filter((r) => r.direction === direction);
	assert.deepEqual(
		[
			[said[0], said[1], said[2], said[3], said[4]],
			[said[5], said[6], said[7], said[8], said[9]],
		],
		['page→app', 'app→page'].map((direction) => {
			const list = countedRows(direction);
			const of = (kind) => list.filter((r) => r.mark.kind === kind).length;
			return [list.length, of('done'), of('planned'), of('parked'), of('na')];
		}),
		'ios/SPEC.md\'s recounted block does not match its own rows',
	);
});
