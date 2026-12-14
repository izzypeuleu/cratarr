// Requests (decision 0070) as the page and its panel share them (the owner, 2026-10-24: the page an index, as
// Downloads, Insights, Health and Settings; the lists in the panel): the account's requests and everyone's waiting ones,
// what Lidarr is looking for, and the actions on them.
import { cancelRequest, getRequests, getWatching, type AlbumRequest, type RequestMark, type RequestsView, type Watching } from './api';
import { toast } from './toast.svelte';
import { markOfState, type Asked } from './requestState';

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
});

export const loadRequests = () =>
  getRequests().then(
    (v) => ((requests.view = v), (requests.error = null)),
    (e) => (requests.error = e instanceof Error ? e.message : String(e)),
  );

/** Lidarr asked, not watched: while the page or its panel shows, again every half minute (its queue moves). */
export const lookAtLidarr = () =>
  getWatching().then(
    (w) => ((requests.watching = w), (requests.watchError = null)),
    (e) => (requests.watchError = e instanceof Error ? e.message : 'Unexpected error'),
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
