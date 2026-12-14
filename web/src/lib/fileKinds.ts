// The files' kinds of problem as the Files part lists them (decision 0063): a plain module, so the page's tests read it.
import type { FileProblem } from './api';

/** Each kind's list: its title and hint, keyed by the server's kinds (FileProblemKind), so a kind without one fails the build. A
 *  broken seek table's words are Health's report's and its length fix's. */
const WORDS: Record<FileProblem['kind'], { title: string; hint: string }> = {
  broken: { title: "Files that can't be read", hint: 'Not readable as audio at all. Usually a damaged or incomplete file; replace it.' },
  damaged_tag: {
    title: 'Files with a damaged tag',
    hint: 'One tag field is broken and was skipped; the music and the other tags are fine. Saving the tags again in a tag editor fixes it.',
  },
  no_tags: { title: 'Files without tags', hint: 'No artist, title or other tags at all.' },
  no_length: { title: 'Files without a length', hint: "The audio's length could not be read." },
  bad_seektable: {
    title: 'Files with a broken seek table',
    hint: 'Its seek table sends a far seek to the wrong place, so the track ends early. Its fix takes the table out; the audio is untouched.',
  },
};

/** The files' kinds of problem, each its own list in the Files part, in the server's order. */
export const FILE_KINDS: { kind: FileProblem['kind']; title: string; hint: string }[] = (Object.keys(WORDS) as FileProblem['kind'][]).map(
  (kind) => ({ kind, ...WORDS[kind] }),
);
