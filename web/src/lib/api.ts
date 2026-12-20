import { loopHeld } from './loopGuard';
import type { PlaylistFavoriteAnswer } from './generated/PlaylistFavoriteAnswer';
import type { PlaylistRowsAnswer } from './generated/PlaylistRowsAnswer';
import type { PlaylistTracksAnswer } from './generated/PlaylistTracksAnswer';
import type { CoverRef } from './generated/CoverRef';
import type { ManyRows } from './generated/ManyRows';
import type { FromQueue } from './generated/FromQueue';
import type { TrackInfoAnswer } from './generated/TrackInfoAnswer';
import type { FavoriteTracksAnswer } from './generated/FavoriteTracksAnswer';
import type { TrackPlayedAnswer } from './generated/TrackPlayedAnswer';
import type { ResumeAnswer } from './generated/ResumeAnswer';
import type { FreshIds } from './generated/FreshIds';
import type { PlaysAnswer } from './generated/PlaysAnswer';
import type { Repaired } from './generated/Repaired';
import type { UndoReply } from './generated/UndoReply';
import type { SourcesAnswer } from './generated/SourcesAnswer';
import type { LidarrOptions } from './generated/LidarrOptions';
import type { LastfmUndone } from './generated/LastfmUndone';
import type { HistoryRemoved } from './generated/HistoryRemoved';
import type { CommandAnswer } from './generated/CommandAnswer';
import type { NextAnswer } from './generated/NextAnswer';
import type { DiscoverArtistAlbumsAnswer } from './generated/DiscoverArtistAlbumsAnswer';
import type { PreviewBandcampAnswer } from './generated/PreviewBandcampAnswer';
import type { VisualsSaved } from './generated/VisualsSaved';
import type { LabelFavoriteAnswer } from './generated/LabelFavoriteAnswer';
import type { AlbumFavoriteAnswer } from './generated/AlbumFavoriteAnswer';
import type { Applied } from './generated/Applied';
import type { MarkClassicalAnswer } from './generated/MarkClassicalAnswer';
import type { ClassicalMark } from './generated/ClassicalMark';
import type { QueueLane } from './generated/QueueLane';
import { shared } from './asksShared';
import { lookAgainAfter } from './recordPage';
import type { ByHand } from './generated/ByHand';
import type { ErrorBody } from './generated/ErrorBody';
import type { CreditOffer } from './generated/CreditOffer';
import type { ArtistPicks } from './generated/ArtistPicks';
import type { HandCredited } from './generated/HandCredited';
import type { ArtistJoined } from './generated/ArtistJoined';
import type { ArtistsKeptApart } from './generated/ArtistsKeptApart';
import type { ConnectionStates } from './connectionStates';
import type { SubjectEntity } from './generated/SubjectEntity';
import type { TrackProperties } from './generated/TrackProperties';
import type { TrackShown } from './generated/TrackShown';
import type { PlaylistProperties } from './generated/PlaylistProperties';
import { trackQuery, type TrackPlace } from './subjectSheet';
import { accountKey, signOutOwed } from './account';
import { track } from './progress.svelte';
import { keepAndTry, later as outbox, laterKey } from './later.svelte';
import { heartKey, heartsWaiting } from './outbox';
import { cue } from './queueCue.svelte';
import { coverStamps } from './coverStamps.svelte';
import { coverKey, coverRounds, localCovers } from './localCovers.svelte';
import { isServerSource, serverAlbumCoverUrl, serverMode, serverSearch, serverSource } from './serverMode.svelte';
import { asksSignIn, notReached, reached, refused, refusedFor, sayHeld, toSignIn, unreached, keptAnswer } from './reach.svelte';
import { deviceCrate, deviceCrateRows, deviceCrates, deviceCrateTempo, devicePick, devicePlaylistRows, devicePlaylists } from './deviceAnswers.svelte';
import { cratarrBusy } from './waiting.svelte';
import { deviceAlbums, deviceArtist, deviceRecord, deviceSearch, readsNow } from './deviceIndex.svelte';
import { asksWithin, curveBody, curveQuery, type CurveAsk } from './likeCurveAsk';
import type { PlaylistOp } from './playlistOps';
import type { Changes } from './changeLog';
import type { Floor } from './room';
import { artistAsk } from './artistIds';
import { serverSaid, shown } from './pageLog';
import { Said } from './said';

/** What a page says while Cratarr is out of reach (lib/reach.svelte.ts). */
export const UNREACHED = 'Cannot reach the Cratarr server';
/** Out of reach, and none of what was asked for is on this device (lib/away's pick). */
export const NOT_HERE = 'Not on this device';
/** A playlist (the server's PlaylistView): whose it is, whether it is shared and whether it is the account's own (decision
 *  0051) are optional here alone, as a Jellyfin's or a Subsonic server's playlists (lib/serverMode) say none of them and
 *  the device's copy only `mine`; Cratarr always sends all three. */
import type { PlaylistView } from './generated/PlaylistView';
export type Playlist = Omit<PlaylistView, 'owner' | 'shared' | 'mine'> & Partial<Pick<PlaylistView, 'owner' | 'shared' | 'mine'>>;

/** A playlist's sync: "shared" (with everyone), or its copy in an account. */
import type { SyncLink } from './generated/SyncLink';
export type { SyncLink as Link };


/** What plays (the server's state answer, PlayingState): the track playing (NowPlayingView), what comes next (UpcomingView)
 *  and how far it is (Progress). The page's own player builds them too, and adds what only it knows: the copy it streams
 *  (`from`, its queue's Play from) and each next track's lane (`next`: added by hand, ahead of the album or playlist,
 *  decision 0033; `radio`: Radio's inserts; `autoplay`: Autoplay's, after everything, decision 0036). */
import type { PlayingState } from './generated/PlayingState';
import type { NowPlayingView } from './generated/NowPlayingView';
import type { UpcomingView } from './generated/UpcomingView';
import type { Progress } from './generated/Progress';
export type { Progress };
export type Upcoming = UpcomingView & { lane?: QueueLane };
export type NowPlaying = Omit<NowPlayingView, 'upcoming'> & { from?: string; upcoming: Upcoming[] };
export type State = Omit<PlayingState, 'now_playing' | 'playlists'> & { now_playing: NowPlaying | null; playlists: Playlist[] };

/** The server's answer refused, in its words (lib/said). `generic`: no words from the server, only its status; callers say
 *  what failed instead (lib/said's errorWords). `status`: the server's answer, where it gave one (a caller that tells a 404
 *  from a 409 reads it). `superseded`: a newer ask from the same place took its place (FB4: the server's `superseded`). */
export class ApiError extends Said {
  constructor(
    message: string,
    generic = false,
    readonly status?: number,
    readonly superseded = false,
  ) {
    super(message, generic);
  }
}
/** It failed for no other reason than that Cratarr did not answer. */
export const notAnswered = (e: unknown) => e instanceof ApiError && e.message === UNREACHED;
/** A newer ask from the same place took its place (FB4): no failure; the newer one answers. */
export const superseded = (e: unknown) => e instanceof ApiError && e.superseded;

/** A request the user is waiting for: counted for the progress bar (lib/progress.svelte.ts). */
function request<T>(path: string, init?: RequestInit): Promise<T> {
  return track(fetchJson<T>(path, init));
}

/** A request in the background (polling, checks while typing): no progress bar, and a hard limit (`watch.mostMs`). */
function quietly<T>(path: string, init?: RequestInit): Promise<T> {
  // Not while a refusal holds them back (lib/reach): each would be one more knock on a ban. Why, said in the console once a hold
  // (RC01: the desktop shell's log keeps it).
  if (refusedFor() > 0) {
    sayHeld();
    return Promise.reject(new ApiError(UNREACHED));
  }
  return fetchJson<T>(path, init, true);
}

/** A request that has waited `afterMs` for its answer's start asks whether Cratarr answers at all (its health, within `probeMs`):
 *  a network that drops what is sent never fails a request, it only never answers (0.16.0 on the tablet, 2026-11-08: the app
 *  opened with Cratarr out of reach and Home loaded for good; in the app no service worker gives up for it). An answer: Cratarr
 *  is there and busy, and it waits on, asking again each `afterMs`. A refused connection, a network error or the proxy's bare
 *  status: Cratarr is out of reach, the request is let go and the page goes on as away.
 *  RC01 (production, 2026-11-18: Fetch said it could not reach Cratarr while it answered in 1.5 to 5.6 s; 0.16.2's desktop app
 *  after a sleep: "unreachable" for hours, a request on a connection dead since the sleep waiting for ever while the health
 *  check answered on a new one):
 *  - a health check with no answer within `probeMs` proves nothing, as a busy Cratarr's can take that long too: it is asked
 *    again, and only a request that heard nothing for `silentMs` is let go as out of reach (the silent network's wait, bounded);
 *  - a background request (`quietly`: polls, checks) has a hard limit, `mostMs`, even while Cratarr answers: let go then as
 *    busy, not away (`TooLong`), so no poll that waits for it waits for ever. */
export const watch = { afterMs: 5_000, probeMs: 4_000, silentMs: 15_000, mostMs: 60_000 };
/** How a look for Cratarr fared: it answered; it is not there; or no answer within `probeMs`, which says nothing either way. */
type Look = 'there' | 'away' | 'slow';
let probing: Promise<Look> | null = null;
/** Whether Cratarr answers now: one health check at a time, however many requests wait. */
function answers(): Promise<Look> {
  probing ??= fetch('/api/health', { cache: 'no-store', signal: AbortSignal.timeout(watch.probeMs) })
    .then(
      (r): Look => (notReached(r.status) ? 'away' : 'there'),
      (e): Look => ((e as { name?: string } | null)?.name === 'TimeoutError' ? 'slow' : 'away'),
    )
    .finally(() => (probing = null));
  return probing;
}
/** A background request let go at its hard limit with Cratarr there: busy, not away (RC01). */
export class TooLong extends Error {}
/** What such a request fails with: no words of its own (its caller says what failed), and never "out of reach". */
export const TOO_LONG = 'Cratarr took too long to answer';
/** It failed only because Cratarr, there and busy, took longer than a background request waits (RC01). */
export const tookTooLong = (e: unknown) => e instanceof ApiError && e.message === TOO_LONG;
/** `fetch`, let go where Cratarr turns out not to answer while it waits (`watch`); a background one at its hard limit too. */
function watched(path: string, init?: RequestInit, background = false): Promise<Response> {
  const gone = new AbortController();
  const signal = init?.signal ? AbortSignal.any([init.signal, gone.signal]) : gone.signal;
  return new Promise<Response>((resolve, reject) => {
    let done = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let most: ReturnType<typeof setTimeout> | undefined;
    /** Counted among those waiting on a busy Cratarr (lib/waiting), from its first look that found it there till it ends. */
    let busy = false;
    /** When Cratarr was last heard from: the request's start, then each look it answered. */
    let heard = Date.now();
    const settle = () => {
      done = true;
      clearTimeout(timer);
      clearTimeout(most);
      if (busy) cratarrBusy.asks--;
      busy = false;
    };
    const letGo = (why: Error) => {
      if (done) return;
      settle();
      gone.abort();
      reject(why);
    };
    const look = () => {
      timer = setTimeout(() => {
        void answers().then((was) => {
          if (done) return;
          if (was === 'there') {
            heard = Date.now();
            if (!busy) cratarrBusy.asks++;
            busy = true;
            return look();
          }
          if (was === 'away' || Date.now() - heard >= watch.silentMs) return letGo(new TypeError('Cratarr does not answer'));
          look();
        });
      }, watch.afterMs);
    };
    look();
    if (background) most = setTimeout(() => letGo(busy ? new TooLong(path) : new TypeError('Cratarr does not answer')), watch.mostMs);
    fetch(path, { ...init, signal }).then(
      (r) => {
        if (done) return;
        settle();
        resolve(r);
      },
      (e) => {
        if (done) return;
        settle();
        reject(e);
      },
    );
  });
}

/** An answer that what it is worked out from is being prepared (SCENARIOS-S3.1: the crate facts not built yet, a fresh server's first
 *  moments): no failure, nothing to show yet. */
const isPreparing = (v: unknown): boolean => {
  if (!v || typeof v !== 'object') return false;
  const o = v as Record<string, unknown>;
  return o.preparing === true && Object.keys(o).length === 1;
};

/** Waits `ms`, or until `signal` aborts (then rejects as the abort, so a view's newer ask never has an older one asking behind it). */
function waitOrAbort(ms: number, signal?: AbortSignal | null): Promise<void> {
  return new Promise((resolve, reject) => {
    const aborted = () => reject(signal?.reason instanceof DOMException ? signal.reason : new DOMException('Aborted', 'AbortError'));
    if (signal?.aborted) return aborted();
    const t = setTimeout(() => {
      signal?.removeEventListener('abort', stop);
      resolve();
    }, ms);
    const stop = () => {
      clearTimeout(t);
      aborted();
    };
    signal?.addEventListener('abort', stop, { once: true });
  });
}

/** `fetchOnce`, asked again while the answer says it is being prepared (SCENARIOS-S3.1), on a record's look-again backoff: the caller's
 *  promise stays pending, so every view keeps its own loader and needs no word of it. Its caller's abort ends the wait at once. */
async function fetchJson<T>(path: string, init?: RequestInit, background = false): Promise<T> {
  for (let n = 0; ; n++) {
    const answer = await fetchOnce<T>(path, init, background);
    if (!isPreparing(answer)) return answer;
    await waitOrAbort(lookAgainAfter(n), init?.signal);
  }
}

/** A background request let go at its hard limit, told to the server's log as the page's other shown errors are (#6, SCENARIOS-LOG
 *  LOG.2): the words shown, the method and the address it waited for (its query left out: what was asked for is no part of a
 *  line), and how long it waited. */
