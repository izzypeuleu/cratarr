// The typed contract (SCENARIOS-S3 T2, 0.19): no server type is written by hand in the page. Every type the server sends or takes
// is generated from the server's own (ts-rs, lib/generated); api.ts declares only the page's own types and re-exports the rest.
// Elsewhere in web/src a hand copy is told by its use or its likeness: a type a call takes from the server (or the rules module)
// that no generator wrote, or one that is a generated type over again, by its name and most of its fields or by its shape alone
// (its keys, each value of the same kind: a `{from: number, to: number}` is no tag alias).
// Those still by hand are listed in typed-contract-left.txt ("<file under web/src> <type>"), a ratchet that only shrinks.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

const SRC = new URL('../src/', import.meta.url);
const read = (f: string) => readFileSync(new URL(f, SRC), 'utf8').replace(/\r\n/g, '\n');
const lib = (f: string) => read(`lib/${f}`);
const GEN = 'lib/generated/';
const files = readdirSync(SRC, { recursive: true })
  .map((x) => String(x).replace(/\\/g, '/'))
  .filter((f) => /\.(ts|svelte)$/.test(f) && !f.startsWith(GEN))
  .sort();
const generated = new Set(readdirSync(new URL(GEN, SRC)).filter((f) => f.endsWith('.ts')).map((f) => f.slice(0, -3)));

/** A declaration's body: from `at` to its `;` outside any brackets (an arrow's `=>` is no bracket); an interface's, to its
 *  closing brace. */
function bodyAt(src: string, at: number, braced: boolean): string {
  let depth = 0;
  for (let i = at; i < src.length; i++) {
    const c = src[i];
    if ('{[(<'.includes(c)) depth++;
    else if ('}])'.includes(c) || (c === '>' && src[i - 1] !== '=')) {
      depth--;
      if (braced && depth === 0) return src.slice(at, i + 1);
    } else if (c === ';' && depth === 0) return src.slice(at, i);
  }
  return src.slice(at);
}
const snake = (k: string) => k.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();
/** Each part of `text` between `sep`s at its top level (outside any brackets; an arrow's `=>` is no bracket). */
function topLevel(text: string, sep: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let cur = '';
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if ('{[(<'.includes(c)) depth++;
    else if ('}])'.includes(c) || (c === '>' && text[i - 1] !== '=')) depth--;
    if (sep.includes(c) && depth === 0) {
      parts.push(cur);
      cur = '';
    } else cur += c;
  }
  parts.push(cur);
  return parts;
}
/** A field's value by its kind: string, number, boolean, array, object, or '*' (a type by its name); null and undefined aside.
 *  Page and generated spellings agree (`T[]` and `Array<T>`). */
