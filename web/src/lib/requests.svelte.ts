// Requests (decision 0070) as the page and its panel share them (the owner, 2026-10-24: the page an index, as
// Downloads, Insights, Health and Settings; the lists in the panel): the account's requests and everyone's waiting ones,
// what Lidarr is looking for, and the actions on them.
import { acceptShort, askLidarrAgain, cancelRequest, getRequests, getWatching, olderRequests, type AlbumRequest, type RequestMark, type RequestsView, type Watching } from './api';
import { toast } from './toast.svelte';
import { withUndo } from './undo.svelte';
import { markOfState, type Asked } from './requestState';
import { errorWords } from './said';
import { keptUnder, withAnswer, withOlder } from './requestLists';

/** A request's mark on its album's cover (lib/CoverStatus), where the server's own is not there, from its state (W5,
 *  lib/requestState): wanted while open, downloading while it is fetched or arrived; none when answered no, taken back,
 *  rejected or in the library. */
export const markOf = (r: Asked | null | undefined): RequestMark | null => markOfState(r);

/** The page's lists, each opened in the panel (`requests:<id>`). */
export { listsShown, REQUESTS_LISTS, type RequestsList } from './requestLists';

export const requests = $state({
  view: null as RequestsView | null,
  watching: null as Watching | null,
  error: null as string | null,
  /** Lidarr not asked (its error): said with Try again, never a loader for ever (the owner, 2026-11-02). */
  watchError: null as string | null,
  /** Your requests all read (0.19.8: the server sends the newest 200, the rest by page as the list scrolls). */
  mineEnd: false,
});
let readingOlder = false;

export const loadRequests = () =>
  getRequests().then(
    (v) => {
      // The pages already read stay under the newest, which came again (lib/requestLists keptUnder).
      const mine = keptUnder(requests.view?.mine ?? [], v.mine);
      if (mine.length === v.mine.length) requests.mineEnd = false;
      requests.view = { ...v, mine };
      requests.error = null;
    },
    (e) => (requests.error = errorWords(e, "Requests couldn't be read.")),
  );

/** Lidarr asked, not watched: while the page or its panel shows, again every half minute (its queue moves). */
export const lookAtLidarr = () =>
  getWatching().then(
    (w) => ((requests.watching = w), (requests.watchError = null)),
    (e) => (requests.watchError = errorWords(e, "Lidarr's queue couldn't be read.")),
  );

/** Those who answer requests. */
export const answersRequests = () => !!requests.view?.may.manage_requests;

export async function takeBack(r: AlbumRequest) {
  try {
    await cancelRequest(r.id);
  } catch (e) {
    toast.fail(e, 'Could not take it back');
  }
  loadRequests();
}

/** Lidarr asked again (0.19.9 fix 15): Cratarr's answer in the old request's place; a refusal said as Take back's is, no toast
 *  when it went (quiet: Soulseek searches on meanwhile). */
export async function askLidarr(id: number) {
  try {
    const fresh = await askLidarrAgain(id);
    if (requests.view) requests.view = withAnswer(requests.view, fresh);
  } catch (e) {
    toast.fail(e, "Lidarr wasn't asked again");
  }
}

/** A request that arrived short accepted as delivered (K7): said with Undo (stateless, as Health's), the lists read again
 *  after either; a refusal said. */
export async function acceptArrived(id: number) {
  try {
    const answer = await acceptShort(id);
    withUndo('Accepted as delivered', [answer.undo], { after: () => loadRequests() });
  } catch (e) {
    toast.fail(e, "It wasn't accepted");
  }
  loadRequests();
}

/** Your requests' next page, older than the last shown (0.19.8, as the list scrolls); none while one is read or after
 *  the end. */
export async function readOlderMine() {
  const last = requests.view?.mine.at(-1)?.id;
  if (readingOlder || requests.mineEnd || last === undefined) return;
  readingOlder = true;
  try {
    const page = await olderRequests('mine', last);
    if (requests.view?.mine.at(-1)?.id !== last) return;
    const { list, end } = withOlder(requests.view.mine, page);
    requests.view = { ...requests.view, mine: list };
    requests.mineEnd = end;
  } catch {
    /* read again as it scrolls */
  } finally {
    readingOlder = false;
  }
}