function gaveUp(path: string, init?: RequestInit) {
  const address = path.split(/[?#]/)[0];
  shown(`${TOO_LONG} (${init?.method ?? 'GET'} ${address}, ${watch.mostMs / 1000} s)`, 'Background request');
}

async function fetchOnce<T>(path: string, init?: RequestInit, background = false): Promise<T> {
  if (loopHeld(path, init)) throw new ApiError('Asked too often', true);
  // A sign-out owed (lib/account): nothing is asked under a session that is over, what one taps either.
  if (signOutOwed()) {
    unreached();
    throw new ApiError(UNREACHED);
  }
  let res: Response;
  try {
    res = await watched(path, init, background);
  } catch (e) {
    // Aborted by whoever asked (a view's newer ask, SCENARIOS-0181.10): no failure, and no sign Cratarr is out of reach.
    if (init?.signal?.aborted) throw init.signal.reason instanceof DOMException ? init.signal.reason : new DOMException('Aborted', 'AbortError');
    // Let go at its hard limit with Cratarr there: busy, not away (RC01); its caller says what failed. No answer of the server's
    // says it: told to its log here (#6).
    if (e instanceof TooLong) {
      gaveUp(path, init);
      throw new ApiError(TOO_LONG, true);
    }
    unreached();
    throw new ApiError(UNREACHED);
  }
  if (asksSignIn(res)) {
    toSignIn();
    throw new ApiError(UNREACHED);
  }
  if (!res.ok) {
    let message: string | null = null;
    let newer = false;
    try {
      // A refusal's one body (the server's ErrorBody); partial, as a proxy in between may answer something else.
      const body: Partial<ErrorBody> = await res.json();
      if (typeof body.error === 'string') message = body.error;
      newer = body.superseded === true;
    } catch {
      /* no words from the server */
    }
    if (!message && (res.status === 403 || res.status === 401)) refused();
    if (!message && notReached(res.status)) {
      unreached();
      throw new ApiError(UNREACHED);
    }
    reached();
    // Its words are its log line's (LOG.1): a page showing them sends nothing of its own (lib/pageLog). A superseded ask is no
    // failure, and nothing shows it.
    if (message && !newer) serverSaid(message);
    throw message ? new ApiError(message, false, res.status, newer) : new ApiError(`Server returned ${res.status}`, true, res.status);
  }
  // Its last copy, the server out of reach (public/sw.js): shown, and said to be offline. The album list's copy shown at once says
  // nothing either way: taken for an answer, it would undo every look that found Cratarr gone.
  if (res.headers.get('X-Cratarr-Kept')) keptAnswer();
  else if (!res.headers.get('X-Cratarr-Copy')) reached();
  if (res.status === 204) return undefined as T;
  return res.json() as Promise<T>;
}

/** The one door for what a page reads (docs/explanation/architecture.md: Reads): from Cratarr, or from this device once lib/deviceIndex says so,
 *  and no page asks which. `fromDevice` answers null where the device has nothing to say: the read then goes where any other
 *  read goes, to a last copy or the one out of reach line. */
export async function read<T>(fromServer: () => Promise<T>, fromDevice: () => Promise<T | null>): Promise<T> {
  if (readsNow().from === 'device') {
    const here = await fromDevice().catch(() => null);
    if (here !== null) return here;
  }
  return fromServer();
}

/** A change through the outbox (lib/later, decision 0085 step 3): kept on this device first, then tried with its op id
 *  and its time; not reached, it waits in order and is sent when Cratarr answers again, `answer` standing for Cratarr's
 *  meanwhile. While others wait, it waits behind them. */
async function later<T>(path: string, init: RequestInit, answer: () => T): Promise<T> {
  const type = new Headers(init.headers).get('Content-Type');
  const op = { key: laterKey(), method: init.method ?? 'POST', path, body: typeof init.body === 'string' ? init.body : null, type, at: Date.now() };
  const r = await keepAndTry(
    op,
    (headers) => fetchJson<T>(path, { ...init, headers }),
    notAnswered,
  );
  return r ? r.value : answer();
}
const laterJson = <T>(path: string, body: unknown, answer: () => T, method = 'POST') =>
  later<T>(path, { method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }, answer);

/** `source`: follow that source; absent: whichever started playing most recently. */
const follow = (source?: string) => (source ? `?source=${encodeURIComponent(source)}` : '');

export const getState = (source?: string) => quietly<State>(`/api/state${follow(source)}`);

// Cratarr's players' messages (Play On, decision 0031), as the server's own types say them (0.10: one protocol,
// generated from the Rust by ts-rs into lib/generated): a track as they hold it, a player's view, a device's audio
// output, a queue in its list and its link (decision 0045); what can be asked of one and what one reports.
import type { TrackInfo } from './generated/TrackInfo';
import type { CrateStats } from './generated/CrateStats';
import type { ExcludedArtist } from './generated/ExcludedArtist';
import type { NotArtist } from './generated/NotArtist';
import type { Answer } from './generated/Answer';
import type { Permissions } from './generated/Permissions';
import type { WorkRecording } from './generated/WorkRecording';
import type { WorkView } from './generated/WorkView';
import type { TrackFile } from './generated/TrackFile';
import type { PhotoCredit } from './generated/PhotoCredit';
import type { RequestMark } from './generated/RequestMark';
import type { WordKind } from './generated/WordKind';
import type { WordSource } from './generated/WordSource';
import type { WordOf } from './generated/WordOf';
export type { TrackInfo, CrateStats, ExcludedArtist, NotArtist, Answer, Permissions, WorkRecording, WorkView, TrackFile, PhotoCredit, RequestMark, WordKind, WordSource, WordOf };
import type { FollowLeader } from './generated/FollowLeader';
import type { LeaderPlayer } from './generated/LeaderPlayer';
import type { Follower } from './generated/Follower';
import type { Asker } from './generated/Asker';
import type { QueueRequest } from './generated/QueueRequest';
import type { QueueRequestState } from './generated/QueueRequestState';
import type { QueueRequestAnswer } from './generated/QueueRequestAnswer';
import type { Following } from './generated/Following';
import type { PlayersAnswer } from './generated/PlayersAnswer';
export type { FollowLeader, LeaderPlayer, Follower, Asker, QueueRequest, QueueRequestState, QueueRequestAnswer, Following, PlayersAnswer };
import type { KeepPreview } from './generated/KeepPreview';
import type { KeepRefused } from './generated/KeepRefused';
import type { KeepResult } from './generated/KeepResult';
import type { DeleteResult } from './generated/DeleteResult';
import type { MoveTo } from './generated/MoveTo';
import type { ReplacePreview } from './generated/ReplacePreview';
import type { ReplaceRefused } from './generated/ReplaceRefused';
import type { ReplaceCovers } from './generated/ReplaceCovers';
import type { TagDiff } from './generated/TagDiff';
import type { ReplaceBody } from './generated/ReplaceBody';
import type { AlbumCovers } from './generated/AlbumCovers';
import type { CoverCandidate } from './generated/CoverCandidate';
import type { CoverCurrent } from './generated/CoverCurrent';
export type { KeepPreview, KeepRefused, KeepResult, DeleteResult, MoveTo, ReplacePreview, ReplaceRefused, ReplaceCovers, TagDiff, ReplaceBody, AlbumCovers, CoverCandidate, CoverCurrent };
export type { QueueTrack } from './generated/QueueTrack';
export type { PlayOnPlayer } from './generated/PlayOnPlayer';
export type { AudioOutput } from './generated/AudioOutput';
export type { QueueItem } from './generated/QueueItem';
import type { AboutAnswer } from './generated/AboutAnswer';
import type { AccountDevice } from './generated/AccountDevice';
import type { AccountSession } from './generated/AccountSession';
import type { AccountView } from './generated/AccountView';
import type { ApiKey } from './generated/ApiKey';
import type { HomeAssistantAnswer } from './generated/HomeAssistantAnswer';
import type { KeysAnswer } from './generated/KeysAnswer';
import type { NewKeyAnswer } from './generated/NewKeyAnswer';
import type { OwnSettingsAnswer } from './generated/OwnSettingsAnswer';
import type { OwnSettingsSaved } from './generated/OwnSettingsSaved';
import type { Preference } from './generated/Preference';
import type { PreferencesView } from './generated/PreferencesView';
import type { RestartAnswer } from './generated/RestartAnswer';
import type { SignInRequired } from './generated/SignInRequired';
import type { SubsonicAccounts } from './generated/SubsonicAccounts';
import type { UsersAnswer } from './generated/UsersAnswer';
import type { Weather } from './generated/Weather';
export type { AboutAnswer, AccountDevice, AccountSession, AccountView, ApiKey, HomeAssistantAnswer, KeysAnswer, NewKeyAnswer, OwnSettingsAnswer, OwnSettingsSaved, Preference, PreferencesView, RestartAnswer, SignInRequired, SubsonicAccounts, UsersAnswer, Weather };
import type { CatalogueFolder } from './generated/CatalogueFolder';
import type { CatalogueProgress } from './generated/CatalogueProgress';
import type { CatalogueStatus } from './generated/CatalogueStatus';
import type { Choice } from './generated/Choice';
import type { EffectivePolicy } from './generated/EffectivePolicy';
import type { Field } from './generated/Field';
import type { FieldKind } from './generated/FieldKind';
import type { FixedSettings } from './generated/FixedSettings';
import type { Issue } from './generated/Issue';
import type { IssueAbout } from './generated/IssueAbout';
import type { IssueLevel } from './generated/IssueLevel';
import type { KindView } from './generated/KindView';
import type { LibraryKind } from './generated/LibraryKind';
import type { LibrarySetting } from './generated/LibrarySetting';
import type { LidarrConfig } from './generated/LidarrConfig';
import type { LidarrView } from './generated/LidarrView';
import type { NamingShare } from './generated/NamingShare';
import type { NamingView } from './generated/NamingView';
import type { PlacedLibrary } from './generated/PlacedLibrary';
import type { Quality } from './generated/Quality';
import type { SettingsOrigin } from './generated/SettingsOrigin';
import type { SettingsView } from './generated/SettingsView';
import type { SourceConfig } from './generated/SourceConfig';
import type { SourceStatus } from './generated/SourceStatus';
import type { SourceTab } from './generated/SourceTab';
import type { SourceView } from './generated/SourceView';
import type { StatusView } from './generated/StatusView';
import type { TagAlias } from './generated/TagAlias';
import type { TagEncoding } from './generated/TagEncoding';
import type { TagRules } from './generated/TagRules';
export type { CatalogueFolder, CatalogueProgress, CatalogueStatus, Choice, EffectivePolicy, Field, FieldKind, FixedSettings, Issue, IssueAbout, IssueLevel, KindView, LibraryKind, LibrarySetting, LidarrConfig, LidarrView, NamingShare, NamingView, PlacedLibrary, Quality, SettingsOrigin, SettingsView, SourceConfig, SourceStatus, SourceTab, SourceView, StatusView, TagAlias, TagEncoding, TagRules };
import type { CatalogueKind } from './generated/CatalogueKind';
import type { FileFacts } from './generated/FileFacts';
import type { FolderEntry } from './generated/FolderEntry';
import type { FolderListing } from './generated/FolderListing';
import type { FolderStatus } from './generated/FolderStatus';
import type { KodiConfig } from './generated/KodiConfig';
import type { KodiView } from './generated/KodiView';
import type { LogLevels } from './generated/LogLevels';
import type { LogQuery } from './generated/LogQuery';
import type { LogRow } from './generated/LogRow';
import type { LogRows } from './generated/LogRows';
import type { PlayOnSettings } from './generated/PlayOnSettings';
import type { PlayOnSettingsView } from './generated/PlayOnSettingsView';
import type { SourceSwitch } from './generated/SourceSwitch';
import type { WordAliases } from './generated/WordAliases';
import type { WordsCatalogue } from './generated/WordsCatalogue';
import type { WordsOfKind } from './generated/WordsOfKind';
export type { CatalogueKind, FileFacts, FolderEntry, FolderListing, FolderStatus, KodiConfig, KodiView, LogLevels, LogQuery, LogRow, LogRows, PlayOnSettings, PlayOnSettingsView, SourceSwitch, WordAliases, WordsCatalogue, WordsOfKind };
import type { HealthFinding } from './generated/HealthFinding';
import type { HealthItem } from './generated/HealthItem';
import type { HealthOpen } from './generated/HealthOpen';
import type { HealthReport } from './generated/HealthReport';
import type { ImportChoices } from './generated/ImportChoices';
import type { ImportCounts } from './generated/ImportCounts';
import type { ImportJob } from './generated/ImportJob';
import type { ImportNow } from './generated/ImportNow';
import type { ImportRequest } from './generated/ImportRequest';
import type { ImportSource } from './generated/ImportSource';
import type { ImportSources } from './generated/ImportSources';
import type { ImportStarted } from './generated/ImportStarted';
import type { ImportStep } from './generated/ImportStep';
import type { ImportUndone } from './generated/ImportUndone';
import type { ImportUndoneAnswer } from './generated/ImportUndoneAnswer';
import type { ImportWhat } from './generated/ImportWhat';
import type { LastFmWhat } from './generated/LastFmWhat';
import type { RecordFinding } from './generated/RecordFinding';
import type { RecordHealth } from './generated/RecordHealth';
export type { HealthFinding, HealthItem, HealthOpen, HealthReport, ImportChoices, ImportCounts, ImportJob, ImportNow, ImportRequest, ImportSource, ImportSources, ImportStarted, ImportStep, ImportUndone, ImportUndoneAnswer, ImportWhat, LastFmWhat, RecordFinding, RecordHealth };
import type { LibrariesOf } from './generated/LibrariesOf';
import type { LibrariesView } from './generated/LibrariesView';
import type { LibraryListed } from './generated/LibraryListed';
import type { ServerLibraryListed } from './generated/ServerLibraryListed';
export type { LibrariesOf, LibrariesView, LibraryListed, ServerLibraryListed };
import type { TrackWords } from './generated/TrackWords';
export type { TrackWords };
import type { Axis } from './generated/Axis';
import type { AxisKind } from './generated/AxisKind';
import type { Condition } from './generated/Condition';
import type { CrateAvoid } from './generated/CrateAvoid';
import type { CrateDef } from './generated/CrateDef';
import type { CrateDefinition } from './generated/CrateDefinition';
import type { CrateName } from './generated/CrateName';
import type { CrateNameKind } from './generated/CrateNameKind';
import type { CrateValue } from './generated/CrateValue';
import type { LikeMode } from './generated/LikeMode';
import type { MomentTarget } from './generated/MomentTarget';
import type { Quantifier } from './generated/Quantifier';
import type { Trait } from './generated/Trait';
export type { Axis, AxisKind, Condition, CrateAvoid, CrateDef, CrateDefinition, CrateName, CrateNameKind, CrateValue, LikeMode, MomentTarget, Quantifier, Trait };
import type { CrateArtists } from './generated/CrateArtists';
import type { CrateEntity } from './generated/CrateEntity';
import type { CrateFavourites } from './generated/CrateFavourites';
import type { CrateFit } from './generated/CrateFit';
import type { CrateFitTrait } from './generated/CrateFitTrait';
import type { CrateView } from './generated/CrateView';
import type { CrateView as Crate } from './generated/CrateView';
export type { CrateArtists, CrateEntity, CrateFavourites, CrateFit, CrateFitTrait };
export type { CrateView as Crate };
/** A list's row (decision 0023): a playlist's line, a crate's, an album's or an artist's track, as the server answers it. */
import type { PlaylistRow } from './generated/PlaylistRow';
import type { CratePage } from './generated/CratePage';
export type { PlaylistRow };
/** A list's answer (decision 0061, 0095): the list a filter is on, why it left things out and what keeps each out, its
 *  profile; a playlist's facts for the Playlists page (decision 0042). */
import type { FilterList } from './generated/FilterList';
import type { ListBlockCause } from './generated/ListBlockCause';
import type { ListBlockGroup } from './generated/ListBlockGroup';
import type { ListBlocked } from './generated/ListBlocked';
import type { ListProfileData } from './generated/ListProfileData';
import type { ListProfileMood } from './generated/ListProfileMood';
import type { ListProfileNumber } from './generated/ListProfileNumber';
import type { ListReason } from './generated/ListReason';
import type { ListReasonKind } from './generated/ListReasonKind';
import type { PlaylistStats } from './generated/PlaylistStats';
export type { FilterList, ListBlockCause, ListBlockGroup, ListBlocked, ListProfileData, ListProfileMood, ListProfileNumber, ListReason, ListReasonKind, PlaylistStats };
export type { PlayerLink } from './generated/PlayerLink';
export type { PlayerCommand } from './generated/PlayerCommand';
export type { PlayerReport } from './generated/PlayerReport';
import type { PlayerCommand } from './generated/PlayerCommand';
import type { OpsAnswer } from './generated/OpsAnswer';
import type { ArtistPicture } from './generated/ArtistPicture';
import { editBody } from './playlistEdit';
import type { QueueTrack } from './generated/QueueTrack';
import type { PlayOnPlayer } from './generated/PlayOnPlayer';

export const getPlayers = () => quietly<PlayersAnswer>('/api/players');
export const getPlayer = (name: string) => quietly<PlayOnPlayer>(`/api/players/${encodeURIComponent(name)}`);

/** Cratarr's diagnostics log (decision 0045), newest first: the rows a query asks for. */
export const getLog = (q: LogQuery) => {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(q)) if (v !== undefined && v !== null && v !== '') p.set(k, String(v));
  return quietly<LogRows>(`/api/diagnostics?${p}`);
};
/** What is logged by area now: the areas, the levels, each area raised for a while (`now`), until when (epoch ms). */
export const getLogLevels = () => quietly<LogLevels>('/api/diagnostics/levels');
export const setLogLevels = (areas: Record<string, string>, hours: number) =>
  request<LogLevels>('/api/diagnostics/levels', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ areas, hours }) });
/** A track's ReplayGain (decision 0035, the server's GainView): gains in dB, peaks linear, what is not known left out; and
 *  the dB the player turns it down by, track- or album-wise (null where its gain is not known: the device's choice). */
import type { GainView } from './generated/GainView';
export type { GainView as TrackGain };
export const getTrackGain = (source: string, id: string) => quietly<GainView>(`/api/track/${encodeURIComponent(source)}/${encodeURIComponent(id)}/gain`);
/** Play On's settings: the webhooks, and the Kodis Cratarr plays on (each password never comes back: whether one is set). */
export const getPlayOnSettings = () => request<PlayOnSettingsView>('/api/players/settings');
export const savePlayOnSettings = (s: PlayOnSettings) =>
  request<PlayOnSettingsView>('/api/players/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(s) });
import type { PlayerDelayAnswer } from './generated/PlayerDelayAnswer';
/** A player's speaker delay (sync play, decision 0037), 0 to 500 ms. */
export const setPlayerDelay = (name: string, ms: number) =>
  request<PlayerDelayAnswer>(`/api/players/${encodeURIComponent(name)}/delay`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ms }),
  });
import type { PlayerSharedAnswer } from './generated/PlayerSharedAnswer';
/** One's own device shared with everyone on this Cratarr, for Play On, or not (0.9.8). */
export const setPlayerShared = (name: string, shared: boolean) =>
  request<PlayerSharedAnswer>(`/api/players/${encodeURIComponent(name)}/shared`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ shared }),
  });
/** A command for one of Cratarr's players (the server's PlayerCommand): nothing back (204), or for a shuffle or a clear that
 *  changed what was to come, its Undo, a command to send back as it is (SCENARIOS-RO PC1). */
export const playerCommand = (name: string, command: PlayerCommand) =>
  request<CommandAnswer | undefined>(`/api/players/${encodeURIComponent(name)}/command`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(command),
  });

// Following and queue requests (0.10; the owner, 2026-10-30: "This is a queue matter"): another user's playing,
// listened along to on one's own player, its leader asked for tracks, who accepts or declines each (some people at
// once); and a guest's, on the home network (lib/guest).
const json = (method: string, body?: unknown): RequestInit => ({ method, headers: { 'Content-Type': 'application/json' }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) });
export const getLeaders = () => quietly<FollowLeader[]>('/api/follow/leaders');
export const getFollowers = () => quietly<Follower[]>('/api/follow/followers');
export const followOn = (mine: string, user: string, player: string) => request<Following>(`/api/players/${encodeURIComponent(mine)}/follow`, json('PUT', { user, player }));
export const stopFollowing = (mine: string) => request<void>(`/api/players/${encodeURIComponent(mine)}/follow`, json('DELETE'));
export const getQueueRequests = (player?: string) => quietly<QueueRequest[]>(`/api/queue-requests${player ? `?${new URLSearchParams({ player })}` : ''}`);
export const askForTrack = (to: { user: string; player: string }, track: QueueTrack, how: 'next' | 'last') =>
  request<QueueRequestAnswer>('/api/queue-requests', json('POST', { to, track, how }));
export const acceptRequest = (id: string) => request<QueueRequestAnswer>(`/api/queue-requests/${encodeURIComponent(id)}/accept`, json('POST'));
export const declineRequest = (id: string) => request<QueueRequestAnswer>(`/api/queue-requests/${encodeURIComponent(id)}/decline`, json('POST'));

/** A track's cover. The device's own music (local mode, decision 0052) has its album's, which the app serves on the
 *  page's own address; so has a server's (decision 0098), through the app. */
export const coverUrl = (np: { source: string; id: string; album_id?: string | null }) =>
  np.source === 'device'
    ? `/__device/cover/${encodeURIComponent(np.album_id ?? '')}`
    : isServerSource(np.source)
      ? serverAlbumCoverUrl(np.source, np.album_id ?? np.id)
      : `/api/cover/${encodeURIComponent(np.source)}/${encodeURIComponent(np.id)}`;

/** A playlist's Play bar's ways (the server's PlayHow but now): play in file order, shuffle, next after the current track,
 *  last at the end of the queue. A playlist sent to a player: PlayResult, its tracks sent of those it can play. */
export type PlayMode = Exclude<PlayHow, 'now'>;
import type { PlayResult } from './generated/PlayResult';
export type { PlayResult };

export const playPlaylist = (playlistId: string, mode: PlayMode, source?: string) =>
  post<PlayResult>(`/api/playlists/${encodeURIComponent(playlistId)}/play${follow(source)}`, { mode }).then((r) => {
    if (mode === 'next' || mode === 'last') cue(mode);
    return r;
  });

import type { PlayerCommandAnswer } from './generated/PlayerCommandAnswer';
// The queue (decision 0019): one track after the current one or at the end, playing on from an upcoming track, and a
// new playlist made of what plays and what comes next (tracks in the library only).
export const queueTrack = (id: string, mode: 'next' | 'last', source?: string) =>
  post<PlayerCommandAnswer>(`/api/queue/add${follow(source)}`, { id, mode }).then((r) => (cue(mode), r));
/** Several tracks, in order (a crate's Play next / Add to queue, decision 0024). */
export const queueTracks = (ids: string[], mode: 'next' | 'last', source?: string) =>
  post<PlayerCommandAnswer>(`/api/queue/add${follow(source)}`, { ids, mode }).then((r) => (cue(mode), r));

// What plays is the server's choice (server/src/app/play.rs): any collection, played, shuffled, put next or queued, at
// most 500 of its tracks, picked from all of it (the owner, 2026-10-23: a big crate's Shuffle played the same few, its
// panel's first page). lib/play.svelte.ts plays them where the output is.
/** `without` (a crate's, an artist's): the libraries switched off (the owner, 2026-11-02: "Only what's switched on";
 *  New for you and Grave digging every library whatever it says). */
import type { Collection } from './generated/Collection';
import type { Within } from './generated/Within';
export type { Collection };
/** How a play is asked (the rules crate's How): play in its order, shuffle, next after the playing track, last at the end of
 *  the queue, or now: one track at once, the rest of the queue kept. */
import type { PlayHow } from './generated/PlayHow';
export type { PlayHow };
/** A crate with its two toggles as the page shows them (a tap may be on its way); else as saved. `without`: the
 *  libraries switched off (CrateLook). */
export type { Collection as Picking };
/** The tracks chosen, in queue order (`n`: each one's place in the collection, for shuffle off), the one that plays
 *  first, how many it has that can be played, and the player that took them when the server queued them. */
import type { Picked } from './generated/Picked';
export type { Picked };
/** The server picks what plays of `what`; with `on` it also queues them: on the server's player (`server`), or on one
 *  of Cratarr's players by name. `from`: the track (its id) to play first. */
export const pickCollection = (what: Collection, how: PlayHow, opts: { from?: string; on?: 'server' | { player: string }; source?: string } = {}) =>
  post<Picked>(`/api/play${follow(opts.source)}`, { what, how, ...(opts.from ? { from: opts.from } : {}), ...(opts.on ? { on: opts.on } : {}) }).then((r) => {
    // Queued by the server (picked only, this browser queues them itself: lib/localPlayer's enqueue tells it).
    if (opts.on && (how === 'next' || how === 'last')) cue(how);
    return r;
  });

/** A crate (decision 0024, Crate: the server's CrateView): a permanent one or one's own; `favourites`, its toggle's setting;
 *  `counts`, its size with each setting (null: the favourites are not known). */

/** A crate's definition (the rules crate's): its conditions, each an axis, what it is tested against (CrateValue), negated
 *  or not, muted or not, of any or all of an item's tracks; CrateDef, as its editor reads it, with the artists it leaves out
 *  by hand (decision 0083) and the names of the ids its conditions hold (decision 0088); an Axis, as the builder draws it. */
/** The libraries a crate leaves out (decision 0024, amended 2026-10-23: a crate draws from every library switched
 *  on): `source/library` keys, as the page's library switches keep them (prefs.hiddenLibraries). None, or left out:
 *  every library. */
/** `filter`: the filter on a crate (decision 0061), conditions besides its own (its rows, tempo spread, Play).
 *  `order`, `down`: the order its list shows (decision 0060), applied on the server before the rows are paged (and
 *  by Play); a value a row does not have comes first, last turned round; equals keep the crate's own order. */
export type CrateLook = { without?: string[]; filter?: Condition[]; order?: CrateOrder; down?: boolean; records?: RecordsAsked };
/** A crate asked as records (0.18.5, the owner 2026-12-02: "Server groups records"): in its tracks' order (`crate`) or by a field;
 *  `down` turns the records round, its tracks come in `order` as it is, and a page's offset and limit count records. */
import type { RecordsAsked } from './generated/RecordsAsked';
export type { RecordsAsked };
/** A crate's list's orders: Best match (by fit to the asking account's taste, decision 0094; what a crate opens on,
 *  asked for or not), its own where it has one (lib/crateRecords ownOrderOf), or by a field. */
export type CrateOrder = 'own' | 'title' | 'artist' | 'albumArtist' | 'album' | 'year' | 'track' | 'length' | 'tempo' | 'plays' | 'lastPlayed' | 'added' | 'bestMatch';
/** `?source=…&without=…&filter=…&order=…&down=true` (each key once; the filter as JSON). */
function crateQuery(q: URLSearchParams, source?: string, look: CrateLook = {}) {
  if (source) q.set('source', source);
  for (const k of look.without ?? []) q.append('without', k);
  if (look.filter?.length) q.set('filter', JSON.stringify(look.filter));
  if (look.order) q.set('order', look.order);
  if (look.down) q.set('down', 'true');
  if (look.records) q.set('records', look.records);
  const t = q.toString();
  return t ? `?${t}` : '';
}
/** The builder's axes, counted over the crate's own rows being edited (`off`, SCENARIOS-DC1b CU20.1), then the switch (`without`);
 *  each over what its `conditions` other than its own hold (disjunctive facets, the owner 2026-12-08). */
export const getCrateAxes = (source?: string, without?: string[], off: readonly string[] = [], conditions: readonly Condition[] = []) => {
  const q = new URLSearchParams();
  for (const k of off) q.append('off', k);
  if (conditions.length) q.set('filter', JSON.stringify(conditions));
  return quietly<Axis[]>(`/api/crates/axes${crateQuery(q, source, { without })}`);
};
/** A crate's tracks for Download…'s offline listening: the very list Sync keeps (SCENARIOS-DC1b CT2, T-DC1b-24), every one, as
 *  kept's tracks are. */
import type { OfflineTrack } from './generated/OfflineTrack';
export type { OfflineTrack };
import type { OfflineCrateAnswer } from './generated/OfflineCrateAnswer';
export const offlineCrate = (id: string, source?: string, without?: readonly string[]) =>
  quietly<OfflineCrateAnswer>(`/api/offline/crates/${encodeURIComponent(id)}${crateQuery(new URLSearchParams(), source, { without: without ? [...without] : undefined })}`);