function valueKind(t: string): string {
  const kinds = new Set<string>();
  for (const p of topLevel(t, '|').map((x) => x.replace(/\s+/g, ''))) {
    if (p === '' || p === 'null' || p === 'undefined') continue;
    if (p.endsWith('[]') || /^(?:Array<|ReadonlyArray<|\[)/.test(p)) kinds.add('array');
    else if (p === 'string' || p === 'number' || p === 'boolean') kinds.add(p);
    else if (/^['"`]/.test(p)) kinds.add('string');
    else if (/^(?:\{|Record<|Partial<Record<)/.test(p)) kinds.add('object');
    else return '*';
  }
  return [...kinds].sort().join('|') || '*';
}
/** An object type's own fields, each with its type's text. */
function members(inner: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const part of topLevel(inner, ';,\n')) {
    const m = /^\s*(?:readonly\s+)?"?(\w+)"?\??\s*:([\s\S]*)$/.exec(part);
    if (m && !out.has(snake(m[1]))) out.set(snake(m[1]), m[2]);
  }
  return out;
}
/** A type's shape: a union of string literals' values, or an object's own keys (snake_case), each with its value's kind
 *  (`kinds`); none for anything else. */
function shapeOf(body: string): { kind: 'union' | 'object'; items: string[]; kinds: string[] } | null {
  const b = body.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/[^\n]*/g, '').trim();
  if (/^\|?\s*(['"][^'"]*['"]\s*\|\s*)*['"][^'"]*['"]$/.test(b)) {
    const items = [...b.matchAll(/['"]([^'"]*)['"]/g)].map((m) => m[1]).sort();
    return items.length >= 2 ? { kind: 'union', items, kinds: items } : null;
  }
  // One object, its first brace closing at its end: `{…} | {…}` is a union, no object's shape.
  if (!b.startsWith('{') || bodyAt(b, 0, true) !== b) return null;
  let inner = b.slice(1, -1).replace(/=>/g, '→');
  const fields = members(inner);
  for (let was = ''; was !== inner; ) {
    was = inner;
    inner = inner.replace(/\{[^{}]*\}|\([^()]*\)|\[[^[\]]*\]|<[^<>]*>/g, '');
  }
  const items = [...new Set([...inner.matchAll(/(?:^|[;,\n])\s*(?:readonly\s+)?"?(\w+)"?\??\s*:/g)].map((m) => snake(m[1])))].sort();
  const kinds = items.map((k) => `${k}:${fields.has(k) ? valueKind(fields.get(k)!) : '*'}`);
  return items.length >= 2 ? { kind: 'object', items, kinds } : null;
}
/** Two shapes' fields each of one kind; a type by its name ('*') may be any. */
const kindsAgree = (a: string[], b: string[]) => a.every((x, i) => x === b[i] || x.endsWith(':*') || b[i].endsWith(':*'));
type Decl = { file: string; name: string; shape: ReturnType<typeof shapeOf> };
function declsOf(file: string, src: string): Decl[] {
  return [...src.matchAll(/^[ \t]*(?:export )?(?:type|interface) (\w+)(?:<[^>\n]*>)?[ \t]*(=|extends|\{)/gm)].map((m) => ({
    file,
    name: m[1],
    shape: m[2] === 'extends' ? null : shapeOf(bodyAt(src, m.index! + m[0].length - (m[2] === '{' ? 1 : 0), m[2] === '{')),
  }));
}
const gen = new Map<string, Decl>();
for (const n of generated) {
  const d = declsOf(`${GEN}${n}.ts`, read(`${GEN}${n}.ts`)).find((x) => x.name === n);
  if (d) gen.set(n, d);
}
const key = (s: NonNullable<Decl['shape']>) => `${s.kind}:${s.items.join(',')}`;
/** Each generated shape and the types that have it (a few share one). */
const genShapes = new Map<string, string[]>();
for (const d of gen.values()) if (d.shape) genShapes.set(key(d.shape), [...(genShapes.get(key(d.shape)) ?? []), d.name]);

/** The types a call takes from the server, by path, or from the rules module (`this.json<T>`), in each page file but api.ts
 *  (a generic's one letter is none). */
const asked = new Set<string>();
for (const f of files.filter((f) => f !== 'lib/api.ts')) {
  const s = read(f);
  for (const m of s.matchAll(/\b\w+<([A-Z]\w*)(?:\[\])?>\(\s*[`'"]\//g)) asked.add(m[1]);
  for (const m of s.matchAll(/\.json\(\)\)? as ([A-Z]\w*)/g)) asked.add(m[1]);
  for (const m of s.matchAll(/\bthis\.json<([A-Z]\w*)>\(/g)) asked.add(m[1]);
}

/** Each hand copy of a server type in web/src, as "<file> <type>", and why. */
function copies(): Map<string, string> {
  const out = inlineAnswers();
  for (const f of files) {
    const all = declsOf(f, read(f));
    for (const d of all) {
      const at = `${f} ${d.name}`;
      if (f === 'lib/api.ts') {
        if (!(d.name in PAGE_OWN)) out.set(at, 'declared in api.ts');
        continue;
      }
      const g = gen.get(d.name);
      if (g?.shape && d.shape && g.shape.kind === d.shape.kind) {
        const shared = d.shape.items.filter((i) => g.shape!.items.includes(i)).length;
        if (shared >= 2 && shared * 2 > d.shape.items.length) out.set(at, `the generated ${d.name} again`);
      }
      const same = d.shape ? (genShapes.get(key(d.shape)) ?? []).filter((n) => kindsAgree(d.shape!.kinds, gen.get(n)!.shape!.kinds)) : [];
      if (same.length && !same.includes(d.name)) out.set(at, `the generated ${same.join(' or ')}'s shape`);
      if (asked.has(d.name) && d.name.length > 1) out.set(at, 'a server answer by hand');
    }
  }
  return out;
}

/** Each server answer typed inline where it is asked for (`request<{ … }>(`, the fetch helpers' own), as "<file> <name>()",
 *  `name` the function that asks: no type of the server's, generated or by hand, names it. */
function inlineAnswers(): Map<string, string> {
  const out = new Map<string, string>();
  for (const f of files) {
    const s = read(f);
    for (const m of s.matchAll(/\b(?:request|quietly|post|call)<\{/g)) {
      const before = s.slice(0, m.index);
      const named = [...before.matchAll(/export (?:const (\w+)\s*=|(?:async )?function (\w+))/g)].at(-1);
      out.set(`${f} ${named ? (named[1] ?? named[2]) : '?'}()`, 'a server answer typed inline');
    }
  }
  return out;
}

/** The server's types still declared by hand. */
const left = readFileSync(new URL('./typed-contract-left.txt', import.meta.url), 'utf8')
  .split(/\r?\n/)
  .map((l) => l.trim())
  .filter((l) => l && !l.startsWith('#'));

/** api.ts' own types, each with why it is no server type. */
const PAGE_OWN: Record<string, string> = {
  Moment: "the generated HomeMoment, or one this device works out with no weather (timeOnly, lib/momentHere)",
  Signal: "the proximity map's choice of a pair's closeness fields, picked from the generated ProximityLink by name",
  TrackEntity: "an alias composing the generated SubjectEntity with the track's generated properties",
  PlaylistEntity: "an alias composing the generated SubjectEntity with the playlist's generated properties",
  LibraryUse: "the Libraries part's own choice, a library's generated kind or two of the page's",
  Look: 'how a look for Cratarr fared (lib/reach), never sent',
  Playlist: "the generated PlaylistView, whose and shared optional for a source that does not say them (decision 0051)",
  Upcoming: "the generated UpcomingView with the lane the page's own player keeps (decisions 0033, 0036)",
  NowPlaying: "the generated NowPlayingView with the copy the page's own player streams, and its Upcoming",
  State: "the generated PlayingState with the page's NowPlaying and Playlist",
  PlayMode: "a playlist's Play bar's ways, the generated PlayHow but now",
  ShelfSource: "the generated AlbumsSource, its libraries optional for a device's own list (decision 0052)",
};

/** The server's enums the page names: each generated, so a value added on the server is one the page's build sees. */
const SERVER_ENUMS = [
  'PlayHow', 'Quantifier', 'TrackOrderKey', 'CrateFavourites', 'ExportFormat', 'ExportLayout', 'FieldKind', 'Quality',
  'IntakeCheckKey', 'ReferenceSource', 'Transport', 'WordKind', 'WordSource', 'SearchKind',
  'SimilaritySignal', 'SpotifyStatus', 'FileProblemKind', 'ScrobbleService', 'ImportedFrom',
];

test('T2: api.ts declares no type the generator writes', () => {
  const twice = declsOf('lib/api.ts', lib('api.ts')).filter((d) => generated.has(d.name)).map((d) => d.name);
  assert.deepEqual(twice, [], 'declared by hand beside lib/generated: re-export the generated one');
});

test('T2: no hand copy of a server type anywhere in the page but those the ratchet still lists', () => {
  const listed = new Set(left);
  const anew = [...copies()].filter(([at]) => !listed.has(at)).map(([at, why]) => `${at}: ${why}`);
  assert.deepEqual(anew, [], 'written by hand anew: use the generated type, or generate it (the list only shrinks)');
});

test('T2: the ratchet lists only copies still there, once each', () => {
  const now = copies();
  assert.deepEqual(left.filter((at) => !now.has(at)), [], 'gone, or no copy now: strike its line');
  assert.deepEqual(left.filter((at, i) => left.indexOf(at) !== i), [], 'listed twice');
});

test('T2: every server enum the page names is generated, or still on the ratchet', () => {
  const listed = new Set(left.map((at) => at.split(' ')[1]));
  const missing = SERVER_ENUMS.filter((t) => !generated.has(t) && !listed.has(t));
  assert.deepEqual(missing, [], 'neither in lib/generated nor listed');
});

test("T2: one CrateOrder: a crate's track order, the server's; the Crates page's own order is named apart", () => {
  assert.doesNotMatch(lib('prefs.svelte.ts'), /\b(?:type|interface) CrateOrder\b/, "prefs.svelte.ts' order has a name of its own");
});

test('T2, Play On and following: the report and the answers are the generated types', () => {
  assert.match(lib('playOnTarget.svelte.ts'), /const body: PlayerReport = \{/, "the player's report is the server's Report (B-M8)");
  const api = lib('api.ts');
  assert.match(api, /export const getPlayers = \(\) => quietly<PlayersAnswer>\(/, '/api/players');
  assert.match(api, /export const followOn = [^\n]*request<Following>\(/, 'following answers what it follows (A8)');
  for (const call of ['askForTrack', 'acceptRequest', 'declineRequest'])
    assert.match(api, new RegExp(`export const ${call} = [^\\n]*\\n?[^\\n]*request<QueueRequestAnswer>\\(`), `${call}: the request and where it stands (A8)`);
});

test("T2, a record's sheet: moving, replacing, deleting and its covers are the server's types", () => {
  const api = lib('api.ts');
  assert.match(api, /request<DeleteResult>\(`\$\{albumPath\(source, album\)\}\/delete`/, 'a delete answers its Undo and title');
  assert.match(api, /request<AlbumCovers>\(`\/api\/albums\//, "an album's covers");
  // A layout still learnt (PL1) is refused with its words, as any refusal but the year's.
  assert.doesNotMatch(lib('SeveralAlbums.svelte'), /p\.refused\?\.kind === 'other' \? p\.refused\.detail : ''/, "a learning refusal's words are said");
  // Replace and carry over is refused whole (T-COU-5): the preview has nothing carried to show.
  assert.doesNotMatch(lib('sheet/Record.svelte'), /swap\.carry/, 'no carried-over list the server never sends');
});

test("T2, accounts: one's own, the users, sign-ins, keys and Home Assistant answer the server's types", () => {
  const api = lib('api.ts');
  const answers: [string, string][] = [
    ['getMe', 'AccountView'],
    ['getUsers', 'UsersAnswer'],
    ['createUser', 'AccountView'],
    ['getPreferences', 'PreferencesView'],
    ['putPreference', 'Preference'],
    ['getMySettings', 'OwnSettingsAnswer'],
    ['putMySettings', 'OwnSettingsSaved'],
    ['getSubsonicAccounts', 'SubsonicAccounts'],
    ['getSignInRequired', 'SignInRequired'],
    ['setSignInRequired', 'SignInRequired'],
    ['newApiKey', 'NewKeyAnswer'],
    ['getApiKeys', 'KeysAnswer'],
    ['getHomeAssistant', 'HomeAssistantAnswer'],
    ['getAbout', 'AboutAnswer'],
    ['restartServer', 'RestartAnswer'],
  ];
  for (const [call, type] of answers)
    assert.match(api, new RegExp(`export const ${call} = [^\\n]*\\n?[^\\n]*(?:quietly|request|post)<${type}>\\(`), `${call} answers ${type}`);
  // The page lists sign-ins from one's account (`/api/me`, the Users panel): no call of its own to the sign-in list.
  assert.doesNotMatch(api, /\b(?:getSignedIn|signOutDevice)\b/, 'no call without a caller');
  // The device's own reading of the weather (Open-Meteo, for the moment rule) is named apart from Home Assistant's.
  assert.doesNotMatch(lib('moment.ts'), /\btype Weather\b/, "the moment rule's weather has a name of its own");
});

test("T2, the Settings page: the settings, a source's preview, Lidarr, naming and the status are the server's types", () => {
  const api = lib('api.ts');
  const answers: [string, string][] = [
    ['getStatus', 'StatusView'],
    ['getSettings', 'SettingsView'],
    ['getCatalogue', 'CatalogueStatus'],
    ['checkNaming', 'NamingView'],
    ['previewLidarr', 'LidarrView \\| null'],
    ['previewSource', 'SourceView'],
  ];
  for (const [call, type] of answers)
    assert.match(api, new RegExp(`export const ${call} = [^\\n]*\\n?[^\\n]*(?:quietly|request|post)<${type}>\\(`), `${call} answers ${type}`);
  assert.match(api, /export const previewLidarr = \(draft: LidarrConfig\)/, "Lidarr's draft is the server's LidarrConfig");
});

test("T2, the Settings page: the log, Play On, file facts, folders and the words' catalogue are the server's types", () => {
  const api = lib('api.ts');
  const answers: [string, string][] = [
    ['getLogLevels', 'LogLevels'],
    ['setLogLevels', 'LogLevels'],
    ['getPlayOnSettings', 'PlayOnSettingsView'],
    ['savePlayOnSettings', 'PlayOnSettingsView'],
    ['getFileFacts', 'FileFacts'],
    ['setFileFacts', 'FileFacts'],
    ['browseFolders', 'FolderListing'],
    ['folderStatus', 'FolderStatus'],
    ['getWordsCatalogue', 'WordsCatalogue'],
    ['setWordsKind', 'WordsOfKind'],
    ['setWordAliases', 'WordAliases\\[\\]'],
    ['mergeWord', 'WordAliases\\[\\]'],
  ];
  for (const [call, type] of answers)
    assert.match(api, new RegExp(`export const ${call} = [^\\n]*\\n?[^\\n]*(?:quietly|request|post)<${type}>\\(`), `${call} answers ${type}`);
  assert.match(api, /export const getLog = \(q: LogQuery\)[\s\S]{0,200}?quietly<LogRows>\(`\/api\/diagnostics\?/, "the log's rows and its query are the server's");
  assert.match(api, /export const savePlayOnSettings = \(s: PlayOnSettings\)/, "Play On's settings saved are the server's PlayOnSettings");
  for (const call of ['setWordsKind', 'setWordAliases', 'mergeWord'])
    assert.match(api, new RegExp(`export const ${call} = \\(kind: CatalogueKind,`), `${call} takes the server's CatalogueKind`);
});

test("T2, the Settings page: health, the imports, Last.fm's choice, the libraries and a track's words are the server's types", () => {
  const api = lib('api.ts');
  const answers: [string, string][] = [
    ['getHealthReport', 'HealthReport'],
    ['getRecordHealth', 'RecordHealth'],
    ['getImportSources', 'ImportSources'],
    ['getImport', 'ImportNow'],
    ['startImport', 'ImportStarted'],
    ['undoImport', 'ImportUndoneAnswer'],
    ['getLibraries', 'LibrariesView'],
    ['setTrackWords', 'TrackWords'],
  ];
  for (const [call, type] of answers)
    assert.match(api, new RegExp(`export const ${call} = [^\\n]*\\n?[^\\n]*(?:quietly|request|post)<${type}>\\(`), `${call} answers ${type}`);
  assert.match(api, /export const startImport = \(r: ImportRequest\)/, "an import asked is the server's ImportRequest");
  for (const call of ['importLastFm', 'previewLastFm'])
    assert.match(api, new RegExp(`export const ${call} = \\(user: string, key\\?: string, what\\?: LastFmWhat\\)`), `${call} takes the server's LastFmWhat`);
  assert.match(api, /export const setTrackWords = \(source: string, id: string, words: TrackWords\)/, "a track's words set are the server's TrackWords");
});

test("T2, a crate's definition: its conditions, their values, the editor's crate, the ids' names, the axes and a trait are the server's types", () => {
  const api = lib('api.ts');
  for (const type of ['Condition', 'CrateValue', 'Quantifier', 'CrateDef', 'CrateName', 'Axis', 'Trait'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, a crate: the list's crate, its favourites, its entity, the artists it leaves out and its fit are the server's types", () => {
  const api = lib('api.ts');
  for (const type of ['CrateView', 'CrateFavourites', 'CrateEntity', 'CrateArtists', 'CrateFit'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
  assert.match(api, /^export type \{ CrateView as Crate \};$/m, "the crates' list keeps its name for its readers");
});

test("T2, a list's answer: what it is, why it left things out, what keeps each out, its profile and a playlist's facts are the server's types", () => {
  const api = lib('api.ts');
  for (const type of ['FilterList', 'ListReason', 'ListBlocked', 'ListProfileData', 'PlaylistStats'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, a list's row: a playlist's (or crate's, album's, artist's) line and the work it performs are the server's types", () => {
  assert.match(lib('api.ts'), /^import type \{ PlaylistRow \} from '\.\/generated\/PlaylistRow';$/m, 'PlaylistRow is generated');
  assert.match(lib('works.ts'), /^import type \{ RowWork \} from '\.\/generated\/RowWork';$/m, "a row's work is generated");
  assert.match(lib('works.ts'), /^export type \{ RowWork as TrackWork \};$/m, "a row's work keeps its name for its readers");
});

test("T2, what plays: the state answer, the track playing, what comes next and how far it is are the server's types (family 6)", () => {
  const api = lib('api.ts');
  for (const type of ['PlayingState', 'NowPlayingView', 'UpcomingView', 'Progress'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, how it plays: a playlist sent to a player, how a play is asked, a player control and a track's gain are the server's types (family 6)", () => {
  const api = lib('api.ts');
  for (const type of ['PlayResult', 'PlayHow', 'Transport', 'GainView'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
  assert.match(api, /^export type PlayMode = Exclude<PlayHow, 'now'>;$/m, "a playlist's Play bar offers the server's ways but now");
});

test("T2, an album held twice: its copies, their tracks, how they compare and which to keep are the server's types (family 7)", () => {
  const api = lib('api.ts');
  for (const type of ['DuplicateAlbum', 'DuplicateTrack', 'DuplicateComparison', 'DuplicateGroup'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, a record's copies and its libraries: a copy, how an Incoming copy stands against another and a library as the list shows it are the server's types (family 7)", () => {
  const api = lib('api.ts');
  for (const type of ['AlbumCopy', 'Against', 'LibraryInfo'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, an album's use and a track's other versions are the server's types (family 7)", () => {
  const api = lib('api.ts');
  for (const type of ['AlbumUse', 'TrackVersion', 'TrackVersions'])
    assert.match(api, new RegExp(`^import type \\{ ${type} \\} from '\\./generated/${type}';$`, 'm'), `${type} is generated`);
});

test("T2, a playlist: the server's PlaylistView, whose and shared optional for a source that does not say (decision 0051)", () => {
  const api = lib('api.ts');
  assert.match(api, /^import type \{ PlaylistView \} from '\.\/generated\/PlaylistView';$/m, 'PlaylistView is generated');
  assert.match(api, /^export type Playlist = Omit<PlaylistView, 'owner' \| 'shared' \| 'mine'> & Partial<Pick<PlaylistView, 'owner' \| 'shared' \| 'mine'>>;$/m,
    "a playlist is the server's, with only what another source may not say made optional");
});
