// The player's source guards (lib/localPlayer.svelte.ts). On iPhone and iPad this player runs on a ManagedMediaSource,
// which the browser detaches when the audio route changes (a car, a headset), on an interruption, and while the page is
// in the background: from then on every appendBuffer, addSourceBuffer, changeType, remove, abort and endOfStream on it
// throws InvalidStateError, whatever the track is. The guards are what keeps the player from writing into a source that
// is gone - and from reading it, or dropping audio out of it, either - so that appendTrack opens the stream again
// instead of taking each of the owner's 167 in one drive (2026-12-22) for a track that failed.
//
// No MediaSource exists in Node, and this page cannot be imported here anyway (its runes need Vite's compiler and a
// browser), so the guards are read as they are written: what is checked is that every call that throws on a closed
// source sits in a function that first asks whether the source is closed, that the stream is only ended while it is
// open, and that a source taken away is handled by the policy of lib/sourceRetry at the place the queue has got to. A
// later edit that drops a guard fails here, which is the whole point of reading the text.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = readFileSync(new URL('../src/lib/localPlayer.svelte.ts', import.meta.url), 'utf8');

/** The page as the reader has to see it: with its comments blanked, so that prose about a guard is not taken for the
 *  guard itself, and - for counting braces - the insides of strings and template literals blanked too, so that a `{` in
 *  a message or a mime type is not a block. Both keep every index and every line where it was. */
function stripped(strings: boolean) {
  const out = src.split('');
  const blank = (from: number, to: number) => {
    for (let k = from; k < to; k++) if (out[k] !== '\n') out[k] = ' ';
  };
  for (let i = 0; i < src.length; ) {
    const c = src[i];
    const d = src[i + 1];
    if (c === '/' && d === '/') {
      const end = src.indexOf('\n', i);
      blank(i, end < 0 ? src.length : end);
      i = end < 0 ? src.length : end;
    } else if (c === '/' && d === '*') {
      const end = src.indexOf('*/', i + 2);
      blank(i, end < 0 ? src.length : end + 2);
      i = end < 0 ? src.length : end + 2;
    } else if (strings && (c === "'" || c === '"')) {
      let k = i + 1;
      while (k < src.length && src[k] !== c) k += src[k] === '\\' ? 2 : 1;
      blank(i + 1, k);
      i = k + 1;
    } else if (strings && c === '`') {
      let k = i + 1;
      let depth = 0;
      while (k < src.length) {
        if (src[k] === '\\') k += 2;
        else if (src[k] === '$' && src[k + 1] === '{') {
          depth++;
          k += 2;
        } else if (depth && src[k] === '}') {
          depth--;
          k++;
        } else if (!depth && src[k] === '`') break;
        else k++;
      }
      blank(i + 1, k);
      i = k + 1;
    } else i++;
  }
  return out.join('');
}

/** The page with its comments blanked: what a check is read in. */
const code = stripped(false);
/** The same with strings blanked: what braces are counted in. */
const shape = stripped(true);

type Block = { start: number; open: number; end: number; header: string };

/** Every `{...}` in the page, with the header in front of it (`if (...)`, `function f(...)`, `try`); `header` is read
 *  from `code`, so a guard written in the header's condition is still there to be read. */
const blocks: Block[] = (() => {
  const found: Block[] = [];
  const open: number[] = [];
  for (let i = 0; i < shape.length; i++) {
    if (shape[i] === '{') open.push(i);
    else if (shape[i] === '}') {
      const at = open.pop();
      if (at === undefined) continue;
      let back = at - 1;
      while (back >= 0 && !';{}'.includes(shape[back]) && shape[back] !== '\n' && !(shape[back] === ')' && shape[back - 1] === '>')) back--;
      found.push({ start: back + 1, open: at, end: i, header: code.slice(back + 1, at).replace(/\s+/g, ' ').trim() });
    }
  }
  return found;
})();

/** A function's body: a block whose header is a `function`, or an arrow's (the page's `place` is one). */
const isFunction = (b: Block) => /\bfunction\b|=>\s*$/.test(b.header);