/** A track's entity, from a place (SCENARIOS-DC1b TK2): its sheet's actions and links as the server decides them for the viewer;
 *  a line's the same shape (TK8). Cratarr's own tracks only (DOMAIN-CORE §14). */
export type TrackEntity = SubjectEntity<TrackProperties, TrackShown>;
export const trackEntity = (source: string, id: string, place: TrackPlace) => {
  const q = trackQuery(place);
  return quietly<TrackEntity>(`/api/tracks/${encodeURIComponent(source)}/${encodeURIComponent(id)}?${q}`);
};
/** A playlist's line by its own id (its row's `entry_id`), a line with no track or whose file is gone included (TK8, DC1b.5). */
export const lineEntity = (id: string, entry: string) => quietly<TrackEntity>(`/api/playlists/${encodeURIComponent(id)}/lines/${encodeURIComponent(entry)}`);
/** A playlist's entity (PK1): its name, owner and count, and its sheet as the server decides it. */
export type PlaylistEntity = SubjectEntity<PlaylistProperties, TrackShown>;
export const playlistEntity = (id: string) => quietly<PlaylistEntity>(`/api/playlists/${encodeURIComponent(id)}`);
/** A crate's entity (CT1, CrateEntity): its definition and its head (count, word, actions, links); `record`, the record whose chip
 *  opened a word's crate (CT7: its Remove from this record). */
export const crateEntity = (id: string, record?: string | null) =>
  quietly<CrateEntity>(`/api/crates/${encodeURIComponent(id)}${record ? `?record=${encodeURIComponent(record)}` : ''}`);
/** A crate's definition as its editor reads it, with the rev Cratarr answered it at (`CrateHead.rev`; none from this device's copy). */
export const getCrate = (id: string) =>
  read(
    () => quietly<CrateDef & { rev?: number }>(`/api/crates/${encodeURIComponent(id)}`),
    () => deviceCrate<CrateDef & { rev?: number }>(id),
  );
/** An artist left out of one crate, or taken back: the crate's list after it, and the undo. Through the outbox (lib/later,
 *  decision 0085), as a track's exclusion: out of reach `meanwhile` stands for Cratarr's answer (the list as it will be). */
export const notInCrate = (id: string, name: string, meanwhile: () => CrateArtists) =>
  laterJson<CrateArtists>(`/api/crates/${encodeURIComponent(id)}/not-artist`, { name }, meanwhile);
export const backInCrate = (id: string, key: string, meanwhile: () => CrateArtists) =>
  later<CrateArtists>(`/api/crates/${encodeURIComponent(id)}/not-artist/${encodeURIComponent(key)}`, { method: 'DELETE' }, meanwhile);
/** The artists the account excluded everywhere (every crate, radio, Autoplay, Discover), and the changes, each with its
 *  undo; a change through the outbox, as above. */
export const getExcludedArtists = () => quietly<ExcludedArtist[]>('/api/me/excluded-artists');
export const excludeArtist = (key: string, name: string) =>
  laterJson<Answer<ExcludedArtist>>(`/api/me/excluded-artists/${encodeURIComponent(key)}`, { name }, () => ({ result: { key, name, at: Date.now() }, rev: 0 }), 'PUT');
export const includeArtist = (key: string) =>
  later<Answer<{ key: string }>>(`/api/me/excluded-artists/${encodeURIComponent(key)}`, { method: 'DELETE' }, () => ({ result: { key }, rev: 0 }));
/** A label put out everywhere (LBL.7), by its id, shown by its title (its number where a namesake shows), since when. */
import type { LabelOuted } from './generated/LabelOuted';
export type { LabelOuted };
/** The labels the account put out everywhere, the newest first, and the two commands, each with its undo (LBL.7, LBL.8). */
export const getExcludedLabels = () => quietly<LabelOuted[]>('/api/me/excluded-labels');
export const excludeLabel = (id: string) =>
  later<Answer<LabelOuted>>(`/api/me/excluded-labels/${encodeURIComponent(id)}`, { method: 'PUT' }, () => ({ result: { label: id }, rev: 0 }));
export const includeLabel = (id: string) =>
  later<Answer<LabelOuted>>(`/api/me/excluded-labels/${encodeURIComponent(id)}`, { method: 'DELETE' }, () => ({ result: { label: id }, rev: 0 }));
/** A record's artist by hand (SCENARIOS-DC3 MATCH.11, MATCH.12), an administrator's: the other records credited the same way (as
 *  stored, never a search), the picker's suggestions (alike names first), a split, a change, and a record's Reset; each command
 *  on the one path with its Undo. */
export const artistOffer = (id: string, record: string) =>
  quietly<CreditOffer>(`/api/artists/${encodeURIComponent(id)}/offer?${new URLSearchParams({ record })}`);
export const artistPicker = (id: string, q: string) =>
  quietly<ArtistPicks>(`/api/artists/${encodeURIComponent(id)}/picker?${new URLSearchParams({ q })}`);
/** `POST /api/artists/{id}/join` (MATCH.8): the artist joined into another by hand, an administrator's, with its Undo. */
export const joinArtist = (id: string, into: string) => post<Answer<ArtistJoined>>(`/api/artists/${encodeURIComponent(id)}/join`, { into });
/** `POST /api/artists/apart` (class 1): artists whose names fold alike said to be two, listed no more; an administrator's, with its Undo. */
export const keepApart = (artists: string[]) => post<Answer<ArtistsKeptApart>>('/api/artists/apart', { artists });
export const splitArtist = (id: string, b: ByHand) => post<Answer<HandCredited>>(`/api/artists/${encodeURIComponent(id)}/split`, b);
export const changeArtist = (id: string, b: ByHand) => post<Answer<HandCredited>>(`/api/artists/${encodeURIComponent(id)}/change`, b);
export const resetRecordArtists = (record: string) =>
  request<Answer<HandCredited>>(`/api/records/${encodeURIComponent(record)}/artists`, { method: 'DELETE' });
/** Every change answers with its undo token (`undo`, decision 0026), for `withUndo`. */
type Undo = { undo: string | null };
import type { CrateSaved } from './generated/CrateSaved';
/** A crate saved with its rows (`off`, SCENARIOS-DC1b CU20.1). */
export const createCrate = (name: string, conditions: Condition[], off: readonly string[]) => post<{ id: string } & Undo>('/api/crates', { name, conditions, off });
/** One's own crate edited, with the rev its editor read (`rev`, the crate's answer's; SCENARIOS-CS CS1): one changed since is refused
 *  (409, in a crate's words; CS2). None (an editor opened on this device's copy): the server refuses it, as it says. */
export const updateCrate = (id: string, name: string, conditions: Condition[], off: readonly string[], rev: number | undefined) =>
  request<CrateSaved>(`/api/crates/${encodeURIComponent(id)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name, conditions, off, rev }),
  });
export const deleteCrate = (id: string) => request<{ deleted: string } & Undo>(`/api/crates/${encodeURIComponent(id)}`, { method: 'DELETE' });
/** The builder's live preview: how many tracks unsaved conditions select, and the first of them. */
/** A crate's card's covers (0.13): a record's, by its first playable track. */
export type CrateCover = { track: string; album_id?: string | null };
/** `look.covers`: its first records' covers asked too, as many (at most 6; the search crate card's strip). */
/** `look.off`: the crate's own rows being edited (CU20.1), the libraries it leaves out before the switch (`look.without`). */
export const previewCrate = (conditions: Condition[], limit: number, source?: string, look: Omit<CrateLook, 'filter'> & { covers?: number; profile?: boolean; off?: readonly string[] } = {}, offset = 0) => {
  const q = new URLSearchParams({ limit: String(limit) });
  if (offset) q.set('offset', String(offset));
  if (source) q.set('source', source);
  if (look.order) q.set('order', look.order);
  if (look.down) q.set('down', 'true');
  return quietly<{ source: string; total: number; rows: PlaylistRow[]; reasons: ListReason[]; all_back: number; blocked?: ListBlocked; names?: Record<string, CrateName>; covers?: CrateCover[]; profile?: ListProfileData }>(`/api/crates/preview?${q}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ conditions, without: look.without ?? [], off: look.off ?? [], ...(look.covers ? { covers: look.covers } : {}), ...(look.profile ? { profile: true } : {}) }),
  });
};
/** What passes: `keys` of the items that do (an album's id, an artist's `source\0name`, a playlist's id, a track row's
 *  `entry`; empty for a crate, whose rows come filtered: CrateLook.filter), how many of how many, and the list's axes
 *  (values with `counts`, most common first; ranges' span) and tempo spread, over all its items. */
import type { Filtered } from './generated/Filtered';
export type { Filtered };
/** A filter on the list in view: its conditions and its own switches that are on (lib/pageView SWITCHES: the server
 *  holds what each means, the owner, 2026-10-29: one filter, one engine); `without`, the libraries switched off (the
 *  Library's albums and artists, and a crate's tracks). */
/** `signal`: a view's one ask (lib/viewAsks): aborted by its next one. The same ask with no signal, while one is on its way, gets
 *  that one's answer (S4.16: the Library's Type axis and the filter sheet's axes ask the same, and each waited its turn). `place`:
 *  where it asks from (`askPlace`): the server stops its older ask from there, which answers superseded (FB1, FB4). */
export const filterList = (list: FilterList, conditions: Condition[], source?: string, without?: string[], switches?: string[], explain = false, signal?: AbortSignal, place?: string) => {
  const path = `/api/filter${follow(source)}`;
  const body = JSON.stringify({ list, conditions, ...(switches?.length ? { switches } : {}), ...(without?.length ? { without } : {}), ...(explain ? { explain: true } : {}), ...(place ? { place } : {}) });
  const ask = () => quietly<Filtered>(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body, signal });
  return signal ? ask() : shared(filtering, `${path}\n${body}`, ask);
};
const filtering = new Map<string, Promise<Filtered>>();
/** This page's own mark, so a place is never another page's (two tabs, two devices of one account). */
const PAGE = Math.random().toString(36).slice(2, 10);
let places = 0;
/** A place of its own to ask the filter from (`filterList`'s `place`): taken once by what asks again and again (a list). */
export const askPlace = (what: string) => `${PAGE}/${what}/${++places}`;
export const getCrates = (source?: string, without?: string[]) =>
  read(
    () => quietly<Crate[]>(`/api/crates${crateQuery(new URLSearchParams(), source, { without })}`),
    () => deviceCrates(source, without),
  );
/** A page of a crate's rows (newest first) and the crate's size. */
/** A crate's own picture (kept as JPEG within 800 px); `round` reads it again after a change. */
export const crateImageUrl = (id: string, round = 0) => `/api/crates/${encodeURIComponent(id)}/image${round ? `?v=${round}` : ''}`;
/** Sets it: any JPEG, PNG, GIF or WebP, up to 32 MB. */
export const setCrateImage = (id: string, file: Blob) =>
  request<void>(`/api/crates/${encodeURIComponent(id)}/image`, { method: 'PUT', headers: { 'Content-Type': file.type || 'application/octet-stream' }, body: file });
export const removeCrateImage = (id: string) => request<void>(`/api/crates/${encodeURIComponent(id)}/image`, { method: 'DELETE' });
/** The crate panel's favourites toggle (decision 0024, amended): all its tracks, only the favourites, or none. */
/** `favourites`, `favouriteAlbums`: the toggles' settings as the page shows them (a tap may be on its way); the saved
 *  ones without. */
export const crateRows = (
  id: string,
  offset: number,
  limit: number,
  source?: string,
  favourites?: CrateFavourites,
  favouriteAlbums?: CrateFavourites,
  look: CrateLook = {},
  /** What keeps each track out (decision 0095), the page's search one of the causes: its words, each line one `q`. */
  explain: { q: string[] } | null = null,
  /** A view's one ask (lib/viewAsks): aborted by its next one. */
  signal?: AbortSignal,
) => {
  const q = new URLSearchParams({ offset: String(offset), limit: String(limit) });
  if (favourites) q.set('favourites', favourites);
  if (favouriteAlbums) q.set('favourite_albums', favouriteAlbums);
  if (explain) {
    q.set('explain', '1');
    for (const w of explain.q) q.append('q', w);
  }
  return read(
    () => quietly<CratePage>(`/api/crates/${encodeURIComponent(id)}/rows${crateQuery(q, source, look)}`, { signal }),
    () => deviceCrateRows<CratePage>(id, offset, limit, source, favourites, favouriteAlbums, look),
  );
};
/** A crate's tempo spread (decision 0041): its tracks' 5-BPM bands, 60 to 180, counted on the server. */
import type { TempoBands } from './generated/TempoBands';
export type { TempoBands };
/** How alike the tracks that sound most like these seeds are, closest first, 0 to 100 (lib/LikeCurve), and the profile
 *  of the closest `count` at every step its handle can stop at (the profile follows a drag). */
import type { LikeCurveData } from './generated/LikeCurveData';
export type { LikeCurveData };
/** Within a crate's other conditions (lib/likeCurveAsk, 0.11), POSTed; a server before 0.11 has only the GET, and
 *  is asked that once it said so (the curve then counts the whole library, as before). */
let curveWithin = true;
export const likeCurve = (ask: CurveAsk, source?: string): Promise<LikeCurveData> => {
  const get = () => quietly<LikeCurveData>(`/api/like-curve?${curveQuery(ask, source)}`);
  if (!curveWithin || !asksWithin(ask)) return get();
  return quietly<LikeCurveData>(`/api/like-curve${source ? `?${new URLSearchParams({ source })}` : ''}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(curveBody(ask)),
  }).catch((e) => {
    if (!missingCall(e)) throw e;
    curveWithin = false;
    return get();
  });
};
export const crateTempo = (id: string, source?: string, favourites?: CrateFavourites, favouriteAlbums?: CrateFavourites, look: CrateLook = {}) => {
  const q = new URLSearchParams();
  if (favourites) q.set('favourites', favourites);
  if (favouriteAlbums) q.set('favourite_albums', favouriteAlbums);
  return read(
    () => quietly<TempoBands>(`/api/crates/${encodeURIComponent(id)}/tempo${crateQuery(q, source, look)}`),
    () => deviceCrateTempo(id, source, favourites, favouriteAlbums, look),
  );
};
export const playlistStats = () => quietly<Record<string, PlaylistStats>>('/api/playlists/stats');
/** Make playlist: the crate's tracks now, as its favourites toggle is set, as a new ordinary playlist (a snapshot). */
export const crateToPlaylist = (id: string, name: string, source?: string, without?: string[]) =>
  post<{ playlist: string; added: number } & Undo>(`/api/crates/${encodeURIComponent(id)}/playlist${follow(source)}`, {
    name,
    ...(without?.length ? { without } : {}),
  });
/** A crate's favourites toggle, kept on the server for every device. */
/** An own crate's toggle is its Favourite condition (the owner, 2026-11-02: one truth): saved as the crate is, `undo`
 *  its Undo; a built-in's is a setting apart, no Undo (a tap again). */
export const setCrateFavourites = (id: string, favourites: CrateFavourites) =>
  request<{ crate: string; favourites: CrateFavourites; undo?: string | null }>(`/api/crates/${encodeURIComponent(id)}/favourites`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ favourites }),
  });
/** A crate's favourite albums toggle (decision 0024, amended 2026-10-19), kept on the server for every device. */
export const setCrateFavouriteAlbums = (id: string, favourite_albums: CrateFavourites) =>
  request<{ crate: string; favourite_albums: CrateFavourites; undo?: string | null }>(`/api/crates/${encodeURIComponent(id)}/favourite-albums`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ favourite_albums }),
  });
/** What is excluded (decision 0024, amended 2026-10-19): tracks (`ids`) and, from a crate, whole albums (`albums`,
 *  their tracks now and later). */
import type { Excluding } from './generated/Excluding';
export type { Excluding };
/** What a ranked crate learned not to suggest from what was turned down for it (the owner, 2026-10-23: playlist fit
 *  models), a Trait: AudioMuse styles, artists, CLAP's moods, a tempo band, an energy band (0 to 100). */
export function traitLabel(t: Trait): string {
  if ('name' in t) return t.kind === 'mood' ? t.name.charAt(0).toUpperCase() + t.name.slice(1) : t.name;
  if (t.kind === 'tempo') return `${Math.round(t.lo)}–${Math.round(t.hi)} BPM`;
  return t.hi >= 100 ? 'Energetic' : 'Calm';
}
/** Its fit, as its Not for sheet shows it: every trait learned (whether dismissed), one's own rules (strict), and how
 *  many were turned down. */
export const getCrateFit = (id: string) => quietly<CrateFit>(`/api/crates/${encodeURIComponent(id)}/fit`);
/** Every ranked crate whose fit holds anything, the account's (Settings' Musical taste): its id and name (`of`: what
 *  it sounds like, its Not for sheet's name, "Cobalt Hour"), what it
 *  avoids (learned, not dismissed), its rules, how many were turned down. Each opens its Not for sheet. */
import type { FitSummary } from './generated/FitSummary';
export type { FitSummary };
export const getCrateFits = () => quietly<FitSummary[]>('/api/crates/fits');
export const setCrateFit = (id: string, fit: { rules: Condition[]; dismissed: string[] }) =>
  request<void>(`/api/crates/${encodeURIComponent(id)}/fit`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(fit) });
import type { LeftOutAnswer } from './generated/LeftOutAnswer';
/** A crate's exclusions: it leaves them out whatever its conditions and toggles say. Out and back in again are
 *  journaled (Undo); ids the library does not know are passed over. */
export const leaveOutOfCrate = (id: string, source: string, what: Excluding) =>
  post<LeftOutAnswer>(`/api/crates/${encodeURIComponent(id)}/left-out`, { source, ...what });
export const putBackInCrate = (id: string, source: string, what: Excluding) =>
  request<LeftOutAnswer>(`/api/crates/${encodeURIComponent(id)}/left-out`, {
    method: 'DELETE',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ source, ...what }),
  });
/** An excluded album, as a crate's list shows it; no title for one the library no longer has. */
import type { ExcludedAlbum } from './generated/ExcludedAlbum';
import type { CrateLeftOut } from './generated/CrateLeftOut';
export type { ExcludedAlbum };
export const crateLeftOut = (id: string, source?: string) =>
  quietly<CrateLeftOut>(`/api/crates/${encodeURIComponent(id)}/left-out${follow(source)}`);
/** Global exclusions (the owner: "every automatic pick"): out of every crate, and never picked by Radio, Autoplay or a
 *  shuffle of the library or the favourites; still played when chosen. Journaled as a crate's are. */
export const excludeTracks = (source: string, ids: string[]) =>
  laterJson<ExcludedChangeAnswer>('/api/excluded', { source, ids }, () => ({ excluded: ids.length, undo: null }));
export const includeTracks = (source: string, ids: string[]) =>
  laterJson<ExcludedChangeAnswer>('/api/excluded', { source, ids }, () => ({ excluded: 0, undo: null }), 'DELETE');
import type { ExcludedChangeAnswer } from './generated/ExcludedChangeAnswer';
import type { ExcludedAnswer } from './generated/ExcludedAnswer';
export const excludedRows = (source?: string) => quietly<ExcludedAnswer>(`/api/excluded${follow(source)}`);
export const jumpTo = (id: string, source?: string) => post<PlayerCommandAnswer>(`/api/queue/jump${follow(source)}`, { id });
/** `ids`: the queue to make it from (the local player's); without, the server's player's queue. `repeats`: a track
 *  the queue plays twice is in it twice (the page asked), else once (decision 0025, amended 2026-10-16). */
export const playlistFromQueue = (name: string, source?: string, ids?: string[], repeats = false) =>
  post<FromQueue>(`/api/queue/playlist${follow(source)}`, ids ? { name, ids, repeats } : { name, repeats });

/** Mark the playing track a favourite or not. Says the state wanted, so a retried request changes nothing more. */
export const setFavorite = (on: boolean, source?: string) => {
  const q = new URLSearchParams({ on: String(on) });
  if (source) q.set('source', source);
  return quietly<State>(`/api/favorite?${q}`, { method: 'POST' }); // shown at once (optimistic)
};

/** Put the playing track in the playlist or take it out. Says the state wanted, so a retried request changes nothing more. */
export const setMember = (playlistId: string, member: boolean, source?: string) => {
  const q = new URLSearchParams({ member: String(member) });
  if (source) q.set('source', source);
  return quietly<State>(`/api/playlists/${encodeURIComponent(playlistId)}/toggle?${q}`, { method: 'POST' }); // shown at once
};

import type { Repair } from './generated/Repair';
export type { Repair };
import type { Repairs } from './generated/Repairs';
export type { Repairs };

export const getRepairs = () => request<Repairs>('/api/repairs');

const post = <T>(path: string, body: unknown) =>
  request<T>(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });


/** The radio's next tracks (decision 0036), already in the radio's lane: like `seed` (the radio's seed, or the queue's
 *  own album or playlist), none of `exclude` (the queue), after `last` (the playing track). */
export const radioNext = (ask: {
  mode: string;
  seed: string[];
  exclude: string[];
  last: string | null;
  count: number;
  /** What it stays inside, only its tracks (decision 0094; null: beyond it). */
  within?: Within | null;
  albums?: boolean;
  /** Radio's inserts: what they are like (the track, its artist, its era). */
  by?: string;
  /** Leave the owner's favourites out. */
  skip_favourites?: boolean;
}) =>
  read<NextAnswer>(
    () => post<NextAnswer>('/api/radio/next', ask),
    () => devicePick(ask),
  ).then(({ tracks, why }) => ({
    // Bandcamp's (Discover's suggestions, 0.9.5): previews, never in a playlist (decision 0071).
    tracks: tracks.map((t) => (t.source === 'bandcamp' ? { ...t, addable: false } : t)),
    // Why nothing was found (SCENARIOS-RD1: rules::radio::nothing_why's word), where nothing was.
    why,
  }));

/** Apply every safe repair, or only those of these playlists (the panel's Repair tab, decision 0025). */
export const applySafe = (playlists?: string[]) =>
  post<Repaired>('/api/repairs/apply', playlists ? { kind: 'safe', playlists } : { kind: 'safe' });

/** Apply one offered repair (used for the ones that need a look). */
export const applyOne = (r: Repair) => post<Repaired>('/api/repairs/apply', { kind: 'one', ...r });
/** A missing line pointed at a track found for it (Health's missing tracks): no repair need offer it; the server
 *  checks the line is dead in the playlist and the track is a file in Music. Journaled as a repair. */
export const relinkLine = (r: Repair) => post<Repaired>('/api/repairs/relink', r);

/** The one undo (decision 0026): an action's tokens, undone newest first; the redo's tokens come back (none for
 *  Incoming's, whose albums' titles come back instead). */
export const undo = (tokens: string[]) => post<UndoReply>('/api/undo', { tokens });


import type { PlaylistChanged } from './generated/PlaylistChanged';
export const createPlaylist = (name: string) => post<PlaylistChanged>('/api/playlists', { name });
/** The track ids started afresh, the catalogue lost (decision 0101): the first new id, and the rows of each table that
 *  still name old tracks (shown missing from now on). An administrator's. */
export const freshTrackIds = () => post<FreshIds>('/api/catalogue/fresh-ids', {});
/** What 0.15 knew each playlist this account sees by (its name, `owner/name` another's) and its id since (decision
 *  0101). */
export const getMovedPlaylists = () => quietly<Record<string, string>>('/api/playlists/moved');

/** What to export (decision 0007): playlists by name, with their tracks or not, the tracks in one folder or the
 *  library's, and the playlists as they are or combined into one of this name. */
import type { ExportChoice } from './generated/ExportChoice';
export type { ExportChoice };
/** What Download… gives as files (decision 0058, lib/ExportStep): playlists by id, or a list of tracks with a name (an
 *  album, an artist's, a crate's, a selection, a queue). Never Bandcamp's previews (decision 0071): the server refuses
 *  them. */
import type { ExportWhat } from './generated/ExportWhat';
export type { ExportWhat };
/** The files as they are; hi-res ones at CD quality (16-bit FLAC, 44.1 kHz); lossless ones as Opus, or as MP3 at 320
 *  kb/s or V0 (0.10; lossy ones always stay as they are). */
import type { ExportFormat } from './generated/ExportFormat';
export type { ExportFormat };
/** One folder, or Artist/Album folders. */
import type { ExportLayout } from './generated/ExportLayout';
export type { ExportLayout };
/** An export (decision 0058): what, its format (Opus at `bitrate` kb/s: 96, 128, 160, 256) and layout; playlists with
 *  their tracks or only the playlist files (`tracks`), as they are or combined into one of this name; tracks with a
 *  playlist file of them or not (`m3u`). */
import type { ExportRequest } from './generated/ExportRequest';
export type { ExportRequest };
/** What an export will hold, before starting: `bytes` only with tracks, `estimate` when converted files make it a
 *  guess; missing tracks are left out. */
import type { ExportPreview } from './generated/ExportPreview';
export type { ExportPreview };
export const exportPreview = (c: ExportChoice | ExportRequest) =>
  quietly<ExportPreview>('/api/export/preview', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(c) });
import type { PrepareExportAnswer } from './generated/PrepareExportAnswer';
/** Readies an export on the server for a few minutes; its download is then a plain link (`exportDownloadUrl`): one
 *  file as itself, several as one zip (0.10; the owner, 2026-10-30: "Multiple files should always be a zip. A single
 *  file, always a single file, not a zip"), `name` its name either way. */
export const prepareExport = (r: ExportRequest) =>
  request<PrepareExportAnswer>('/api/export', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(r) });
export const exportDownloadUrl = (token: string) => `/api/export/${encodeURIComponent(token)}`;
/** The download itself: a link, so the browser shows its progress and can cancel it. */
export function exportUrl(c: ExportChoice): string {
  const q = new URLSearchParams();
  for (const p of c.playlists) q.append('playlist', p);
  if (c.tracks) q.set('tracks', '1');
  if (c.tracks && c.flat) q.set('flat', '1');
  if (c.combine !== null) q.set('combine', c.combine);
  return `/api/export?${q}`;
}

/** A playlist's first albums (up to four, in playlist order), for the mosaic in its menu (decision 0021). */

/** Take a playlist's repeats out, the first copy of each track staying (decision 0025, amended 2026-10-16). */
export const removeRepeats = (id: string) =>
  request<PlaylistChanged>(`/api/playlists/${encodeURIComponent(id)}/repeats`, { method: 'DELETE' });

import type { AppendTracksAnswer } from './generated/AppendTracksAnswer';
/** Add tracks (ids on `source`, in order) at a playlist's end, whether or not it holds them already: Add again. */
export const appendTracks = (id: string, source: string, ids: string[]) =>
  laterJson<AppendTracksAnswer>(`/api/playlists/${encodeURIComponent(id)}/append`, { source, ids }, () => ({
    playlist: id,
    added: ids.length,
    undo: null,
  }));

/** `signal`: a view's one ask (lib/viewAsks): aborted by its next one. */
export const playlistRows = (id: string, source?: string, signal?: AbortSignal) =>
  read(
    () => quietly<PlaylistRowsAnswer>(`/api/playlists/${encodeURIComponent(id)}/rows${source ? `?source=${encodeURIComponent(source)}` : ''}`, { signal }),
    () => devicePlaylistRows(id, source),
  );
/** The playlists as `/api/state` lists them, through the door (0.17): from this device while reads come from it. */
export const readPlaylists = (source?: string) => read(() => getState(source).then((s) => s.playlists), () => devicePlaylists(source));

import type { EditPlaylistAnswer } from './generated/EditPlaylistAnswer';
/** Saves a playlist edited in its view (decision 0023): its lines reordered or some left out (`entries`), replacing
 *  `expected` (the lines as the view showed them); refused when it changed since. `without`: the switch its rows were drawn
 *  with, as they said it (LC11): a hidden line keeps its place. */
export const editPlaylist = (id: string, expected: string[], entries: string[], without: readonly string[]) =>
  request<EditPlaylistAnswer>(`/api/playlists/${encodeURIComponent(id)}/entries`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(editBody(expected, entries, without)),
  });

/** A playlist's edits as operations (decision 0087, lib/playlistOps): through the outbox, so they are made with no
 *  network too; Cratarr merges them and answers with the entries as they now stand and what it refused (`OpsAnswer`;
 *  meanwhile none of either, nothing refused: SCENARIOS-RO RO2). */
export const playlistOps = (id: string, ops: PlaylistOp[]) =>
  laterJson<OpsAnswer | { rev: null; entries: null; refused: [] }>(`/api/playlists/${encodeURIComponent(id)}/ops`, { ops }, () => ({
    rev: null,
    entries: null,
    refused: [],
  }));

/** What changed since `since` (decision 0087, lib/changes), of these kinds. */
/** `index`: where this device's index stands, for the log's word on the library (lib/deviceSync): a device with none asks none. */
export const getChanges = (since: number, kinds: readonly string[], index?: number | null) =>
  quietly<Changes>(
    `/api/changes?${new URLSearchParams({ since: String(since), ...(typeof index === 'number' ? { kinds: [...kinds, 'index'].join(','), index: String(index) } : { kinds: kinds.join(',') }) })}`,
  );

/** Lists like a list, of its kind (the one similarity): the closest first, each with how alike (0 to 100). */
import type { Alike } from './generated/Alike';
export type { Alike };
export const similarAlbums = (source: string, album: string) =>
  quietly<Alike[]>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/similar`);
export const similarPlaylists = (id: string) => quietly<Alike[]>(`/api/playlists/${encodeURIComponent(id)}/similar`);
export const similarCrates = (id: string) => quietly<Alike[]>(`/api/crates/${encodeURIComponent(id)}/similar`);
export const playlistCovers = (id: string) =>
  quietly<CoverRef[]>(`/api/playlists/${encodeURIComponent(id)}/covers`);
export const renamePlaylist = (id: string, to: string) =>
  laterJson<PlaylistChanged>(`/api/playlists/${encodeURIComponent(id)}/rename`, { to }, () => ({ playlist: id, undo: null }));
import type { DeletePlaylistAnswer } from './generated/DeletePlaylistAnswer';
export const deletePlaylist = (id: string) =>
  request<DeletePlaylistAnswer>(`/api/playlists/${encodeURIComponent(id)}`, { method: 'DELETE' });
/** Shares one's own playlist with the other users, or stops (decision 0051): they see it, play it and copy it. */
export const setPlaylistShared = (id: string, shared: boolean) =>
  request<void>(`/api/playlists/${encodeURIComponent(id)}/shared`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ shared }) });
import type { CopyPlaylistAnswer } from './generated/CopyPlaylistAnswer';
/** Another user's shared playlist (its id "owner/name"), copied into one's own under a free name: that name. */
/** A copy of another's shared playlist into one's own: its id and the free name the server gave it (PK3). */
export const copyPlaylist = (id: string) => post<CopyPlaylistAnswer>(`/api/playlists/${encodeURIComponent(id)}/copy`, {});

/** The other names a playlist is spoken as, exactly these. */
/** The names a playlist is also spoken as, from what was typed (comma-separated). */
export const spokenNames = (text: string) =>
  text
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);

import type { SpokenSetAnswer } from './generated/SpokenSetAnswer';
export const setSpoken = (id: string, names: string[]) =>
  request<SpokenSetAnswer>(`/api/playlists/${encodeURIComponent(id)}/spoken`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ names }),
  });
const linkPath = (id: string, target: string, extra: Record<string, string> = {}) =>
  `/api/playlists/${encodeURIComponent(id)}/link?${new URLSearchParams({ target, ...extra })}`;
/** Link a playlist to a target, or change how it is kept (the state wanted: safe to repeat). */
export const linkPlaylist = (id: string, target: string) => request<null>(linkPath(id, target), { method: 'PUT' });
/** Take a link off; its copy on the target is deleted. */
export const unlinkPlaylist = (id: string, target: string) => request<null>(linkPath(id, target), { method: 'DELETE' });

export const getStatus = () => quietly<StatusView>('/api/status');

/** A server library as it is used: its kind in the list, someone's own music, or not used. */
export type LibraryUse = LibrarySetting['kind'] | 'own' | 'unused';

/** Measure a template as typed; without one, the template in use. */
export const checkNaming = (template?: string) =>
  quietly<NamingView>(`/api/settings/naming${template === undefined ? '' : `?template=${encodeURIComponent(template)}`}`);

export const getSettings = () => request<SettingsView>('/api/settings');

export const getCatalogue = () => quietly<CatalogueStatus>('/api/catalogue');
/** Types and years into the files (0.13; the owner, 2026-10-31; administrators'): whether Cratarr offers to write a
 *  record's release types, its year and Classical into its files' tags, and how many records' files differ now. */
export const getFileFacts = () => quietly<FileFacts>('/api/settings/file-facts');
export const setFileFacts = (on: boolean) =>
  request<FileFacts>('/api/settings/file-facts', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ on }) });

// The Catalogue's words (decision 0097, the controls; administrators'): per kind whether Cratarr's are written into the
// files, its sources on or off, and its spellings that are one word. Type and year share one write (0.13's switch): set
// either, both come back changed. Their sources and spellings are none; `hand` is always on.
export const getWordsCatalogue = () => request<WordsCatalogue>('/api/words/catalogue');
export const setWordsKind = (kind: CatalogueKind, part: { write?: boolean; sources?: Partial<Record<WordSource, boolean>> }) =>
  request<WordsOfKind>(`/api/words/catalogue/${kind}`, json('PUT', part));
/** A word's other spellings (none: its entry goes), back as the kind's list. */
export const setWordAliases = (kind: CatalogueKind, word: string, aliases: string[]) =>
  request<WordAliases[]>(`/api/words/aliases/${kind}`, json('PUT', { word, aliases }));
/** `from` read as `into` everywhere (Merge into…; Rename everywhere with a new spelling), back as the kind's list. */
export const mergeWord = (kind: CatalogueKind, from: string, into: string) => request<WordAliases[]>(`/api/words/${kind}/merge`, json('POST', { from, into }));
/** A track's own words where they differ from its record's: a list sets them, null goes back to the record's. */
export const setTrackWords = (source: string, id: string, words: TrackWords) =>
  request<TrackWords>(`${trackPath(source, id)}/words`, json('PUT', words));

// One way to change files (decision 0092; administrators'): a plan reviewed (what each record's files hold, what
// Cratarr holds, and from where), applied as a run; every run in one shape, also told live (`file_run`).
/** A field's change: its values as the files hold them and as Cratarr does ([] none); `track` where it differs by
 *  track (else the same in every file of the record). */
import type { FileField } from './generated/FileField';
export type { FileField };
/** A record in a plan, or in a run (`written` of its `files`, `undone`). */
/** `stamp`: what the sheet shows of it, sent back with Write so a record changed since is set aside (a plan's, not a run's). */
import type { FileRecord } from './generated/FileRecord';
export type { FileRecord };
/** `making`: still being made (a match looked for): asked again. */
import type { FilePlan } from './generated/FilePlan';
export type { FilePlan };
/** A fix plan's choices besides the records ticked: per record the fields ticked, a genre's words picked. */
import type { FileChosen } from './generated/FileChosen';
export type { FileChosen };
/** A run: `l…` while live, `r…` once kept (its undo token too); `done` of `of` records; `albums` how many. */
import type { FileRun } from './generated/FileRun';
export type { FileRun };
/** A record's files against Cratarr (`done` of `of` files while writing; `written` for a day): the server's. */
import type { FilesState } from './generated/FilesState';
export type { FilesState };
const posting = (body: unknown): RequestInit => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
export const getFilePlan = (kind: string, albums?: string[]) =>
  request<FilePlan>(`/api/file-changes/plans/${encodeURIComponent(kind)}${albums?.length ? `?albums=${albums.map(encodeURIComponent).join(',')}` : ''}`);
export const applyFilePlan = (kind: string, records: Pick<FileRecord, 'album' | 'stamp'>[], chosen?: FileChosen) =>
  request<FileRun>(
    `/api/file-changes/plans/${encodeURIComponent(kind)}/apply`,
    posting({ albums: records.map((r) => r.album), stamps: Object.fromEntries(records.flatMap((r) => (r.stamp ? [[r.album, r.stamp]] : []))), ...chosen }),
  );
export const getFileRuns = (since?: number) => request<FileRun[]>(`/api/file-changes/runs${since ? `?since=${since}` : ''}`);
import type { FileRunAnswer } from './generated/FileRunAnswer';
export const getFileRun = (id: string) => request<FileRunAnswer>(`/api/file-changes/runs/${encodeURIComponent(id)}`);
export const undoFileRun = (id: string, albums?: string[]) => request<FileRun>(`/api/file-changes/runs/${encodeURIComponent(id)}/undo`, posting(albums ? { albums } : {}));

/** Folders, chosen and shown (decision 0044): a folder in the browser, with how much audio is in it (`more`: past the
 *  count) and whether Cratarr can write there; at a place (`path` null: the top, Cratarr's mounts), `parent` null: up is
 *  the top. */
export const browseFolders = (path?: string | null) =>
  request<FolderListing>(`/api/folders${path ? `?path=${encodeURIComponent(path)}` : ''}`);
/** A chosen folder's row: whether it is there and writable, its disk's free bytes, and the tracks Cratarr knows in it. */
export const folderStatus = (path: string) => quietly<FolderStatus>(`/api/folders/status?path=${encodeURIComponent(path)}`);
import type { SuggestedFoldersAnswer } from './generated/SuggestedFoldersAnswer';
/** Music folders Cratarr found that are not chosen yet. */
export const suggestedFolders = () => quietly<SuggestedFoldersAnswer>('/api/folders/suggested');

/** A file the catalogue could not read properly. */
import type { FileProblem } from './generated/FileProblem';
export type { FileProblem };

export const getFileProblems = () => request<FileProblem[]>('/api/catalogue/problems');

export const getSubsonicAccounts = () => quietly<SubsonicAccounts>('/api/subsonic/accounts');
/** The first account; refused once one exists. */
export const createSubsonicAccount = (username: string, password: string) =>
  post<SubsonicAccounts>('/api/subsonic/accounts', { username, password });
export const changeSubsonicPassword = (username: string, current: string, password: string) =>
  post<SubsonicAccounts>('/api/subsonic/password', { username, current, password });

/** Sign-in everywhere (decision 0043): whether every request needs a sign-in, and switching it (the password again). */
export const getSignInRequired = () => quietly<SignInRequired>('/api/auth/required');
export const setSignInRequired = (on: boolean, password: string) =>
  request<SignInRequired>('/api/auth/required', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ on, password }) });
/** An API key (decision 0043), for what cannot sign in on a page (Home Assistant): never the key itself. Since
 *  decision 0051 it acts for its owner, and only reads (`read`) or also plays and changes (`control`); kept with what
 *  uses it (`purpose`, the owner, 2026-10-24: under Connections, not Authentication). */
/** A new key: `key` is shown in this answer only, never again. */
export const newApiKey = (name: string, password: string, owner?: string, scope?: ApiKey['scope'], purpose?: NonNullable<ApiKey['purpose']>) =>
  post<NewKeyAnswer>('/api/auth/keys', { name, password, owner, scope, purpose });
/** Every key (an administrator's list); what uses each is its `purpose`. */
export const getApiKeys = () => quietly<KeysAnswer>('/api/auth/keys');
/** Connections' Home Assistant: its keys (their last use is when it last called) and the weather it last told. */
export const getHomeAssistant = () => quietly<HomeAssistantAnswer>('/api/connections/home-assistant');
/** Home Assistant switched on or off: off, its keys are kept but refused. */
export const setHomeAssistantOn = (on: boolean) => putJson('/api/connections/home-assistant', { on });

/** A device that belongs to an account (it plays only on its own, decision 0051): `id` is its player's name. One that is
 *  connected, or a Kodi (removed under Players), is not taken away. */
/** Whether a device can be taken away now. */
export const removable = (d: AccountDevice) => !d.online && d.kind !== 'kodi';
/** Whoever is signed in (decision 0051): their name (from the directory), whether they administer this server, what they
 *  may do, whether they have set a password for OpenSubsonic apps, their devices and sign-ins. */
export const getMe = () => quietly<AccountView>('/api/me');
/** A preference kept on the account (decision 0101 point 14, lib/accountPrefs): its value, and when it was changed
 *  (epoch ms). */
/** The account's preferences, those the server holds. */
export const getPreferences = () => quietly<PreferencesView>('/api/me/preferences').then((r) => r.values);
/** A preference as changed on this device at `changed`: the server keeps it if that is later than what it holds (per
 *  preference the latest change wins, the whole value; one ahead of its clock counts as now), and answers what it
 *  holds then. */
export const putPreference = (key: string, value: unknown, changed: number) =>
  quietly<Preference>(`/api/me/preferences/${key}`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ value, changed }) });