/** The innermost block around `at` - a function's or not: an `if`'s is what a guarded call sits in. */
const around = (at: number) =>
  blocks.filter((b) => b.open < at && at < b.end).sort((a, b) => a.open - b.open).pop();

/** The function `at` sits in, or undefined where it sits in none. */
const enclosing = (at: number): Block | undefined =>
  blocks.filter((b) => isFunction(b) && b.open < at && at < b.end).sort((a, b) => a.open - b.open).pop();

/** A function's text as it is written, header and all. */
const text = (b: Block) => code.slice(b.start, b.end + 1);

/** An index in `code` as the place a reader would name it: the function it is in, and the page's line. */
const where = (at: number) => `${enclosing(at)?.header ?? 'no function'} (line ${code.slice(0, at).split('\n').length})`;

/** Every index where `code` calls `needle`. */
const sites = (needle: string) => {
  const found: number[] = [];
  for (let at = code.indexOf(needle); at >= 0; at = code.indexOf(needle, at + 1)) found.push(at);
  return found;
};

/** The `function <name>` the page writes, by the name it is written with (its calls are at column 0 of the page). */
const named = (name: string): Block => {
  const at = code.indexOf(`function ${name}(`);
  assert.ok(at >= 0, `${name} is in the page's module`);
  const found = blocks.filter((b) => isFunction(b) && b.start <= at && at < b.open).sort((a, b) => b.open - a.open)[0];
  assert.ok(found, `${name} is written as a function with a body`);
  return found;
};

/** The check that the browser has not taken the source away: what every write into it must stand behind. */
const SOURCE_GUARD = /ms\?\.readyState === 'closed'/;

test('every append into the stream stands behind the check that the source is still there', () => {
  const appends = sites('.appendBuffer(');
  assert.ok(appends.length > 0, 'the page writes into its buffer nowhere: nothing here is guarded');
  for (const at of appends) {
    const fn = enclosing(at);
    assert.ok(fn, `an append into the buffer is outside every function: ${where(at)}`);
    assert.match(text(fn), SOURCE_GUARD, `an append into the buffer is not behind the check that the source is closed: ${where(at)}`);
  }
});

test('the one place that adds, retypes, drops from and aborts a buffer stands behind that same check', () => {
  const opens = sites('addSourceBuffer(');
  assert.equal(opens.length, 1, 'the buffer is added in one place');
  const place = enclosing(opens[0]);
  assert.ok(place, `addSourceBuffer is outside every function: ${where(opens[0])}`);
  assert.match(text(place), SOURCE_GUARD, 'the function that adds the buffer does not first ask whether the source is closed');
  // changeType and abort throw on a closed source as an append does, and this is the one function that calls them on the
  // buffer (`ctl.abort()` and a fetch's are another matter: those are not the stream's source).
  for (const needle of ['sb.changeType(', 'sb.abort('])
    for (const at of sites(needle)) assert.equal(enclosing(at), place, `${needle} is called outside that function: ${where(at)}`);
  // And it drops from the buffer too (an ended stream is opened where it stands by removing from it).
  assert.ok(
    sites('sb.remove(').some((at) => enclosing(at) === place),
    'the function that adds the buffer never drops from it: an ended stream is never opened again',
  );
});

test('the stream is ended only where it is open', () => {
  const ends = sites('.endOfStream(');
  assert.ok(ends.length > 0, 'the page ends its stream nowhere: nothing here is guarded');
  for (const at of ends) {
    const line = code.slice(code.lastIndexOf('\n', at) + 1, code.indexOf('\n', at));
    // Either the call's own line asks it, or the `if` the call sits in does.
    const guarded = /readyState === 'open'/.test(line) || /readyState === 'open'/.test(around(at)?.header ?? '');
    assert.ok(guarded, `the stream is ended without asking whether it is open: ${where(at)}`);
  }
});

test('a whole track landed clears the allowance, before the branch that counts a source taken away', () => {
  const track = text(named('appendTrack'));
  const cleared = track.indexOf('sourceTries = 0');
  assert.ok(cleared >= 0, 'appendTrack never clears sourceTries: a whole track in would not start the allowance afresh');
  const appended = track.lastIndexOf('appendBytes(');
  assert.ok(appended >= 0 && appended < cleared, 'the allowance is cleared before the track was appended');
  const caught = track.indexOf('} catch (');
  assert.ok(caught > cleared, 'the allowance is cleared after the catch: a track that failed would clear it too');
});