/** What this server can do (0.11, lib/capabilities): the names of what it has configured and what its code supports. */
export const getCapabilities = () => quietly<import('./generated/Capabilities').Capabilities>('/api/capabilities');
/** Ends one of one's own sign-ins, or takes one of one's own devices away. */
export const endMySession = (id: string) => request<void>(`/api/me/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
export const removeMyDevice = (id: string) => request<void>(`/api/me/devices/${encodeURIComponent(id)}`, { method: 'DELETE' });
/** About Cratarr: its version, since when it runs, its licence (SPDX) and where its source is. */
export const getAbout = () => quietly<AboutAnswer>('/api/about');
/** What's New (UC02, UC03): what this account has not seen, newest first (lib/whatsNewRule); marked seen up to a version. */
export const getWhatsNew = () => quietly<import('./whatsNewRule').WhatsNew>('/api/whats-new');
import type { WhatsNewSeenAnswer } from './generated/WhatsNewSeenAnswer';
export const whatsNewSeen = (version: string) => post<WhatsNewSeenAnswer>('/api/whats-new/seen', { version });
/** Cratarr restarted (0.9.6; its administrators'): it answers, then stops as `docker stop` stops it, and Docker's
 *  restart policy starts it again. */
export const restartServer = () => post<RestartAnswer>('/api/server/restart', {});
/** Whether the server answers at all (its health), as a restart waits for it to be back. */
export async function serverAnswers(): Promise<boolean> {
  try {
    return (await fetch('/api/health', { cache: 'no-store' })).ok;
  } catch {
    return false;
  }
}
/** One's own settings (decision 0051), one object per account, as the pages and the app name its parts; `version`
 *  counts its saves (0: none kept yet). A save names the version it changed, and is refused (409) if another came first. */
export const getMySettings = () => quietly<OwnSettingsAnswer>('/api/me/settings');
/** How well these tracks (song ids) fit the account's taste (decision 0094: Best match on the lists the page orders
 *  itself, a playlist's, a record's, an artist's): `{id: fit}` for those whose fit is known, the higher the better. */
export const tasteFits = (ids: string[]) =>
  quietly<Record<string, number>>('/api/me/taste/fits', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ ids }) });
export const putMySettings = (base: number, settings: Record<string, unknown>) =>
  request<OwnSettingsSaved>('/api/me/settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ base, settings }) });
/** Each server's own name and libraries, and what each library is used as, for everyone (the filter): the part of the
 *  server's settings that is not its administrators' alone. */
export const getLibraries = () => quietly<LibrariesView>('/api/libraries');
/** Their own password for OpenSubsonic apps, whose sign-in needs the password itself (a directory never gives it): set with
 *  the password they sign in with (`current`), a lasting way in being more than a page left open may make. */
export const setAppPassword = (current: string, password: string) =>
  request<void>('/api/me/subsonic-password', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ current, password }) });
/** Every user, for the administrators' Users panel: their profile, permissions, devices, sign-ins. `directory`: an
 *  account from the directory (its name and role set there); else Cratarr's own (decision 0051, amended 2026-10-19). */
export const getUsers = () => request<UsersAnswer>('/api/users').then((r) => r.users);
const putJson = (url: string, body: unknown) => request<void>(url, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
const userUrl = (name: string, what: string) => `/api/users/${encodeURIComponent(name)}/${what}`;
/** A Cratarr account of its own (the first one there is administers, whatever is asked). */
export const createUser = (name: string, password: string, admin: boolean) => post<AccountView>('/api/users', { name, password, admin });
/** A Cratarr account's role (never one's own, never the last active administrator's). */
export const setUserRole = (name: string, admin: boolean) => putJson(userUrl(name, 'role'), { admin });
/** A Cratarr account's new password, set by an administrator; its other sign-ins end. */
export const setUserPassword = (name: string, password: string) => putJson(userUrl(name, 'password'), { password });
/** A user's room in GB (AL01, OQ-R5: decimals taken, kept in bytes), set by an administrator. */
export const setUserRoom = (name: string, gb: number) => putJson(userUrl(name, 'room'), { gb });
/** A Cratarr account switched off (its data kept, its sign-ins ended) or on again. */
export const setUserActive = (name: string, active: boolean) => putJson(userUrl(name, 'active'), { active });
/** One's own password, for a Cratarr account (it is its OpenSubsonic one too). */
export const changeOwnPassword = (current: string, password: string) => putJson('/api/me/password', { current, password });
export const setPermissions = (name: string, p: Permissions) =>
  request<void>(`/api/users/${encodeURIComponent(name)}/permissions`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(p) });
/** Ends a user's sign-in (an administrator, or the user themselves). */
export const endSession = (name: string, id: string) =>
  request<void>(`/api/users/${encodeURIComponent(name)}/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
/** Takes a device from a user: it plays for nobody until it signs in again. */
export const removeDevice = (name: string, id: string) =>
  request<void>(`/api/users/${encodeURIComponent(name)}/devices/${encodeURIComponent(id)}`, { method: 'DELETE' });
export const revokeApiKey = (id: string) => request<void>(`/api/auth/keys/${encodeURIComponent(id)}`, { method: 'DELETE' });

/** A directory (LDAP) asked first at sign-in (decision 0040): set by the operator in `ldap.json`, shown read-only. */
import type { DirectoryConfig } from './generated/DirectoryConfig';
export type { DirectoryConfig };
import type { DirectorySettings } from './generated/DirectorySettings';
export type { DirectorySettings };
export const getDirectory = () => quietly<DirectorySettings>('/api/auth/ldap');

/** Importing an account's plays, favourites, ratings and added dates from a server into a Subsonic account. */
export const getImportSources = () => quietly<ImportSources>('/api/subsonic/import/sources');
/** The import running now, or the last one. */
export const getImport = () => quietly<ImportNow>('/api/subsonic/import');
export const startImport = (r: ImportRequest) => post<ImportStarted>('/api/subsonic/import', r);
/** An import from a server undone as a whole (decision 0067): what it took back. */
export const undoImport = (source: string, user: string, account: string) =>
  request<ImportUndoneAnswer>('/api/subsonic/import', { method: 'DELETE', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ source, user, account }) });

/** The saved Lidarr's quality and metadata profiles ([id, name]) and root folders: Want's choices on its page. */
export const getLidarrOptions = () => quietly<LidarrOptions>('/api/settings/lidarr/options');
import type { LastfmServerKeyAnswer } from './generated/LastfmServerKeyAnswer';
/** The server's own Last.fm key for Discover (artists like each account's own most played, decision 0069 amended): in
 *  use, and saved here (else the container's LASTFM_API_KEY gives it). The key itself is never sent. */
/** `set`: in use (false while switched off); `saved`: a key kept; `enabled`: switched on (0.9.6). */
export const getLastfmServerKey = () => quietly<LastfmServerKeyAnswer>('/api/settings/lastfm');
/** Switched on or off, the key kept (0.9.6: off, no Discover artists from it). */
export const setLastfmEnabled = (enabled: boolean) => putJson('/api/settings/lastfm', { enabled });
/** The server's own Last.fm key saved at once; an empty one takes it away. */
export const setLastfmServerKey = (key: string) => putJson('/api/settings/lastfm', { key });
/** The server's Discogs app (0.9.5): set or not, and the requests a minute Discogs last allowed. The secret is never
 *  sent back; both empty take it away. */
import type { DiscogsSetting } from './generated/DiscogsSetting';
export type { DiscogsSetting };
export const getDiscogs = () => quietly<DiscogsSetting>('/api/settings/discogs');
export const setDiscogs = (key: string, secret: string) =>
  request<DiscogsSetting>('/api/settings/discogs', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ key, secret }) });
/** Switched on or off, the keys kept (0.9.6: off, Discogs is asked nothing). */
export const setDiscogsEnabled = (enabled: boolean) =>
  request<DiscogsSetting>('/api/settings/discogs', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) });
/** The server's slskd, Soulseek (0.9.8: single-track replacement): its address, its API key kept or not (`set`; the
 *  key is never sent back), the folder its completed downloads are in as Cratarr sees them, and what it answered: its
 *  version, or what is wrong. */
import type { SlskdSetting } from './generated/SlskdSetting';
export type { SlskdSetting };
export const getSlskd = () => quietly<SlskdSetting>('/api/settings/slskd');
/** Saved at once; without a key the kept one stays, an empty address takes it away. */
export const setSlskd = (s: { url: string; key?: string; folder: string }) =>
  request<SlskdSetting>('/api/settings/slskd', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(s) });
/** Switched on or off, the key kept (0.9.8: off, slskd is asked nothing). */
export const setSlskdEnabled = (enabled: boolean) =>
  request<SlskdSetting>('/api/settings/slskd', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) });
/** The disk floor (AL03; administrators'), as just read against the disks users' music lands on. */
export const getFloor = () => request<Floor>('/api/settings/floor');
/** The floor set, in GB from 0: the answer is the floor read again. */
export const setFloor = (gb: number) =>
  request<Floor>('/api/settings/floor', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ gb }) });
/** The server's AcoustID key (0.9.8: single-track replacement fingerprints what it fetched): set or not, never sent
 *  back; an empty one takes it away. */
import type { AcoustidSetting } from './generated/AcoustidSetting';
export type { AcoustidSetting };
export const getAcoustid = () => quietly<AcoustidSetting>('/api/settings/acoustid');
export const setAcoustid = (key: string) =>
  request<AcoustidSetting>('/api/settings/acoustid', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ key }) });
/** How Cratarr's MusicBrainz questions stand (0.9.6; administrators'): when it last answered or failed (since the
 *  server started), its pace, each background pass (how many of the albums with a release it has asked about). */
import type { MusicBrainzStatus } from './generated/MusicBrainzStatus';
export type { MusicBrainzStatus };
export const getMusicBrainz = () => quietly<MusicBrainzStatus>('/api/settings/musicbrainz');
/** Settings › Connections' state words: each service with Health's own word for its row (T-HS01-10, lib/connectionStates). */
export const getConnectionStates = () => request<ConnectionStates>('/api/settings/connections/state');
/** Every source the server asks (EQ1, lib/sources): its switch and its pace now. */
export const getSources = () => quietly<SourcesAnswer>('/api/settings/sources');
/** A source switched on or off, whichever it is (EQ1): every source as it is now. */
export const setSourceOn = (name: string, on: boolean) =>
  request<SourcesAnswer>(`/api/settings/sources/${encodeURIComponent(name)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ enabled: on }),
  });
/** Switched on or off (off: no background passes, and Find more music, Renumber and artist lookups say so). */
export const setMusicBrainzEnabled = (enabled: boolean) =>
  request<MusicBrainzStatus>('/api/settings/musicbrainz', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) });

import type { BandcampSetting } from './generated/BandcampSetting';
/** Bandcamp switched on or off, and until when it is left alone after its browser check (O4; on again lifts that, V8): an
 *  administrator's (lib/serverSwitches). */
export const getBandcamp = () => quietly<BandcampSetting>('/api/settings/bandcamp');
export const setBandcampEnabled = (enabled: boolean) =>
  request<import('./serverSwitches').BandcampSetting>('/api/settings/bandcamp', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) });
import type { BackgroundSetting } from './generated/BackgroundSetting';
/** Whether Cratarr reads outside services in the background (O5): off is "Pause background reading". An administrator's. */
export const getBackground = () => quietly<BackgroundSetting>('/api/settings/background');
export const setBackground = (s: import('./serverSwitches').BackgroundSetting) =>
  request<import('./serverSwitches').BackgroundSetting>('/api/settings/background', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(s) });

/** Check a Lidarr as filled in; nothing is saved. Null for a blank address. */
export const previewLidarr = (draft: LidarrConfig) => post<LidarrView | null>('/api/settings/lidarr', draft);

/** `lidarr` left out: keep the saved one. */
export const saveSettings = (
  sources: SourceConfig[],
  extra: { tag_rules: TagRules; lidarr?: LidarrConfig; trash_days: number; naming?: string },
) =>
  request<SettingsView>('/api/settings', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ sources, ...extra }),
  });

/** One source as it is being filled in: status, choices and libraries, nothing saved. */
export const previewSource = (source: SourceConfig) => post<SourceView>('/api/settings/preview', { source });

/** An album held twice or more (the server's duplicates): each copy's folder, its tracks with their plays and favourites, how
 *  each later copy compares with the first, and which to keep. */
import type { DuplicateAlbum } from './generated/DuplicateAlbum';
import type { DuplicateTrack } from './generated/DuplicateTrack';
import type { DuplicateComparison } from './generated/DuplicateComparison';
import type { DuplicateGroup } from './generated/DuplicateGroup';
export type { DuplicateAlbum as Album, DuplicateTrack as AlbumTrack, DuplicateComparison as Comparison, DuplicateGroup as AlbumGroup };

import type { AlbumDuplicatesAnswer } from './generated/AlbumDuplicatesAnswer';
export const getAlbumDuplicates = () => request<AlbumDuplicatesAnswer>('/api/albums/duplicates');
/** Every domain's findings, worst first, the most recent first among equals; when each domain was checked. */
export const getHealthReport = () => request<HealthReport>('/api/health/report');
import type { ReconnectAnswer } from './generated/ReconnectAnswer';
/** A track on Health's Missing music is `to` (A5): for good, so what names it follows it. */
export const reconnectTrack = (track: string, to: string) => post<ReconnectAnswer>('/api/missing/reconnect', { track, to });
import type { MissingGoneAnswer } from './generated/MissingGoneAnswer';
/** Tracks of Missing music let go (LS02, administrators'): each with no file left retires as a reconnect retires one, its plays
 *  kept should its file come back; a record left with no tracks retires too. */
export const missingGone = (tracks: string[]) => post<MissingGoneAnswer>('/api/missing/gone', { tracks });
import type { MissingAcceptAnswer } from './generated/MissingAcceptAnswer';
/** A held library's walk let through (LS03, administrators'): what was not found there leaves the library, its moves found. */
export const missingAccept = (folder: string) => post<MissingAcceptAnswer>('/api/missing/accept', { folder });
/** A stuck change's step tried again now (SE1b, administrators'): failing again, its cause. */
export const changeRetry = (token: string) => post<unknown>(`/api/changes/${encodeURIComponent(token)}/retry`, {});
/** A stuck change dropped (SE1b, administrators'): its steps not run never will be, its done ones undone where they can be. */
export const changeDrop = (token: string) => post<unknown>(`/api/changes/${encodeURIComponent(token)}/drop`, {});
/** A record's own Health problems (0.14, `/api/albums/{source}/{id}/health`): each finding that names it, worst first, by
 *  its kind (the report's key) and row, with only the record's items; its tracks' file problems as `files:{kind}`
 *  findings, an item for each track (`track`, `files`, the problem in `line`). */
export const getRecordHealth = (source: string, id: string) =>
  quietly<RecordHealth>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(id)}/health`);

/** The intake card (0.14; the owner, 2026-11-02: Health's "Records waiting for you", checks on top, tracks under): a
 *  record waiting in an Incoming library of Cratarr's own, where it came from, its format, its checks (`waiting` while
 *  its tracks are still heard: asked again), its tracks (length beside the reference's, 48 peaks 0–255, three snippets'
 *  starts in ms), and Keep suggested where every check agrees. */
import type { IntakeCheckKey } from './generated/IntakeCheckKey';
export type { IntakeCheckKey };
import type { CardCheck } from './generated/CardCheck';
export type { CardCheck };
import type { IntakeTrack } from './generated/IntakeTrack';
export type { IntakeTrack };
import type { IntakeCard } from './generated/IntakeCard';
export type { IntakeCard };
export const getIntakeCard = (source: string, album: string) => request<IntakeCard>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/card`);

/** A record's references (0.14; the owner, 2026-11-02: a row per source): what each source says of it, agreeing,
 *  differing, found (nothing to compare yet) or missing; the one that counts (Use this, or a link pasted: its source
 *  then counts), and whether it was checked by hand. `lengths`: ms per track in the source's own order, 0 where it
 *  gives none; `guessed`: not certain to be this record (Discogs and Bandcamp until confirmed or pasted; MusicBrainz
 *  where its release is not the one the files name). */
import type { ReferenceSource } from './generated/ReferenceSource';
export type { ReferenceSource };
import type { Reference } from './generated/Reference';
export type { Reference };
/** A record's references; after a Confirm or a pasted link, `task` names the record's read it began (`record:read`, keyed by the
 *  record), whose findings reach the page by `changed` for the record. */
import type { References } from './generated/References';
export type { References };
export const getReferences = (album: string) => request<References>(`/api/albums/cratarr/${encodeURIComponent(album)}/references`);
/** Use this (`counting`), Confirm (`confirm`: a guessed one is this record), Paste a link (`link`: its source then
 *  counts), Checked by hand (`by_hand`; the first time also the record's type and year, as set): the references then. */
export const setReferences = (album: string, choice: { counting?: ReferenceSource | null; confirm?: ReferenceSource; link?: string; by_hand?: boolean }) =>
  request<References>(`/api/albums/cratarr/${encodeURIComponent(album)}/references`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(choice),
  });

/** One copy of a record: one folder's files of it (docs/explanation/records-and-copies.md). `format` and `kbps` are as `ListedAlbum`'s,
 *  `bits` and `rate` a lossless copy's, null where one of its files is not read. `deletable`, `keepable`, `keep_to` and
 *  `lacks` are what the viewer may do with this copy and what it lacks: said on the copy alone (C36; another server's album
 *  comes with its one copy). `plays`: the
 *  one the server would play them. `size`: its files' bytes, null where not known. `tracks`: how many of the record's it
 *  holds. `job`: the conversion at work on this copy, `Job.id`. */
import type { AlbumCopy } from './generated/AlbumCopy';
export type { AlbumCopy };

/** A copy against another of its record (C37a): `better` where it ranks above it, `replaces` where that copy lies in a main
 *  library (Replace's), that copy's `library` and folder there (`dir`), and `why` in words. An Incoming copy's is against the
 *  copy that plays its record for most; someone's own copy's against each main library's copy it beats (RY01). */
import type { Against } from './generated/Against';
export type { Against };

/** An album in a server's library list (Incoming, Collection): the server's (store `source::Album`). */
import type { ListedAlbum } from './generated/ListedAlbum';
export type { ListedAlbum };

/** One server's album list as the shelf shows it: the server's AlbumsSource, whose libraries a device's own list (LocalAlbums,
 *  decision 0052) says none of. */
export type ShelfSource = Omit<AlbumsSource, 'libraries' | 'library_info'> & Partial<Pick<AlbumsSource, 'libraries' | 'library_info'>>;

/** A used library of a server, as the page shows it (decision 0101 point 1: no roles; the list's order is the default,
 *  the first main library taking every fallback): a main library, an Incoming (its fetcher's), or someone's own music
 *  (`owner`; `mine`: the viewer's). `colour`: the dot on its albums (decision 0034); `quality`: its limit on the way in.
 *  `seen`: whether Cratarr sees its files (`seen_why` when not). `naming`: a main library's template, Keep and Move
 *  renaming by the target's. */
import type { LibraryInfo } from './generated/LibraryInfo';
export type { LibraryInfo };

/** A server's albums of every used library in one list (decision 0034), with what holds between them: the server's. */
import type { AlbumsSource } from './generated/AlbumsSource';
import type { AlbumsView } from './generated/AlbumsView';
export type { AlbumsSource, AlbumsView };

/** Every album of each server's used libraries (the Library page). `fresh` asks past the service worker's copy (which
 *  answers at once, see sw.js) for the server's latest. */
export const getAlbums = (source?: string, fresh = false) =>
  read(
    () => quietly<AlbumsView>(`/api/albums${follow(source)}`, fresh ? { cache: 'no-cache' } : undefined),
    () => deviceAlbums(source),
  );

// Classical (0.10): its composers, each one's records, a record's mark, and a track's other versions (the library's
// recordings of the same work, by MusicBrainz's work links).
/** `without`: the libraries switched off (their counts; a composer with none there left out). */
export const getClassicalComposers = (without?: string[]) => {
  const u = new URLSearchParams();
  for (const w of without ?? []) u.append('without', w);
  return quietly<import('./composers').Composer[]>(`/api/classical/composers${without?.length ? `?${u}` : ''}`);
};
import type { ClassicalComposerAnswer } from './generated/ClassicalComposerAnswer';
export const getClassicalComposer = (key: string) => quietly<ClassicalComposerAnswer>(`/api/classical/composers/${encodeURIComponent(key)}`);
// Works and movements (0.12, decision 0086, when the server says `works`): a composer's works, and a work with its
// movements and the library's recordings of it (Cratarr's own library).
export const getComposerWorks = (key: string) => quietly<import('./works').WorkListed[]>(`/api/classical/composers/${encodeURIComponent(key)}/works`);
export const getWork = (mbid: string) => quietly<WorkView>(`/api/works/${encodeURIComponent(mbid)}`);
import type { SetOverridesAnswer } from './generated/SetOverridesAnswer';
/** Sets records' own values by hand, for every account (0.13, administrators'; lib/recordEdit): a field present sets it,
 *  null puts it back to what Cratarr finds, one absent is left alone. One call for one record or a selection. */
export const setAlbumOverrides = (albums: string[], set: import('./recordEdit').OverrideSet) =>
  request<SetOverridesAnswer>('/api/albums/overrides', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ albums, set }) });
/** Marks a record classical or not, library-wide (administrators'); null: as Cratarr finds it. */
export const markClassical = (source: string, id: string, mark: ClassicalMark | null) =>
  request<MarkClassicalAnswer>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(id)}/classical`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ mark }),
  });
import type { TrackVersion } from './generated/TrackVersion';
export type { TrackVersion };
import type { TrackVersions } from './generated/TrackVersions';
export type { TrackVersions };
/** A track's work and the library's other recordings of it; 404 where it has no work link. */
export const getTrackVersions = (source: string, id: string) => quietly<TrackVersions>(`/api/tracks/${encodeURIComponent(source)}/${encodeURIComponent(id)}/versions`);
/** Play an album of a connected server on the followed player; answers with the player's label. */
export const playAlbum = (source: string, album: string) =>
  request<PlayerCommandAnswer>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/play`, { method: 'POST' });
/** Make an album a favourite or not (the album panel's heart). */
export const setAlbumFavorite = (source: string, album: string, on: boolean) =>
  later<Applied<AlbumFavoriteAnswer>>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/favorite?on=${on}`, { method: 'POST' }, () => ({ favorite: on }));
/** The album's cover as the server has it (no picture chosen on this device, no reading again). */
export const serverCoverUrl = (source: string, album: string) =>
  source === 'device'
    ? `/__device/cover/${encodeURIComponent(album)}`
    : // A Bandcamp album's: its page's, relayed (an album's id there is its track 0's, decision 0071).
      source === 'bandcamp'
      ? `/api/cover/bandcamp/${encodeURIComponent(album)}`
      : `/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/cover`;
/** The album's cover as this device shows it: a picture chosen here, else the server's, its address carrying the
 *  cover's stamp (lib/coverStamps: a new cover, a new address, everywhere) and, just after a change made here, a round
 *  of its own (until the stamp has come). Cratarr's own library has no covers of a device's own (the owner,
 *  2026-10-25: its administrators upload one for everyone instead), so one chosen here before is passed over. */
export const albumCoverUrl = (source: string, album: string) => {
  // A server's mode (decision 0098): its covers through the app, with the sign-in it keeps.
  if (isServerSource(source)) return serverAlbumCoverUrl(source, album);
  const key = coverKey(source, album);
  const v = [coverStamps[key], coverRounds[key]].filter(Boolean).join('-');
  return (source === 'cratarr' ? undefined : localCovers[key]) ?? `${serverCoverUrl(source, album)}${v ? `?v=${v}` : ''}`;
};
/** How the owner used an album (decided 2026-10-16: the Library's orders and filters): its plays, when last played
 *  (epoch seconds), its rating (0: none). */
import type { AlbumUse } from './generated/AlbumUse';
export type { AlbumUse };
/** Every album of a server played or rated, by id; read fresh each time (plays change). */
export const getAlbumUses = (source: string) => quietly<Record<string, AlbumUse>>(`/api/album-uses/${encodeURIComponent(source)}`);
import type { AlbumRatingAnswer } from './generated/AlbumRatingAnswer';
/** An album's rating, 0 to 5; null when its server keeps none. */
export const getAlbumRating = (source: string, album: string) =>
  quietly<AlbumRatingAnswer>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/rating`);
export const setAlbumRating = (source: string, album: string, stars: number) =>
  later<Applied<AlbumRatingAnswer>>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/rating?stars=${stars}`, { method: 'POST' }, () => ({ rating: stars }));

/** A player control, as the now-playing header sends it (the server's Transport). */
import type { Transport } from './generated/Transport';
export type { Transport };

// The local player (decision 0022): a playlist's track ids, a track's details, and handing a queue to the server's
// player (from a track and a position).
export const playlistTrackIds = (id: string, source?: string) =>
  request<PlaylistTracksAnswer>(`/api/playlists/${encodeURIComponent(id)}/tracks${follow(source)}`);
const trackPath = (source: string, id: string) => `/api/track/${encodeURIComponent(source)}/${encodeURIComponent(id)}`;

export const trackDetails = (source: string, id: string) =>
  quietly<TrackInfoAnswer>(trackPath(source, id));

/** A given track's playlists and favourite: for the local player's track (decision 0022), what `State` is for the
 *  server's player's. `favorite` null: not known. */
import type { TrackStateView } from './generated/TrackStateView';
export type { TrackStateView };

export const trackState = (source: string, id: string) =>
  quietly<TrackStateView>(`${trackPath(source, id)}/playlists`).then((s) => {
    const waiting = heartsWaiting(outbox.list, accountKey()).get(heartKey(`${trackPath(source, id)}/favorite`));
    return knownState(source, id, waiting === undefined ? s : { ...s, favorite: waiting });
  });
/** Each track's state as last told, for a change kept for later to answer with (lib/later). */
const trackStates = new Map<string, TrackStateView>();
const knownState = (source: string, id: string, s: TrackStateView) => (trackStates.set(`${source}/${id}`, s), s);
const stateOf = (source: string, id: string): TrackStateView =>
  trackStates.get(`${source}/${id}`) ?? { addable: false, album_id: null, favorite: null, playlists: [], info: null };

/** `from`: the copy that streams, a queue's Play from (lib/localPlayer's `from`), as the stream is asked. */
export const trackFile = (source: string, id: string, from?: string) =>
  quietly<TrackFile>(`${trackPath(source, id)}/details${from ? `?from=${encodeURIComponent(from)}` : ''}`);

/** Put the track in the playlist or take it out (the state wanted, as `setMember`). */
export const setTrackMember = (source: string, id: string, playlistId: string, member: boolean) =>
  later<TrackStateView>(`${trackPath(source, id)}/playlists/${encodeURIComponent(playlistId)}?member=${member}`, { method: 'POST' }, () => {
    const s = stateOf(source, id);
    return { ...s, playlists: s.playlists.map((p) => (p.id === playlistId ? { ...p, member } : p)) };
  }).then((s) => knownState(source, id, s));

export const setTrackFavorite = (source: string, id: string, on: boolean) =>
  later<Applied<TrackStateView>>(`${trackPath(source, id)}/favorite?on=${on}`, { method: 'POST' }, () => ({ ...stateOf(source, id), favorite: on })).then((s) =>
    knownState(source, id, s),
  );

/** Which of these tracks (ids on `source`) are favourites, in one request: the hearts on a list's rows (decision 0023).
 *  Tracks the server cannot tell about are left out. */
export const getFavorites = (source: string, ids: string[]) =>
  quietly<Record<string, boolean>>(`/api/favorites/${encodeURIComponent(source)}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ids }),
  }).then((found) => {
    const waiting = heartsWaiting(outbox.list, accountKey());
    for (const id of ids) {
      const on = waiting.get(heartKey(`${trackPath(source, id)}/favorite`));
      if (on !== undefined) found[id] = on;
    }
    return found;
  });

/** A list of hearts as read, with those whose change waits in the outbox as they will be: `of` names an item's heart path. */
function withWaiting(list: string[], of: (item: string) => string, waitingOf: (key: string) => string | null): string[] {
  const out = new Set(list);
  for (const [key, on] of heartsWaiting(outbox.list, accountKey())) {
    const item = waitingOf(key);
    if (item === null || heartKey(of(item)) !== key) continue;
    if (on) out.add(item);
    else out.delete(item);
  }
  return [...out];
}

/** The favourite albums of a server (their ids): the Library's Favourites only and the albums' hearts. */
export const getFavoriteAlbums = (source: string) => {
  const at = `/api/albums/${encodeURIComponent(source)}/`;
  const path = (id: string) => `${at}${encodeURIComponent(id)}/favorite`;
  return quietly<string[]>(`/api/favorites/${encodeURIComponent(source)}/albums`).then((list) =>
    withWaiting(list, path, (key) => (key.startsWith(at) && key.endsWith('/favorite') ? decodeURIComponent(key.slice(at.length, -'/favorite'.length)) : null)),
  );
};
/** A server's favourite artists, by name (the Library's Artists, Favourites only). */
export const getFavoriteArtists = (source: string) => {
  const at = `/api/artists/${encodeURIComponent(source)}/favorite`;
  const path = (name: string) => `${at}?name=${encodeURIComponent(name)}`;
  return quietly<string[]>(`/api/favorites/${encodeURIComponent(source)}/artists`).then((list) =>
    withWaiting(list, path, (key) => (key.startsWith(`${at}?`) ? new URLSearchParams(key.slice(at.length + 1)).get('name') : null)),
  );
};
/** Cratarr's own favourite tracks as rows (Home's Favourite tracks), at most 100. */
export const getFavoriteTracks = () => quietly<FavoriteTracksAnswer>('/api/favorites/cratarr/tracks');

/** Which playlists (by name) are favourites, as Finamp's playlist hearts (decision 0023). */
export const getPlaylistFavorites = (source?: string) => quietly<Record<string, boolean>>(`/api/playlists/favorites${follow(source)}`);

export const setPlaylistFavorite = (id: string, on: boolean, source?: string) => {
  const q = new URLSearchParams({ on: String(on) });
  if (source) q.set('source', source);
  return later<Applied<PlaylistFavoriteAnswer>>(`/api/playlists/${encodeURIComponent(id)}/favorite?${q}`, { method: 'POST' }, () => ({ playlist: id, favorite: on }));
};

/** The local player played most of the track: one play counts in the media server (decision 0022). */
/** A track heard (decision 0064), as a player tells it: `id` its own, so a report sent again is one; `at` epoch ms. */
import type { HeardEvent } from './generated/HeardEvent';
export type { HeardEvent };
/** Home's looks back (the owner, 2026-10-23): Blast from the past, the favourite tracks unplayed longest; Grave digging,
 *  the albums most like the taste and furthest from the listening (`last_played` null: never). Times epoch seconds. */
import type { Digging } from './generated/Digging';
export type { Digging };
import type { HomeHeardAnswer } from './generated/HomeHeardAnswer';
/** Of these albums (Cratarr's), those the account heard 5% or more of: not new to it (Home's New for you). */
export const heardAlbums = (ids: string[]) => post<HomeHeardAnswer>('/api/home/heard', { ids });
import type { HomeNewAnswer } from './generated/HomeNewAnswer';
/** Home's sections the server puts together (app::home, the owner 2026-10-24): New for you, Jump back in (the asking
 *  player's queues among it), Sounds like your week. */
export const getHomeNew = () => quietly<HomeNewAnswer>('/api/home/new');
import type { HomeBackAnswer } from './generated/HomeBackAnswer';
import type { HomeBack } from './generated/HomeBack';
export type { HomeBack };
export const getHomeBack = (player: string | null) =>
  quietly<HomeBackAnswer>(`/api/home/back${player ? `?${new URLSearchParams({ player })}` : ''}`);
import type { HomeWeekAnswer } from './generated/HomeWeekAnswer';
import type { HomeWeek } from './generated/HomeWeek';
export type { HomeWeek };
export const getHomeWeek = (source: string | undefined, without: string[] | undefined) =>
  quietly<HomeWeekAnswer>(`/api/home/week?${new URLSearchParams({ ...(source ? { source } : {}), without: (without ?? []).join(',') })}`);
/** Home's Artists to explore: artists in a random order, the first open (its TheAudioDB description and photo, the
 *  server's artist store), each with its biggest albums (Cratarr's ids). */
import type { ExploredArtist } from './generated/ExploredArtist';
import type { HomeArtists } from './generated/HomeArtists';
export type { ExploredArtist };
export const getHomeArtists = (source?: string, without?: string[]) =>
  quietly<HomeArtists>(`/api/home/artists?${new URLSearchParams({ ...(source ? { source } : {}), ...(without?.length ? { without: without.join(',') } : {}) })}`);
/** Tracks of Cratarr's own library matching words, each with its playlist line (Health's missing tracks). */
/** `sure`: the one answer for a missing line (the same title at heart by the same artist, alone at the top). */
import type { FoundTrack } from './generated/FoundTrack';
export type { FoundTrack };
/** The library searched by words (`q`), or found again for a missing playlist line (`line`, lib/HealthMissing). */
export const findTracks = (q: string, line?: string) =>
  request<FoundTrack[]>(`/api/library/find?${new URLSearchParams(line ? { line } : { q })}`);
import type { ArtistAboutAnswer } from './generated/ArtistAboutAnswer';
/** About an artist (their page): TheAudioDB's description and their one picture (PIC.2: `picture`); nulls when unknown. By their
 *  id for life where it is one (`ar-<n>`, W10), else by name. */
export const getArtistAbout = (nameOrId: string) =>
  quietly<ArtistAboutAnswer>(`/api/artists/about?${new URLSearchParams(artistAsk(nameOrId))}`);
export const getDigging = (source?: string, without?: string[]) =>
  quietly<Digging>(`/api/home/digging?${new URLSearchParams({ ...(source ? { source } : {}), ...(without?.length ? { without: without.join(',') } : {}) })}`);
import type { ArtistPicksAnswer } from './generated/ArtistPicksAnswer';
/** An artist's Top recommendations (the owner, 2026-10-23: "a list of tracks which follows taste"): their tracks
 *  that fit the account's taste best, best first (Cratarr's song ids). */
export const artistPicks = (name: string, without?: string[], id?: string | null) =>
  quietly<ArtistPicksAnswer>(`/api/artists/picks?${new URLSearchParams({ name, ...(id ? { id } : {}), ...(without?.length ? { without: without.join(',') } : {}) })}`);
/** Home's moment (the owner, 2026-10-23): named after the weather Home Assistant tells and the time of day ("Music for a Rainy
 *  Evening"), a few albums near it (Cratarr's ids); its radio plays inside the crate `like:now`. */
/** `sky`: the canvas Home paints (sunny, clear, fewclouds, cloudy, foggy, rainy, stormy, snowy, windy, hot, plain); `dark`
 *  after sunset. `timeOnly`: worked out on this device with no weather (lib/momentHere). */
import type { HomeMoment } from './generated/HomeMoment';
export type Moment = HomeMoment & { timeOnly?: boolean };
export const getMoment = (source?: string, without?: string[]) =>
  quietly<Moment>(
    `/api/home/moment?${new URLSearchParams({ ...(source ? { source } : {}), ...(without?.length ? { without: without.join(',') } : {}), tz: String(-new Date().getTimezoneOffset() * 60) })}`,
  );
/** What an import would bring (a preview) or brought (decision 0067): the source's items, those found in the library,
 *  those new; and what was not found, the most first (at most 100 of `missing_tracks`). */
import type { ImportTally } from './generated/ImportTally';
export type { ImportTally };
/** Long work on the server (`app::tasks`): where it is (`step`: what it does, how many done, of how many where known),
 *  and once finished its `result` or `error`. Followed on the live channel (`task`), or by `getTasks`. */
import type { Task } from './generated/Task';
export type { Task };
import type { Started } from './generated/Started';
import type { TasksAnswer } from './generated/TasksAnswer';
export const getTasks = () => quietly<TasksAnswer>('/api/tasks');
import type { ActivityAnswer } from './generated/ActivityAnswer';
/** Health › Activity (RN; administrators'): every job that runs or waits (lib/activityRows). */
export const getActivity = () => quietly<ActivityAnswer>('/api/activity');
/** An album's numbers as a release has them (0.9.6; Health's track numbers): where from, whether its discs stay
 *  (a CD's, a CD-sized digital release's) or run on as one (vinyl, cassette), each track now and after. */
import type { Renumbering } from './generated/Renumbering';
export type { Renumbering };
export const lookRenumber = (album: string) => post<Started>(`/api/albums/cratarr/${encodeURIComponent(album)}/renumber/look`, {});
/** What Discogs says of an album (0.9.8): its labels and catalogue numbers, credits (`tracks`: the positions as Discogs
 *  writes them; none for the whole release), genres and styles, and its page; `{}` where Discogs has none. */
import type { AlbumDiscogs } from './generated/AlbumDiscogs';
export type { AlbumDiscogs };
export const getAlbumDiscogs = (source: string, album: string) =>
  quietly<AlbumDiscogs>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/discogs`);
/** What Discogs says of an artist (0.9.8): their profile (plain text), real name, aliases and spellings, members and
 *  the groups they are in, and their page; `{}` where it has none (by the MusicBrainz id when given, else an exact name). */
import type { ArtistDiscogs } from './generated/ArtistDiscogs';
export type { ArtistDiscogs };
export const getArtistDiscogs = (name: string, mbid?: string | null, id?: string | null) =>
  quietly<ArtistDiscogs>(`/api/artists/discogs?${new URLSearchParams({ name, ...(id ? { id } : {}), ...(mbid ? { mbid } : {}) })}`);
/** A track as the server describes it (decision 0033, amended: the queue holds identities, Cratarr describes them;
 *  0.9.6): `found` false for one it does not know (its name empty); `favorite` the signed-in account's, null for none. */
import type { Described } from './generated/Described';
import type { DescribeAnswer } from './generated/DescribeAnswer';
export type { Described as DescribedTrack };
/** At most 500 at a time, in the order asked. */
export const describeTracks = (tracks: { source: string; id: string }[]) => post<DescribeAnswer>('/api/tracks/describe', { tracks });
/** Stops one of the account's tasks (0.9.6: Change cover's look, once a cover is chosen). */
export const stopTask = (id: number) => request<unknown>(`/api/tasks/${id}`, { method: 'DELETE' });

/** An album Discover suggests (decision 0069): outside the library, with why (one reason a source), and any account's open
 *  request's mark: the server's (records `discover::Suggestion`). */
import type { DiscoverAlbum } from './generated/DiscoverAlbum';
export type { DiscoverAlbum };
/** An artist the library does not have (Discover's New artists): why, how well they fit, their records that fit best
 *  (keys of `found.albums`, the best first). */
import type { DiscoverArtist } from './generated/DiscoverArtist';
export type { DiscoverArtist };
/** Discover's page: the suggestions as last found (none before the first look), which services it asks, and whether
 *  Want can fetch through Lidarr. */
import type { DiscoverView } from './generated/DiscoverView';
import type { DiscoverOpened } from './generated/DiscoverOpened';
export type { DiscoverView };
export const getDiscover = () => request<DiscoverView>('/api/discover');
export const refreshDiscover = () => post<Started>('/api/discover/refresh', {});
/** Discover's open (SCENARIOS-LOOKUPS LK.D5), sent as its page opens: what is kept, at once, and the look's task where it began one
 *  (the last over a day old, none running); Around's group made where none is. Its re-reads are the GET. */
export const openDiscover = () => post<DiscoverOpened>('/api/discover/open', {});
/** Around artists you play (0.9.7, the server's app::around; the owner, 2026-10-26: a refresh brings other artists,
 *  from all those played): the three artists shown, their related artists' albums (Discover's cards, "Like <artist>"),
 *  and whether the group is still being made (ask again). */
import type { AroundView } from './generated/AroundView';
export type { AroundView };
export const getAround = () => request<AroundView>('/api/discover/around');
/** Around's Refresh: on to the three most played artists not shown yet (from the top again once all have been). */
export const nextAround = () => post<AroundView>('/api/discover/around/next', {});
/** Want: a request, handed to Lidarr at once where the account may (decision 0070). */
export const wantDiscover = (key: string) => post<WantAlbumAnswer>('/api/discover/want', { key });

/** An album asked for (decision 0070) as every view shows it: who asked, its status and who answered, where it stands (W5,
 *  lib/requestState) and its album's state: the server's (requests_base `View`). */
import type { AlbumRequest } from './generated/AlbumRequest';
import type { AcceptAnswer } from './generated/AcceptAnswer';
import type { RequestedAlbum } from './generated/RequestedAlbum';
export type { AlbumRequest, RequestedAlbum };
/** The Requests page: the account's own, everyone's waiting ones for those who answer them (else null). */
/** `fetchers`: those connected, configured and answering (decision 0099's amendment: Lidarr and Soulseek siblings,
 *  either or both); an approved request goes to each. */
import type { RequestsView } from './generated/RequestsView';
export type { RequestsView };
/** An album Lidarr is looking for, or fetching (`done`, 0 to 1, and what it says of it). */
import type { WatchedAlbum } from './generated/WatchedAlbum';
export type { WatchedAlbum };
import type { Watching } from './generated/Watching';
export type { Watching };
export const getRequests = () => request<RequestsView>('/api/requests');
/** A list's requests older than one shown (0.19.8): the next page under it, newest first; none at its end. */
export const olderRequests = (list: 'mine' | 'waiting', before: number) => request<AlbumRequest[]>(`/api/requests/more?list=${list}&before=${before}`);
/** What Lidarr is looking for and fetching now; null without Lidarr. */
export const getWatching = () => quietly<Watching | null>('/api/requests/watching');
export const cancelRequest = (id: number) => post<void>(`/api/requests/${id}/cancel`, {});
/** Lidarr asked again to take a Want it didn't (0.19.9 fix 15; offered where the request says `ask_lidarr_again`): the request as it
 *  now is. */
export const askLidarrAgain = (id: number) => post<AlbumRequest>(`/api/requests/${id}/ask-lidarr`, {});
/** A request that arrived short accepted as delivered (K7; offered where the request says `accept`): its undo, for the
 *  toast. */
export const acceptShort = (id: number) => post<AcceptAnswer>(`/api/requests/${id}/accept`, {});
/** Lidarr's part of a request's story (RQ01): where it is with it (`done`, 0 to 1, while grabbed), and its own words
 *  (`said`: the queue's message, the hand-over's), administrators' only (W6). Not handed to it yet, what it waits for: its
 *  asker's room, space, or its release (`day`, as its release date reads); told to stop: its album arrived (PB4). */
import type { StoryLidarr } from './generated/StoryLidarr';
export type { StoryLidarr };
/** A folder Soulseek found of a story's record: whose, its last part, and how good and how soon (as the Soulseek list's). */
import type { StorySource } from './generated/StorySource';
export type { StorySource };
/** Soulseek's part of a request's story (RQ01): its record's item whole, as the asker may read it (never a path on the server),
 *  by its id (what an administrator's tick and Search now name); `off`: slskd switched off, so nothing moves. Times in seconds. */
import type { StorySoulseek } from './generated/StorySoulseek';
export type { StorySoulseek };
/** A request's story (RQ01, `GET /api/requests/{id}`, its asker's and the administrators'): its row as the list gives it, the
 *  record it opens (merges followed), when it was asked and delivered and where its asker's copy is, each fetcher's part. */