test('a source taken away is the policy module\'s to answer, asked with what the player reads of it', () => {
  assert.match(code, /import \{ nextTry \} from '\.\/sourceRetry'/, 'the player does not import nextTry from lib/sourceRetry');
  const track = text(named('appendTrack'));
  const asked = track.indexOf('nextTry(');
  assert.ok(asked >= 0, 'appendTrack handles a closed source without asking lib/sourceRetry');
  assert.match(
    track,
    /nextTry\(\{ readyState: ms\?\.readyState \?\? null, tries: sourceTries, at: at\?\.from \?\? null \}\)/,
    'nextTry is asked something other than the readyState the player reads, its tries, and where it would open at',
  );
  assert.ok(track.indexOf("how === 'reopen'") > asked, 'the answer is asked after the stream was already opened again');
});

/** The last place `needle` is written before `at`, inside the block `b`; -1 where it is written not at all. */
const written = (b: Block, at: number, needle: string) => {
  const found = code.slice(b.start, at).lastIndexOf(needle);
  return found < 0 ? -1 : b.start + found;
};

test('the readiness read that guards an end of stream is taken after the last await in front of it', () => {
  // A source can be taken away while the page waits for its buffer (lib/sourceRetry): a readiness read from before that
  // wait says nothing of the source the end of stream would be written into, and a stream that keeps failing there is
  // taken for a track that failed - or counted as a source gone at the allowance it never earned back.
  for (const at of sites('.endOfStream(')) {
    const fn = enclosing(at);
    assert.ok(fn, `an end of stream is outside every function: ${where(at)}`);
    const read = written(fn, at, 'readyState');
    assert.ok(read >= 0, `the stream is ended without asking whether it is open: ${where(at)}`);
    const waited = written(fn, at, 'await');
    assert.ok(
      read > waited,
      `the stream is ended on a readiness read taken before the last await in front of it: ${where(at)}`,
    );
  }
});

test('the allowance is given back only after the steps that can throw: the length read and the end of stream', () => {
  const track = text(named('appendTrack'));
  const cleared = track.indexOf('sourceTries = 0');
  assert.ok(cleared >= 0, 'appendTrack never clears sourceTries: a whole track in would not start the allowance afresh');
  assert.equal(track.split('sourceTries = 0').length - 1, 1, 'the allowance is cleared in more than one place');
  // Both are the last steps of a whole track, and both throw on a source the browser has taken away. Cleared before
  // them, a stream that keeps failing there has the allowance wiped by a track that never landed.
  for (const step of ['sb.buffered', '.endOfStream(']) {
    const at = track.indexOf(step);
    assert.ok(at >= 0, `${step} is not in appendTrack: the steps the allowance waits for have moved`);
    assert.ok(cleared > at, `the allowance is given back before ${step}: a failure there would wipe it`);
  }
});

test('a source taken away is opened again at the place the queue has got to, not at the track\'s top', () => {
  const track = text(named('appendTrack'));
  const branch = track.slice(track.indexOf("how === 'reopen'"));
  assert.match(branch, /sourceTries\+\+/, 'the reopen is not counted: the allowance would never run out');
  assert.match(
    branch,
    /fresh\(at\.index, at\.from, !local\.paused\)/,
    'the stream is not opened at the queue\'s own place and play state',
  );
});

test('a closed source is neither read for what it holds nor dropped from, so nothing throws on it', () => {
  // ahead() is what the player asks its buffer; read on a closed source it throws, and every answer would be a failure.
  const ahead = text(named('ahead'));
  assert.match(ahead, /readyState === 'closed'\) return 0/, 'ahead() reads a buffer the browser has taken away');
  // evict() drops played audio; one removal opens a closed or ended stream again.
  assert.match(text(named('evict')), /if \(ms\?\.readyState !== 'open'\) return;/, 'evict() drops audio from a stream that is not open');
});