import type { RequestStory } from './generated/RequestStory';
export type { RequestStory };
/** Read while its sheet shows, so quietly (no progress bar). */
export const getRequestStory = (id: number) => quietly<RequestStory>(`/api/requests/${id}`);
import type { DiscoverMarkAnswer } from './generated/DiscoverMarkAnswer';
/** Not interested: never again, its artist held against it (twice, and they are left out). Its undo token. */
export const notDiscover = (key: string) => post<DiscoverMarkAnswer>('/api/discover/no', { key });
/** Not interested in an artist (the owner, 2026-10-29): they and their records leave every mode of Discover for good. */
export const notDiscoverArtist = (name: string) => post<DiscoverMarkAnswer>(`/api/discover/artist/${encodeURIComponent(name)}/not`, {});
/** Hidden: gone from the list, its artist not held against it (unlike Not interested). Its undo token. */
export const hideDiscover = (key: string) => post<DiscoverMarkAnswer>('/api/discover/hide', { key });
import type { DiscoverArtistAnswer } from './generated/DiscoverArtistAnswer';
/** A Bandcamp album's tracks to play as a preview (decision 0071), as players hold them; never a play. */
/** An artist new to the library (Discover's New to you): TheAudioDB's description, and whether there is a photo. */
export const getDiscoverArtist = (name: string) =>
  quietly<DiscoverArtistAnswer>(`/api/discover/artist?name=${encodeURIComponent(name)}`);
import type { DiscoverArtistAlbumsReadAnswer } from './generated/DiscoverArtistAlbumsReadAnswer';
/** How many studio albums an artist from Discover has made (MusicBrainz: albums, no secondary type; 0.9.3), as kept (LK.D5): the
 *  tap's read sent first (`POST /api/discover/artist/albums { mbid, name }`, one job an artist), which answers the count kept at
 *  once, else its job's task; that followed to its end, the count read (the GET, asking nothing). */
export async function discoverArtistAlbums(mbid: string, name: string): Promise<DiscoverArtistAlbumsAnswer> {
  const sent = await post<DiscoverArtistAlbumsReadAnswer>('/api/discover/artist/albums', { mbid, name });
  if (!sent.task) return { albums: sent.albums };
  const { tasks } = await import('./tasks.svelte');
  await tasks.ended(sent.task);
  return quietly<DiscoverArtistAlbumsAnswer>(`/api/discover/artist/albums?${new URLSearchParams({ mbid, name })}`);
}
/** A record of an artist's the library has none of (0.9.3; a record not had, C53a: MusicBrainz's, Discogs' or Bandcamp's list). */
import type { MissingAlbum } from './generated/MissingAlbum';
export type { MissingAlbum };
import type { DiscoverMissingAnswer } from './generated/DiscoverMissingAnswer';
/** Every album missing from the library's artists read so far (`artists`: how many), newest first. */
export const getDiscoverMissing = () => quietly<DiscoverMissingAnswer>('/api/discover/missing');
import type { ArtistMissing } from './generated/ArtistMissing';
/** One artist's missing albums (their page), by their id for life where it is one (W10), else by name (the first of it). */
export const getArtistMissing = (nameOrId: string) =>
  quietly<ArtistMissing>(`/api/artists/missing?${new URLSearchParams(artistAsk(nameOrId))}`);
/** What Discover leaves out for the account: its answers (Not interested: `no`, Hide: `hidden`), the artists left out. */
import type { DiscoverExcluded } from './generated/DiscoverExcluded';
import type { DiscoverExclusions } from './generated/DiscoverExclusions';
export type { DiscoverExcluded };
export const getDiscoverExcluded = () => quietly<DiscoverExclusions>('/api/discover/excluded');
/** Takes an exclusion back, any time (as Undo): an album's answer, or an artist's every "no". */
export const takeBackExcluded = (what: { key: string } | { artist: string }) =>
  request<void>(`/api/discover/excluded?${new URLSearchParams(what)}`, { method: 'DELETE' });
import type { FindOnBandcampAnswer } from './generated/FindOnBandcampAnswer';
/** An album's page on Bandcamp (ENT.15, ENT.16, LK.D1 (f)): the page a record of its release group holds by a link, asking nothing;
 *  never a search by its names. */
export const findOnBandcamp = (release_group: string) =>
  request<FindOnBandcampAnswer>(`/api/bandcamp/find?${new URLSearchParams({ release_group })}`);
import type { OpenLabelAnswer } from './generated/OpenLabelAnswer';
/** A label's row found or made by its reference (F9): its id, opened then as any label's page. */
export const openLabelByRef = (b: import('./labelPage').LabelOpenBody) => post<OpenLabelAnswer>('/api/labels/open', b);
/** A label's one entity (D1, LBL.1): read under its place's set (`from`), asking no source (lib/labelCache keeps it). */
export const getLabel = (id: string, place: { from: string }) =>
  quietly<import('./generated/LabelEntity').LabelEntity>(`/api/labels/${encodeURIComponent(id)}?${new URLSearchParams({ from: place.from })}`);
/** A label's open (RLB.4, LK.D6): its lists' read begun as a job where due, at most once a day; `more`, that source's next hundred.
 *  What it reads reaches the page as the label told changed (LVA.1). */
export const openLabel = (label: string, more?: import('./labelPage').LabelSource) =>
  post<OpenLabelAnswer>('/api/labels/open', more ? { label, more } : { label });
/** A label's heart (LBL.6), the account's own, by its id; the device's time decides where two meet (decision 0087). */
export const favoriteLabel = (id: string, on: boolean) =>
  later<Applied<LabelFavoriteAnswer>>(`/api/labels/${encodeURIComponent(id)}/favorite?on=${on}`, { method: 'POST' }, () => ({ favorite: on }));

import type { SeveralAnswer } from './generated/SeveralAnswer';
import type { SeveralRecord } from './generated/SeveralRecord';
export type { SeveralRecord };
/** The most ids one ask carries (RS15: more is refused). */
export const SEVERAL_AT_ONCE = 500;
/** What several records allow the viewer, asked SEVERAL_AT_ONCE at a time, their answers in the order asked; an id the server
 *  knows no record by is left out. */
export async function recordsSeveral(ids: string[]): Promise<SeveralRecord[]> {
  const out: SeveralRecord[] = [];
  for (let at = 0; at < ids.length; at += SEVERAL_AT_ONCE) {
    const { records } = await post<SeveralAnswer>('/api/records/several', { ids: ids.slice(at, at + SEVERAL_AT_ONCE) });
    out.push(...records);
  }
  return out;
}
import type { OpenRecordAnswer } from './generated/OpenRecordAnswer';
import type { OpenAlbumAnswer } from './generated/OpenAlbumAnswer';
import type { BandcampFoundBy } from './generated/BandcampFoundBy';
import { albumIdOf } from './bandcampPreview';
/** A row no record holds yet opened (C56, C57; Q33: kept at open): the record made of what its sources know it by, or the one
 *  that already holds it (lib/openRecord). */
export const openRecord = (b: import('./openRecord').RecordOpenBody) => post<OpenRecordAnswer>('/api/records/open', b);
/** A Bandcamp album view's open, beside its GET (BCA.6): its artist's lookup begun where needed, given the artists the card that
 *  opened it named by id (BCA.9); the job it follows, if any. */
/** How Bandcamp albums' lookups found an artist, by their MusicBrainz id (BCA.5, BCA.8). */
export const bandcampFound = (mbid: string) => quietly<BandcampFoundBy[]>(`/api/artists/bandcamp-found?mbid=${encodeURIComponent(mbid)}`);
/** One of a Bandcamp album's candidates picked for its credit, for every account (BCA.8). */
export const pickCredit = (page: string, mbid: string) => post<void>(`/api/albums/bandcamp/${encodeURIComponent(albumIdOf(page))}/credit`, { mbid });
export const openAlbumView = (source: string, album: string, artists: ({ id: string } | { mbid: string })[]) =>
  post<OpenAlbumAnswer>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/open`, { artists });
/** A record's page viewed is its open (0.18.4, RV12): what is due of it begins as jobs; its read's task where one runs. */
export const openRecordById = (record: string) =>
  post<OpenRecordAnswer>('/api/records/open', { record });
import type { WantAlbumAnswer } from './generated/WantAlbumAnswer';
/** Want for any album (a missing one): the same request and rights as Discover's Want. */
export const wantAlbum = (a: import('./wantPath').WantBody) =>
  post<WantAlbumAnswer>('/api/requests/want', a);
export const discoverArtistPhotoUrl = (name: string) => `/api/discover/artist/photo?name=${encodeURIComponent(name)}`;
/** An artist related to another (the server's app/related.rs): why, their id in the library, or an album of theirs on
 *  Bandcamp. */
import type { Related } from './generated/Related';
import type { RelatedAnswer } from './generated/RelatedAnswer';
export type { Related };
/** An artist's related artists to explore (0.9.2) as last looked up; `looking`: a look runs now. */
export const getRelatedArtists = (nameOrId: string) =>
  quietly<RelatedAnswer>(`/api/artists/related?${new URLSearchParams(artistAsk(nameOrId))}`);
import type { OpenArtistAnswer } from './generated/OpenArtistAnswer';
/** An artist Beyond listed opened (C57, Z8): Cratarr's artist who holds their MusicBrainz id, made now where none does. Refused
 *  (403) to one who is no administrator for an artist Beyond did not list within the day. */
/** The open (W10; SCENARIOS-LOOKUPS LK.P1): the name's one artist at once, and, where MusicBrainz' question is still to ask,
 *  its job's task, whose result names the artist it decided on. */
export const openArtist = (mbid: string, name: string) => post<OpenArtistAnswer>('/api/artists/open', { mbid, name });
/** An artist here opened by their id (SCENARIOS-DC3 REL.8; LK.D3, LK.D4): their reads begun as one job an artist (`artist:reads`)
 *  where due, its task; in the background, so quietly. */
export const openArtistById = (artist: string) =>
  quietly<OpenArtistAnswer>('/api/artists/open', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ artist }) });
export const previewBandcamp = (url: string) =>
  request<PreviewBandcampAnswer>(`/api/preview/bandcamp?url=${encodeURIComponent(url)}`);
import type { PreviewBandcampArtistAnswer } from './generated/PreviewBandcampArtistAnswer';
/** Everything an artist has on Bandcamp to hear as previews (New to you's Listen; the owner, 2026-10-27): their own
 *  page's releases, newest first; none where nothing was found. */
export const previewBandcampArtist = (name: string, page?: string | null) =>
  request<PreviewBandcampArtistAnswer>(
    `/api/preview/bandcamp/artist?${new URLSearchParams({ name, ...(page ? { page } : {}) })}`,
  );

import type { DiscoverPreview } from './generated/DiscoverPreview';
/** A Discover card's thirty seconds (the owner, 2026-12-20: heard before an album is asked for): the album's one preview on
 *  Deezer, none where it has no album that is both this title and this artist (204, the card's button gone). A POST because the
 *  server reaches Deezer for it (LK.0), kept there ten minutes, hits and misses alike. */
export const previewDiscover = (artist: string, album: string) =>
  post<DiscoverPreview | undefined>('/api/discover/preview', { artist, album });

import type { ListenBrainzKeptAnswer } from './generated/ListenBrainzKeptAnswer';
/** A ListenBrainz user's listens into the asking account's history (decisions 0064 and 0067), as a task. */
/** The ListenBrainz user the account imported from last (kept on the server). */
export const getListenBrainzKept = () => quietly<ListenBrainzKeptAnswer>('/api/history/listenbrainz');
export const importListenBrainz = (user: string) => post<Started>('/api/history/listenbrainz', { user });
/** What importing them would bring, nothing written. */
export const previewListenBrainz = (user: string) => post<Started>('/api/history/listenbrainz/preview', { user });
/** Last.fm into the asking account (decision 0067): its scrobbles into the history, its loved tracks as favourites;
 *  `key` the API key made at Last.fm, else the one kept from last time. */
import type { LastFmImported } from './generated/LastFmImported';
export type { LastFmImported };
import type { LastFmAnswer } from './generated/LastFmAnswer';
export const getLastFm = () => quietly<LastFmAnswer>('/api/history/lastfm');
/** What a Last.fm import brings (0.9.2, LastFmWhat): its scrobbles, its loved tracks; un-loved ones stop being favourites
 *  only when asked. */
export const importLastFm = (user: string, key?: string, what?: LastFmWhat) => post<Started>('/api/history/lastfm', { user, key, what });
export const previewLastFm = (user: string, key?: string, what?: LastFmWhat) => post<Started>('/api/history/lastfm/preview', { user, key, what });
export const undoLastFm = (user: string) =>
  request<LastfmUndone>('/api/history/lastfm', { method: 'DELETE', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ user }) });
/** What a file brought or would bring (decision 0067, step 4): listens into the history (`from` the kind of export), or
 *  a playlist made of the tracks found (its name, and its undo token once made); or Spotify's account data (0073): its
 *  listens, where it has them, and its library's snapshot, with how much of it is here. */
import type { FileBrought } from './generated/FileBrought';
export type { FileBrought };
export const importFile = (file: File, preview: boolean) =>
  request<Started>(`/api/import/file?${new URLSearchParams({ name: file.name, preview: String(preview) })}`, { method: 'POST', body: file });
/** The listens imported from files of one kind out of the asking account's history again: how many. */
import type { ImportedFrom } from './generated/ImportedFrom';
export type { ImportedFrom };
import type { UndoFileImportAnswer } from './generated/UndoFileImportAnswer';
export const undoFileImport = (from: ImportedFrom) => request<UndoFileImportAnswer>(`/api/import/file?${new URLSearchParams({ from })}`, { method: 'DELETE' });
/** A listening service the asking account scrobbles to (decision 0068): its account there, why it stopped (until
 *  connected again), and how many plays wait. Never its secret. */
import type { ScrobbleTarget } from './generated/ScrobbleTarget';
export type { ScrobbleTarget };
import type { ScrobblesAnswer } from './generated/ScrobblesAnswer';
export const getScrobbles = () => quietly<ScrobblesAnswer>('/api/scrobble');
import type { ScrobbleListenBrainzAnswer } from './generated/ScrobbleListenBrainzAnswer';
/** ListenBrainz connected with the user token from its settings page (checked there first). */
export const scrobbleListenBrainz = (token: string) => post<ScrobbleListenBrainzAnswer>('/api/scrobble/listenbrainz', { token });
import type { ScrobbleLastFmAnswer } from './generated/ScrobbleLastFmAnswer';
/** Last.fm's API key and shared secret kept; the answer is Last.fm's sign-in page, which comes back to `callback`. */
export const scrobbleLastFm = (api_key: string, api_secret: string, callback: string, app: boolean) =>
  post<ScrobbleLastFmAnswer>('/api/scrobble/lastfm', { api_key, api_secret, callback, app });
/** A listening service switched on or off, its sign-in kept. */
export const setScrobbleOn = (target: string, on: boolean) =>
  putJson(`/api/scrobble/${encodeURIComponent(target)}`, { on });
export const forgetScrobble = (target: string) => request<void>(`/api/scrobble/${encodeURIComponent(target)}`, { method: 'DELETE' });
/** Soulseek in Cratarr (decision 0099): the records Lidarr wants as Cratarr searches and fetches them; found ones
 *  fetched on a tick (`folder`: one picked, else the best), one searched now, one out of the list; those placed stay, as
 *  history (LI3). Administrators'. A tick from a request's story names its source too (`user`, `folder_name`: RQ01.8 (b)), so
 *  one no longer at that place is refused. */
export const getSoulseek = () => request<import('./soulseekRules').SoulseekView>('/api/soulseek');
export const approveSoulseek = (items: { id: string; folder?: number; user?: string; folder_name?: string }[]) =>
  post<import('./soulseekRules').SoulseekView>('/api/soulseek/approve', { items });
export const soulseekNow = (id: string) => post<import('./soulseekRules').SoulseekView>(`/api/soulseek/${encodeURIComponent(id)}/now`, {});
/** An administrator's word on a refused track (SKR3.3, SKR3.7): take its kept copy, or let it go and look for another. */
export const soulseekTrack = (id: string, disc: number, position: number, word: 'take' | 'letgo') =>
  post<import('./soulseekRules').SoulseekView>(`/api/soulseek/${encodeURIComponent(id)}/track`, { disc, position, word });
export const dropSoulseekItem = (id: string) => request<import('./soulseekRules').SoulseekView>(`/api/soulseek/${encodeURIComponent(id)}`, { method: 'DELETE' });
import type { UndoListenBrainzAnswer } from './generated/UndoListenBrainzAnswer';
/** Every listen imported from ListenBrainz out of the asking account's history again: how many. */
export const undoListenBrainz = () => request<UndoListenBrainzAnswer>('/api/history/listenbrainz', { method: 'DELETE' });
/** What a ListenBrainz import brings (SCENARIOS-LF LF.8): its listens, and its loved tracks as favourites. */
import type { ListenBrainzBrought } from './generated/ListenBrainzBrought';
export type { ListenBrainzBrought };
/** Tells the server tracks heard; answers with the ids it has (now or before). */
export const reportPlays = (events: HeardEvent[]) => post<PlaysAnswer>('/api/plays', { events });
export const trackPlayed = (source: string, id: string) => quietly<TrackPlayedAnswer>(`${trackPath(source, id)}/played`, { method: 'POST' });
/** An album as its view in the panel shows it: its tracks in play order, as a playlist's rows (decision 0023). */
/** `id`: the album's, another than asked for when it moved (Keep, Replace) and the server followed it. */
/** A kind's words, strongest first; `hand`: set by hand (exactly the hand's list): the server's (base words store). */
import type { KindWords } from './generated/KindWords';
export type { KindWords };
/** A record's words (the album view's `words`, the server's one store): its kinds that have any, in the order genre,
 *  style, mood, tag; its tracks whose words differ, each with its differing kinds whole (shared/words.json). */
import type { RecordWords } from './generated/RecordWords';
export type { RecordWords };
/** What a source said of a list (F1): switched off; held back (Bandcamp's bot check, `until` its end, epoch seconds); no answer;
 *  no list there; an artist's list not read yet: the server's (records `references::Said`). */
import type { NoList } from './generated/NoList';
export type { NoList };
/** What a list read in the background says of itself (an artist's sections, F8; a label's, F10): `looking` while it is read,
 *  `reading` the source asked now; once read, `no_list`: the sources whose read could not be had, in the order read, in F1's
 *  words (`source` also `listenbrainz`, `lastfm` or another list source by its id). */
import type { ListRead } from './generated/ListRead';
export type { ListRead };
import type { AlbumView } from './generated/AlbumView';
/** A record's label as its page names it (C54, F9): its name, its catalogue number there, its id for life (`la-<n>`) where it
 *  has a row, else its reference: the server's (records `labels::LabelOf`). */
import type { LabelOf } from './generated/LabelOf';
export type { AlbumView, LabelOf };
/** What the server's search finds (decision 0072) and one search's answer: per kind, and the kinds merged for Top results; a
 *  track's subject its album's, the track itself in `track`. The server's (SCENARIOS-S3 T2). */
import type { SearchKind } from './generated/SearchKind';
import type { SearchAnswer } from './generated/SearchAnswer';
import type { SearchItem } from './generated/SearchItem';
export type { SearchKind, SearchAnswer, SearchItem };
/** Searches the server: `kinds` only (all where none), `limit` a kind (20; 100 at most), from `offset` on (a Show all's
 *  next page, decision 0076; a server before 0.9.13 answers from the start again). */
/** `without`: the libraries switched off (the owner, 2026-11-02: "Only what's switched on", its counts too). */
export const search = (q: string, kinds: SearchKind[] = [], limit = 20, offset = 0, without?: string[]) => {
  // A server's mode (decision 0098): that server's search.
  const server = serverMode();
  if (server) return serverSearch(serverSource(server.id), q, kinds, limit);
  const u = new URLSearchParams({ q, ...(kinds.length ? { kinds: kinds.join(',') } : {}), limit: String(limit), ...(offset ? { offset: String(offset) } : {}) });
  for (const w of without ?? []) u.append('without', w);
  return read(
    () => quietly<SearchAnswer>(`/api/search?${u}`),
    () => deviceSearch(q, kinds, limit, offset, without),
  );
};
/** An album found beyond what Cratarr knows (decision 0076): MusicBrainz's and Discogs' live search, merged; where. */
import type { BeyondAlbum } from './generated/BeyondAlbum';
export type { BeyondAlbum };
/** Beyond's albums for the words (decision 0076): the server's own merged search where it has it (0.9.13), else
 *  MusicBrainz's alone, as Find more music asks it. */
/** An artist Beyond lists (C57): by their MusicBrainz id; `artist`, Cratarr's who holds it (`ar-<n>`), none until opened. */
import type { BeyondArtist } from './generated/BeyondArtist';
export type { BeyondArtist };
import type { BeyondFound } from './generated/BeyondFound';
export type { BeyondFound };
import type { SearchBeyondAskedAnswer } from './generated/SearchBeyondAskedAnswer';
/** Beyond's search for the words (SCENARIOS-LOOKUPS LK.D8, global search's and Find more music's): what Cratarr keeps for
 *  them read; where nothing is kept (404), the search sent (`POST`), which answers the rows or begins its job, followed by
 *  its id, `seen` told the rows as each source answers (its task's `result` while it runs), the whole answer at its end. */
export async function searchBeyond(q: string, limit = 20, offset = 0, seen?: (r: BeyondFound) => void): Promise<BeyondFound> {
  const kept = `/api/search/beyond?${new URLSearchParams({ q, limit: String(limit), ...(offset ? { offset: String(offset) } : {}) })}`;
  try {
    return await request<BeyondFound>(kept);
  } catch (e) {
    if (!(e instanceof ApiError && e.status === 404)) throw e;
  }
  const sent = await post<BeyondFound | SearchBeyondAskedAnswer>('/api/search/beyond', { q, limit, offset });
  if (!('task' in sent)) return sent;
  // No task to follow: it ended between the ask and the answer, and what it found is kept.
  if (!sent.task) return request<BeyondFound>(kept);
  const { tasks } = await import('./tasks.svelte');
  const ended = await tasks.ended(sent.task, (t) => {
    if (t.result && seen) seen(t.result as BeyondFound);
  });
  if (ended.error) throw new ApiError(ended.error, false, 200);
  return (ended.result ?? { q, albums: [], artists: [] }) as BeyondFound;
}
import type { WindPlan } from './generated/WindPlan';
/** A wind's plan, without its sound (map=1): where in the track(s) each moment of its stream is. */
export const windMap = (url: string) =>
  quietly<WindPlan>(`${url}${url.includes('?') ? '&' : '?'}map=1`);
export const albumView = (source: string, album: string) =>
  read(
    () => quietly<AlbumView>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}`),
    () => deviceRecord(source, album),
  );
/** A record as one entity (SCENARIOS-DC1 RV1): for this viewer, from the place it is shown from (`from`, the libraries its opener
 *  has switched off, the record's own page's `opener`); a merged one answers as the one it went into, one gone 404 in the
 *  server's words. Read through the one page cache (lib/cache.svelte). */
export function getRecord(id: string, place: { from: string; without?: readonly string[]; opener?: string }) {
  const q = new URLSearchParams({ from: place.from });
  for (const w of place.without ?? []) q.append('without', w);
  if (place.opener) q.set('opener', place.opener);
  return quietly<import('./generated/Entity').Entity<import('./generated/RecordProperties').RecordProperties>>(`/api/records/${encodeURIComponent(id)}?${q}`);
}
/** An artist here by their id as one entity (ENT.1): their title, picture and state; one forgotten answers their tombstone, one
 *  joined into another names it (ENT.4); 404 for an id never given. Read through the one page cache (lib/cache.svelte, LVA.2). */
// Under the switch (`without`, as the lists' and the record's requests carry it): its counts leave the libraries switched off out (0.18.12).
export function getArtistEntity(id: string, place: { without?: readonly string[] }) {
  const q = new URLSearchParams();
  for (const w of place.without ?? []) q.append('without', w);
  return quietly<import('./generated/ArtistEntity').ArtistEntity>(`/api/artists/${encodeURIComponent(id)}${q.size ? `?${q}` : ''}`);
}
/** A record's action as the server addresses it (RV10): its method, its address and its body, answered as its handler answers. */
export const actOn = (a: import('./generated/ActionView').ActionView) =>
  request<unknown>(a.href, a.method === 'GET' ? undefined : { method: a.method, headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(a.fields ?? {}) });
/** An artist as their panel shows them (decided 2026-10-16, as Symfonium's), by name as the albums credit them: their
 *  albums and the albums they appear on, newest first, and their tracks album by album with the plays. */
import type { ArtistView } from './generated/ArtistView';
export type { ArtistView };
/** `without`: the libraries switched off; theirs left out of its records, appearances and tracks. By their id for life where it is
 *  one (W10), else by name. */
export const artistView = (source: string, nameOrId: string, without?: string[]) => {
  const u = new URLSearchParams(artistAsk(nameOrId));
  for (const w of without ?? []) u.append('without', w);
  return read(
    () => quietly<ArtistView>(`/api/artists/${encodeURIComponent(source)}?${u}`),
    () => deviceArtist(source, nameOrId, without),
  );
};
import type { ArtistFavoriteAnswer } from './generated/ArtistFavoriteAnswer';
/** Whether an artist is a favourite (the heart on an album's artist chip); null where the server keeps none. */
export const artistFavorite = (source: string, nameOrId: string) =>
  quietly<ArtistFavoriteAnswer>(`/api/artists/${encodeURIComponent(source)}/favorite?${new URLSearchParams(artistAsk(nameOrId))}`);
export const setArtistFavorite = (source: string, nameOrId: string, on: boolean) =>
  later<Applied<ArtistFavoriteAnswer>>(`/api/artists/${encodeURIComponent(source)}/favorite?${new URLSearchParams({ ...artistAsk(nameOrId), on: String(on) })}`, { method: 'POST' }, () => ({ favorite: on }));
/** Where an album of Cratarr's own library was left (Resume): a track and a position, from the bookmarks apps keep
 *  (decision 0030); `track` null when there is none. */
export const albumResume = (album: string) =>
  quietly<ResumeAnswer>(`/api/library/albums/${encodeURIComponent(album)}/resume`);
/** The album's resume point gone. */
export const forgetAlbumResume = (album: string) => request<void>(`/api/library/albums/${encodeURIComponent(album)}/resume`, { method: 'DELETE' });
export const handover = (ids: string[], index: number, positionSecs: number, source?: string) =>
  post<PlayerCommandAnswer>(`/api/player/handover${follow(source)}`, { ids, index, position_secs: positionSecs });
/** Previous / play-pause / next on the player that plays now. */
export const transport = (command: Transport, source?: string) =>
  quietly<PlayerCommandAnswer>(`/api/player/${command}${follow(source)}`, { method: 'POST' }); // shown at once

const albumPath = (source: string, album: string) => `/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}`;
/** What a preview's address says of a copy: a library's id holds `/`, so each value is encoded. */
const copyQuery = (asked: Record<string, string | undefined>) =>
  Object.entries(asked)
    .flatMap(([k, v]) => (v ? `${k}=${encodeURIComponent(v)}` : []))
    .join('&');
const asJson = (body: unknown) => ({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
/** What moving a record's copy in library `from` into library `to` would do (decision 0034): its folder there, or why it
 *  can't. `from`, here and below: which copy, a library's id; one copy needs none, and with several the server refuses. */
export const movePreview = (source: string, album: string, from: string | undefined, to: string, year?: string) =>
  request<KeepPreview>(`${albumPath(source, album)}/move?${copyQuery({ from, to, year })}`);
/** Move a copy into another used library of its server, named and converted that library's way (Undo brings it back);
 *  with lossless files above that library's quality limit it is queued. */
export const moveAlbum = (source: string, album: string, from: string | undefined, to: string, year?: string, sheet?: Pick<MoveTo, 'folder' | 'files' | 'from_dir'>) =>
  request<KeepResult>(`${albumPath(source, album)}/move`, asJson({ from, to, year, ...sheet } satisfies MoveTo));
/** Delete a copy, into its library's trash (Undo brings it back). The record stays while another copy does. */
export const deleteAlbum = (source: string, album: string, from: string | undefined) => request<DeleteResult>(`${albumPath(source, album)}/delete`, asJson({ from }));
/** Delete a record's copy in someone's own music from the Users panel: an administrator's, only there. */
export const deleteOwnAlbum = (source: string, album: string, from: string) => request<DeleteResult>(`${albumPath(source, album)}/delete-own`, asJson({ from }));

const replacePath = (source: string, album: string) =>
  `/api/incoming/replace/${encodeURIComponent(source)}/${encodeURIComponent(album)}`;
/** `to`: the main library whose copy it takes the place of. */
export const replacePreview = (source: string, album: string, from: string | undefined, to: string, year?: string) =>
  request<ReplacePreview>(`${replacePath(source, album)}?${copyQuery({ from, to, year })}`);
/** Replace a main library's copy with an upgrade: the old files go to the trash (Undo brings them back). From someone's own
 *  music (RY01) the copy is copied in and stays, and `sheet` says what its sheet showed. */
export const replaceIncoming = (source: string, album: string, from: string | undefined, to: string, year?: string, cover?: 'keep' | 'new', sheet?: Pick<ReplaceBody, 'folder' | 'tracks' | 'added' | 'files' | 'from_dir'>) =>
  request<KeepResult>(replacePath(source, album), asJson({ from, to, year, cover, ...sheet } satisfies ReplaceBody));

/** An album in the conversion queue: waiting, converting (`done` of `total` files), or just finished. */
import type { Job } from './generated/Job';
export type { Job };
export const getJobs = () => quietly<Job[]>('/api/incoming/jobs');
/** Take an album out of the queue while it waits or converts. */
export const cancelJob = (id: number) => request<null>(`/api/incoming/jobs/${id}/cancel`, { method: 'POST' });

/** A name with a count: "Downtempo", 120 albums. */
import type { Count } from './generated/Count';
export type { Count };
/** Collection's overview beyond the files: Incoming, growth, and what the account heard (decision 0065). */
import type { InsightsOverview } from './generated/InsightsOverview';
export type { InsightsOverview };
/** A genre's or an artist's tracks (`n`) and those of them in a playlist (`listed`). */
import type { Layered } from './generated/Layered';
export type { Layered };

/** A top artist, album or track of a period (Insights' Listening, decision 0065). */
import type { ListeningTop } from './generated/ListeningTop';
export type { ListeningTop };
/** The asking account's listening over a week, a month or a year (from the play log, decision 0064). */
import type { Listening } from './generated/Listening';
export type { Listening };
/** Of the libraries switched on (`without`, of the server followed: Insights' switches). */
export const getListening = (period: Listening['period'], source?: string, without?: string[]) => {
  const q = new URLSearchParams({ period, tz: String(-new Date().getTimezoneOffset() * 60) });
  return request<Listening>(`/api/history/listening${crateQuery(q, source, { without })}`);
};

/** The listener's taste and what they avoid, from the one similarity (app/taste.rs): Listening's Profile. */
import type { ProfileWord } from './generated/ProfileWord';
export type { ProfileWord };
/** `lo` and `hi`: the library's own range (its 2nd and 98th percentiles), the axis. */
import type { ProfileNumber } from './generated/ProfileNumber';
export type { ProfileNumber };
/** `lift`: how far above the library's middle, in the library's spreads (what makes a mood stand out). */
import type { ProfileMood } from './generated/ProfileMood';
export type { ProfileMood };
import type { ProfileSide } from './generated/ProfileSide';
export type { ProfileSide };
import type { TasteProfile } from './generated/TasteProfile';
export type { TasteProfile };
/** `without` comma-separated, as like-curve takes it; the period narrows plays and skips; `off`: the sources left out. */
/** The taste, from the sources the account has on (its settings' `taste_off`, lib/mySettings). */
export const getTasteProfile = (source?: string, without?: string[], period: Listening['period'] = 'all') => {
  const q = new URLSearchParams({ period });
  if (source) q.set('source', source);
  if (without?.length) q.set('without', without.join(','));
  return request<TasteProfile>(`/api/history/profile?${q}`);
};

import type { Insights } from './generated/Insights';
export type { Insights };

/** Playlists as points and how close each two are, by three signals (0..1 each). */
import type { Proximity } from './generated/Proximity';
export type { Proximity };

/** The map's signals: the four closeness fields of a pair, as the generated link names them. */
import type { ProximityLink } from './generated/ProximityLink';
export type Signal = keyof Pick<ProximityLink, 'tracks' | 'genre' | 'artists' | 'sound'>;

/** Collection's figures from the libraries switched on (`without`) of the server followed (decision 0065). */
export const getInsights = (source?: string, without?: string[], period: Listening['period'] = 'all') =>
  request<Insights>(`/api/insights${crateQuery(new URLSearchParams({ period }), source, { without })}`);

/** A sync group's visuals (decision 0046, amended): the settings that shape the picture, and the version the server
 *  gave them. None yet: a 404. */
import type { GroupVisuals } from './generated/GroupVisuals';
export type { GroupVisuals };
export const getGroupVisuals = (group: string) => quietly<GroupVisuals>(`/api/groups/${encodeURIComponent(group)}/visuals`);
/** Settings into a group's visuals (the server merges them key by key, the routes route by route): `base` 0 only where
 *  the group has none yet (else a 409); `writer` names this page, so it knows its own change when it comes back. */
export const putGroupVisuals = (group: string, body: { base: number; settings: Record<string, unknown>; writer: string }) =>
  quietly<VisualsSaved>(`/api/groups/${encodeURIComponent(group)}/visuals`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

/** A saved look of the visuals: the settings that shape the picture, named (after the track it was saved on). */
import type { VisualsSnapshot } from './generated/VisualsSnapshot';
export type { VisualsSnapshot };
export const getVisualsSnapshots = () => quietly<VisualsSnapshot[]>('/api/visuals/snapshots');
export const saveVisualsSnapshot = (name: string, settings: Record<string, unknown>, picture: string | null = null) =>
  request<VisualsSnapshot>('/api/visuals/snapshots', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(picture ? { name, settings, picture } : { name, settings }),
  });
export const renameVisualsSnapshot = (id: string, name: string) =>
  request<VisualsSnapshot>(`/api/visuals/snapshots/${encodeURIComponent(id)}`, { method: 'PATCH', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name }) });
/** A snapshot saved over: the visuals' settings now and a new picture, its name (changed, where given) and time kept. */
export const saveOverVisualsSnapshot = (id: string, settings: Record<string, unknown>, picture: string | null, name?: string) =>
  request<VisualsSnapshot>(`/api/visuals/snapshots/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ settings, ...(picture ? { picture } : {}), ...(name ? { name } : {}) }),
  });
export const deleteVisualsSnapshot = (id: string) => request<void>(`/api/visuals/snapshots/${encodeURIComponent(id)}`, { method: 'DELETE' });

import type { AlbumsTracksAnswer } from './generated/AlbumsTracksAnswer';
/** Several albums' tracks in one call (0.9.4): in the albums' order, each album's in its play order; one that can't
 *  be read left out. Counted for the progress bar. */
export const albumsTracks = (albums: { source: string; id: string }[]) =>
  request<AlbumsTracksAnswer>(
    '/api/albums/tracks',
    { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ albums }) },
  );

/** Those of `ids` a playlist does not hold yet, added in one call (0.9.4). */
export const appendNew = (id: string, source: string, ids: string[]) =>
  post<AppendTracksAnswer>(`/api/playlists/${encodeURIComponent(id)}/append`, { source, ids, only_new: true });
import type { BatchFavorited } from './generated/BatchFavorited';
import type { BatchDeleted } from './generated/BatchDeleted';
import type { BatchLinked } from './generated/BatchLinked';
/** Several playlists at once (0.9.4): favourites, deleted (their undo tokens), shared or not, their rows. */
export const batchFavorite = (ids: string[], on: boolean, source?: string) => post<BatchFavorited>('/api/batch/playlists/favorite', { ids, on, source });
export const batchDelete = (ids: string[]) => post<BatchDeleted>('/api/batch/playlists/delete', { ids });
export const batchLink = (ids: string[], on: boolean, target?: string) => post<BatchLinked>('/api/batch/playlists/link', { ids, on, target });
export const batchRows = (ids: string[], source?: string) =>
  post<ManyRows>('/api/batch/playlists/rows', { ids, source });
/** A call the server does not have (one before 0.9.4): the caller goes one by one instead. */
export const missingCall = (e: unknown) => e instanceof ApiError && (e.status === 404 || e.status === 405);

export const getAlbumCovers = (source: string, album: string) =>
  request<AlbumCovers>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/covers`);
/** One of them as the album's cover, inside every file and beside them; its undo token. */
/** Change cover's look as a task (0.9.6; kind `covers:<album>`), its steps per source (MusicBrainz, the Cover Art
 *  Archive, Discogs), its result the same as getAlbumCovers'. One already running for the album is given back. */
export const lookAlbumCovers = (source: string, album: string) =>
  post<Started>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/covers/look`, {});
/** A run on the one path (0.14): the choice is the yes, its Undo the run's (lib/fileRuns whenWritten). */
/** Change cover (COU.11): the picture kept as the record's chosen cover in Cratarr's store, a command on the one path; no file is
 *  written. Its answer's `undo` gives back the cover shown before. */
/** Change cover from an address, a candidate's or any https picture's (COU.21): a job (`cover:al-N`). The POST answers 202 with its
 *  task, followed by its id until it ends: its `result` is the Answer (its `undo` Undo's), its `error` the refusal's words, as sent.
 *  A refusal that needs no fetch (http, an address by number, not an administrator) is a 4xx at once. */
export async function setAlbumCover(source: string, album: string, url: string): Promise<Answer<string | null>> {
  const { task } = await post<Started>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/covers`, { url });
  const { tasks } = await import('./tasks.svelte');
  const ended = await tasks.ended(task);
  if (ended.error) throw new ApiError(ended.error);
  return ended.result as Answer<string | null>;
}
/** Reset (COU.11): the record's chosen cover dropped, so the files' picture shows again; its answer's `undo` gives the choice back. */
export const resetAlbumCover = (source: string, album: string) =>
  request<Answer<string | null>>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/covers`, { method: 'DELETE' });
/** A picture of one's own as the album's cover, for everyone (its administrators', the owner 2026-10-25): written as a
 *  chosen cover is, inside the files and beside them; Undo puts the old one back. JPEG, PNG or WebP, kept as sent, at
 *  most COVER_MAX (a FLAC's picture holds 16 MiB, and every track carries it). */
export const COVER_MAX = 12 * 1024 * 1024;
export const uploadAlbumCover = (source: string, album: string, file: Blob) =>
  request<Answer<string | null>>(`/api/albums/${encodeURIComponent(source)}/${encodeURIComponent(album)}/covers`, {
    method: 'PUT',
    headers: { 'Content-Type': file.type || 'application/octet-stream' },
    body: file,
  });

/** The account's play history deleted, and what was learned from it (0.9.5): how many plays went. */
export const deleteHistory = () => request<HistoryRemoved>('/api/me/history', { method: 'DELETE' });

// --- Spotify (decision 0073): the signed-in account's Spotify library, from its export or its own live connection ---
/** Where an item of it stands here: in the library, some of it, none, or asked for (0070). */
import type { SpotifyStatus } from './generated/SpotifyStatus';
export type { SpotifyStatus };
/** What the account's Spotify lists came from: its own app's live connection (`live`, Premium), the export it uploaded
 *  (`imported`); `shown`: which the lists are now (live wins), null while it has none. */
import type { SpotifyState } from './generated/SpotifyState';
import type { SpotifySynced } from './generated/SpotifySynced';
export type { SpotifyState };
import type { SpotifyAlbum } from './generated/SpotifyAlbum';
export type { SpotifyAlbum };
import type { SpotifyTrack } from './generated/SpotifyTrack';
export type { SpotifyTrack };
import type { SpotifyPlaylist } from './generated/SpotifyPlaylist';
export type { SpotifyPlaylist };
import type { SpotifyArtist } from './generated/SpotifyArtist';
export type { SpotifyArtist };
export const getSpotify = () => request<SpotifyState>('/api/spotify');
/** The account's own Spotify app (its Client ID); empty forgets it, and disconnects. */
export const setSpotifyClient = (client_id: string) =>
  request<void>('/api/spotify/client', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ client_id }) });
import type { ConnectSpotifyAnswer } from './generated/ConnectSpotifyAnswer';
/** Spotify's consent page, which comes back to `callback` (in the app, on to the app). */
export const connectSpotify = (callback: string, app: boolean) => post<ConnectSpotifyAnswer>('/api/spotify/connect', { callback, app });
/** The live connection forgotten; an uploaded export's lists show again. */
export const disconnectSpotify = () => request<void>('/api/spotify', { method: 'DELETE' });
export const syncSpotify = () => post<SpotifySynced>('/api/spotify/sync', {});
/** The uploaded export's lists forgotten (its listens stay, undone in Import). */
export const forgetSpotifyImport = () => request<void>('/api/spotify/import', { method: 'DELETE' });
import type { SpotifyAlbumsAnswer } from './generated/SpotifyAlbumsAnswer';
export const getSpotifyAlbums = () => request<SpotifyAlbumsAnswer>('/api/spotify/albums');
import type { SpotifyTracksAnswer } from './generated/SpotifyTracksAnswer';
export const getSpotifyTracks = () => request<SpotifyTracksAnswer>('/api/spotify/tracks');
import type { SpotifyPlaylistsAnswer } from './generated/SpotifyPlaylistsAnswer';
export const getSpotifyPlaylists = () => request<SpotifyPlaylistsAnswer>('/api/spotify/playlists');
export const getSpotifyPlaylist = (id: string) => request<SpotifyPlaylist & { tracks: SpotifyTrack[] }>(`/api/spotify/playlists/${encodeURIComponent(id)}`);
import type { SpotifyArtistsAnswer } from './generated/SpotifyArtistsAnswer';
export const getSpotifyArtists = () => request<SpotifyArtistsAnswer>('/api/spotify/artists');
