<script lang="ts">
  import ChoiceMark from './ChoiceMark.svelte';
  import PlayingDots from './PlayingDots.svelte';
  import { rowRoot, rowPiece } from './glassRow.svelte';
  import { hrefOf, pageHere } from './addresses';
  import { askIfMany, fewAtATime } from './many.svelte';
  import { untrack } from 'svelte';
  import { holdUntil } from './holdPlace.svelte';
  // A viewed playlist (decision 0023), in the panel beside the page or in its own layer, styled as Finamp's playlist
  // screen (lib/components/AlbumScreen) in less room: a bar with ✕ and the menu; the covers beside the name, "N tracks
  // (length)" and the genres; Play, Shuffle, Play next and Add to queue as icons over labels; what Insights knows of it
  // (Related: the Info tab); then the tracks in file order. A tap on a track plays the playlist from
  // there on the chosen output, a swipe right plays it next, a swipe left takes it out of the crate or the playlist (with
  // Undo; not an album's or an artist's), a long-press is its menu; the heart adds it to playlists
  // (long-press: favourite). Lines the server does not know, or files that are missing, show by file name, dimmed.
  // Edit mode (the pencil; Finamp's playlist edit screen): rows get the reorder handle and ✕ (a swipe left removes too),
  // removed tracks wait in their own section to be restored, and Save writes the playlist once (Cancel drops it).
  // A crate (decision 0024, `?view=crate:…`) shows the same way, without the statistics (genres, length, Related) and
  // without editing; its rows come in pages (newest first), and the save icon makes a playlist of it (a snapshot).
  // Playlists show in tabs (decision 0025): Tracks, Info, Export, Repair, Sync, under the header, for the selection: one
  // playlist as above, or several (the Playlists page's Select): their covers and count in the header, and on Tracks a
  // section per playlist, in the order ticked, each folding, read-only. A crate has no tabs.
  // An album (`?view=album:<server>/<id>`, from the Incoming page or a track's Go to album) shows as a crate does, its
  // tracks in play order, with all four actions: an album, like a crate, is a list of tracks but no playlist file.
  import {
    albumResume,
    ApiError,
    wantAlbum,
    albumView,
    type AlbumView,
    previewBandcamp,
    artistFavorite,
    artistView,
    type ArtistView,
    coverUrl,
    crateRows,
    filterList,
    likeCurve,
    type LikeCurveData,
    type FilterList,
    type ListProfileData,
    type Condition,
    type CrateLook,
    crateToPlaylist,
    createPlaylist,
    getCrate,
    artistPicks,
    crateLeftOut,
    appendTracks,
    leaveOutOfCrate,
    editPlaylist,
    albumCoverUrl,
    playlistCovers,
    playlistRows,
    playlistOps,
    queueTrack,
    setTrackFavorite,
    setAlbumFavorite,
    getArtistAbout,
    favoriteLabel,
    type ListedAlbum,
    type ListBlocked,
    type ListReason,
    type PlaylistRow,
    tasteFits,
    getRecordHealth,
    type RecordFinding,
  } from './api';
  import {
    builderOf,
    CRATE,
    crateArt,
    crateName,
    crateNameKnown,
    homeCrate,
    crateOf,
    crates,
    crateRadio as crateRadioOf,
    cycleFavouriteAlbums,
    cycleFavourites,
    setFavouriteAlbums,
    setFavourites,
    EDIT_CRATE,
    FAVOURITE_ALBUMS,
    FAVOURITES,
    favouriteAlbumsOf,
    favouritesOf,
    leaveOut,
    favouritesSaved,
    forgetDraft,
    keepDraft,
    likeParts,
    nameLike,
    seeded,
    viewLike,
    draftOf,
    keptDraft,
    loadCrates,
    resumable,
    afterRefused,
    staleKept,
    deleteOwnCrate,
    saveOwnCrate,
    setCrateArt,
    startCrate,
    type CrateDraft,
    withoutFor,
  } from './crates.svelte';
  import { DEVICE, deviceAlbumView, deviceArtistView } from './deviceMusic.svelte';
  import { deleteServerPlaylist, isServerSource, saveServerPlaylist, serverAlbumView, serverArtistView, serverPlaylistView, serverStar } from './serverMode.svelte';
  import { BANDCAMP, previewPage, samePage } from './bandcampPreview';
  import { rowTracks } from './rowTracks';
  import { givenOf, handedOn } from './handedOn';
  import { panelFilterList } from './panelFilterList';
  import { bandcampWant } from './bandcampWant.svelte';
  import { albumRowSub, emptyPlace, isNotHad, keptRows, listCount, lookAgainAfter, opensOnView } from './recordPage';
  import { getAlbumDiscogs, openAlbumView, openRecordById, pickCredit } from './api';
  import type { BandcampCandidate } from './generated/BandcampCandidate';
  import { recordOf } from './cache.svelte';
  import { artistLine } from './recordTypeRules';
  import Notice from './Notice.svelte';
  import { albumChips, artistSource, artistTitle, bandcampChips, candidateLine, isArtistId, movedTo } from './artistIds';
  import * as artistKind from './artistCache';
  // The page's one artist cache (LVA.2); its binding named apart from lib/panel's `artistOf`, which reads an address.
  import { artistOf as artistEntityOf, artistPlace, artists } from './cache.svelte';
  // The page's one label cache (D1).
  import { labelEntityOf, labels } from './cache.svelte';
  import { labelCovers, labelHeader, labelOf } from './labelPage';
  import { LABEL_PLACE } from './labelCache';
  import { wantOf } from './wantPath';
  import LabelBody from './LabelBody.svelte';
  import LabelSheet from './LabelSheet.svelte';
  import HandCreditSheet from './HandCreditSheet.svelte';
  import RowHeart from './RowHeart.svelte';
  import type { ExcludeEntry } from './crates.svelte';
  import CrateEditor from './CrateEditor.svelte';
  import CrateHead from './CrateHead.svelte';
  import SelectSheet from './SelectSheet.svelte';
  import { Reorder } from './reorder.svelte';
  import { followCreate, followDelete, followRename, renameEverywhere } from './follow.svelte';
  import { undos, withUndo } from './undo.svelte';
  import { OneAsk, shownValues, wasAborted } from './viewAsks.svelte';
  import { artistHeartOf, isFavorite, isPlaylistFavorite, keepArtistHeart, loadAlbumFavorites, loadFavorites, loadPlaylistFavorites, setArtistHeart, setFavorite, setPlaylistFavorites } from './favourites.svelte';
  import Icon, { type IconName } from './Icon.svelte';
  import NavigationControls from './NavigationControls.svelte';
  import { can, offers } from './capabilities.svelte';
  import { laterKey, waitingHere } from './later.svelte';
  import { applyOps, opsFor, refusedSaid, type PlaylistOp } from './playlistOps';
  import { reach } from './reach.svelte';
  import ProgressRing from './ProgressRing.svelte';
  import { untilAudible } from './audible.svelte';
  import AlbumMenu from './AlbumMenu.svelte';
  import RecordMenu, { opensRecord } from './sheet/Record.svelte';
  import { openerOf, playRow, stateLine as recordStateLine, versionLines } from './sheet/record';
  import RecordProblemSheet from './RecordProblemSheet.svelte';
  import { sheetFor } from './healthTools';
  import { ICON_OF } from './menuTable';
  import BandcampAlbumMenu from './BandcampAlbumMenu.svelte';
  import CrateMenu from './CrateMenu.svelte';
  import SubjectMenu from './SubjectMenu.svelte';
  import SelectionMenu from './SelectionMenu.svelte';
  import RecordSheet from './RecordSheet.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import ConfirmSheet from './settings/ConfirmSheet.svelte';
  import MenuGroup from './MenuGroup.svelte';
  import { pickOf, playCollection } from './play.svelte';
  import { away, rowsAway } from './away.svelte';
  import { pictureOf } from './artistPicture';
  import { openDue } from './entityOpen';
  import { addedOn, artistPictureId, goToArtist, openArtistHere, openArtistPage, library, libraryDots, listedAlbum, mainArtist, playListedAlbum, quality, readLibrary, sayNotFetching, sayWantFailed } from './albums.svelte';
  import { librariesOf } from './copiesRule';
  import { shownIn } from './sources.svelte';
  import AlbumAbout from './AlbumAbout.svelte';
  import AlbumMore from './AlbumMore.svelte';
  import { moreArtists } from './albumMore';
  import SimilarAlbums from './SimilarAlbums.svelte';
  import CoverFlow from './CoverFlow.svelte';
  import SimilarLists from './SimilarLists.svelte';
  import SuggestedTracks from './SuggestedTracks.svelte';
  import { glass, handGlass } from './glass.svelte';
  import { excludedArtists, loadCrateArtists, setNotInCrate } from './excludedArtists.svelte';
  import GlobalResults from './GlobalResults.svelte';
  import { everywhere, homeLeavesSearch } from './globalSearch.svelte';
  import AvoidLine from './AvoidLine.svelte';
  import ListHead from './ListHead.svelte';
  import SectionHead from './SectionHead.svelte';
  import { crateViewOf, holdsLine, ranksAlike, RECORD_COLUMNS, recordCell, recordKey, recordOrderOf, recordOrders, recordsAsked, recordsBySize, recordsOf, tracksForRecords, type CrateRecord, type RecordOrder } from './crateRecords';
  import { insights, plural } from './insights.svelte';
  import { stateLine } from './fileChangeRules';
  import { openReview, undoRun } from './fileRuns.svelte';
  import { player, refresh } from './live.svelte';
  import { enqueue, type LocalTrack } from './localPlayer.svelte';
  import { inApp } from './app.svelte';
  import { isKept, setKept } from './kept.svelte';
  import { longpress } from './longpress';
  import { playlistsKnown, playPlaylistFrom, shownPlaylists, startPlaylists } from './output.svelte';
  import { choosePlayer, port } from './player/port.svelte';
  import { shuffled } from './shuffle';
  import { serverPlaylistOf } from './panel.svelte';
  import { keepsPlace } from './keepsPlace';
  import { whenChanged } from './dataChanged';
  import { albumMoved, albumOf, albumSubject, artistMoved, artistOf, artistSubject, backOne, backToTracks, closePlaylist, goHome, NEW_PLAYLIST, panel, panelDepth, TABS, viewedBelow, viewOver, viewPlaylist } from './panel.svelte';
  import { health, recordProblem } from './healthReport.svelte';
  import { listRows, wordRows } from './wordRows';
  import WordRows from './WordRows.svelte';
  import { openRadio } from './radioAsk.svelte';
  import { reveal } from './reveal';
  import ArtistBody from './ArtistBody.svelte';
  import ArtistMenu from './ArtistMenu.svelte';
  import { coverKey, localCovers } from './localCovers.svelte';
  import ExportTab from './ExportTab.svelte';
  import PlaylistItem from './PlaylistItem.svelte';
  import Row from './Row.svelte';
  import TrackCover from './TrackCover.svelte';
  import Section from './Section.svelte';
  import { layerColor } from './Spread.svelte';
  import ListProfile from './ListProfile.svelte';
  import LikeCurve from './LikeCurve.svelte';
  import type { Cell } from './Row.svelte';
  import { columnOrder, fit } from './columns.svelte';
  import { headCells as headCellsOf, headSort, type Order } from './columnHead';
  import { fromAction } from 'svelte/attachments';
  import RepairTab from './RepairTab.svelte';
  import SyncTab from './SyncTab.svelte';
  import PlaylistMenu from './PlaylistMenu.svelte';
  import PanelPlace from './PanelPlace.svelte';
  import ContentControls from './ContentControls.svelte';
  import SelectBar from './SelectBar.svelte';
  import { work } from './panelWork.svelte';
  import { prefs, type ListSort, type PanelKind } from './prefs.svelte';
  import { causeChip, conditionsFor, filterBlocked, filtersOn, hiddenLibraries, passing } from './listFilter.svelte';
  import { windowsOf } from './profileWindow';
  import NothingPopover, { type NothingChip } from './NothingPopover.svelte';
  import { answers, pointAt, type Answer } from './attribution';
  import { lastOf } from './lastChange.svelte';
  import { explainHidden, matchesSearch, pageView, searchLines, searchNone, trackOrders, type TrackOrderKey } from './pageView.svelte';
  import { matches, words } from './search';
  import { clockText, paused, playing } from './remote.svelte';
  import { on } from './events.svelte';
  import { swipe } from './swipe';
  import SwipeBehind from './SwipeBehind.svelte';
  import ExcludedSheet from './ExcludedSheet.svelte';
  import { toast } from './toast.svelte';
  import { groupByWork } from './works';
  import { discHeads, sideHeads, type ListPlace } from './discHeads';
  import { me } from './me.svelte';
  import TrackMenu, { type MenuTrack } from './TrackMenu.svelte';
  import WorkMenu from './WorkMenu.svelte';
  import WorkSheet from './WorkSheet.svelte';
  import Cover, { coverBroke, coverBroken, mosaicOf } from './Cover.svelte';
  import PageLoading from './PageLoading.svelte';
  import Asking from './Asking.svelte';
  import { keepWhile } from './keepWhile.svelte';
  import { readAtFoot } from './loader';
  import type { PlayMode } from './api';
  import { flowOpened } from './backdrop.svelte';
  import { errorWords } from './said';
  import { shownLine } from './pageLog';

  const id = $derived(panel.viewed ?? '');
  /** New playlist: edit mode with no playlist yet (no tracks, no file); Save makes it. */
  const creating = $derived(panel.viewed === NEW_PLAYLIST);
  /** A crate being made (`crate-new`) or one's own being changed (`crate-edit:<id>`): its edit mode, the editor where
   *  its tracks were (decision 0024). */
  const builder = $derived(builderOf(panel.viewed));
  const crateEditing = $derived(builder !== null);
  /** One's own crate, which its Edit changes (not Home's, nor a seeded one: lib/CrateMenu's). */
  const ownCrate = $derived.by(() => {
    const c = crate;
    const it = c ? crates.list?.find((x) => x.id === c) : null;
    return !!c && !!it && !it.permanent && !seeded(c);
  });
  let crateDraft = $state<CrateDraft | null>(null);
  /** The name the builder's sentence gives a crate not named yet (lib/quickCrate nameOf): it saves under it. */
  let crateNamed = $state('');
  /** Edit mode's picture, saved with Save as the rest is: one picked (shown at once), or the crate's own removed. */
  let crateImage = $state<{ file: Blob; url: string } | 'remove' | null>(null);
  /** The viewed crate's id, when a crate is viewed (not a playlist), or changed. */
  const crate = $derived(crateOf(panel.viewed) ?? builder?.id ?? null);
  // The artists left out of it by hand (0.10, decision 0083), read as it shows.
  $effect(() => {
    if (crate && !crateEditing) untrack(() => loadCrateArtists(crate));
  });
  // Its name comes from the crates' list, read on the Crates page: opened by a link or after a reload, it is read here
  // (or the title would be the crate's id).
  $effect(() => {
    if (crate && crates.list === null) untrack(() => loadCrates());
  });
  /** The viewed album (an Incoming one, or a track's), when an album is viewed. */
  const album = $derived(albumOf(panel.viewed));
  // Viewing a record's page is its open (0.18.4; RV12, RN2.2): what is due of it begins on the server as jobs (a library album's
  // Discogs link too, which only the scheduled pass read before); once per view of it. What its read learns reaches the page by
  // `changed`; where it answers its read's task, the page reads the record again when that ends.
  let openedOnView = '';
  $effect(() => {
    const a = album;
    if (!a || !opensOnView(a.source, a.id) || openedOnView === a.id) return;
    openedOnView = a.id;
    openRecordById(a.id).then(
      async (r) => {
        if (!r.task) return;
        const { tasks } = await import('./tasks.svelte');
        await tasks.ended(r.task);
        if (untrack(() => album?.id) === a.id) saved++;
      },
      () => {},
    );
  });
  /** The viewed artist (their page), or all their tracks (`tracks`: their Top recommendations' ›), when an artist is viewed. */
  const artist = $derived(artistOf(panel.viewed));
  /** A server's playlist in its mode (decision 0098): its tracks as that server lists them; its name as it came. */
  const serverList = $derived(serverPlaylistOf(panel.viewed));
  let serverListName = $state<string | null>(null);
  let serverListMenu = $state(false);
  let serverListDeleting = $state(false);
  /** A crate, an album or an artist: tracks without a playlist's file (no tabs, no editing, no statistics). */
  /** The viewed label (W11, lib/labelPage): its records by year, its name the title. */
  const label = $derived(labelOf(panel.viewed));
  /** A label's page has no tracks of its own: its records are its lists (lib/LabelBody). */
  const labelTracks = () => Promise.resolve({ source: 'cratarr', rows: [] as PlaylistRow[], total: 0, genres: null });
  /** Its one entity (D1, LBL.1), read through the one label cache and kept current by what the server tells (LVA.1). */
  const labelShown = labelEntityOf(() => (label ? { id: label, place: LABEL_PLACE } : null));
  const labelEntity = $derived(labelShown.shown?.entity ?? null);
  /** Its entry answered (the label, its tombstone or a failure). */
  const labelKnown = $derived(!!labelShown.shown && (!!labelShown.shown.entity || !!labelShown.shown.gone || (!!labelShown.shown.error && !labelShown.shown.fetching)));
  const plain = $derived(!!crate || !!album || !!artist || !!label || !!serverList || crateEditing || creating);
  /** What the artist's answer says besides their tracks: their albums, what they appear on, the heart. */
  let artistHead = $state<Pick<ArtistView, 'albums' | 'appears_on' | 'favorite' | 'mbid' | 'id' | 'name' | 'namesakes'> | null>(null);
  /** Cratarr's own artist by their id (W10): their one entry of the page's cache (SCENARIOS-DC3 LVA.2), which their header, a
   *  record's chip of them and every other view of them read, kept current by what the server tells (a rename, a photo picked). */
  const artistById = $derived(!!artist && artist.source === 'cratarr' && isArtistId(artist.name));
  const artistEntity = artistEntityOf(() => (artist && artist.source === 'cratarr' && isArtistId(artist.name) ? artist.name : null));
  // REL.8 (LK.D3, LK.D4): the artist's open, once per opening, by every account but a key that only reads (lib/entityOpen): their
  // reads begun as a job where due, followed, the artist read again at its end (albums openArtistHere).
  let openedArtist: string | null = null;
  $effect(() => {
    const id = artist && artist.source === 'cratarr' && isArtistId(artist.name) ? artist.name : null;
    if (!id) return void (openedArtist = null);
    if (!openDue(openedArtist, id, artistEntity.shown?.entity?.actions ?? null)) return;
    openedArtist = id;
    void openArtistHere(id, (to) => (openedArtist = to));
  });
  /** What their header shows from it (ENT.1): their title, their picture, the tombstone's words where they are gone (ENT.4). */
  const artistShown = $derived(artistKind.artistHead(artistEntity.shown));
  /** Their entry answered (an artist, their tombstone or a failure): until then their header's picture waits. */
  const artistEntityKnown = $derived.by(() => {
    const s = artistEntity.shown;
    return !artistById || (!!s && (!!s.entity || !!s.gone || (!!s.error && !s.fetching)));
  });
  /** The artist's name as the server says it (they may be asked for by their id, W10), plain even with namesakes. */
  const artistName = $derived(artist ? artistTitle(artist.name, artistShown.name ?? artistHead?.name) : '');
  /** Their heart as last heard (LVA.2: told by the live channel, on every device of the account), else as their page read it;
   *  undefined where the server keeps no favourite artists. */
  const artistFav = $derived.by(() => {
    const h = artistHead;
    if (!artist || !h || h.favorite === undefined) return undefined;
    return (h.id ? artistHeartOf(artist.source, h.id) : undefined) ?? h.favorite;
  });
  /** What the album's tracks say of it: its name, artist and year; its files' format and weakest bitrate. */
  // The record's libraries, as dots before its details (0.9.3): where it lies, beside its year.
  const albumDots = $derived(album ? libraryDots(album.source, { id: album.id }) : []);
  let albumHead = $state<Pick<AlbumView, 'title' | 'artist' | 'year' | 'format' | 'added' | 'played' | 'plays' | 'released' | 'label' | 'about' | 'credits' | 'tags' | 'links' | 'listeners' | 'bandcamp_credit' | 'words' | 'labels' | 'artists' | 'bandcamp' | 'looking' | 'no_list' | 'reading' | 'not_had'> & { kbps: number | null } | null>(null);
  /** The record's one entity (RV9): the page's head and its sheet read one cache entry, from the place the page was opened from
   *  (its sheet's own place: `from: 'page'`, its opener, the libraries switched off). None for another server's album or the
   *  device's. */
  const pageOpener = $derived(openerOf(viewedBelow(), pageHere(), pageView.query.trim() !== ''));
  const head = recordOf(() =>
    album && opensRecord(album.source) ? { id: album.id, place: { from: 'page', without: hiddenLibraries() ?? [], ...(pageOpener ? { opener: pageOpener } : {}) } } : null,
  );
  const headEntity = $derived(head.shown?.entity ?? null);
  /** A record not had (C54): its page from the catalogue, of an album the library has no copy of; its view says so with its rows
   *  (0.19.9), its entity's state with its head, whichever comes first. */
  const notHad = $derived(!!album && isNotHad(albumHead, headEntity));
  /** About's Sources row as the entity sends it (F7, F19; DL2 (a)): a link per source. */
  const headSources = $derived(headEntity?.links.filter((l) => l.section === 'sources') ?? []);
  /** Its state line under its title, the sheet's (RS2): its holding in the server's words, none where it is simply had. */
  const headState = $derived(headEntity && headEntity.state.is !== 'had' ? recordStateLine(headEntity) : null);
  /** An album's or a crate's genres, most shared first, as its first page came (a playlist's are its Insights'). */
  let listGenres = $state<string[] | null>(null);
  /** A crate's styles as its first page says them (0.18.5: its header's Style row). */
  let listStyles = $state<string[] | null>(null);
  /** The selected playlists; several: Tracks shows a section per playlist (decision 0025). */
  const ids = $derived(panel.selection);
  const multi = $derived(ids.length > 1);
  const tab = $derived(plain ? 'tracks' : panel.tab);
  // One of the playlists' other views (from their menu): a plain bar with back to the tracks, no cover.
  const other = $derived(tab !== 'tracks');
  const title = $derived(
    crateEditing
      ? crateDraft?.name.trim() || crateNamed || 'New crate'
      : creating
        ? 'New playlist'
        : crate
          ? (crateNameKnown(crate) ?? '')
          : album
            ? (albumHead?.title ?? '')
            : label
              ? (labelEntity?.properties?.title ?? '')
            : serverList
              ? (serverListName ?? '')
              : artist
              ? artist.tracks
                ? 'All tracks'
                : (artistShown.title ?? artistName)
              : multi
              ? `${ids.length} playlists`
              : (shownPlaylists().find((x) => x.id === id)?.name ?? id),
  );
  const isPermanentCrate = $derived(!!crate && (crates.list?.find((c) => c.id === crate)?.permanent ?? true));
  const p = $derived(plain || multi ? null : (shownPlaylists().find((x) => x.id === id) ?? null));
  /** Its values, each its own (SCENARIOS-0181.8): what asks Cratarr follows them, so a pushed state with the same playlist (a new
   *  object) asks nothing again. */
  const shownList = shownValues(() => p);
  /** The selected playlists, in the order ticked (for the menu, the counts). */
  const selected = $derived(ids.flatMap((x) => shownPlaylists().filter((y) => y.id === x)));
  const chosen = $derived(multi ? selected : []);
  const chosenDead = $derived(chosen.reduce((n, x) => n + x.dead, 0));
  // The heart: on when every selected playlist is a favourite; a tap sets all of them.
  const allFav = $derived(ids.length > 0 && ids.every((x) => isPlaylistFavorite(x)));
  const chosenCount = $derived(chosen.reduce((n, x) => n + x.count, 0));
  const np = $derived(playing());
  /** A crate's size (its rows come in pages). */
  let total = $state(0);
  const PAGE = 200;
  /** A crate shown as records (0.18.5): how many it holds, and how many rows each of those loaded holds (the server's, record
   *  by record); a page asks this many records. */
  let recordsTotal = $state<number | null>(null);
  let recordSizes = $state<number[] | null>(null);
  const RECORDS_PAGE = 60;
  // A crate changes as tracks are sorted into playlists (Unlisted) or hearted: asked for again when the playlists change.
  const listsKey = $derived(crate ? shownPlaylists().map((x) => x.count).join(',') : '');
  // An Incoming album changes as Lidarr adds to it (or it is kept or deleted elsewhere): asked for again when Incoming
  // changes.
  let incomingChanged = $state(0);
  $effect(() => on<{ area: string }>('changed', ({ area }) => (area === 'incoming' || area === 'collection') && album && incomingChanged++));
  // A Bandcamp album's view (BCA.6): its open beside its GET begins its artist's lookup, with what the card that opened it handed
  // on (BCA.9); read again when Cratarr says its page's lookup changed (`changed { area: 'bandcamp', page }`).
  const bandcampOpened = $derived(album?.source === BANDCAMP ? album.id : null);
  $effect(() => {
    const id = bandcampOpened;
    if (!id) return;
    const a = { source: BANDCAMP, id };
    untrack(() => void openAlbumView(a.source, a.id, givenOf(handedOn(albumSubject(a.source, a.id)))).catch(() => {}));
  });
  let bandcampChanged = $state(0);
  $effect(() =>
    on<{ area: string; page?: string }>(
      'changed',
      ({ area, page }) => area === 'bandcamp' && album?.source === BANDCAMP && (!page || samePage(page, previewPage(album.id) ?? '')) && bandcampChanged++,
    ),
  );
  /** A Bandcamp credit's candidates, its chip's sheet (BCA.5): one tap opens that one. */
  let bandcampCandidates = $state<readonly BandcampCandidate[] | null>(null);
  // A record's files written (lib/dataChanged: a fix's lengths, tags, numbers), or another copy picked, whose quality its
  // head says: its rows read again, as after a save.
  $effect(() => whenChanged(['files', 'words'], () => untrack(() => album || artist) && saved++));

  // The album's place in the Library's list (lib/albums.svelte.ts): its library, and what Cratarr may do with it there,
  // for its menu. Read when an album shows and the list is not known yet, and again when an album list changed (the
  // Library page, while it shows, keeps it fresh itself).
  let seenChange = 0;
  $effect(() => {
    const a = album;
    const n = incomingChanged;
    if (!a) return;
    loadAlbumFavorites(a.source, [a.id]);
    if (untrack(() => library.view) === null || n !== seenChange) {
      seenChange = n;
      readLibrary(n > 0).catch(() => {});
    }
  });
  // Its files against Cratarr (decision 0092: the record's state line, under its title): the album answer's, read again
  // as a run's news comes while it differs, waits or is written.
  let filesState = $state<import('./api').FilesState | null>(null);
  $effect(() => {
    const a = album;
    if (!a || a.source !== 'cratarr') return;
    let t = 0;
    const off = on('file_run', () => {
      clearTimeout(t);
      t = window.setTimeout(() => albumView(a.source, a.id).then((r) => (filesState = r.files_state ?? null), () => {}), 500);
    });
    return () => (off(), clearTimeout(t));
  });
  const listedHere = $derived(album ? listedAlbum(album.source, album.id) : null);
  // A record of several copies has a line each, with its details. The lines say where it lies, so the dots before the
  // details go with what they take from them.
  // Its versions (RS4, RV9): a line per copy and edition, as the entity sends them; a copy's tap its Play from, an edition's its
  // record; none on the one that plays.
  const albumVersions = $derived(headEntity ? versionLines(headEntity) : []);
  const headDots = $derived(albumVersions.length ? [] : albumDots);
  /** Another copy's line tapped: its Play from, as the record's menu does it. */
  function playCopy(library: string) {
    if (!listedHere) return;
    navigator.vibrate?.(8);
    void playListedAlbum(listedHere.s.id, listedHere.a, library);
  }
  const filesLine = $derived(album ? stateLine(filesState ?? listedHere?.a.files_state) : null);
  // Its own Health problems (the owner, 2026-11-02: "on its page", a line each under its title; its missing tracks one
  // of them): an administrator's, as Health is; a tap opens that problem narrowed to this record, Back returns here.
  let recordHealth = $state.raw<{ for: string; findings: RecordFinding[]; lines: ReturnType<typeof recordProblem>[]; failed: string | null } | null>(null);
  /** Read again after something was done in its sheet (F28.5), or Try again there. */
  let healthAgain = $state(0);
  $effect(() => {
    const a = album;
    void health.findings;
    void saved;
    void undos.n;
    void healthAgain;
    // The server's to give or refuse (CN13): a viewer it gives none to sees no lines.
    if (!a || offServer) return void (recordHealth = null);
    const key = `${a.source}/${a.id}`;
    if (untrack(() => recordHealth?.for) !== key) recordHealth = null;
    let gone = false;
    getRecordHealth(a.source, a.id).then(
      (h) => !gone && (recordHealth = { for: key, findings: h.findings, lines: h.findings.map(recordProblem), failed: null }),
      // Read before: kept, its sheet saying why (F28.5 (c)); never read: no lines.
      (e) => !gone && (recordHealth = untrack(() => recordHealth?.for === key ? { ...recordHealth!, failed: errorWords(e, "Its health couldn't be read.") } : { for: key, findings: [], lines: [], failed: null })),
    );
    return () => (gone = true);
  });
  const healthLines = $derived(album && recordHealth?.for === `${album.source}/${album.id}` ? recordHealth.lines : []);
  // Its line opened in place (F28): a sheet over the page, the panel where it is. The first tap wins (F28.6); the finding read again
  // without its key closes it (F28.5), and another record shown too.
  let problemOpen = $state<{ key: string; title: string; for: string } | null>(null);
  const problemFinding = $derived(
    album && problemOpen?.for === `${album.source}/${album.id}` ? sheetFor(recordHealth?.findings, problemOpen.key, (f) => recordProblem(f).key) : null,
  );
  $effect(() => {
    if (problemOpen && !problemFinding) untrack(() => (problemOpen = null));
  });
  const lineText = (l: ReturnType<typeof recordProblem>) => {
    const whole = l.key === 'library:incomplete' ? listedHere?.a.whole_tracks : null;
    return whole ? `${listedHere!.a.tracks} of ${plural(whole, 'track')}` : l.missing ? `${plural(l.missing, 'track')} missing` : l.text;
  };
  const openRecordProblem = (l: ReturnType<typeof recordProblem>) => album && (problemOpen ??= { key: l.key, title: lineText(l), for: `${album.source}/${album.id}` });

  // The album's artist chips: who it opens (their panel), and whether they are a favourite (a heart in the chip, as on
  // their own panel's chip). One chip per credited artist, in the credit's order (the owner, 2026-11-19, F39: "This shows
  // two artists, but when I click on it, it goes to Nicola Conte"); each with their photo where the artist store has one,
  // never the album's own cover (F38). The record's own credit first, each by their id (lib/artistIds albumChips: M8, M9).
  const albumChipsShown = $derived(album && albumHead ? albumChips(albumHead.artist, mainArtist(albumHead.artist), albumHead.artists, listedHere?.a.artists, artistSource(album.source) === 'cratarr') : []);
  let byOf = $state<Record<string, { photo: string | null; favorite: boolean | null }>>({});
  // Read again only when who is credited changes, not each time the list's answer is made anew (a new array of the same
  // names restarted it before its answers came, F39).
  const albumByKey = $derived(albumChipsShown.flatMap((c) => c.ask ?? []).join('|'));
  const albumFrom = $derived(album?.source ?? null);
  $effect(() => {
    const from = albumFrom;
    const asks = albumByKey ? albumByKey.split('|') : [];
    // Written whole, never read here: an effect that reads what it writes runs again, and this one asked the server in a loop
    // (thousands of asks a minute, the server then refusing the page's covers too).
    const fresh: Record<string, { photo: string | null; favorite: boolean | null }> = {};
    for (const ask of asks) fresh[ask] = { photo: null, favorite: null };
    byOf = fresh;
    if (!from || !asks.length) return;
    let live = true;
    const stops: (() => void)[] = [];
    // By their id where the credit has one: two artists of one name are two (M9).
    for (const ask of asks) {
      artistFavorite(from, ask).then(
        (r) => {
          if (!live) return;
          if (byOf[ask]) byOf[ask].favorite = r.favorite;
          if (isArtistId(ask)) keepArtistHeart(from, ask, r.favorite);
        },
        () => {},
      );
      // Their picture by their id: their one entry's, as their page's header shows it (LVA.2: a photo picked shows on both).
      // Watched outside this effect's reads: the first answer comes at once, and is written.
      if (from === 'cratarr' && isArtistId(ask)) stops.push(untrack(() => artists.watch(ask, artistPlace(), (s) => live && byOf[ask] && (byOf[ask].photo = artistKind.artistHead(s).picture))));
      else if (from === 'cratarr')
        getArtistAbout(ask).then(
          (x) => live && byOf[ask] && (byOf[ask].photo = pictureOf(x.id === null ? null : x.picture)),
          () => {},
        );
    }
    return () => {
      live = false;
      for (const stop of stops) stop();
    };
  });
  /** A chip's heart: by their id as last heard (LVA.2), else as its read said. */
  const chipFav = (ask: string | null, by: { favorite: boolean | null } | undefined) => (album && ask && isArtistId(ask) ? artistHeartOf(album.source, ask) : undefined) ?? by?.favorite;

  // Where the album comes from (its About): the server, and every library holding it as the Library's list names them.
  const provider = $derived.by(() => {
    const s = album ? library.view?.sources.find((x) => x.id === album.source) : undefined;
    const libraries = listedHere ? librariesOf(listedHere.a).flatMap((id) => s?.library_info?.find((x) => x.id === id) ?? []) : [];
    return { server: s?.label ?? album?.source ?? '', libraries };
  });

  // The album's heart: shows the change at once, back as it was when the server refuses.
  const albumFav = $derived(album ? isFavorite(album.source, album.id) : false);
  /** An album or artist of the device's own music (local mode, decision 0052), or of a server's in its mode (decision
   *  0098): played and played next, nothing of Cratarr's (hearts, menus, About, radio, select). */
  const onDevice = $derived((album?.source ?? artist?.source) === DEVICE || isServerSource(album?.source ?? artist?.source) || !!serverList);
  // Played here and kept by none of Cratarr's: the device's own music, or a Bandcamp album (a Discover suggestion's,
  // decision 0071, the owner 2026-10-25): its tracks, no heart, rating, Resume or similar albums of the server's.
  const offServer = $derived(onDevice || album?.source === BANDCAMP);
  async function toggleAlbumFavorite() {
    if (!album) return;
    const { source: s, id: a } = album;
    const on = !albumFav;
    navigator.vibrate?.(8);
    // A server's album (decision 0098): its star there.
    if (isServerSource(s)) return serverStar(s, 'album', a, on).catch((e) => toast.fail(e, "The favourite didn't change"));
    setFavorite(s, a, on);
    try {
      await setAlbumFavorite(s, a, on);
    } catch (e) {
      setFavorite(s, a, !on);
      toast.fail(e, "The favourite didn't change");
    }
  }

  /** A record not had asked again while the server reads its list (F1.12, lib/recordNotHad): soon at first, then seldom,
   *  for as long as its answer says it reads and the page shows it; one ask waiting at a time. */
  let lookedFor = { subject: '', n: 0 };
  let lookTimer: ReturnType<typeof setTimeout> | undefined;
  function lookAgain(subject: string, reading: boolean) {
    clearTimeout(lookTimer);
    if (lookedFor.subject !== subject || !reading) lookedFor = { subject, n: 0 };
    if (reading) lookTimer = setTimeout(() => id === subject && saved++, lookAgainAfter(lookedFor.n++));
  }

  // The rows: asked for when the playlist is viewed and again when it changes (its counts, from the shell's state).
  let rows = $state<PlaylistRow[] | null>(null);
  /** The switch a playlist's rows were drawn with, as they said it (LC11): its edits name it. */
  let rowsWithout = $state<string[]>([]);
  let source = $state('');
  let error = $state<string | null>(null);
  let shownFor = '';
  /** Bumped after a save: the rows are asked for again (a reorder changes no count), as after an undo or redo. */
  let saved = $state(0);
  /** The rows' one ask in flight (SCENARIOS-0181.10): a new one aborts the one before, the page gone too. */
  const rowsAsk = new OneAsk();
  $effect(() => () => rowsAsk.stop());
  $effect(() => {
    const want = id;
    void shownList.count;
    void shownList.dead;
    void saved;
    // An artist left out of this crate or taken back (0.10, decision 0083): its rows again.
    void excludedArtists.version;
    void undos.n;
    void listsKey;
    void incomingChanged;
    void bandcampChanged;
    // A new playlist: nothing yet, not the list shown before (the owner, 2026-11-02: its header said the last one's
    // tracks, length and genres).
    if (want === NEW_PLAYLIST && shownFor !== want) {
      shownFor = want;
      rows = [];
      total = 0;
      recordsTotal = null;
      recordSizes = null;
      error = null;
      albumHead = null;
      filesState = null;
      artistHead = null;
      listGenres = null;
      listStyles = null;
    }
    if (!want || multi || builderOf(want) || want === NEW_PLAYLIST) return;
    const c = crateOf(want);
    const a = albumOf(want);
    const ar = artistOf(want);
    const lb = labelOf(want);
    // A crate's rows wait for the crates (read on opening, above): asked before, they were asked again with its
    // favourites setting, the list showing, then loading, then again (the owner, 2026-10-23).
    if (c && !crates.list && !crates.error) return;
    // As the toggle shows it (the server's saved setting until the crates are known).
    const shownFav = () => (c && crates.list ? favouritesOf(c) : undefined);
    const fav = shownFav();
    const alb = c && crates.list ? favouriteAlbumsOf(c) : undefined;
    const look = c ? untrack(() => crateLook) : {};
    const key = `${want}\n${fav}\n${alb}\n${c ? lookKey : ''}`;
    // The same subject asked again otherwise (a crate's heart or disc, its look): what shows stays until the answer is
    // in, the waiting sign in its place only after LOADER_AFTER_MS (decision 0095's first rule; the owner, 2026-11-02:
    // the list cleared to the large loader and came back, changing more than once).
    const again = untrack(() => key !== shownFor && rowsFor === want && rows !== null);
    if (again) untrack(() => (waitingFor = key));
    else if (key !== shownFor) {
      rows = null;
      error = null;
      albumHead = null;
      filesState = null;
      artistHead = null;
      listGenres = null;
      listStyles = null;
    }
    // A crate keeps the pages it has (at least the first) when it is asked for again. The ask before, if any, aborted (0181.10).
    const signal = rowsAsk.next();
    const asked = c
      ? crateRows(c, 0, look.records ? Math.max(RECORDS_PAGE, untrack(() => recordSizes?.length ?? 0)) : Math.max(PAGE, untrack(() => rows?.length ?? 0)), prefs.source || undefined, fav, alb, look, null, signal)
      : a
        ? (a.source === DEVICE ? Promise.resolve(deviceAlbumView(a.id)) : isServerSource(a.source) ? serverAlbumView(a.source, a.id) : albumView(a.source, a.id)).then((r) => {
            if (want === id && r.id !== a.id) albumMoved(a.source, a.id, r.id);
            if (want === id) filesState = r.files_state ?? null;
            if (want === id)
              albumHead = { title: r.title, artist: r.artist, year: r.year, format: r.format ?? null, kbps: r.bitrate_kbps ?? null, added: r.added, played: r.played, plays: r.plays, released: r.released, label: r.label, about: r.about, credits: r.credits, tags: r.tags, links: r.links, listeners: r.listeners, bandcamp_credit: r.bandcamp_credit, words: r.words, labels: r.labels, artists: r.artists, bandcamp: r.bandcamp, looking: r.looking, no_list: r.no_list, reading: r.reading, not_had: r.not_had };
            // A record not had whose list is being read (C54, F1): asked again a little later, until the server has read it (only a
            // record not had's list is read so).
            if (want === id) lookAgain(want, !!r.looking);
            // Its rows once shown stay while the server reads again (F6): never the loader again for it.
            const kept = keptRows(r.rows, rowsFor === want ? rows : null, { not_had: !!r.looking, looking: r.looking });
            return { ...r, rows: kept, total: kept.length };
          })
        : lb
          ? // A label's page (W11): its records are its own lists (lib/LabelBody, the one cache's entity), no tracks.
            labelTracks()
        : ar
          ? (ar.source === DEVICE ? Promise.resolve(deviceArtistView(ar.name)) : isServerSource(ar.source) ? serverArtistView(ar.source, ar.name) : artistView(ar.source, ar.name)).then((r) => {
              if (want === id) {
                artistHead = { albums: r.albums, appears_on: r.appears_on, favorite: r.favorite, mbid: r.mbid, id: r.id, name: r.name, namesakes: r.namesakes };
                // Their heart as read, for every heart of them (LVA.2).
                keepArtistHeart(ar.source, r.id, r.favorite);
              }
              // Opened by name, the server says who that is (W10): the page moves to their id once its rows are in.
              return { ...r, total: r.rows.length, genres: null, movedTo: movedTo(ar.source, ar.name, r) };
            })
          : serverPlaylistOf(want)
            ? serverPlaylistView(serverPlaylistOf(want)!.source, serverPlaylistOf(want)!.id).then((r) => {
                if (want === id) {
                  serverListName = r.title;
                  covers = r.cover ? [r.cover] : [];
                }
                return { ...r, genres: null };
              })
          : playlistRows(want, prefs.source || undefined, signal).then((r) => {
              const shown = withWaiting(want, r.rows);
              return { ...r, rows: shown, total: shown.length, genres: null };
            });
    asked.then(
      (r) => {
        if (want !== id || shownFav() !== fav) return;
        if (waitingFor === key) waitingFor = null;
        // The same rows again (the crates read anew after a setting was saved): nothing that shows changes.
        const same = shownFor === key && rows !== null && rows.length === r.rows.length && rows.every((x, i) => x.entry === r.rows[i].entry && x.id === r.rows[i].id);
        shownFor = key;
        error = null;
        if (!same) rows = r.rows;
        // The switch they were drawn with (LC11): an edit of them names it.
        rowsWithout = (r as { without?: string[] }).without ?? [];
        // Why nothing came (decision 0095): a crate's page says each cause that kept anything out.
        const said = r as { reasons?: ListReason[]; all_back?: number };
        reasons = c ? (said.reasons ?? []) : [];
        allBack = c ? (said.all_back ?? 0) : 0;
        rowsFor = want;
        source = r.source;
        total = r.total;
        recordsTotal = (r as { records?: number }).records ?? null;
        recordSizes = (r as { record_sizes?: number[] }).record_sizes ?? null;
        listGenres = r.genres;
        listStyles = (r as { styles?: string[] }).styles ?? null;
        if (r.source !== DEVICE && !isServerSource(r.source) && r.source !== BANDCAMP) loadFavorites(r.source, r.rows.flatMap((x) => (x.id ? [x.id] : [])));
        // An artist opened by name, by their id from now on (W10): the rows shown are theirs, so the page asked again stays as it is.
        const to = (r as { movedTo?: string | null }).movedTo;
        if (ar && to) {
          const now = artistSubject(ar.source, to, ar.tracks);
          shownFor = `${now}\n${fav}\n${alb}\n`;
          rowsFor = now;
          artistMoved(ar.source, ar.name, to);
        }
      },
      (e) => {
        // Aborted by a newer ask: it shows nothing, and is no error.
        if (wasAborted(e) || want !== id) return;
        if (waitingFor === key) waitingFor = null;
        error = errorWords(e, "It couldn't be read.");
        rowsFor = want;
      },
    );
  });
  /** What kept a crate's tracks out, and how many would come with every cause lifted (decision 0095). */
  let reasons = $state.raw<ListReason[]>([]);
  let allBack = $state(0);
  let heartEl = $state<HTMLElement>();
  let discEl = $state<HTMLElement>();
  /** The excluded everywhere, opened from its cause's chip (the owner, 2026-11-02: too much for one ✕). */
  let excludedOpen = $state(false);
  /** Nothing, caused here: each cause a chip, the popover's tip on the one control that alone brings tracks back, or on
   *  the Filter button where it takes more than one (decision 0095; the owner, 2026-11-02: a crate empty by its
   *  heart or disc, "the user does not necessarily understand what's going on"). */
  // What keeps every track out, asked when the panel shows none (the server's `blocked`): the true cause, not every cause that
  // is on (the owner, 2026-11-02: "I want the real true attribution"; lib/attribution). The search is one of them.
  let blocked = $state.raw<{ for: string; of: ListBlocked } | null>(null);
  $effect(() => {
    const c = crate;
    const empty = !!c && !crateEditing && !!rows && !!shown && shown.length === 0;
    if (!empty || !c) return void (blocked = null);
    const q = searchLines();
    const fav = favouritesOf(c);
    const alb = favouriteAlbumsOf(c);
    const look = crateLook;
    const asked = JSON.stringify([c, q, fav, alb, look]);
    if (untrack(() => blocked?.for) === asked) return;
    let gone = false;
    crateRows(c, 0, 1, prefs.source || undefined, fav, alb, look, { q }).then(
      (r) => !gone && (blocked = r.blocked ? { for: asked, of: r.blocked } : null),
      () => !gone && (blocked = null),
    );
    return () => (gone = true);
  });
  const nothing = $derived.by(() => {
    const b = blocked?.of;
    const c = crate;
    if (!b || !c) return null;
    const found = answers(b.groups);
    const first = pointAt(found, lastOf(b.causes));
    if (!first) return null;
    const chipOf = (i: number): NothingChip => {
      const r = b.causes[i];
      if (r.kind === 'favourites') return { label: r.label, onclear: () => setFavourites(c, () => 'all') };
      if (r.kind === 'favourite_albums') return { label: r.label, onclear: () => setFavouriteAlbums(c, () => 'all') };
      return causeChip('crate', r, () => (excludedOpen = true));
    };
    const said = (a: Answer) => `${plural(a.frees, 'track')} without`;
    const funnel = () => (handed ? document.querySelector<HTMLElement>('.page-row .funnel:not(.globe)') : pillsEl?.querySelector<HTMLElement>('.funnel:not(.globe)')) ?? null;
    // Its tip on the one control that holds the cause; a combination's on the Filter button.
    const controlOf = (i: number) => {
      const k = b.causes[i].kind;
      return k === 'favourites' ? heartEl : k === 'favourite_albums' ? discEl : k === 'search' ? document.querySelector<HTMLElement>('.page-row .lens') : null;
    };
    // Only a control that shows (the action row is set aside while the panel's own search narrows it): else the next.
    const seen = (e: HTMLElement | null | undefined) => (e && e.isConnected && e.getClientRects().length > 0 && e.getBoundingClientRect().width > 0 ? e : null);
    // The one control that holds the cause, or the Filter button for several; neither in sight: in the list, no tip
    // (never on another control).
    const anchor = first.causes.length === 1 ? seen(controlOf(first.causes[0]) ?? funnel()) : seen(funnel());
    const chips = first.causes.map(chipOf);
    return {
      anchor,
      said: said(first),
      chips,
      clearAll: () => chips.forEach((x) => x.onclear?.()),
      more: found.filter((a) => a !== first).slice(0, 2).map((a) => ({ said: `or ${said(a)}`, chips: a.causes.map(chipOf) })),
    };
  });
  /** The rows asked again for the same subject (its key), shown as they were meanwhile. */
  let waitingFor = $state<string | null>(null);
  const waitSign = keepWhile(() => null, () => waitingFor !== null, () => waitingFor);
  /** The item the rows (or their error) are of. */
  let rowsFor = $state('');
  // One commit (lib/holdPlace; the owner, 2026-10-26, "All together"): the panel keeps what it showed until this item's
  // picture, header and rows are in; Similar and what else is asked for later may follow.
  holdUntil(
    () => id,
    () =>
      !id ||
      multi ||
      crateEditing ||
      creating ||
      (rowsFor === id && (error !== null || (!heroPending && (!album || albumHead !== null) && (!artist || artistHead !== null) && (!label || labelKnown)))),
  );

  // The covers: the playlist's first albums, four as a mosaic (decision 0021).
  let covers = $state<string[]>([]);
  /** The covers asked for have come (or are not asked for): until then the hero holds its place (below). */
  let coversKnown = $state(false);
  $effect(() => {
    const want = id;
    covers = [];
    coversKnown = true;
    // An artist's comes with their albums (above).
    // An artist's and a label's come with their page (above).
    if (!want || crateOf(want) || builderOf(want) || want === NEW_PLAYLIST || artistOf(want) || labelOf(want) || serverPlaylistOf(want)) return;
    const a = albumOf(want);
    if (a) {
      covers = [albumCoverUrl(a.source, a.id)];
      return;
    }
    coversKnown = false;
    if (multi) {
      // Several: the first cover of each of the first four, as a mosaic.
      const first = ids.slice(0, 4);
      Promise.all(first.map((x) => playlistCovers(x).catch(() => []))).then((lists) => {
        if (want !== id) return;
        const urls = lists.flatMap((l) => (l[0] ? [albumCoverUrl(l[0].source, l[0].album_id)] : []));
        covers = urls.length >= 4 ? urls.slice(0, 4) : urls.slice(0, 1);
        coversKnown = true;
      });
      return;
    }
    playlistCovers(want).then(
      (list) => {
        if (want !== id) return;
        const urls = list.map((c) => albumCoverUrl(c.source, c.album_id));
        covers = urls.length >= 4 ? urls.slice(0, 4) : urls.slice(0, 1);
        coversKnown = true;
      },
      () => want === id && (coversKnown = true),
    );
  });
  // A label's picture is its one picture (LBL.1, LVA.4), the server's: after the covers' own reset above, and again as it changes.
  $effect(() => {
    if (label && labelEntity) covers = labelCovers(labelEntity);
  });

  // An artist's photo, where the server's artist store has one (TheAudioDB's): the header shows it rather than an album
  // cover (the owner, 2026-10-23); a picture chosen on this device still comes first.
  let artistPhoto = $state<string | null>(null);
  /** Whether they have one is known: until then neither the photo nor an album's cover shows (no cover that the photo
   *  then replaces). */
  let artistPhotoKnown = $state(true);
  $effect(() => {
    const ar = artist;
    artistPhoto = null;
    artistPhotoKnown = true;
    if (!ar || ar.tracks) return;
    // By their id, their picture is their one entry's (artistShown, LVA.2).
    if (ar.source !== 'cratarr' || isArtistId(ar.name)) return;
    artistPhotoKnown = false;
    let gone = false;
    getArtistAbout(ar.name).then(
      (a) => {
        if (gone) return;
        artistPhoto = pictureOf(a.id === null ? null : a.picture);
        artistPhotoKnown = true;
      },
      () => !gone && (artistPhotoKnown = true),
    );
    return () => (gone = true);
  });

  // The cover's place: a crate's picture (its own, else its albums' covers; in edit mode as Save will leave it).
  const heroArt = $derived.by(() => {
    if (crateEditing) {
      if (crateImage && crateImage !== 'remove') return [crateImage.url];
      return builder?.id ? crateArt(builder.id, crateImage !== 'remove') : [];
    }
    if (artist) {
      const own = localCovers[coverKey(artist.source, artistPictureId(artistName))];
      const photo = artistById ? artistShown.picture : artistPhoto;
      // Their one picture, else the artist's stand-in: never a record's cover (PIC.2, DEL.2).
      return own ? [own] : photo ? [photo] : [];
    }
    if (crate && seeded(crate)) return rowCovers;
    return crate ? crateArt(crate) : covers;
  });
  /** A Sounds like or genre crate's covers: its first rows' first four albums, as a mosaic (it has no picture of its
   *  own, and showed Cratarr's mark). */
  const rowCovers = $derived.by(() => {
    const seen = new Set<string>();
    const out: string[] = [];
    for (const r of rows ?? []) {
      if (!r.id || r.missing) continue;
      const key = r.album_id ?? `${r.album ?? ''}
${r.album_artist ?? r.artist ?? ''}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(coverUrl({ source, id: r.id, album_id: r.album_id }));
      if (out.length === 4) break;
    }
    return out.length >= 4 ? out : out.slice(0, 1);
  });
  /** A crate's albums to flip through in its header (lib/CoverFlow; the owner, 2026-10-23): its rows' albums as loaded,
   *  each once. A playlist's too where its header is too wide for its cover (the owner, 2026-10-26: the same rule as an
   *  album's single cover, less than 90% of it shown). */
  const flowCovers = $derived.by(() => {
    if (crateEditing || !(crate || (kind === 'playlist' && heroWide))) return [];
    // One cover an album (the owner, 2026-10-23: duplicates consolidated): by its name and album artist in any case (the
    // same album in Music and in Incoming, or without its id), and no cover twice.
    const seen = new Set<string>();
    const out: { url: string; key: string; album: { id: string; title: string; artist: string | null } | null }[] = [];
    for (const r of rows ?? []) {
      if (!r.id || r.missing) continue;
      const named = r.album ? `${r.album}\n${r.album_artist ?? r.artist ?? ''}`.toLowerCase() : null;
      const url = coverUrl({ source, id: r.id, album_id: r.album_id });
      const keys = [named, r.album_id, url].filter((k): k is string => !!k);
      if (keys.some((k) => seen.has(k))) continue;
      for (const k of keys) seen.add(k);
      // Its album, for the long-press's menu (the owner, 2026-10-24).
      out.push({ url, key: recordKey(r), album: r.album_id ? { id: r.album_id, title: r.album ?? '', artist: r.album_artist ?? r.artist ?? null } : null });
      if (out.length === 60) break;
    }
    return out;
  });
  // Each fetched ahead: an album without art answers 404 and is left out (the owner, 2026-10-23: no empty covers here).
  $effect(() => {
    for (const { url } of flowCovers) {
      if (coverBroken(url)) continue;
      const probe = new Image();
      probe.onerror = () => coverBroke(url);
      probe.src = url;
    }
  });
  const flowItems = $derived(flowCovers.filter((c) => !coverBroken(c.url)));
  const flowShown = $derived(flowItems.map((c) => c.url));
  /** A flow cover's album, its menu open (a long-press or a right-click on it). */
  let flowMenu = $state<{ id: string; title: string; artist: string | null } | null>(null);
  const flowing = $derived(flowShown.length >= 3);
  // A crate's flow opening: Shuffle's next (Settings › Appearance).
  $effect(() => {
    const of = id;
    if (flowing && of) untrack(() => flowOpened(of));
  });
  // One cover in a header too wide for it (the owner, 2026-10-26): the square fills the width up to 60% of the window's
  // height, so a wide panel shows only a band of it. Where less than 90% of it would show, the flow's canvas instead,
  // the cover whole in the middle (lib/CoverFlow, one cover alone).
  let heroW = $state(0);
  let heroH = $state(0);
  const heroWide = $derived(heroW > 0 && heroH / heroW < 0.9);
  /** The hero's art is not known yet (the owner, 2026-10-23: nothing shown that something else then replaces): it keeps
   *  its full size, empty; a crate's on the coverflow's canvas, which most become. */
  const heroPending = $derived.by(() => {
    if (crateEditing) return false;
    if (artist) return !artistPhotoKnown || !artistEntityKnown || rows === null;
    if (crate) return rows === null || (!seeded(crate) && !crates.list);
    return !coversKnown;
  });
  // As drawn: covers that fail to load leave a mosaic (lib/Cover).
  const coversShown = $derived(mosaicOf(covers));
  const heroShown = $derived(mosaicOf(heroArt));
  /** One cover, too wide for it: the flow's canvas instead (above). Not while a crate is edited (its tools sit there). */
  const oneWide = $derived(!heroPending && !flowing && !crateEditing && heroShown.length === 1 && heroWide);
  /** Edit mode: there is a picture of its own to remove (as saved, or picked). */
  const ownImage = $derived(crateImage ? crateImage !== 'remove' : !!crates.list?.find((c) => c.id === builder?.id)?.image);

  /** Offline, a track that cannot play: not on this device (the owner, 2026-10-26: dimmed; lib/away). */
  const awayDim = (r: PlaylistRow, src: string) => rowsAway(src, [r.id]);
  const length = $derived(rows ? rows.reduce((a, r) => a + (r.duration_secs ?? 0), 0) : 0);
  const playable = $derived(rows ? rows.filter((r) => r.id && !r.missing) : []);

  // Symfonium's header over the tracks: their order (the subject's own, or by a field, either way round), how many, and
  // select mode. The list shows and plays in that order; an album's rows keep their track numbers. Every list of tracks
  // offers all its rows know, remembered per kind of list (decision 0060); an artist's All tracks start most played
  // first and are not remembered.
  const kind = $derived<PanelKind>(album ? 'album' : crate || crateEditing || creating ? 'crate' : artist ? 'artist' : 'playlist');
  const topTracks = $derived(!!artist?.tracks);
  let topSort = $state<ListSort>({ key: 'plays', down: true });
  // A crate with a Sounds like on: its Best match is Most alike (lib/crateRecords ranksAlike), read from its conditions; a draft's
  // as they stand. The effect reads a local, never the state it writes: reading it asked the crate again for ever (H2).
  let crateAlike = $state(false);
  $effect(() => {
    const c = crate;
    const sure = ranksAlike(c);
    crateAlike = sure;
    if (!c || sure) return;
    let gone = false;
    getCrate(c).then(
      (d) => !gone && (crateAlike = ranksAlike(c, d.conditions)),
      () => {},
    );
    return () => (gone = true);
  });
  const sortFields = $derived(trackOrders(kind, crate, !offServer, crateEditing ? ranksAlike(null, crateDraft?.conditions) : crateAlike));
  const sort = $derived.by(() => {
    const s = topTracks ? topSort : prefs.panelSorts[kind];
    // Where none was chosen, or this crate has not the one chosen: its own order; a crate's Best match ("Every crate").
    return s && sortFields.some((f) => f.value === s.key) ? s : { key: sortFields[0].value, down: false };
  });
  const sortKey = $derived(sort.key as TrackOrderKey);
  const sortDown = $derived(sort.down);
  function setSort(key: string, down: boolean) {
    if (topTracks) topSort = { key, down };
    else prefs.panelSorts[kind] = { key, down };
  }
  let sortOpen = $state(false);
  // Columns where the list has room (decision 0042): as many as its own width allows, in the owner's order; not on an
  // album's numbered tracks.
  let listWidth = $state(0);
  const cols = $derived(album ? [] : fit('tracks', listWidth, (id) => sortFields.some((f) => f.value === id)));
  const shows = (id: string) => cols.some((c) => c.id === id);
  /** A track's value in a column. */
  function cellText(id: string, r: PlaylistRow): string {
    if (id === 'album') return r.album ?? '';
    if (id === 'albumArtist') return r.album_artist ?? '';
    if (id === 'tempo') return r.bpm ? String(Math.round(r.bpm)) : '';
    if (id === 'plays') return r.play_count ? r.play_count.toLocaleString() : '';
    if (id === 'year') return r.year ? String(r.year) : '';
    if (id === 'lastPlayed') return r.last_played ? addedOn(r.last_played) : '';
    if (id === 'added') return r.added ? addedOn(r.added) : '';
    return '';
  }
  const cellsOf = (r: PlaylistRow): Cell[] | undefined =>
    cols.length ? cols.map((c) => ({ ...c, text: cellText(c.id, r) })) : undefined;
  /** The list's head: its column names, Title and Length among them, a tap orders by one, a second turns it round,
   *  as every table's head (lib/columnHead). */
  const trackNow = $derived<Order<TrackOrderKey>>({ key: sortKey, down: sortDown });
  const setTrackOrder = (o: Order<TrackOrderKey>) => setSort(o.key, o.down);
  const headCells = $derived<Cell[]>(headCellsOf(cols, (id) => columnOrder<TrackOrderKey>('tracks', id), trackNow, sortFields, setTrackOrder));
  const trackHeads = $derived({ title: headSort<TrackOrderKey>('title', trackNow, sortFields, setTrackOrder), count: headSort<TrackOrderKey>('length', trackNow, sortFields, setTrackOrder) });
  // The same order in the pill's View (lib/ViewSheet).
  const listOrder = $derived({
    fields: sortFields,
    value: sortKey,
    down: sortDown,
    set: setSort,
    columns: { kind: 'tracks' as const, shown: cols.map((c) => c.id), offered: sortFields.map((f) => f.value) },
    view: crate && !crateEditing ? { value: crateViewOf(crate, prefs.crateViews), set: (v: 'records' | 'tracks') => setCrateView(crate, v) } : undefined,
  });
  // The list's filter, remembered per kind of list (decisions 0060 and 0061): its switches (Favourites only, Unplayed
  // only, Hide missing tracks) and its conditions (any of what the server knows of a track: genre, mood, tempo, …),
  // both the server's, which says which rows pass (the owner, 2026-10-29: one filter, one engine). A crate's rows come
  // filtered and ordered by the server, as they are paged, from the libraries switched on.
  // A playlist's (the owner, 2026-10-24: an album is too short and alike to filter, an artist's lists are theirs; a
  // filter left on there from before goes by nothing), and a crate's that cannot be edited (the owner, 2026-11-02:
  // Home's, a Sounds like's; one's own crate is a filter already, its conditions edited in it). A crate's conditions go
  // to the server with its rows (CrateLook.filter), 300 ms after the last change.
  const fixedCrate = $derived(!!crate && !crateEditing && !creating && !ownCrate);
  /** Music Cratarr holds, which its filter and profile can answer: not the device's own, a server's of its own, a Bandcamp preview. */
  const heldHere = (source: string) => source !== DEVICE && !isServerSource(source) && source !== BANDCAMP;
  // A label's panel has a funnel per list, at each list's heading (lib/LabelBody), none for the panel as a whole.
  const filterable = $derived((kind === 'playlist' && !label) || fixedCrate);
  let crateFilter = $state<Condition[] | undefined>(undefined);
  $effect(() => {
    const now = fixedCrate ? $state.snapshot(conditionsFor('crate')) : undefined;
    if (JSON.stringify(now) === JSON.stringify(untrack(() => crateFilter))) return;
    const t = setTimeout(() => (crateFilter = now), 300);
    return () => clearTimeout(t);
  });
  // A Home shelf's crate shows what Home showed, of every library, whatever is switched off (the owner, 2026-10-24).
  // A crate as records or as tracks (lib/crateRecords), and its records' order.
  const recordsView = $derived(!!crate && !crateEditing && crateViewOf(crate, prefs.crateViews) === 'records');
  const recordFields = $derived(recordOrders(crate, crateAlike));
  const recordSort = $derived(recordOrderOf(crate, prefs.crateRecordSort));
  // As records: its tracks in Best match or its own order, the records ordered from them (lib/crateRecords).
  const crateLook = $derived<CrateLook>({
    without: withoutFor(crate),
    filter: crateFilter,
    ...(recordsView ? { order: tracksForRecords(recordSort.key), records: recordsAsked(recordSort.key), down: recordSort.down } : { order: sortKey, down: sortDown }),
  });
  const lookKey = $derived(JSON.stringify(crateLook));
  /** The list this panel's Filter works on (lib/panelFilterList: the one rule), or none. */
  const filterOn = $derived(
    panelFilterList({
      crate: fixedCrate && crate ? { id: crate, favourites: favouritesOf(crate), favourite_albums: favouriteAlbumsOf(crate) } : null,
      album: !!album,
      artist: artist && artistName ? { source: artist.source, name: artistName } : null,
      playlist: kind === 'playlist' && p ? { id: p.id } : null,
      multi,
      source: prefs.source || undefined,
    }),
  );
  const pass = passing(() => kind, () => filterOn);
  const keeps = (r: PlaylistRow) => !pass.keys || pass.keys.has(r.entry);
  const ordered = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true });
  // Best match on a list the page orders itself (a playlist's, a record's, an artist's; decision 0094 #3): the
  // account's fit for each of its tracks, asked of the server (POST /api/me/taste/fits); a track whose fit is not known
  // after the rest, either way round. Until they are in, the list waits (the one loading rule).
  const fitsKey = $derived(!crate && sortKey === 'bestMatch' && rows ? rows.flatMap((r) => (r.id && !r.missing ? [r.id] : [])).join(',') : null);
  let fits = $state.raw<{ for: string; of: Record<string, number> } | null>(null);
  $effect(() => {
    const key = fitsKey;
    if (key === null || untrack(() => fits?.for) === key) return;
    let gone = false;
    tasteFits(key ? key.split(',') : []).then(
      (f) => !gone && (fits = { for: key, of: f }),
      () => !gone && (fits = { for: key, of: {} }),
    );
    return () => (gone = true);
  });
  /** The rows as the list shows them, each with its place in the subject (`i`). */
  const shown = $derived.by(() => {
    // What a filter goes by not in yet: loading, not the rows unfiltered or none (the owner, 2026-10-23).
    if (!rows || (pass.pending && !pass.keys)) return null;
    if (fitsKey !== null && fits?.for !== fitsKey) return null;
    // The page's search narrows what its panel shows too (the owner, 2026-10-25: the page finds, the panel shows the
    // item narrowed to the same words): a track whose title, artist or album holds every word.
    const list = rows.map((r, i) => ({ r, i })).filter((x) => keeps(x.r) && matchesSearch(x.r.name ?? x.r.file, x.r.artist, x.r.album));
    const text = (r: PlaylistRow) =>
      sortKey === 'title' ? (r.name ?? r.file) : sortKey === 'artist' ? (r.artist ?? '') : sortKey === 'albumArtist' ? (r.album_artist ?? '') : (r.album ?? '');
    // A number to order by; none (a value the file or the plays do not have) comes first, in the playlist's order.
    const num = (r: PlaylistRow): number | null =>
      sortKey === 'length' ? (r.duration_secs ?? null)
      : sortKey === 'tempo' ? (r.bpm ?? null)
      : sortKey === 'year' ? (r.year ?? null)
      : sortKey === 'track' ? (r.track == null ? null : (r.disc ?? 1) * 10_000 + r.track)
      : sortKey === 'plays' ? (r.play_count ?? 0)
      : sortKey === 'lastPlayed' ? (r.last_played ?? null)
      : (r.added ?? null);
    const byNumber = (x: number | null, y: number | null) => (x === y ? 0 : x === null ? -1 : y === null ? 1 : x - y);
    // Turned round, equals keep the subject's order (an artist's most played: as their All tracks show them).
    const way = sortDown ? -1 : 1;
    if (crate) {
      // As the server ordered them.
    } else if (sortKey === 'own') {
      if (sortDown) list.reverse();
    } else if (sortKey === 'bestMatch') {
      const f = fits?.of ?? {};
      const fit = (r: PlaylistRow) => (r.id ? f[r.id] : undefined);
      list.sort((a, b) => {
        const [x, y] = [fit(a.r), fit(b.r)];
        return x === undefined || y === undefined ? (x === undefined ? 1 : 0) - (y === undefined ? 1 : 0) : way * (y - x);
      });
    } else if (['length', 'tempo', 'year', 'track', 'plays', 'lastPlayed', 'added'].includes(sortKey)) list.sort((a, b) => way * byNumber(num(a.r), num(b.r)));
    else list.sort((a, b) => way * ordered(text(a.r), text(b.r)));
    return list;
  });
  const shownRows = $derived(shown ? shown.map((x) => x.r) : []);
  // Part of it hidden (a long-press on the lit magnifier or funnel, lib/pageView explainHidden): how many, and each cause
  // keeping one out, truly.
  explainHidden(async () => {
    if (!rows || !shown) return null;
    const words = pageView.query.trim() !== '';
    const searchOut = (r: PlaylistRow) => words && !matchesSearch(r.name ?? r.file, r.artist, r.album);
    const c = crate;
    if (c && !crateEditing) {
      const r = await crateRows(c, 0, 1, prefs.source || undefined, favouritesOf(c), favouriteAlbumsOf(c), crateLook, { q: searchLines() });
      const b = r.blocked;
      const hiddenN = (b?.groups ?? []).reduce((n, g) => n + g.keys.length, 0);
      if (!b || !hiddenN) return null;
      const used = [...new Set(b.groups.flatMap((g) => g.causes))].sort();
      const chipOf = (i: number): NothingChip => {
        const x = b.causes[i];
        if (x.kind === 'favourites') return { label: x.label, onclear: () => setFavourites(c, () => 'all') };
        if (x.kind === 'favourite_albums') return { label: x.label, onclear: () => setFavouriteAlbums(c, () => 'all') };
        return causeChip('crate', x, () => (excludedOpen = true));
      };
      return { said: `${hiddenN.toLocaleString()} of ${plural(hiddenN + r.total, 'track')} hidden by`, chips: used.map(chipOf) };
    }
    const b = filterOn && !crate ? await filterBlocked(kind, filterOn.list, filterOn.source).catch(() => null) : null;
    const causes = [...(b?.causes ?? []), ...(words ? [{ kind: 'search' as const, label: 'Search' }] : [])];
    const search = words ? causes.length - 1 : -1;
    const byKey = new Map<string, number[]>();
    for (const g of b?.groups ?? []) for (const k of g.keys) byKey.set(k, g.causes);
    const used = new Set<number>();
    let hiddenN = 0;
    for (const r of rows) {
      const out = [...(byKey.get(r.entry) ?? []), ...(search >= 0 && searchOut(r) ? [search] : [])];
      if (out.length) hiddenN++;
      for (const x of out) used.add(x);
    }
    if (!hiddenN) return null;
    return { said: `${hiddenN.toLocaleString()} of ${plural(rows.length, 'track')} hidden by`, chips: [...used].sort().map((i) => causeChip('playlist', causes[i], () => (excludedOpen = true))) };
  }, 'panel');
  // A record's or a playlist's words leaving none of what its filter keeps (decision 0095): said from the magnifier. A
  // crate's search is one of its causes (its explain), an artist's said by lib/ArtistBody.
  searchNone(() => !crate && !artist && !!rows && !!shown && !shown.length && { n: rows.filter((r) => keeps(r)).length, one: 'track' }, 'panel');
  /** A crate as records or as tracks, chosen in View or by a tap on the list's count (the owner, 2026-11-02). */
  const setCrateView = (c: string, v: 'records' | 'tracks') => (prefs.crateViews = { ...prefs.crateViews, [c]: v });
  // A crate as records or tracks (0.10; the owner, 2026-10-30: lib/crateRecords): its tracks grouped by album, in the
  // crate's order or an album order, each saying how much of its album the crate holds; a record opened shows its crate
  // tracks in a sheet (lib/RecordSheet). Playing the crate is as ever: its tracks in its order, whichever way it shows.
  // As the server grouped and ordered them (0.18.5): every page holds its records whole.
  const records = $derived(recordsView && shown ? (recordSizes ? recordsBySize(shown, recordSizes) : recordsOf(shown)) : []);
  // As a table (the owner, 2026-10-30: one table head): the Library's records' columns as far as a record has them,
  // where the list has room (a crate's row is wider in front: its cover's 60 px and the rows' sides), and its head.
  const recordCols = $derived(recordsView ? fit('albums', listWidth - 28, (id) => id in RECORD_COLUMNS) : []);
  const recordNow = $derived<Order<RecordOrder>>(recordSort);
  const setRecordOrder = (o: Order<RecordOrder>) => (prefs.crateRecordSort = o);
  const recordHeadCells = $derived<Cell[]>(headCellsOf(recordCols, (id) => RECORD_COLUMNS[id], recordNow, recordFields, setRecordOrder));
  const recordHeads = $derived({ title: headSort<RecordOrder>('title', recordNow, recordFields, setRecordOrder) });
  const recordCells = (rec: CrateRecord): Cell[] => recordCols.map((c) => ({ ...c, text: recordCell(rec, c.id, albumTotal(rec), clockText, addedOn) }));
  // An album's own count, from the Library's list (Cratarr's own albums: a row of another source has no album id).
  $effect(() => {
    if (recordsView && !library.view) untrack(() => readLibrary(false)).catch(() => {});
  });
  // As its rows say (album_tracks), else as the Library's list has the album.
  const albumTotal = (rec: { of: number | null; albumId: string | null }) =>
    rec.of ?? (rec.albumId ? (library.view?.sources.find((s) => s.id === source)?.albums.find((a) => a.id === rec.albumId)?.tracks ?? null) : null);
  /** A record opened: its crate tracks in a sheet over the list (lib/RecordSheet; the owner, 2026-11-02: it replaced
   *  the crate's list in place). */
  let recordOpen = $state<string | null>(null);
  // Of the records view, or of the flow in the header (a crate's, a wide playlist's) whichever way the list shows.
  const openRecord = $derived(recordOpen && shown ? ((recordsView ? records : recordsOf(shown)).find((r) => r.key === recordOpen) ?? null) : null);
  const recordShown = $derived(openRecord && shown ? shown.filter((x) => openRecord.at.includes(x.i)) : []);
  // Another list: no record open.
  $effect(() => {
    void panel.viewed;
    untrack(() => (recordOpen = null));
  });
  /** A record's menu: its crate tracks as a selection's (lib/SelectionMenu), with Go to album and out of this crate. */
  let recordMenu = $state.raw<CrateRecord | null>(null);
  const recordRows = (rec: CrateRecord) => rec.at.map((i) => rows![i]).filter(Boolean);
  /** In select mode a record ticks its crate tracks, or unticks them where all were. */
  function tickRecord(rec: CrateRecord) {
    if (!selecting) return;
    const t = new Set(selecting);
    const all = rec.at.every((i) => t.has(i));
    for (const i of rec.at) {
      if (all) t.delete(i);
      else t.add(i);
    }
    selecting = t;
  }
  const shownPlayable = $derived(shownRows.filter((r) => r.id && !r.missing));
  const sorted = $derived(sortKey !== 'own' || sortDown);
  /** What shows is not the subject as it is: ordered otherwise, or filtered; it plays as it shows. */
  const reshaped = $derived(sorted || (filterable && filtersOn(kind) > 0));
  // Works and movements (0.12, decision 0086; the owner, 2026-10-30): an album in its own order shows its movements under
  // their work's heading, where the server knows works; sorted or filtered, as before.
  const workLines = $derived(album && !reshaped && can('works') === true && shown ? groupByWork(shownRows) : null);
  // A record of more than one disc in its own order (0.19.1, the owner, 2026-12-08): a "Disc 2" heading where each disc starts and
  // each track's number from 1 on its disc (lib/discHeads, the record's places); one disc, sorted or filtered, as before. The
  // numbers from the whole record, the headings where a disc starts in what shows (a search may narrow it).
  const discs = $derived(album && !reshaped && rows ? discHeads(rows) : null);
  const discStarts = $derived(discs && shownRows.length ? (discHeads(shownRows)?.heads ?? null) : null);
  // A vinyl record's sides (0.19.1, SCENARIOS-SD; the owner, 2026-12-08): "Disc 1 · Side A" (or "Side A" on one disc) where a
  // side starts, from Discogs' list of the record (the About's read, AlbumDiscogs.list), where that list holds every row at its
  // place (lib/discHeads sideHeads); else the discs' headings as above.
  let albumList = $state<ListPlace[] | null>(null);
  $effect(() => {
    const a = album;
    albumList = null;
    if (!a) return;
    let gone = false;
    getAlbumDiscogs(a.source, a.id).then(
      (d) => !gone && (albumList = d?.list ?? null),
      () => {},
    );
    return () => (gone = true);
  });
  const sideStarts = $derived(album && !reshaped && albumList && shownRows.length ? sideHeads(shownRows, albumList) : null);
  /** Each heading where it goes in what shows: a side's where the list names sides, else a disc's. */
  const headings = $derived<Map<number, string> | null>(sideStarts ?? (discStarts ? new Map([...discStarts].map(([i, d]) => [i, `Disc ${d}`])) : null));
  /** With works' headings: which line a disc's or side's heading goes before (a work's heading, else its first row), once each. */
  const workDiscs = $derived.by(() => {
    if (!headings || !workLines) return null;
    const out = new Map<number, string>();
    const done = new Set<number>();
    workLines.forEach((l, j) => {
      const first = l.kind === 'work' ? l.at[0] : l.at;
      const d = headings.get(first);
      if (d !== undefined && !done.has(first)) {
        out.set(j, d);
        done.add(first);
      }
    });
    return out;
  });

  // Select mode (Symfonium's): a long-press on a track or the header's icon starts it, a tap ticks a track, and a bar
  // over the list acts on the ticked ones. A tick is a row (its place), so a track that is there twice is ticked once.
  let selecting = $state<Set<number> | null>(null);
  // In select mode a long-press asks what to tick among the tracks shown: all, none or the others (lib/SelectSheet).
  let selectSheet = $state(false);
  function selectWhich(which: 'all' | 'none' | 'others') {
    const all = (shown ?? []).map((x) => x.i);
    selecting = new Set(which === 'all' ? all : which === 'none' ? [] : all.filter((i) => !selecting?.has(i)));
  }
  function startSelect(i?: number) {
    navigator.vibrate?.(8);
    selecting = new Set(i === undefined ? [] : [i]);
  }
  function tick(i: number) {
    if (!selecting) return;
    const s = new Set(selecting);
    if (s.has(i)) s.delete(i);
    else s.add(i);
    selecting = s;
  }
  const ticked = $derived(selecting && shown ? shown.filter((x) => selecting!.has(x.i) && x.r.id && !x.r.missing).map((x) => x.r) : []);
  const tickedFav = $derived(ticked.length > 0 && ticked.every((r) => isFavorite(source, r.id!)));
  $effect(() => {
    // Another subject: nothing ticked; an artist's All tracks most played first again.
    void id;
    topSort = { key: 'plays', down: true };
    selecting = null;
  });
  async function actOnTicked(mode: 'play' | 'next' | 'last') {
    const tracks = tracksOf(ticked);
    if (!tracks.length) return;
    navigator.vibrate?.(8);
    try {
      if (mode === 'play') await playPlaylistFrom(title, source, tracks, 0);
      else await port().enqueue(tracks, mode, source);
      selecting = null;
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  /** The heart on the ticked tracks: all favourites, or none when all already are. Shown at once, back on a refusal.
   *  Many ask first (lib/many), the selection kept on Cancel. */
  function favouriteTicked() {
    const list = ticked;
    const on = !tickedFav;
    const [src, n] = [source, plural(list.length, 'track')];
    askIfMany(list.length, { title: on ? `Favourite ${n}?` : `Unfavourite ${n}?`, label: on ? `Favourite ${n}` : `Unfavourite ${n}`, icon: 'heart' }, async () => {
      navigator.vibrate?.(8);
      for (const r of list) setFavorite(src, r.id!, on);
      selecting = null;
      const failed = await fewAtATime(list, (r) => setTrackFavorite(src, r.id!, on));
      for (const r of failed) setFavorite(src, r.id!, !on);
      if (failed.length) toast.fail(null, "The favourites didn't all change");
    });
  }
  // An album's tracks carry its id: its cover, and the Incoming page's mark on what plays.
  // A row of a source of its own (a record not had's its Bandcamp page has, 0.19.9) plays through it (lib/rowTracks).
  const tracksOf = (list: PlaylistRow[], src = source): LocalTrack[] => rowTracks(list, src, album?.id ?? null);

  // Several playlists: each section's rows, asked for when it comes into view; a section folds.
  let sections = $state<Record<string, { rows: PlaylistRow[]; source: string; without: string[] } | { error: string }>>({});
  /** The tempos of what is viewed (decision 0041): the filter's spread. A selection counts its loaded sections. */
  const listTempos = $derived(
    multi ? Object.values(sections).flatMap((s) => ('rows' in s ? s.rows.map((r) => r.bpm) : [])) : (rows?.map((r) => r.bpm) ?? null),
  );
  $effect(() => {
    if (!multi) return;
    // A selection's stacked spread in the header (decision 0041).
    for (const pid of ids) untrack(() => loadSection(pid));
  });
  /** The list's profile (the owner, 2026-10-23: lib/ListProfile), worked out on the server over all its tracks, as
   *  the Filter sheet's list is; asked again after an edit. Not a selection's. Every list's, its own question: only the
   *  filter is a playlist's alone (2026-10-24), and the profile asked through the filter's list vanished from records,
   *  crates and artists with it (the owner, 2026-11-02: "Profile everywhere"); Settings › Display says how much shows. */
  const profileList = $derived.by((): { list: FilterList; source?: string } | null => {
    if (crate) return { list: { kind: 'crate', id: crate }, source: prefs.source || undefined };
    const ours = heldHere;
    if (album) return ours(album.source) ? { list: { kind: 'album', source: album.source, id: album.id } } : null;
    if (artist) return ours(artist.source) && artistName ? { list: { kind: 'artist', source: artist.source, name: artistName } } : null;
    return shownList.id ? { list: { kind: 'playlist', id: shownList.id }, source: prefs.source || undefined } : null;
  });
  let profile = $state<ListProfileData | null>(null);
  /** While the profile (or a Sounds like crate's curve) is on its way: the header holds its place rather than showing
   *  the tempo spread that would make way for it (the owner, 2026-10-23: no flash of what is not going to stay). */
  let profileComing = $state(false);
  /** The list the profile is of. */
  let profileOf = '';
  /** The profile's one ask in flight (SCENARIOS-0181.10): a new one aborts the one before, the page gone too. */
  const profileAsk = new OneAsk();
  $effect(() => () => profileAsk.stop());
  $effect(() => {
    const at = profileList;
    void saved;
    void undos.n;
    if (!at || multi || crateEditing || creating) {
      profile = null;
      profileComing = false;
      profileOf = '';
      return;
    }
    // An edit asks again with the old profile still shown; another list starts empty and waits. A Sounds like crate's
    // cut moved is the same list (its seed): the profile stays until the new one comes, not the empty place between.
    const seed = likeParts(at.list.kind === 'crate' ? at.list.id : null);
    const key = seed ? `like:${seed.item}` : JSON.stringify([at.list, at.source]);
    if (key !== profileOf) {
      profileOf = key;
      profile = null;
    }
    if (untrack(() => profile) === null) profileComing = true;
    let gone = false;
    // With the switch its list follows, whatever the list (SCENARIOS-DC1b LC8: an artist's profile counts what its list shows).
    filterList(at.list, [], at.source, hiddenLibraries(), undefined, false, profileAsk.next()).then(
      (f) => {
        if (gone) return;
        profile = f.profile ?? null;
        profileComing = false;
      },
      (e) => {
        // Aborted by a newer ask: no word of it. Otherwise no profile without it.
        if (wasAborted(e)) return;
        if (!gone) profileComing = false;
      },
    );
    return () => {
      gone = true;
    };
  });
  /** A Sounds like crate (`like:<item>@<count>`): its seed and how many, and its curve (lib/LikeCurve), read from its
   *  condition's seeds; moving the cut opens the crate of that many in its place. */
  const like = $derived(likeParts(crate));
  let curve = $state<LikeCurveData | null>(null);
  let curveComing = $state(false);
  /** Where the curve's handle is while dragged: the count and the profile follow it (the owner, 2026-10-23), from the
   *  profiles sent with the curve, so a drag asks nothing of the server; the tracks follow on release. */
  let preview = $state<number | null>(null);
  const previewProfile = $derived.by(() => {
    if (preview === null || !curve) return null;
    let best: LikeCurveData['profiles'][number] | null = null;
    for (const p of curve.profiles) if (p.count <= preview && (!best || p.count > best.count)) best = p;
    return best?.profile ?? null;
  });
  /** The profile shown: the preview's or the list's, while music profiles are on (Settings › Display › Content). */
  // Beside the similarity curve always, whatever Settings says of music profiles (the owner, 2026-10-25): what the
  // curve's cut takes in is read off it.
  // The list filter's window on the profile's bars (the owner, 2026-11-02): a playlist's, or a crate's that cannot be
  // edited, as its Filter sheet has it on.
  const profileWindows = $derived(filterable ? windowsOf(conditionsFor(kind)) : {});
  const shownProfile = $derived(prefs.profile || !!(like && curve?.alike.length) ? (previewProfile ?? profile) : null);
  /** The seed the curve is of: moving the cut (another crate of the same seed) keeps it shown until the new one comes. */
  let curveOf = '';
  $effect(() => {
    const c = crate;
    const seed = like?.item ?? '';
    if (seed !== curveOf) {
      curveOf = seed;
      curve = null;
    }
    curveComing = false;
    if (!c || !like) return;
    // Read untracked: its own answer must not ask again.
    if (!untrack(() => curve)) curveComing = true;
    let gone = false;
    getCrate(c)
      .then((d) => {
        nameLike(c, d.name);
        const v = d.conditions.find((x) => x.value.kind === 'like')?.value;
        return v && v.kind === 'like' ? likeCurve({ of: v.of, within: d.conditions, without: hiddenLibraries(), fresh: v.fresh, weights: v.weights, own: v.own ?? undefined, records: v.records }, prefs.source || undefined) : null;
      })
      .then(
        (k) => {
          if (gone) return;
          curve = k;
          curveComing = false;
        },
        () => {
          /* no curve without it */
          if (!gone) curveComing = false;
        },
      );
    return () => {
      gone = true;
    };
  });
  let folded = $state<Record<string, boolean>>({});
  // A playlist left out of the selection drops its section; the others keep theirs.
  const sectionsAsked = new Set<string>();
  $effect(() => {
    const keep = new Set(ids);
    untrack(() => {
      for (const k of Object.keys(sections)) if (!keep.has(k)) delete sections[k];
      for (const k of [...sectionsAsked]) if (!keep.has(k)) sectionsAsked.delete(k);
    });
  });
  function loadSection(sid: string) {
    if (sectionsAsked.has(sid)) return;
    sectionsAsked.add(sid);
    playlistRows(sid, prefs.source || undefined).then(
      (r) => {
        sections[sid] = { rows: r.rows, source: r.source, without: r.without ?? [] };
        loadFavorites(r.source, r.rows.flatMap((x) => (x.id ? [x.id] : [])));
      },
      (e) => (sections[sid] = { error: errorWords(e, "Its tracks couldn't be read.") }),
    );
  }
  /** Asks for a section's rows once it is near the screen. */
  function seen(el: HTMLElement, sid: string) {
    const o = new IntersectionObserver(([e]) => e.isIntersecting && loadSection(sid), { rootMargin: '400px' });
    o.observe(el);
    return { destroy: () => o.disconnect() };
  }

  // Related: what Insights knows of it; its genres go in the header, as Finamp's genre line.
  $effect(() => insights.load());
  const at = $derived(insights.indexOf(id));
  const point = $derived(at >= 0 ? insights.shown!.playlists[at] : null);

  $effect(() => void loadPlaylistFavorites());

  // Viewing it again scrolls it to the top: as it is viewed again, never as the list mounts (F25.3: a place brought back by back
  // stands).
  let scroller = $state<HTMLElement>();
  let againSeen = untrack(() => panel.again);
  $effect(() => {
    const again = panel.again;
    if (again === againSeen) return;
    againSeen = again;
    // Viewed again for one of its tracks: that track's place instead (below).
    if (untrack(() => panel.mark?.subject === id)) return;
    scroller?.scrollTo({ top: 0, behavior: 'smooth' });
  });
  // Opened for one of its tracks (lib/reveal; a track's Go to album, a track found by global search, the player's
  // album): the list scrolls to it, in the middle, and marks it as the page marks what the panel shows.
  // Found deep by its tracks (search's deep find, plans.md 0.19): every track the words match marked, the first in view, the
  // list whole.
  const marked = $derived(panel.mark?.subject === id ? (panel.mark.track ?? null) : null);
  const markedBy = $derived(panel.mark?.subject === id && panel.mark.words ? words(panel.mark.words) : null);
  const isMarked = (r: PlaylistRow) => !!r.id && (marked === r.id || (!!markedBy?.length && matches(markedBy, r.name ?? r.file, r.artist, r.album)));
  const listed = $derived(!!shown);
  $effect(() => {
    const m = panel.mark;
    if (!m || m.subject !== id || !listed) return;
    void m.n;
    const first = m.track ?? untrack(() => (shown ?? []).find((x) => isMarked(x.r))?.r.id ?? null);
    if (!first) return;
    const sc = scroller;
    return reveal(() => sc?.querySelector(`[data-track="${CSS.escape(first)}"]`), { block: 'center' });
  });

  let menuOpen = $state(false);
  /** The crate's menu (its header's ⋮, decision 0058). */
  let crateMenuOpen = $state(false);
  /** A badge's menu (decision 0058: a genre badge, a related playlist: what its tap opens, by its subject). */
  let badgeMenu = $state<string | null>(null);
  /** A word's long-pressed under a record's title: the record and that kind's words (its menu's Remove from this record). */
  let badgeFrom = $state<{ album: string; words: string[] } | null>(null);
  /** The ticked tracks' menu (the select bar's ⋮, lib/SelectionMenu): their rows, for its Remove from and Exclude from. */
  let tickedMenu = $state.raw<{ rows: PlaylistRow[]; tracks: LocalTrack[] } | null>(null);
  /** The menu opens at its entries, or at Delete's confirmation (the edit bar's trash). */
  let menuStart = $state<'menu' | 'delete'>('menu');
  /** `outs`: its list's Remove from (one's own playlist) or Exclude from (a crate: the track, its album). */
  /** `list`: the playlist it is opened in (its sheet's place, TK2); `line`: a line with no playable file, by its own id (TK8). */
  /** `startHere`: the list it is opened from, played from this track (its Play from here, SCENARIOS-HP HP12). */
  let trackMenu = $state<{ track: MenuTrack; start: 'menu' | 'lists' | 'versions'; outs?: { label: string; icon: IconName; run: () => void }[]; list?: string; line?: { playlist: string; entry: string }; startHere?: () => void } | null>(null);
  /** A playlist's (its id `pl-…`), not a crate's, an album's or an artist's list. */
  const isPlaylist = (list: string) => !crate && !album && !artist && list.startsWith('pl-');
  /** A row's sheet: its track's, from its list; a line with no playable file its line's (SCENARIOS-DC1b TK8: every row has one). */
  function rowMenu(r: PlaylistRow, src: string, out: (() => 'away') | null, name: string, listId: string, startHere?: () => void) {
    const ok = !!r.id && !r.missing;
    const list = isPlaylist(listId) ? listId : undefined;
    if (ok) return void (trackMenu = { track: asTrack(r, src), start: 'menu', outs: menuOuts(out, name), list, startHere });
    // Every playlist row carries its line's id (decision 0087; 0.17's keys moved to ids by UG3); a crate's rows have none and need none.
    if (list && r.entry_id) trackMenu = { track: { ...asTrack(r, src), id: r.id ?? '' }, start: 'menu', outs: menuOuts(out, name), list, line: { playlist: listId, entry: r.entry_id } };
  }
  /** A work's heading's menu (its movements here, in the album's order), and the work opened from it (0.12). */
  let workMenu = $state<{ mbid: string; title: string; ids: string[] } | null>(null);
  let workOpen = $state<{ mbid: string; title: string } | null>(null);
  const workIds = (list: PlaylistRow[]) => list.filter((x) => x.id && !x.missing).map((x) => x.id!);
  const asTrack = (r: PlaylistRow, src = source): MenuTrack => ({
    source: src,
    id: r.id!,
    name: r.name ?? r.file,
    artist: r.artist,
    album: r.album,
    album_id: album?.id ?? r.album_id ?? null,
    has_versions: r.has_versions,
    album_type: r.album_type ?? null,
    album_secondary: r.album_secondary ?? [],
  });

  // The action bar's playback actions, icons only as Symfonium's: a new queue (Play, Shuffle), or the whole of it next
  // or at the end of the queue; an album also Resume. A crate plays and shuffles; its favourites toggle sits at the
  // bar's end (decision 0024, amended): its icon and label say what the crate shows now.
  type BarAction = { key: string; icon: IconName; label: string; run: () => void; disabled: boolean };
  const canPlay = $derived(multi ? chosenCount > 0 : playable.length > 0);
  const barActions = $derived.by((): BarAction[] => {
    // A label: nothing of its own to play; its records play on their own pages.
    if (label) return [];
    // A record not had: its Bandcamp preview's play where it has one (OQ14), and Want or Requested (W9).
    if (notHad && headEntity)
      return playRow(headEntity).flatMap((a) => {
        const k = NOT_HAD_KEYS[a.name];
        return k ? [{ key: k, icon: a.icon as IconName, label: a.title, run: () => void notHadAct(k), disabled: k === 'want' && wanting }] : [];
      });
    const play = (key: PlayMode, icon: IconName, label: string): BarAction => ({ key, icon, label, run: () => act(key), disabled: !canPlay });
    const list = [play('play', 'play', 'Play')];
    // Resume only where there is somewhere to resume from (the owner, 2026-11-02), not a dead button.
    if (album && !offServer && resumeAt) list.push({ key: 'resume', icon: 'resume', label: 'Resume', run: resumeAlbum, disabled: false });
    list.push(play('shuffle', 'shuffle', 'Shuffle'));
    // Play next and Add to queue: an album's and an artist's, not a playlist's or a crate's (the owner, 2026-10-23).
    if (album || artist) list.push(play('next', 'playNext', 'Play next'), play('last', 'listAdd', 'Add to queue'));
    // An artist as the radio's input (decision 0036), as a crate is: their tracks, and like them from anywhere.
    if (artist && port().radio && source === 'cratarr') list.push({ key: 'radio', icon: 'radio', label: 'Start radio', run: artistRadio, disabled: !canPlay });
    // A crate as the radio's input (decision 0036): like it, from anywhere. Its Play as radio went (decision 0094, the
    // owner 2026-11-02): only this list, endlessly, is the radio sheet's Where.
    else if (crate && port().radio) list.push({ key: 'radio', icon: 'radio', label: 'Start radio', run: crateRadio, disabled: !canPlay });
    // A Bandcamp album no record holds (the owner, 2026-12-07): Want, or Requested, beside its plays, the one its sheet's Discover
    // group offers (lib/bandcampWant).
    const w = bandcampWanted.entry;
    if (w)
      list.push(
        w.asked
          ? { key: 'requested', icon: 'inbox', label: 'Requested', run: () => void (location.hash = hrefOf('requests')), disabled: false }
          : { key: 'want', icon: 'circlePlus', label: 'Want', run: () => void w.run(), disabled: !w.may },
      );
    return list;
  });
  /** A Bandcamp album's Want, read from the one source its sheet's is (lib/bandcampWant); nothing for any other page. */
  const bandcampWanted = bandcampWant(() =>
    album?.source === BANDCAMP && albumHead ? { page: previewPage(album.id), artist: albumHead.artist ?? null, album: albumHead.title } : null,
  );
  /** A record not had's header actions: the entity's names (its Play row, RV9), as the page runs them. */
  type NotHadAction = 'play' | 'shuffle' | 'next' | 'last' | 'want' | 'requested';
  const NOT_HAD_KEYS: Record<string, NotHadAction> = { play: 'play', shuffle: 'shuffle', play_next: 'next', add_to_queue: 'last', want: 'want', requested: 'requested' };
  let wanting = $state(false);
  async function notHadAct(k: NotHadAction) {
    if (k === 'requested') return void (location.hash = hrefOf('requests'));
    if (k === 'want') return wantNotHad();
    await playPreview(k);
  }
  /** Want for a record not had: by its record (C49b); its request's state then read with the record again. */
  async function wantNotHad() {
    const a = album;
    if (!a || !albumHead || wanting) return;
    wanting = true;
    try {
      const { request } = await wantAlbum(wantOf({ record: a.id, artist: albumHead.artist ?? '', album: albumHead.title }));
      sayNotFetching(request);
      saved++;
    } catch (e) {
      sayWantFailed(e);
    } finally {
      wanting = false;
    }
  }
  /** Its Bandcamp preview (OQ14, decision 0071): the server's preview of its page, played through the Bandcamp source; where it
   *  refuses ("None of its tracks can be heard on Bandcamp."), its words are the toast's (CN4). */
  async function playPreview(how: 'play' | 'shuffle' | 'next' | 'last') {
    const page = albumHead?.bandcamp;
    if (!page) return;
    navigator.vibrate?.(8);
    try {
      const p = await previewBandcamp(page);
      const list: LocalTrack[] = p.tracks.map((t) => ({ ...t, addable: false }));
      await port().playTracks(list, how, title, BANDCAMP);
      if (how === 'next' || how === 'last') toast.show({ text: how === 'next' ? 'Plays next.' : 'Added to the queue.', tone: 'done' });
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  // A genre shows all its tracks: no favourites toggles.
  // Not before the crates are known: it showed No favourites first.
  const favState = $derived(crate && !seeded(crate) && crates.list ? FAVOURITES[favouritesOf(crate)] : null);
  // Beside it, its favourite albums toggle (decision 0024, amended 2026-10-19).
  const albState = $derived(crate && !seeded(crate) ? FAVOURITE_ALBUMS[favouriteAlbumsOf(crate)] : null);
  // The row's end, one list for the row and the glass: the list's heart (not a crate's: its toggles are what it shows)
  // and its menu. Once the row has scrolled away the menu is on the right glass; the heart stays in the row, as a
  // crate's own Edit and toggles do (the owner, 2026-11-03: "the heart button, just like the edit button, should not be
  // adopted in the top right glass").
  type EndAction = { key: 'heart' | 'menu'; label: string; run: () => void; on?: boolean };
  const barEnds = $derived.by((): EndAction[] => {
    const menu = (label: string, open: () => void): EndAction => ({ key: 'menu', label, run: open });
    const heart = (on: boolean, run: () => void): EndAction => ({ key: 'heart', label: 'Favourite', run, on });
    if (crate) return [menu(`Menu of ${title}`, () => (crateMenuOpen = true))];
    // A label (LBL.2, LBL.6): its heart where its entity offers one, and its sheet.
    if (label) return labelEntity ? [...(labelHeart !== null ? [heart(labelHeart, toggleLabelFavorite)] : []), menu(`Menu of ${title}`, () => (labelMenuOpen = true))] : [];
    // A Bandcamp album (decision 0071): no heart, its own menu (lib/BandcampAlbumMenu).
    if (album?.source === BANDCAMP) return [menu(`Menu of ${title}`, () => (bandcampMenuOpen = true))];
    // A server's album in its mode (decision 0098): its heart, its star there; no Cratarr menu. Its playlist: a menu
    // of what that server does with one (Delete).
    if (album && isServerSource(album.source)) return [heart(albumFav, toggleAlbumFavorite)];
    // A record not had: no heart (nothing of it is the library's), its menu.
    if (notHad) return [menu(`Menu of ${title}`, () => (albumMenuOpen = true))];
    if (serverList) return [menu(`Menu of ${title}`, () => (serverListMenu = true))];
    // The device's own music (local mode, decision 0052), an artist from Discover: no heart, no Cratarr menu.
    if (offServer) return [];
    if (artist) return [...(artistFav !== undefined ? [heart(artistFav, toggleArtistFavorite)] : []), menu(`Menu of ${artistName}`, () => (artistMenuOpen = true))];
    if (album) return [heart(albumFav, toggleAlbumFavorite), menu(`Menu of ${title}`, () => (albumMenuOpen = true))];
    return [heart(allFav, () => setPlaylistFavorites([...ids], !allFav)), menu(`Menu of ${title}`, () => (menuOpen = true))];
  });
  const closeLabel = $derived(
    crate ? 'Close the crate' : album ? 'Close the album' : artist ? 'Close the artist' : label ? 'Close the label' : multi ? 'Close the playlists' : 'Close the playlist',
  );

  // Under the cover, as Symfonium's: the name large, then one line of what it is (an album: its length, year, format
  // and bitrate; a playlist or a crate: how many tracks, and the length), and the genres.
  const details = $derived.by(() => {
    if (creating) return '';
    if (crateEditing) return crateTotal === null ? '' : plural(crateTotal, 'track');
    if (crate && preview !== null) return plural(preview, 'track');
    if (crate) return rows ? plural(total, 'track') : '';
    if (multi) return playlistsKnown() ? plural(chosenCount, 'track') : '';
    if (!rows) return '';
    if (label) return labelEntity ? labelHeader(labelEntity) : '';
    if (artist) return artistLine(artist.tracks ? null : (artistHead?.albums ?? []).map((a) => a.type), rows.length, length ? clockText(length) : null);
    const h = album ? albumHead : null;
    // Each copy says its own where it has a line: here it would read as the record's, in the one wording (lib/copiesRule).
    const heard = albumVersions.length || !h || (!h.format && !h.kbps) ? [] : [quality({ format: h.format, bitrate_kbps: h.kbps })];
    const parts = album
      ? [length ? clockText(length) : null, h?.year, ...heard]
      : [plural(p?.count ?? rows.length, 'track'), length ? clockText(length) : null];
    return parts.filter((x) => x !== null && x !== undefined && x !== '').join(' • ');
  });
  // Not while a crate is changed: its genres are the editor's to choose.
  const shownArtists = $derived(!album && !artist && !multi ? ((previewProfile ?? profile)?.artists ?? []) : []);
  // A record of Cratarr's own: its words a row per kind (decision 0097, lib/wordRows) in place of the genres' line.
  const recordWords = $derived(album && albumHead?.words ? wordRows(albumHead.words) : null);
  const shownGenres = $derived(multi || crateEditing ? [] : plain ? (listGenres ?? []) : (point?.genres ?? []));
  const shownStyles = $derived(multi || crateEditing || !plain ? [] : (listStyles ?? []));
  /** The header's words, one block on every page (lib/WordRows; 0.18.5, the owner: "One block everywhere"): a record's own as
   *  its words say, else its list's genres and styles. */
  const headRows = $derived(recordWords ?? listRows({ genre: shownGenres, style: shownStyles }));

  // As Symfonium's album screen: two floating pills over the cover (back and ✕; the filter and where it plays), and the
  // action bar at the cover's foot. It scrolls away with the rest (the owner, 2026-11-02: it stuck, and beside the page
  // a bar's height below the panel's top); once it is under the glass, the glass's left part takes its Radio, then
  // Shuffle, then Play, as many as there is room for beside the right part ("the priority is radio shuffle play").
  let actbar = $state<HTMLElement>();
  let pillsEl = $state<HTMLElement>();
  let rowAway = $state(false);
  /** What the glass takes once the row is under it: the row's Radio, Shuffle, Play, Resume, Play next and Add to
   *  queue, on the left glass's extension beside Back and Home (the owner, 2026-11-03), as a page's title is. As many as
   *  there is room for, in this order of going (the owner, 2026-11-02: Play first, Radio last; Resume, Play next and Add
   *  to queue before them); all of them while the search is open, as the title (the owner, 2026-11-03; lib/glassRow). */
  const GAINED: Record<string, number> = { radio: 40, shuffle: 41, play: 42, resume: 43, next: 44, last: 45 };
  function onScroll() {
    const a = actbar;
    // The glass on top: this panel's own pills, or App's row it is handed to (lib/glass).
    const g = handed ? document.querySelector('.page-row .lead') : pillsEl?.querySelector('.navpill');
    if (!a || !g) return void (rowAway = false);
    rowAway = a.getBoundingClientRect().bottom <= g.getBoundingClientRect().bottom + 0.5;
  }
  $effect(() => {
    // Another subject shows from its cover.
    void id;
    rowAway = false;
  });
  /** The row's actions the glass takes, in the row's order (one action, two places; Radio the radio sheet's, decision
   *  0094); which of them show is the row's decision. */
  const gained = () => (!rowAway || editing || crateEditing ? [] : barActions.filter((a) => a.key in GAINED));
  // How it is left (ui-conventions, Panels; the owner, 2026-10-24): full screen (a phone; a window without room beside
  // the page), Back always, closing it where there is no view before this one, and Home beside it, as the navigation
  // under it is out of reach, then ✕ (the owner, 2026-12-14, #8: every level of it closed, the page under it as it was);
  // beside the page, ✕, and Back where there is a view before this one. Every mode and view of the panel the same, in
  // the same place.
  let { full = false }: { full?: boolean } = $props();
  /** The page under the panel (its address), whose search the panel carries while it covers it (a phone). */
  const pageUnder = pageHere();
  const canGoBack = $derived(panelDepth() > 1);

  // Resume (Symfonium's clock): where an album of Cratarr's own library was left, from the bookmarks apps keep
  // (decision 0030). Other sources' albums have none to offer.
  let resumeAt = $state<{ track: string; position: number } | null>(null);
  $effect(() => {
    const a = album;
    void undos.n;
    resumeAt = null;
    if (!a || !a.id.startsWith('al-')) return;
    albumResume(a.id).then(
      (r) => {
        if (album?.id === a.id && r.track) resumeAt = { track: r.track, position: r.position_secs ?? 0 };
      },
      () => {},
    );
  });
  // An album's menu (its ⋮ in the action bar).
  let albumMenuOpen = $state(false);
  let bandcampMenuOpen = $state(false);
  let artistMenuOpen = $state(false);
  /** A record's artist by hand (MATCH.11, MATCH.12): its chip's long-press. The page reads no right (CN13): the server refuses one
   *  who is no administrator in its words, until the record's entity offers the two as actions. */
  let creditSheet = $state<{ record: string; artist: string; credit: string } | null>(null);
  /** The label's sheet (LBL.2), from its own page. */
  let labelMenuOpen = $state(false);
  /** The viewer's heart on the label where its entity offers one (LBL.6), else none. */
  const labelHeart = $derived(labelEntity?.actions.some((a) => a.name === 'favourite') ? !!labelEntity.properties?.favorite : null);
  /** The label's heart, by its id; read again from the server either way (the live channel tells the account's other devices). */
  async function toggleLabelFavorite() {
    const id = label;
    if (!id || labelHeart === null) return;
    try {
      await favoriteLabel(id, !labelHeart);
    } catch (e) {
      toast.fail(e, "The favourite didn't change");
    } finally {
      labels.after(id);
    }
  }
  async function resumeAlbum() {
    const at = resumeAt;
    const i = at ? playable.findIndex((r) => r.id === at.track) : -1;
    if (!at || i < 0) return;
    navigator.vibrate?.(8);
    try {
      await playPlaylistFrom(title, source, tracksOf(playable), i, at.position);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }
  // A crate's next page, when the end of the list comes into view, and on while it still is after a page (lib/loader's
  // readAtFoot).
  let more = $state<HTMLElement>();
  // A page of it read: its foot's mark moves only then (lib/MarkLoader's `moving`).
  let loadingMore = $state(false);
  $effect(() => {
    const el = more;
    const c = crate;
    if (!el || !c) return;
    return readAtFoot(
      el,
      async () => {
        if (!rows) return false;
        // As records, paged by record (0.18.5).
        const asRecords = !!crateLook.records;
        const had = asRecords ? (recordSizes?.length ?? 0) : rows.length;
        if (had >= (asRecords ? (recordsTotal ?? 0) : total)) return false;
        // What the page was asked for: a page that comes back after the list changed (another order, read again) is not added.
        const asked = lookKey;
        try {
          const r = await crateRows(c, had, asRecords ? RECORDS_PAGE : PAGE, prefs.source || undefined, favouritesOf(c), favouriteAlbumsOf(c), crateLook);
          if (crate === c && rows && lookKey === asked && (asRecords ? (recordSizes?.length ?? 0) : rows.length) === had) {
            rows = [...rows, ...r.rows];
            if (asRecords) recordSizes = [...(recordSizes ?? []), ...(r.record_sizes ?? [])];
            loadFavorites(r.source, r.rows.flatMap((x) => (x.id ? [x.id] : [])));
          }
          return r.rows.length > 0;
        } catch (err) {
          toast.fail(err, 'More tracks could not be loaded');
          return false;
        }
      },
      { reading: (on) => (loadingMore = on) },
    );
  });

  /** A Play or a Shuffle under way: its button the ring until the music can be heard (the owner, 2026-10-26), then the
   *  player changes all at once. */
  let starting = $state<PlayMode | null>(null);
  async function act(mode: PlayMode) {
    if (starting) return;
    navigator.vibrate?.(8);
    const plays = mode === 'play' || mode === 'shuffle';
    if (plays) starting = mode;
    try {
      const heard = plays ? untilAudible() : null;
      if (plain || (sorted && !multi)) await actOnRows(mode);
      else await startPlaylists([...ids], mode);
      if (mode === 'next' || mode === 'last') toast.show({ text: mode === 'next' ? 'Plays next.' : 'Added to the queue.', tone: 'done' });
      await heard;
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    } finally {
      starting = null;
    }
  }

  // The artist the page shows, by their id where the server said it (G6): their play, radio and picks are theirs, never a
  // namesake's.
  const byId = (): { id?: string } => (artistHead?.id ? { id: artistHead.id } : {});

  function artistRadio() {
    navigator.vibrate?.(8);
    const a = artist;
    const shown = playable.map((r) => r.id!);
    openRadio({
      name: title,
      kind: 'artist',
      within: a ? { kind: 'artist', source: a.source, name: artistName, ...byId() } : null,
      // The seed: 300 of all their tracks, the server's fair draw (decision 0059), not the rows shown.
      seed: async () => (a ? (await pickOf({ kind: 'artist', source: a.source, name: artistName, ...byId() }, 'shuffle', 'cratarr')).tracks.slice(0, 300).map((t) => t.id) : shown),
    });
  }

  // The artist's heart: shows the change at once, back as it was when the server refuses.
  async function toggleArtistFavorite() {
    const h = artistHead;
    const was = artistFav;
    if (!artist || !h || was === undefined) return;
    const on = !was;
    h.favorite = on;
    keepArtistHeart(artist.source, h.id, on);
    try {
      await setArtistHeart(artist.source, artistName, on, h.id);
    } catch (e) {
      h.favorite = was;
      keepArtistHeart(artist.source, h.id, was);
      toast.fail(e, "The favourite didn't change");
    }
  }
  // Top recommendations (the owner, 2026-10-23, in place of their most played): the artist's tracks that fit one's
  // taste best, the server's; on another server, or until they come, none. › shows all their tracks.
  let picks = $state<{ name: string; ids: string[] } | null>(null);
  $effect(() => {
    const a = artist;
    const name = artistName;
    picks = null;
    if (!a || a.tracks || a.source !== 'cratarr' || !name) return;
    artistPicks(name, hiddenLibraries(), artistHead?.id).then(
      (r) => {
        if (artistName === name) picks = { name, ids: r.ids };
      },
      () => {},
    );
  });
  const topRows = $derived(
    (artist && !artist.tracks && rows && picks?.name === artistName ? picks.ids.flatMap((x) => playable.find((r) => r.id === x) ?? []) : []).filter(
      (r) => !own || matchesSearch(r.name ?? r.file, r.artist, r.album),
    ),
  );
  // Seen through a search, on every device (the owner, 2026-10-25: beside the page and over it they differed): the
  // cover and the action bar go; the name and its lines, the About stay; the tracks and the albums narrow to the
  // words; what leads off the panel (similar ones, More by, suggestions, related artists) goes.
  const own = $derived(words(pageView.query).length > 0);

  /** The crate as the radio's input (decision 0036): tracks like the crate's, from the whole library (up to 300 of its
   *  tracks as the seed). */
  function crateRadio() {
    const c = crate;
    if (!c) return;
    navigator.vibrate?.(8);
    crateRadioOf(c, title);
  }

  /** An album's actions (a sorted playlist's too) work on the tracks it has shown, in the order shown; a crate's on the
   *  whole crate, not the pages shown so far (crates.svelte.ts: its shuffle from all of it; 500 at most). */
  async function actOnRows(mode: PlayMode) {
    const c = crate;
    if (c && !crateEditing) return playCollection({ kind: 'crate', id: c }, mode, title, undefined, crateLook);
    // The server's library (decision 0059): an album or an artist whole, in its order; a sorted view what shows.
    if (!offServer) {
      if (album && !reshaped) return playCollection({ kind: 'album', source: album.source, id: album.id }, mode, title);
      // Played by the server, by their id (G6); one it has not said yet who shares their name plays their own rows (W10).
      if (artist && !reshaped && (artistHead?.id || !artistHead?.namesakes)) return playCollection({ kind: 'artist', source: artist.source, name: artistName, ...byId() }, mode, title);
      return playCollection({ kind: 'tracks', source, ids: shownPlayable.map((r) => r.id!) }, mode, title);
    }
    const tracks = tracksOf(shownPlayable);
    if (mode === 'play' || mode === 'shuffle') {
      const order = mode === 'shuffle' ? shuffled(tracks) : tracks;
      return playPlaylistFrom(title, source, order, 0);
    }
    return port().enqueue(tracks, mode, source);
  }

  // Make playlist (the save icon): the crate's tracks now as a new playlist, which then shows here. Its name in progress
  // outlives this view (panelWork: going over the page or back beside it builds the view again).
  type Making = { name: string; saving: boolean };
  let making = $state<Making | null>(work.making && work.making.for === untrack(() => panel.viewed) ? (work.making.state as Making) : null);
  $effect(() => {
    const m = making;
    work.making = m ? { for: untrack(() => panel.viewed) ?? '', state: m } : null;
  });
  async function makePlaylist() {
    if (!making || !crate || !making.name.trim()) return;
    making.saving = true;
    const name = making.name.trim();
    try {
      await favouritesSaved();
      // Its id as the server made it (its name today), followed and viewed.
      const { added, undo, playlist } = await crateToPlaylist(crate, name, prefs.source || undefined, withoutFor(crate));
      withUndo(`Made ${name}: ${added} ${added === 1 ? 'track' : 'tracks'}.`, [undo], {
        after: (undone) => (undone ? followDelete(playlist) : followCreate(playlist)),
      });
      making = null;
      refresh();
      loadCrates();
      viewOver(playlist);
    } catch (e) {
      toast.fail(e, "The playlist wasn't made");
      if (making) making.saving = false;
    }
  }

  /** A tap on a row: its playlist (`name`, these rows) plays from it. */
  /** A work's heading's Play (0.12): its movements, in the album's order. */
  async function playWork(title: string, list: PlaylistRow[]) {
    const ok = list.filter((x) => x.id && !x.missing);
    if (!ok.length) return;
    navigator.vibrate?.(8);
    try {
      await playCollection({ kind: 'tracks', source, ids: ok.map((x) => x.id!) }, 'play', title, ok[0].id!);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }

  /** A row's tap: its track alone, now, the queue kept, as a track's Play now (decision 0033 amended; SCENARIOS-HP HP11).
   *  The list from it is its menu's Play from here (`playFrom`). */
  async function playAlone(name: string, src: string, r: PlaylistRow) {
    if (!r.id || r.missing) return;
    navigator.vibrate?.(8);
    if (!port().holdsQueue) return choosePlayer();
    const t = tracksOf([r], src)[0];
    try {
      await port().playTracks([t], 'now', name, t.source);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }

  async function playFrom(name: string, src: string, list: PlaylistRow[], r: PlaylistRow) {
    if (!r.id || r.missing) return;
    navigator.vibrate?.(8);
    const ok = list.filter((x) => x.id && !x.missing);
    try {
      // Play from here (the track's menu, SCENARIOS-HP HP12). The device's own music: its rules here (decision 0059). The
      // server's library: the server's choice from this track on (500 at most): the crate, album, artist or playlist in
      // its order; a sorted view or several lists, what shows, in the order it shows (a queue's order is what is seen).
      // A record not had: the rows it shows (its Bandcamp page's among them, 0.19.9), not the server's album, which has none.
      if (offServer || notHad) return await playPlaylistFrom(name, src, tracksOf(ok, src), ok.indexOf(r));
      const c = crate;
      if (c && !crateEditing) return await playCollection({ kind: 'crate', id: c }, 'play', name, r.id, crateLook);
      if (album && !reshaped) return await playCollection({ kind: 'album', source: album.source, id: album.id }, 'play', name, r.id);
      if (artist && !reshaped && (artistHead?.id || !artistHead?.namesakes)) return await playCollection({ kind: 'artist', source: artist.source, name: artistName, ...byId() }, 'play', name, r.id);
      if (p && !multi && !reshaped) return await playCollection({ kind: 'playlist', id: p.id }, 'play', name, r.id);
      await playCollection({ kind: 'tracks', source: src, ids: ok.map((x) => x.id!) }, 'play', name, r.id);
    } catch (e) {
      toast.fail(e, 'Could not start playing');
    }
  }

  // A swipe right plays the track next (it was Finamp's swipe left until the owner gave left to Remove, 2026-10-19); the
  // row springs back.
  function playNext(r: PlaylistRow, src = source) {
    (async () => {
      try {
        await port().enqueueOne(tracksOf([r], src)[0], 'next');
        toast.show({ text: 'Plays next.', tone: 'done' });
        setTimeout(refresh, 700);
      } catch (e) {
        toast.fail(e, "It couldn't be put next");
      }
    })();
    return 'back' as const;
  }

  // Swipes on a list's rows (the owner, 2026-10-19: "on any library content list in the panel, swiping to the left should
  // remove it from that list"): right plays the track next on every list; left excludes it from the crate (decision
  // 0024 amended: "exclude, not remove") or takes it out of the playlist file (one's own), at once, with Undo. An album's or an artist's
  // tracks are no list of one's own: no left. What each does shows in the strip the row uncovers (lib/SwipeBehind).
  const PLAY_NEXT = { icon: 'playNext', label: 'Play next' } as const;
  const OUT_OF_CRATE = { icon: 'crateOut', label: 'Exclude', danger: true } as const;
  const OUT_OF_PLAYLIST = { icon: 'listRemove', label: 'Remove', danger: true } as const;
  /** A playlist's name for what is shown: an id is `pl-` and hex digits, and says nothing to anyone (decision 0101). */
  const playlistName = (list: string) => shownPlaylists().find((x) => x.id === list)?.name ?? list;
  /** A swipe left on a row of `list` (a playlist's id; the crate viewed): null where it takes nothing out. */
  function outOf(r: PlaylistRow, list: string): (() => 'away') | null {
    const c = crate;
    if (c) return r.id && !r.missing ? () => outOfCrate(c, [r]) : null;
    if (album || artist) return null;
    const pl = shownPlaylists().find((x) => x.id === list);
    if (!pl || pl.mine === false || (multi ? !(list in sections) : list !== id)) return null;
    const s = sections[list];
    if (reach.away && !opsReady(multi ? (s && 'rows' in s ? s.rows : null) : rows)) return null;
    return () => outOfPlaylist(list, [r]);
  }
  /** How many tracks and albums the crate viewed excludes, and their sheet. */
  // A playlist's suggestions crate (lib/SuggestedTracks) is not among one's crates: its count of what was turned down
  // for the playlist is read on its own.
  let suggestionsLeftOut = $state(0);
  $effect(() => {
    const c = crate;
    void saved;
    suggestionsLeftOut = 0;
    if (!c || !likeParts(c)?.item.startsWith('list:')) return;
    crateLeftOut(c).then(
      (r) => {
        if (c === crate) suggestionsLeftOut = r.rows.length + (r.albums?.length ?? 0);
      },
      () => {},
    );
  });
  /** The playlist whose suggestions this crate is (`like:list:<id>`, lib/SuggestedTracks): its rows add to it or are
   *  turned down for it. */
  const suggestsFor = $derived.by(() => {
    const item = crate ? likeParts(crate)?.item : null;
    if (!item?.startsWith('list:')) return null;
    const id = item.slice('list:'.length);
    return shownPlaylists().find((x) => x.id === id && x.mine !== false) ?? null;
  });
  async function suggestion(r: PlaylistRow, src: string, add: boolean) {
    const s = suggestsFor;
    if (!s || !crate) return;
    try {
      if (add) {
        const done = await appendTracks(s.id, src, [r.id!]);
        withUndo(`Added to ${s.name}.`, [done.undo], { after: () => saved++ });
      } else {
        const done = await leaveOutOfCrate(crate, src, { ids: [r.id!] });
        withUndo(`Not suggested for ${s.name} again.`, [done.undo], { after: () => saved++ });
      }
      saved++;
    } catch (e) {
      toast.fail(e, add ? "The track wasn't added" : "The suggestion wasn't turned down");
    }
  }
  const leftOut = $derived(crate && !crateEditing ? (crates.list?.find((x) => x.id === crate)?.left_out ?? suggestionsLeftOut) : 0);
  let leftOutOpen = $state(false);
  /** A row's menu: Remove from one's own playlist, as its swipe left does. A crate's Excludes are its heart's (one
   *  thing in one place, as the full player's: the owner, "Heart sheet only"). */
  function menuOuts(out: (() => 'away') | null, list: string) {
    return out && !crate ? [{ label: `Remove from ${list}`, icon: 'listRemove' as IconName, run: () => void out() }] : [];
  }
  /** A row's heart's sheet (lib/HeartSheet) in a crate: Exclude the track (as its swipe left), or its album. */
  function crateExcludes(out: (() => 'away') | null, r: PlaylistRow): ExcludeEntry[] {
    const c = crate;
    if (!c || !out) return [];
    const name = crateName(c);
    return [
      { label: `Exclude from ${name}`, icon: 'crateOut', run: () => void out() },
      ...(r.album_id ? [{ label: `Exclude album from ${name}`, icon: 'crateOut' as const, run: () => albumOutOfCrate(c, [r]) }] : []),
    ];
  }
  /** The ticked rows' Remove from and Exclude from, in the select bar's ⋮ (the owner, 2026-10-27: what one has, several
   *  have): where each row's own menu has them, all at once. Many ask first (lib/many). */
  function tickedOuts(rs: PlaylistRow[]): { label: string; icon: IconName; run: () => void }[] {
    if (!rs.length || !rs.every((r) => outOf(r, id))) return [];
    const [c, list, n] = [crate, title, plural(rs.length, 'track')];
    const asked = (what: string, icon: IconName, run: () => void) => () => askIfMany(rs.length, { title: `${what}?`, label: what, icon }, run);
    if (!c) return [{ label: `Remove from ${list}`, icon: 'listRemove', run: asked(`Remove ${n} from ${list}`, 'listRemove', () => void outOfPlaylist(id, rs)) }];
    const name = crateName(c);
    const albums = new Set(rs.flatMap((r) => (r.album_id ? [r.album_id] : []))).size;
    return [
      { label: `Exclude from ${name}`, icon: 'crateOut', run: asked(`Exclude ${n} from ${name}`, 'crateOut', () => void outOfCrate(c, rs)) },
      ...(albums
        ? [{ label: albums === 1 ? `Exclude album from ${name}` : `Exclude albums from ${name}`, icon: 'crateOut' as const, run: () => albumOutOfCrate(c, rs) }]
        : []),
    ];
  }
  /** The row leaves the list as it slides out (the list is keyed by place, so the next takes its row). */
  function dropShown(list: string, r: PlaylistRow) {
    setTimeout(() => {
      const s = sections[list];
      if (multi && s && 'rows' in s) sections[list] = { ...s, rows: s.rows.filter((x) => x !== r) };
      else if (rows) rows = rows.filter((x) => x !== r);
    }, 200);
  }
  /** Rows out of the crate (a swipe's one, or the ticked ones: one call, one Undo). */
  function outOfCrate(c: string, rs: PlaylistRow[]) {
    for (const r of rs) dropShown(id, r);
    leaveOut(c, source, { ids: rs.map((r) => r.id!) }).catch((e) => {
      toast.fail(e, "It wasn't excluded");
      saved++;
    });
    return 'away' as const;
  }
  /** The rows' whole albums out of the crate (the owner: "exclude album from crate"): their rows leave the list. */
  function albumOutOfCrate(c: string, rs: PlaylistRow[]) {
    const albums = [...new Set(rs.flatMap((r) => (r.album_id ? [r.album_id] : [])))];
    if (!albums.length) return;
    for (const x of rows?.filter((x) => !!x.album_id && albums.includes(x.album_id)) ?? []) dropShown(id, x);
    leaveOut(c, source, { albums }).catch((e) => {
      toast.fail(e, "It wasn't excluded");
      saved++;
    });
  }
  // A playlist's edits with no network (decision 0087, 0.12): as operations through the outbox, where Cratarr takes them
  // (its `playlist_ops`, and an id on every line); its rows shown as the operations still waiting leave them. Online
  // the whole-list save stays, with its Undo. Where Cratarr cannot take them, editing is not offered while away, and a
  // line says so (decision 0085: never offered and then refused).
  const opsReady = (rs: readonly PlaylistRow[] | null | undefined) => can('playlist_ops') === true && !!rs?.length && rs.every((r) => !!r.entry_id);
  const opsPath = (list: string) => `/api/playlists/${encodeURIComponent(list)}/ops`;
  function withWaiting(list: string, rs: PlaylistRow[]): PlaylistRow[] {
    const ops = waitingHere()
      .filter((c) => c.path === opsPath(list) && c.body)
      .flatMap((c): PlaylistOp[] => {
        try {
          return (JSON.parse(c.body ?? '') as { ops: PlaylistOp[] }).ops.filter((o) => o.op !== 'add');
        } catch {
          return [];
        }
      });
    if (!ops.length || !rs.every((r) => !!r.entry_id)) return rs;
    return applyOps(rs, ops, (r) => r.entry_id ?? '', () => {
      throw new Error('a line added here is not shown before Cratarr has it');
    });
  }
  const editWaits = $derived(reach.away && !!p && p.mine !== false && !!rows && !opsReady(rows));
  // Changed elsewhere while this page was away (lib/changes): the list, and this one's rows unless being edited.
  $effect(() =>
    on<{ area: string; ids?: string[] | null }>('changed', ({ area, ids }) => {
      if (area !== 'playlists') return;
      refresh();
      if (!editing && (!ids || ids.includes(id))) saved++;
    }),
  );
  // A playlist's line out of its file. Swipes in a row wait for each other: each save names the lines as the one before
  // left them (the server refuses a save over lines that changed), and the list is read again once they are all done.
  const leaving: Record<string, PlaylistRow[]> = {};
  let outs = 0;
  let outChain: Promise<unknown> = Promise.resolve();
  /** A swipe's row, or the ticked ones (one save, one Undo). */
  function outOfPlaylist(list: string, rs: PlaylistRow[]) {
    const s = sections[list];
    const before = leaving[list] ?? (multi ? (s && 'rows' in s ? s.rows : null) : rows);
    const drawnWithout = multi ? (s && 'rows' in s ? s.without : []) : rowsWithout;
    if (!before) return 'away' as const;
    const after = before.filter((x) => !rs.includes(x));
    if (reach.away && opsReady(before)) {
      for (const r of rs) dropShown(list, r);
      playlistOps(
        list,
        opsFor(
          before.map((x) => x.entry_id ?? ''),
          after.map((x) => x.entry_id ?? ''),
          Date.now(),
          laterKey,
        ),
      ).then(
        // What Cratarr refused of it is said (SCENARIOS-RO RO1); the rest stands.
        (a) => {
          const said = refusedSaid(a.refused);
          if (said) toast.show({ text: said, tone: 'error' });
          saved++;
        },
        (e) => toast.fail(e, "It wasn't taken out"),
      );
      return 'away' as const;
    }
    leaving[list] = after;
    outs++;
    for (const r of rs) dropShown(list, r);
    outChain = outChain
      .then(async () => {
        const { undo } = await editPlaylist(
          list,
          before.map((x) => x.entry),
          after.map((x) => x.entry),
          drawnWithout,
        );
        withUndo(`Removed from ${playlistName(list)}.`, [undo]);
      })
      .catch((e) => toast.fail(e, "It wasn't taken out"))
      .finally(() => {
        if (--outs) return;
        for (const k of Object.keys(leaving)) delete leaving[k];
        saved++;
        refresh();
      });
    return 'away' as const;
  }

  // Edit mode: a working copy of the rows (each with its place in the file, so a restored one goes back there), and of
  // the playlist's name: its title is editable where it is, looking the same (a tap puts the caret in it; Enter or a
  // tap elsewhere ends it), and Save renames it with the rest.
  // The edit under way outlives this view (panelWork), as Make playlist's name does.
  type Item = { r: PlaylistRow; at: number };
  type Editing = { rows: Item[]; removed: Item[]; name: string; saving: boolean };
  let editing = $state<Editing | null>(work.editing && work.editing.for === untrack(() => panel.viewed) ? (work.editing.state as Editing) : null);
  $effect(() => {
    const e = editing;
    work.editing = e ? { for: untrack(() => panel.viewed) ?? '', state: e } : null;
  });
  const editingFor = $derived(editing ? id : null);
  $effect(() => {
    // Another playlist viewed (or this one closed): the edit is dropped.
    if (editingFor !== null && editingFor !== id) editing = null;
  });
  // New playlist: the same edit mode, empty (kept like any edit until Save or Cancel).
  $effect(() => {
    if (creating && !untrack(() => editing)) editing = { rows: [], removed: [], name: '', saving: false };
  });
  const tracksChanged = $derived(!!editing && (editing.removed.length > 0 || editing.rows.some((x, i) => x.at !== i)));
  const newName = $derived(editing ? editing.name.trim() : '');
  /** The name the edit mode starts from: a server's playlist's own (decision 0098), else its id (Cratarr's are by name). */
  const editBase = $derived(serverList ? (serverListName ?? '') : (shownPlaylists().find((x) => x.id === id)?.name ?? id));
  const nameChanged = $derived(!!editing && newName !== '' && newName !== editBase && !creating);
  // A crate's edit mode: the draft (kept, else the crate as saved, else empty; above), its size as the editor works it
  // out.
  let crateTotal = $state<number | null>(null);
  let crateSaving = $state(false);
  /** How a grabbed crate starts (0.13, lib/quickCrates): its sentence as read, words still to read. Taken from its draft
   *  as it is read (`crateRead` counts the reads, the builder made anew each), so a reload starts from its conditions. */
  let crateStart = $state<Pick<CrateDraft, 'sentence' | 'words'>>({});
  let crateRead = $state(0);
  /** Delete asked from the edit bar: it asks first (0.18.12), as a playlist's does. */
  let crateDeleting = $state(false);
  const forgetPicked = () => {
    if (crateImage && crateImage !== 'remove') URL.revokeObjectURL(crateImage.url);
    crateImage = null;
  };
  function pickCrateImage(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    forgetPicked();
    crateImage = { file, url: URL.createObjectURL(file) };
  }
  function removeCrateImage() {
    const own = !!crates.list?.find((c) => c.id === builder?.id)?.image;
    forgetPicked();
    if (own) crateImage = 'remove';
  }
  $effect(() => {
    const b = builder;
    void panel.again;
    crateDraft = null;
    crateTotal = null;
    crateDeleting = false;
    untrack(forgetPicked);
    if (!b) return;
    const kept = resumable(b.id, keptDraft(b.id));
    if (kept) {
      const { sentence, words, ...draft } = kept;
      crateStart = { sentence, words };
      // Untracked: read here, the count made this effect run again with each count, a thousand times, the builder
      // made anew each (its tracks never asked; the owner, 2026-10-31: a grabbed crate showed no tracks).
      untrack(() => crateRead++);
      crateDraft = draft;
      // Its crate read again (0.19.9 fix 13): a draft kept at a rev the crate has gone past (saved meanwhile, here or elsewhere)
      // is never resumed, as its save would be refused at every try; the crate as it now is instead.
      const which = b.id;
      if (which)
        getCrate(which).then(
          (c) => {
            if (builder?.id !== which || c.rev === undefined || !staleKept(kept, c.rev)) return;
            forgetDraft(which);
            crateDraft = draftOf(c);
            toast.show({ text: "The crate changed meanwhile: it shows as it is now; your changes weren't saved.", tone: 'warn' });
          },
          () => {},
        );
      return;
    }
    crateStart = {};
    // A new crate draws from everything (2026-11-07): none of its rows off.
    if (!b.id) return void (crateDraft = { name: '', conditions: [], off: [] });
    const which = b.id;
    getCrate(which).then(
      // The rev it was read at goes with the draft, so its save says it (SCENARIOS-CS CS1).
      (c) => builder?.id === which && (crateDraft = draftOf(c)),
      (e) => (error = errorWords(e, "The crate couldn't be read.")),
    );
  });
  $effect(() => {
    const b = builder;
    const d = crateDraft;
    if (b && d) keepDraft(b.id, JSON.parse(JSON.stringify(d)));
  });
  const permanentNames = $derived((crates.list ?? []).filter((c) => c.permanent).map((c) => c.name.toLowerCase()));

  /** After a crate's undo or redo: the list follows, and a crate that is gone no longer shows in the panel. */
  async function followCrate(c: string) {
    await loadCrates();
    if (panel.viewed === CRATE + c && !crates.list?.some((x) => x.id === c)) backOne();
  }
  async function saveCrate() {
    const b = builder;
    const d = crateDraft;
    const name = d?.name.trim() || crateNamed;
    if (!b || !d || !name || crateSaving) return;
    crateSaving = true;
    try {
      // Saved with its library rows (SCENARIOS-DC1b CU20.1) and the rev its editor read, in the list at once (0.18.12).
      const saved = await saveOwnCrate(b.id, name, d.conditions, d.off, d.rev);
      withUndo(b.id ? `Saved ${name}.` : `Created ${name}.`, [saved.undo], { after: () => followCrate(saved.id) });
      const img = crateImage;
      if (img) await setCrateArt(saved.id, img === 'remove' ? null : img.file).catch((e) => toast.fail(e, "The crate's picture wasn't saved"));
      forgetDraft(b.id);
      viewPlaylist(CRATE + saved.id);
    } catch (e) {
      if (!(await crateRefused(b, d, name, e))) toast.fail(e, "The crate wasn't saved");
    } finally {
      crateSaving = false;
    }
  }
  /** A save refused as changed meanwhile (0.19.9 fix 13): the crate read again, never this draft kept at a rev it has gone
   *  past. Already what the draft says, under the name it was sent with (saved twice at once, the other passed): saved. Else
   *  the crate as it now is, this draft's changes unsaved. False where the failure was another, or the editor moved on. */
  async function crateRefused(b: NonNullable<typeof builder>, d: CrateDraft, name: string, e: unknown): Promise<boolean> {
    if (!b.id || !(e instanceof ApiError) || e.status !== 409) return false;
    const again = await afterRefused(b.id, { ...d, name }).catch(() => null);
    if (!again || builder !== b) return false;
    forgetDraft(b.id);
    if (again.saved) viewPlaylist(CRATE + b.id);
    else {
      crateDraft = again.fresh;
      toast.show({ text: "The crate changed meanwhile: it shows as it is now; your changes weren't saved.", tone: 'warn' });
    }
    return true;
  }
  function cancelCrate() {
    const b = builder;
    if (!b) return;
    forgetDraft(b.id);
    if (b.id) viewPlaylist(CRATE + b.id);
    else closePlaylist();
  }

  // The pencil beside the name in edit mode: the caret goes to the name's end, as a tap on the name puts it there.
  let nameEl = $state<HTMLElement>();
  function editName() {
    const el = nameEl;
    if (!el) return;
    el.focus();
    const range = document.createRange();
    range.selectNodeContents(el);
    range.collapse(false);
    const sel = getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  }
  // A new playlist: the caret in its name at once, as a tap on the name puts it there. A new crate's goes to its sentence
  // (0.13, lib/CrateEditor: an example in its field), which names it.
  let named = '';
  $effect(() => {
    const key = creating ? 'playlist' : '';
    const el = nameEl;
    if (key === named || (key && !el)) return;
    named = key;
    if (key) editName();
  });
  function startEdit() {
    if (!rows) return;
    navigator.vibrate?.(8);
    editing = { rows: rows.map((r, at) => ({ r, at })), removed: [], name: editBase, saving: false };
  }
  const reorder = new Reorder(
    () => scroller,
    () => editing?.rows.length ?? 0,
    (from, to) => {
      if (!editing) return;
      const list = [...editing.rows];
      const [x] = list.splice(from, 1);
      list.splice(to, 0, x);
      editing.rows = list;
    },
  );
  function removeAt(i: number) {
    if (!editing) return;
    const [x] = editing.rows.splice(i, 1);
    editing.removed = [...editing.removed, x];
  }
  function restore(x: Item) {
    if (!editing) return;
    editing.removed = editing.removed.filter((y) => y !== x);
    const before = editing.rows.findIndex((y) => y.at > x.at);
    editing.rows.splice(before < 0 ? editing.rows.length : before, 0, x);
  }
  const removeSwiped = (i: number) => {
    setTimeout(() => removeAt(i), 200);
    return 'away' as const;
  };
  // New playlist's Save: made under its name (Undo deletes it again), and the panel shows it.
  async function create() {
    const name = newName;
    if (!editing || !name || editing.saving) return;
    editing.saving = true;
    try {
      // Its id as the server made it (its name today), followed and viewed.
      const { undo, playlist } = await createPlaylist(name);
      withUndo(`Created ${name}.`, [undo], { after: (undone) => (undone ? followDelete(playlist) : followCreate(playlist)) });
      editing = null;
      await refresh();
      viewPlaylist(playlist);
    } catch (e) {
      toast.fail(e, "The playlist wasn't made");
      if (editing) editing.saving = false;
    }
  }
  async function save() {
    if (creating) return create();
    if (!editing || !rows) return;
    if (!tracksChanged && !nameChanged) return void (editing = null);
    if (serverList) return saveOnServer(serverList.source, serverList.id);
    editing.saving = true;
    // Fixed now: once renamed, the panel follows the new name, and what changed would no longer show.
    const [from, to, renamed] = [id, newName, nameChanged];
    const tokens: (string | null)[] = [];
    try {
      if (tracksChanged && reach.away && opsReady(rows)) {
        const { refused } = await playlistOps(
          id,
          opsFor(
            rows.map((r) => r.entry_id ?? ''),
            editing.rows.map((x) => x.r.entry_id ?? ''),
            Date.now(),
            laterKey,
          ),
        );
        // What Cratarr refused of it is said (SCENARIOS-RO RO1); the rest stands.
        const said = refusedSaid(refused);
        if (said) toast.show({ text: said, tone: 'error' });
      }
      else if (tracksChanged)
        tokens.push(
          (
            await editPlaylist(
              id,
              rows.map((r) => r.entry),
              editing.rows.map((x) => x.r.entry),
              rowsWithout,
            )
          ).undo,
        );
      // Last: the writes above still name it as it was. The panel's view follows its id as the server says it now.
      let now = from;
      if (renamed) {
        const r = await renameEverywhere(from, to);
        tokens.push(r.undo);
        now = r.id;
      }
      // One Undo for both (the rename undone first, then the tracks under the old name).
      withUndo(`Saved ${to}.`, tokens, {
        after: (undone) => renamed && (undone ? followRename(now, from) : followRename(from, now)),
      });
      editing = null;
      saved++;
      refresh();
    } catch (e) {
      toast.fail(e, "The playlist wasn't saved");
      if (editing) editing.saving = false;
    }
  }

  /** A server's playlist (decision 0098; the owner, 2026-11-03: edited on that server): saved there, then read again. */
  async function saveOnServer(source: string, playlist: string) {
    if (!editing) return;
    editing.saving = true;
    try {
      await saveServerPlaylist(source, playlist, tracksChanged ? editing.rows.map((x) => x.r.entry) : null, nameChanged ? newName : null);
      editing = null;
      saved++;
    } catch (e) {
      toast.fail(e, "The playlist wasn't saved");
      if (editing) editing.saving = false;
    }
  }

  // Esc closes it (when no sheet of its own is open; in edit mode Cancel is the way out). Never while the player is over everything,
  // nor an Esc the player took: that one closes the player only, the panel as it was (0.19.2, the owner, 2026-12-08).
  $effect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || player.full || menuOpen || crateMenuOpen || trackMenu || editing || crateEditing || making || sortOpen || albumMenuOpen || bandcampMenuOpen || artistMenuOpen || labelMenuOpen) return;
      if (selecting) selecting = null;
      else if (other) backToTracks();
      else closePlaylist();
    };
    addEventListener('keydown', esc);
    return () => removeEventListener('keydown', esc);
  });
  // On a phone this panel's glass is App's (lib/glass, the owner 2026-10-25: one glass, page's and panel's): its pills
  // handed over while it shows its tracks (making a playlist and the playlists' other views keep their own bar).
  const handed = $derived(glass.one && full && !making && !other);
  const pill = () =>
    editing || crateEditing
      ? selecting
        ? null
        : { view: false, filter: false, extra: editActions }
      : {
          view: true,
          order: listOrder,
          filter: filterable,
          tempos: listTempos,
          kind,
          counted: rows && shown ? { shown: shown.length, total: rows.length, pending: pass.pending } : null,
          search: full ? pageUnder : null,
          // Not while the search is open (the owner, 2026-11-03: the menu coming in as the row went took the field's room,
          // and the search wobbled): the field keeps the glass, as the left glass's gained actions go for it.
          extra: rowAway && !pageView.searchOpen && barEnds.some((e) => e.key === 'menu') ? endsGained : null,
        };
  handGlass(() => handed, { left: glassLeft, pill, extra: glassExtra, item: true });
</script>

<!-- This panel's glass: its floating pills, or App's row on a phone (lib/glass). -->
{#snippet glassLeft()}<span class="navpill">{@render leave()}</span
  >{#if gained().length}<span class="gained" role="group" aria-label="Play"
      >{#each gained() as r (r.key)}<button
          {@attach rowPiece(() => ({ id: `gained:${r.key}`, rank: GAINED[r.key], yields: true }))}
          aria-label={r.label}
          title={r.label}
          disabled={r.disabled || (!!starting && starting !== r.key)}
          aria-busy={starting === r.key}
          onclick={r.run}><Icon name={r.icon} size={22} /></button
        >{/each}</span
    >{/if}{/snippet}
{#snippet editActions()}
  <!-- Edit mode's buttons on the top right glass (the owner, 2026-11-02: "The bottom glass was a bad idea!! Should be
       top right glass"), as the pill's own: a playlist's Delete, Cancel (in red once something changed), the heart,
       Save; a crate's Delete (one's own; a second tap confirms), Cancel, the favourites toggles, Save. -->
  {#if editing}

        {#if creating}
          <!-- New playlist: nothing to delete or favour yet; Cancel leaves, Save makes it once it has a name. -->
          <button class="icon on-glass" aria-label="Cancel" title="Cancel" onclick={() => closePlaylist()} disabled={editing.saving}><Icon name="reset" size={22} /></button>
          <button class="icon on-glass save" aria-label="Save" title="Save" onclick={save} disabled={editing.saving || !newName} aria-busy={editing.saving}
            ><Icon name="arrowDownToLine" size={22} /></button
          >
        {:else}
        <button
          class="icon on-glass"
          aria-label={`Delete ${title}`}
          title="Delete"
          disabled={editing.saving}
          onclick={() => {
            menuStart = 'delete';
            menuOpen = true;
          }}><Icon name="trash" size={22} /></button
        >
        <button class="icon on-glass" class:destructive={tracksChanged || nameChanged} aria-label="Cancel" title="Cancel" onclick={() => (editing = null)} disabled={editing.saving}
          ><Icon name="reset" size={22} /></button
        >
        <button class="icon on-glass" class:fav={allFav} aria-pressed={allFav} aria-label="Favourite" onclick={() => setPlaylistFavorites([...ids], !allFav)}
          ><Icon name="heart" size={22} /></button
        >
        <button class="icon on-glass save" aria-label="Save" title="Save" onclick={save} disabled={editing.saving} aria-busy={editing.saving}><Icon name="arrowDownToLine" size={22} /></button>
        {/if}
  {:else if crateEditing}

        {#if builder?.id}
          <button
            class="icon on-glass"
            aria-label={`Delete ${title}`}
            title="Delete"
            disabled={crateSaving}
            onclick={() => (crateDeleting = true)}><Icon name="trash" size={22} /></button
          >
        {/if}
        <button class="icon on-glass" aria-label="Cancel" title="Cancel" onclick={cancelCrate} disabled={crateSaving}><Icon name="reset" size={22} /></button>
        {#if favState && crate}
          {@const c = crate}
          <button class="icon on-glass" class:fav={favState.filled} aria-label={`Showing: ${favState.label}. Tap for the next`} title={favState.label} onclick={() => cycleFavourites(c)}
            ><Icon name={favState.icon} size={22} /></button
          >
        {/if}
        {#if albState && crate}
          {@const c = crate}
          <button class="icon on-glass" class:fav={albState.filled} aria-label={`Showing: ${albState.label}. Tap for the next`} title={albState.label} onclick={() => cycleFavouriteAlbums(c)}
            ><Icon name={albState.icon} size={22} /></button
          >
        {/if}
        <button class="icon on-glass save" aria-label="Save" title="Save" onclick={saveCrate} disabled={crateSaving || !(crateDraft?.name.trim() || crateNamed)} aria-busy={crateSaving}
          ><Icon name="arrowDownToLine" size={22} /></button
        >
  {/if}
{/snippet}
{#if serverListMenu && serverList}
  <MenuSheet label="Playlist" title={title} onclose={() => (serverListMenu = false)}>
    <div role="menu">
      <MenuEntry icon="trash" label="Delete…" onclick={() => ((serverListMenu = false), (serverListDeleting = true))} />
    </div>
  </MenuSheet>
{/if}
{#if serverListDeleting && serverList}
  {@const sl = serverList}
  <ConfirmSheet
    title={`Delete ${title}?`}
    label="Delete"
    onconfirm={() =>
      deleteServerPlaylist(sl.source, sl.id).then(
        () => closePlaylist(),
        (e) => toast.fail(e, "The playlist wasn't deleted"),
      )}
    onclose={() => (serverListDeleting = false)}
  />
{/if}
{#if crateDeleting && builder?.id}
  {@const c = builder.id}
  <!-- Asked first, then every view of it closed (lib/crates deleteOwnCrate), as a playlist's delete. -->
  <ConfirmSheet
    title={`Delete ${title}?`}
    label="Delete"
    onconfirm={() => void deleteOwnCrate(c).catch((e) => toast.fail(e, "The crate wasn't deleted"))}
    onclose={() => (crateDeleting = false)}
  />
{/if}
{#snippet endButton(e: EndAction, size: number, glass = false)}<button class="icon" class:on-glass={glass} class:fav={e.on} aria-pressed={e.key === 'heart' ? e.on : undefined} aria-label={e.label} onclick={e.run}
    ><Icon name={e.key === 'heart' ? 'heart' : 'moreVert'} {size} /></button
  >{/snippet}
<!-- The row's end on the right glass once the row has scrolled away. -->
{#snippet endsGained()}{#each barEnds.filter((e) => e.key === 'menu') as e (e.key)}{@render endButton(e, 22, true)}{/each}{/snippet}
{#snippet glassExtra()}<PanelPlace />{/snippet}

{#snippet leave()}
  {#if full}
    <button aria-label="Back" title="Back" onclick={() => (canGoBack ? backOne() : closePlaylist())}><Icon name="back" size={22} /></button>
    <button aria-label="Home" title="Home" onclick={() => (homeLeavesSearch(), goHome())}><Icon name="home" size={22} /></button>
    <button aria-label={closeLabel} title="Close" onclick={() => closePlaylist()}><Icon name="close" size={22} /></button>
  {:else}
    {#if canGoBack}<button aria-label="Back" title="Back" onclick={() => backOne()}><Icon name="back" size={22} /></button>{/if}
    <button aria-label={closeLabel} title="Close" onclick={() => closePlaylist()}><Icon name="close" size={22} /></button>
  {/if}
{/snippet}

<section class="view" aria-label={title}>
  {#if making}
    <div class="bar">
      <span class="navpill">{@render leave()}</span>
      <span class="end">
        <button class="barbtn iconic" aria-label="Cancel" title="Cancel" onclick={() => (making = null)} disabled={making.saving}><Icon name="reset" size={20} /></button>
        <button class="barbtn save" onclick={makePlaylist} disabled={making.saving || !making.name.trim()} aria-busy={making.saving}>Make playlist</button>
        <PanelPlace />
      </span>
    </div>
  {:else if other}
    <!-- Another of the playlists' views (Info, Export, Repair, Sync; from their menu): back to the tracks, its name over
         theirs, the panel's place. -->
    <div class="bar sub">
      <span class="navpill"
        ><button aria-label="Back to the tracks" title="Back" onclick={backToTracks}><Icon name="back" size={22} /></button
        >{#if full}<button aria-label="Home" title="Home" onclick={() => (homeLeavesSearch(), goHome())}><Icon name="home" size={22} /></button
          ><button aria-label={closeLabel} title="Close" onclick={() => closePlaylist()}><Icon name="close" size={22} /></button>{/if}</span
      >
      <div class="subtitle">
        <h2>{TABS.find((t) => t.tab === tab)?.label}</h2>
        <p>{multi ? ids.join(', ') : title}</p>
      </div>
      <span class="end"><PanelPlace /></span>
    </div>
  {:else}
    <!-- Symfonium's floating pills over the cover: back (when there is a view before this one) and ✕ on the left; the
         filter, View and where it plays, and the panel's place, on the right (in edit mode the place only). Once the
         action bar has the top they float just under it. -->
    {#if !handed}
      <div class="pills" bind:this={pillsEl} {@attach rowRoot()}>
        <NavigationControls left={glassLeft} />
        <span class="end">{#if pill()}<ContentControls {...pill()!} />{/if}<PanelPlace /></span>
      </div>
    {/if}
  {/if}

  <div class="scroll" class:away={(handed || full) && everywhere()} class:own bind:this={scroller} onscroll={onScroll} {@attach keepsPlace()}>
    {#if making}
      <header class="head">
        <div class="top">
        <div class="art" class:mosaic={coversShown.length === 4}>
          {#each coversShown as c, i (i)}<Cover src={c} whole />{:else}<Cover src={null} />{/each}
        </div>
          <div class="info fields">
            <label class="field">
              <span>Name of the new playlist</span>
              <!-- svelte-ignore a11y_autofocus -->
              <input type="text" maxlength="100" autofocus bind:value={making.name} disabled={making.saving} onkeydown={(e) => e.key === 'Enter' && makePlaylist()} />
            </label>
          </div>
      </div>
      </header>
    {:else if !other}
      <div
        class="hero"
        class:mosaic={!heroPending && heroShown.length === 4 && !flowing}
        class:bare={!heroPending && !heroShown.length && !flowing}
        class:flowing={flowing || (heroPending && !!crate) || oneWide}
        data-held-backdrop
        bind:clientWidth={heroW}
        bind:clientHeight={heroH}
      >
        {#if heroPending}
          <!-- Its art on its way: the place kept, empty. -->
        {:else if flowing}
          <!-- A crate's albums as a coverflow on a light canvas (the owner, 2026-10-23); a drag or a tap moves through them. -->
          <!-- A tap on the front cover opens its record's tracks here in a sheet (lib/RecordSheet), one beside it comes to the
               front (the owner, 2026-11-02). -->
          <CoverFlow covers={flowShown} onopen={(i) => flowItems[i] && (recordOpen = flowItems[i].key)} onmenu={(i) => (flowMenu = flowItems[i]?.album ?? null)} />
        {:else if oneWide}
          <!-- Alone, it takes the top row's middle too (the glass is at that row's far ends) and comes nearer the action
               bar (the owner, 2026-10-26: at least twice the size it had). -->
          <CoverFlow covers={heroShown} top={8} foot={40} whole />
        {:else}
          {#each heroShown as c, i (i)}<Cover src={c} lazy={false} whole />{:else}{#if !crateEditing}<Cover src={null} artist={!!artist} />{/if}{/each}
        {/if}
        {#if crateEditing}
          <!-- The crate's own picture, set or removed with Save. -->
          <span class="art-tools">
            <label class="art-tool"
              ><Icon name="image" size={18} /><span>Change image</span><input type="file" accept="image/*" hidden onchange={pickCrateImage} /></label
            >
            {#if ownImage}<button class="art-tool" onclick={removeCrateImage}><Icon name="imageOff" size={18} /><span>Remove image</span></button>{/if}
          </span>
        {/if}
      </div>
      {#if !editing && !crateEditing}
      <!-- The action bar, at the cover's foot; it scrolls away with the rest (the owner, 2026-11-02), Radio then in
           the top left glass. -->
      <div class="actbar" bind:this={actbar} role="toolbar" aria-label="Play">
        {#each barActions as a (a.key)}
          <button class="icon" aria-label={a.label} title={a.label} disabled={a.disabled || (!!starting && starting !== a.key)} aria-busy={starting === a.key} onclick={a.run}
            >{#if starting === a.key}<span class="ring-in"><ProgressRing progress={null} size={24} spin /></span>{:else}<Icon name={a.icon} size={24} />{/if}</button
          >
        {/each}
        <span class="grow"></span>
        {#if crate}
          <!-- What shows the crate stays here (its favourites filters); what is done with it is its menu's (decision
               0058: Sync to this device, Save as playlist, Start a crate from a genre). Edit, one's own crate's, left
               of the heart (the owner, 2026-11-02): edit mode's Cancel takes its place, the heart and the albums'
               button staying where they are. -->
          {#if ownCrate}
            {@const c = crate}
            <button class="icon" aria-label={`Edit ${title}`} title="Edit" onclick={() => viewPlaylist(EDIT_CRATE + c)}><Icon name="pencil" size={22} /></button>
          {/if}
          {#if favState}
            <button class="icon" bind:this={heartEl} class:fav={favState.filled} aria-label={`Showing: ${favState.label}. Tap for the next`} title={favState.label} onclick={() => crate && cycleFavourites(crate)}
              ><Icon name={favState.icon} size={24} /></button
            >
          {/if}
          {#if albState}
            <button class="icon" bind:this={discEl} class:fav={albState.filled} aria-label={`Showing: ${albState.label}. Tap for the next`} title={albState.label} onclick={() => crate && cycleFavouriteAlbums(crate)}
              ><Icon name={albState.icon} size={24} /></button
            >
          {/if}
        {:else if !album && !artist && !offServer && p && p.mine !== false}
          <button class="icon" aria-label={`Edit ${title}`} title="Edit" disabled={!rows || editWaits} onclick={startEdit}><Icon name="pencil" size={22} /></button>
        {:else if serverList}
          <button class="icon" aria-label={`Edit ${title}`} title="Edit" disabled={!rows} onclick={startEdit}><Icon name="pencil" size={22} /></button>
        {/if}
        {#each barEnds as e (e.key)}{@render endButton(e, 24)}{/each}
      </div>
      {/if}
      {#if editWaits}<p class="note">Editing this playlist needs Cratarr.</p>{/if}
      <header class="meta">
        <!-- Its profile first: on a wide panel what it says flows around it (the owner: "Flow around"); last on a narrow one. -->
        {#if (shownProfile || (like && curve?.alike.length)) && !multi}
          <div class="head-spread" class:artist-head={!!artist && !artist.tracks}>
            {#if like && curve?.alike.length}<LikeCurve curve={curve.alike} count={like.count} onpreview={(n) => (preview = n)} onchange={(n) => viewLike(like.item, n)} />{/if}
            {#if shownProfile}<ListProfile data={shownProfile} windows={profileWindows} styles={!headRows.some((r) => r.kind === 'style')} />{/if}
          </div>
        {:else if (prefs.profile && profileComing) || curveComing}
          <div class="head-spread waiting" class:artist-head={!!artist && !artist.tracks} aria-hidden="true"></div>
        {/if}
        <!-- What it is, and beside it on a wide panel its tempo spread (decision 0041). -->
        <div class="meta-main">
          {#if editing}
          <!-- The name, editable where it is and looking the same; the pencil beside it says so (and puts the caret
               in it too). -->
          <div class="name-row">
          <h2
            bind:this={nameEl}
            class="editable"
            contenteditable="plaintext-only"
            class:saving={editing.saving}
            aria-label="Name"
            data-placeholder="New playlist"
            spellcheck="false"
            bind:textContent={editing.name}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                e.currentTarget.blur();
              }
            }}
            oninput={(e) => {
              const el = e.currentTarget;
              if ((el.textContent ?? '').length > 100) el.textContent = (el.textContent ?? '').slice(0, 100);
            }}
          ></h2>
          <button class="name-pen" aria-label="Rename" title="Rename" disabled={editing.saving} onclick={editName}><Icon name="pencil" size={16} /></button>
          </div>
          {:else if crateEditing && crateDraft}
          <!-- A crate's name, as a playlist's in edit mode. -->
          <div class="name-row">
          <h2
            bind:this={nameEl}
            class="editable"
            contenteditable="plaintext-only"
            class:saving={crateSaving}
            aria-label="Name"
            data-placeholder={crateNamed || 'New crate'}
            spellcheck="false"
            bind:textContent={crateDraft.name}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                e.currentTarget.blur();
              }
            }}
            oninput={(e) => {
              const el = e.currentTarget;
              if ((el.textContent ?? '').length > 100) el.textContent = (el.textContent ?? '').slice(0, 100);
            }}
          ></h2>
          <button class="name-pen" aria-label="Rename" title="Rename" disabled={crateSaving} onclick={editName}><Icon name="pencil" size={16} /></button>
          </div>
          {#if permanentNames.includes(crateDraft.name.trim().toLowerCase())}<p class="details dead">That is a permanent crate's name.</p>{/if}
          {:else}
            <h2>{title}</h2>
          {/if}
          {#if details}<p class="details">{#each headDots as dot (dot.id)}<i class="dot" style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}{details}</p>{/if}
          <!-- Its versions (RS4, RV9): a line per copy and edition as the entity sends them; what plays marked, a copy's tap its
               Play from, an edition's its record. -->
          {#if albumVersions.length}
            <div class="details copies">
              {#each albumVersions as v (v.key)}
                {@const tap = v.play}
                {@const open = v.open}
                {#if tap}<button class="copy" title={tap.title} onclick={() => playCopy(tap.fields?.from ?? '')}><span class="copy-name">{v.text}</span></button>
                {:else if open}<button class="copy" onclick={() => viewOver(open)}><span class="copy-name">{v.text}</span></button>
                {:else}<p class="copy"><span class="copy-name">{v.text}</span></p>{/if}
              {/each}
            </div>
          {/if}
          {#if multi}<p class="details">{ids.join(', ')}</p>{/if}
          <!-- A record missing tracks (0.13): how many of its release's it holds, to Health's albums missing tracks. -->
          {#if album && filesLine}
            {@const l = filesLine}
            {@const run = filesState?.run}
            <button
              class="details left-out"
              class:warn={l.tone === 'warn'}
              disabled={!l.act}
              onclick={() => (l.act === 'review' ? openReview('types', album.id) : l.act === 'undo' && run ? void undoRun(run, [album.id]) : undefined)}
              ><Icon name={l.tone === 'warn' ? 'bang' : l.act === 'undo' ? 'check' : l.act === 'review' ? 'pencil' : 'save'} size={14} /><span
                >{l.text}{#if l.say} · <b class="act">{l.say}</b>{/if}</span
              >{#if l.progress !== null}<span class="files-meter"><i style:width={`${l.progress * 100}%`}></i></span>{/if}</button
            >
          {/if}
          <!-- Its state (RS2, RV9): its holding in the server's words, as its sheet's head says it. -->
          {#if headState}<span class="details left-out"><Icon name="clock" size={14} /><span>{headState}</span></span>{/if}
          <!-- Its missing tracks over it, to look for (the owner, 2026-11-01: it opened Health's whole list, a U-turn);
               where they can't be looked for here, only said. -->
          {#if album && healthLines.length && !offServer && !notHad}
            {#each healthLines as l (l.key)}
              <button class="details left-out" class:warn={l.urgent} onclick={() => openRecordProblem(l)}
                ><Icon name={l.key === 'library:incomplete' ? 'search' : 'bang'} size={14} /><span>{lineText(l)}</span></button
              >
            {/each}
          {:else if album && listedHere?.a.whole_tracks}<span class="details left-out"><Icon name="search" size={14} /><span>{listedHere.a.tracks} of {plural(listedHere.a.whole_tracks, 'track')}</span></span>{/if}
          {#if album && albumHead && album.source === BANDCAMP}
            <span class="by">
              {#each bandcampChips(albumHead.bandcamp_credit, albumHead.artist ?? '', handedOn(albumSubject(album.source, album.id))) as chip, i (i)}
                <button
                  class="chip"
                  disabled={!chip.open && !chip.candidates}
                  title={chip.why ?? undefined}
                  onclick={() => (chip.open ? void openArtistPage(chip.open) : chip.candidates && (bandcampCandidates = chip.candidates))}
                  ><span class="chip-art"><Cover src={null} artist /></span><span>{chip.label}</span></button
                >
              {/each}
            </span>
          {:else if album && albumChipsShown.length}
            <span class="by">
              {#each albumChipsShown as chip, i (i)}
                {@const by = chip.ask ? byOf[chip.ask] : undefined}
                <button
                  class="chip"
                  disabled={!chip.ask}
                  onclick={() => chip.ask && goToArtist(album.source, chip.ask)}
                  use:longpress={() => album.source === 'cratarr' && chip.ask && isArtistId(chip.ask) && (creditSheet = { record: album.id, artist: chip.ask, credit: chip.label })}
                  ><span class="chip-art"><Cover src={by?.photo ?? null} artist /></span><span>{chip.label}</span>{#if chipFav(chip.ask, by)}<i class="liked" role="img" aria-label="Favourite"
                      ><Icon name="heart" size={16} /></i
                    >{/if}</button
                >
              {/each}
            </span>
          {:else if artist?.tracks}
            <button class="chip" onclick={() => viewOver(artistSubject(artist.source, artist.name))}
              ><span class="chip-art"><Cover src={heroArt[0] ?? null} artist /></span><span>{artistName}</span>{#if artistFav}<i class="liked" role="img" aria-label="Favourite"
                  ><Icon name="heart" size={16} /></i
                >{/if}</button
            >
          {/if}
          <!-- A genre opens in the panel (its own crate). -->
          {#if headRows.length}<WordRows rows={headRows} onhold={(s, row) => ((badgeMenu = s), (badgeFrom = album && recordWords ? { album: album.id, words: row.words } : null))} />{/if}
          <!-- A playlist's or a crate's telling artists (its profile's), each opening the artist, headed "Typical artists";
               not an album's or an artist's own, whose header names them. -->
          {#if shownArtists.length}<p class="genres"><span class="row-head">Typical artists</span>{#each shownArtists as a (a)}<button onclick={() => goToArtist(source || 'cratarr', a)}>{a}</button>{/each}</p>{/if}
          {#if p?.dead || chosenDead}<p class="details dead missing">{p?.dead || chosenDead} missing</p>{/if}
          <!-- A crate's exclusions (decision 0024, amended 2026-10-19): a tap shows them, to put back. -->
          {#if leftOut}<button class="details left-out" onclick={() => (leftOutOpen = true)}><Icon name="crateOut" size={14} /><span>{leftOut.toLocaleString()} excluded</span></button>{/if}
          <!-- The artists left out of it by hand (0.10, decision 0083: Not in this crate), each a tap to take back. -->
          {#if crate && !crateEditing && excludedArtists.crates[crate]?.length}<p class="genres"><span class="row-head">Not in this crate</span>{#each excludedArtists.crates[crate] as a (a.key)}<button aria-label="Take {a.name} back into this crate" title="Take back" onclick={() => setNotInCrate(crate, a.name, false)}>{a.name}</button>{/each}</p>{/if}
        </div>
        <!-- One's own crate says itself as the builder does (0.13, lib/CrateHead: one crate view, seen or made); a change
             there opens its edit mode with it. -->
        {#if crate && !crateEditing && !multi && !isPermanentCrate}<CrateHead {crate} name={title} />{/if}
        <!-- A ranked crate's fit (the owner, 2026-10-23): what it learned not to suggest; a tap corrects it. -->
        {#if crate && like && !multi}<AvoidLine {crate} name={suggestsFor?.name ?? title} round={saved} seed={like.item} onchange={() => saved++} />{/if}
      </header>
    {/if}

    {#if tab === 'export'}
      <ExportTab {ids} />
    {:else if tab === 'repair'}
      <RepairTab {ids} />
    {:else if tab === 'sync' && me.admin}
      <SyncTab {ids} />
    {:else if multi}
      <!-- Their columns' names once over all of them; each keeps its own order, so the names do not order. -->
      {#if cols.length}{@render columnHead(false)}{/if}
      {#each ids as sid, k (sid)}
        {@const s = sections[sid]}
        {@const count = shownPlaylists().find((x) => x.id === sid)?.count ?? 0}
        <!-- As the one list's: its filter and the page's words (the owner, 2026-11-02: it said 36 while 12 showed). -->
        {@const all = s && 'rows' in s ? s.rows : null}
        {@const left = all ? all.filter((r) => keeps(r) && matchesSearch(r.name ?? r.file, r.artist, r.album)) : null}
        <Section
          title={playlistName(sid)}
          dot={layerColor(k, ids.length)}
          count={all && left && left.length < all.length ? `${left.length.toLocaleString()} of ${plural(all.length, 'track')}` : playlistsKnown() ? plural(count, 'track') : ''} bind:open={() => !folded[sid], (v) => (folded[sid] = !v)} attach={fromAction(seen, () => sid)}>
          {#if s && 'error' in s}
            <p class="error" role="alert" {@attach shownLine(s.error, 'PlaylistView')}>{s.error}</p>
          {:else if !s}
            <PageLoading />
          {:else if !s.rows.length}
            <p class="empty">No tracks yet.</p>
          {:else}
            <ol class="rows" bind:clientWidth={listWidth}>
              {#each s.rows as r, i (i)}{#if keeps(r) && matchesSearch(r.name ?? r.file, r.artist, r.album)}{@render trackRow(r, s.source, playlistName(sid), s.rows, null, true, sid)}{/if}{/each}
            </ol>
          {/if}
        </Section>
      {/each}
    {:else if crateEditing}
      {#if crateDraft}
        {#key crateRead}
          <CrateEditor bind:conditions={crateDraft.conditions} bind:off={crateDraft.off} bind:total={crateTotal} names={crateDraft.names ?? {}} crate={builder?.id ?? null} name={crateDraft.name} sentence={crateStart.sentence ?? null} words={crateStart.words ?? ''} bind:named={crateNamed} />
        {/key}
      {:else if error}
        <p class="error" role="alert" {@attach shownLine(error, 'PlaylistView')}>{error}</p>
      {:else}
        <PageLoading />
      {/if}
    {:else if editing}
      <ol class="rows edit" class:dragging={!!reorder.drag}>
        {#each editing.rows as x, i (x.at)}
          {@const r = x.r}
          <li class:lifted={reorder.drag?.from === i} style:transform={reorder.drag ? `translateY(${reorder.offset(i)}px)` : null}>
            <SwipeBehind left={OUT_OF_PLAYLIST} />
            <Row
              size="large"
              title={r.name ?? r.file}
              sub={r.missing ? 'Missing file' : !r.id ? 'Not matched yet' : (r.artist ?? '')}
              off={!r.id || r.missing}
              attach={fromAction(swipe, () => ({ enabled: !reorder.drag && !editing!.saving, left: () => removeSwiped(i) }))}
            >
              {#snippet lead()}{@render cover(r, source)}{/snippet}
              {#snippet action()}
                <button class="tool" aria-label={`Remove ${r.name ?? r.file}`} onclick={() => removeAt(i)}><Icon name="close" size={22} /></button>
                <button
                  class="tool grip"
                  aria-label="Drag to reorder"
                  onpointerdown={(e) => reorder.down(e, i)}
                  onpointermove={reorder.move}
                  onpointerup={reorder.end}
                  onpointercancel={reorder.end}><Icon name="order" size={24} /></button
                >
              {/snippet}
            </Row>
          </li>
        {/each}
      </ol>
      {#if editing.removed.length}
        <h3 class="removed-head">Removed tracks</h3>
        <ol class="rows">
          {#each editing.removed as x (x.at)}
            <li>
              <Row size="large" title={x.r.name ?? x.r.file} sub={x.r.artist ?? ''} off>
                {#snippet lead()}{@render cover(x.r, source)}{/snippet}
                {#snippet action()}<button class="tool" aria-label={`Restore ${x.r.name ?? x.r.file}`} onclick={() => restore(x)}><Icon name="back" size={22} /></button>{/snippet}
              </Row>
            </li>
          {/each}
        </ol>
      {/if}
    {/if}

    {#if tab !== 'tracks' || multi || editing || crateEditing}
      <!-- another tab, the sections, or the edit list: above -->
    {:else if artist && artistShown.gone}
      <Notice text={artistShown.gone} />
      <!-- An artist forgotten, where their page is open: their tombstone's words (LVA.3, ENT.4), as a record gone says its own. -->
    {:else if label && labelShown.shown?.gone}
      <Notice text={labelShown.shown.gone} />
      <!-- A label forgotten, or never given, where its page is open: the server's words (LBL.9). -->
    {:else if label && !labelEntity && labelShown.shown?.error && !labelShown.shown.fetching}
      <Notice text={errorWords(labelShown.shown.error, "The label couldn't be read.")} onretry={() => labels.refused(label)} away="This label needs Cratarr." />
    {:else if error && (album || label)}
      <!-- Out of reach, a record this device holds nothing of (a record not had among them, PR01), or a label: it needs Cratarr. -->
      <Notice text={error} onretry={() => saved++} away={label ? 'This label needs Cratarr.' : 'This record needs Cratarr.'} />
    {:else if error}
      <p class="error" role="alert" {@attach shownLine(error, 'PlaylistView')}>{error}</p>
    {:else if label && labelEntity}
      <!-- A label's page (W11): its records by year, each opening its record. -->
      <LabelBody entity={labelEntity} searching={own} />
    {:else if artist && !artist.tracks && rows && artistHead}
      <!-- An artist's page (Symfonium's): their albums, what they appear on, their most played. -->
      <ArtistBody
        source={artist.source}
        name={artistName}
        id={artistHead.id ?? null}
        mbid={artistHead.mbid ?? null}
        searching={own}
        judged={heldHere(artist.source)}
        relations={artistEntity.shown?.entity?.properties?.relations ?? []}
        albums={artistHead.albums}
        appearsOn={artistHead.appears_on}
        top={topRows.length ? topList : undefined}
        ontracks={() => viewOver(artistSubject(artist.source, artist.name, true))}
        profile={shownProfile ? artistProfile : undefined}
        profileComing={prefs.profile && profileComing}
      />
      {#snippet artistProfile()}<ListProfile data={shownProfile!} fixed />{/snippet}
      {#snippet topList()}
        <ol class="rows">{#each topRows as r (r.id)}{@render trackRow(r, source, title, topRows, null, false)}{/each}</ol>
      {/snippet}
    {:else if waitSign.loader}
      <!-- The panel's list as a whole: its mark in the middle of the room under the header (F42). -->
      <Asking now room="page" />
    {:else if rows && !rows.length}
      {#if nothing}
        <NothingPopover anchor={nothing.anchor} said={nothing.said} chips={nothing.chips} onclearall={nothing.clearAll} more={nothing.more} />
      {:else}
        <!-- A record not had whose list is read: the standard loader saying what it reads (F6), holding no page, so its header,
             Want and About show at once and only its track list waits (PB1); else why it has none (F1). -->
        {@const place = emptyPlace(notHad && albumHead ? { ...albumHead, not_had: true } : {})}
        {#if 'reading' in place}<PageLoading held={false}><p class="opening">{place.reading}</p></PageLoading>{:else}<p class="empty">{place.line}</p>{/if}
        {#if notHad}{@render albumFoot()}{/if}
      {/if}
    {:else if nothing && shown && !shown.length}
      <!-- What it holds, every track kept out by its words or its filter: why, at what did it (decision 0095). -->
      <NothingPopover anchor={nothing.anchor} said={nothing.said} chips={nothing.chips} onclearall={nothing.clearAll} more={nothing.more} />
    {:else if rows && shown}
      {#if recordsView}
        <ListHead
          fields={recordFields}
          bind:value={() => recordSort.key, (v) => (prefs.crateRecordSort = { key: v as RecordOrder, down: recordSort.down })}
          bind:down={() => recordSort.down, (d) => (prefs.crateRecordSort = { key: recordSort.key, down: d })}
          count={plural(recordsTotal ?? records.length, 'record')}
          oncount={() => crate && setCrateView(crate, 'tracks')}
          countLabel="Show as tracks"
          selecting={!!selecting}
          onselect={() => (selecting ? (selecting = null) : startSelect())}
        />
        {#if recordCols.length}{@render recordHead()}{/if}
        <ol class="rows" class:selecting={!!selecting} bind:clientWidth={listWidth}>
          {#each records as rec (rec.key)}{@render recordRow(rec)}{/each}
        </ol>
      {:else}
      <ListHead
        fields={sortFields}
        bind:value={() => sortKey, (v) => setSort(v, sortDown)}
        bind:down={() => sortDown, (d) => setSort(sortKey, d)}
        bind:open={sortOpen}
        count={crate ? plural(total, 'track') : listCount({ notHad, shown: shownRows.length, playable: shownPlayable.length })}
        oncount={crate && !crateEditing ? () => crate && setCrateView(crate, 'records') : null}
        countLabel="Show as records"
        selecting={!!selecting}
        onselect={() => (selecting ? (selecting = null) : startSelect())}
      />
      {#if cols.length}{@render columnHead()}{/if}
      <ol class="rows" class:numbered={!!album} class:selecting={!!selecting} bind:clientWidth={listWidth}>
        {#if workLines && shown}
          {@const at = shown}
          {#each workLines as l, j (l.kind === 'work' ? `work ${l.at[0]}` : at[l.at].i)}{#if workDiscs?.has(j)}{@render discHead(workDiscs.get(j) ?? '')}{/if}{#if l.kind === 'work'}{@render workHead(l.work, l.rows)}{:else}{@render albumRow(l.row, at[l.at].i, shownRows, l.movement, discs?.numbers[at[l.at].i] ?? null)}{/if}{/each}
        {:else}
        {#each shown as x, k (x.i)}{#if album}{#if headings?.has(k)}{@render discHead(headings.get(k) ?? '')}{/if}{@render albumRow(x.r, x.i, shownRows, null, discs?.numbers[x.i] ?? null)}{:else}{@render trackRow(x.r, source, title, shownRows, x.i)}{/if}{/each}
        {/if}
      </ol>
      {/if}
      {#if crate && rows.length < total}<div class="loading" bind:this={more}><Asking size={40} now room="given" moving={loadingMore} said={`Reading more tracks: ${rows.length.toLocaleString()} of ${total.toLocaleString()}`} /></div>{/if}
      <!-- Each list's own kind of similar ones at its foot (the owner, 2026-10-23); a crate's once all its rows are in. -->
      <!-- One's own playlist: tracks to add to it (lib/SuggestedTracks; the owner, 2026-10-23). -->
      {#if !own}
      {#if p && !multi && p.mine !== false}<SuggestedTracks id={p.id} name={p.name} count={shownList.count} />{/if}
      {#if p && !multi}<SimilarLists kind="playlist" id={p.id} />{/if}
      {#if crate && !seeded(crate) && !crateEditing && rows.length >= total}<SimilarLists kind="crate" id={crate} />{/if}
      {/if}
      {@render albumFoot()}
    {:else}
      <PageLoading />
    {/if}
      <!-- On a phone, over the page: the global results at the end of this list (decision 0072). -->
    {#if (handed || full) && everywhere()}<GlobalResults />{/if}
  </div>

  {#if selecting}
    <SelectBar label="Selected tracks" count="{selecting.size}/{shown?.length ?? 0}" onclose={() => (selecting = null)} every={{ all: !!shown?.length && selecting.size === shown.length, onall: () => selectWhich('all'), onnone: () => selectWhich('none') }}>
        <button class="icon" aria-label="Play" title="Play" disabled={!ticked.length} onclick={() => actOnTicked('play')}><Icon name="play" size={24} /></button>
        <button class="icon" aria-label="Play next" title="Play next" disabled={!ticked.length} onclick={() => actOnTicked('next')}><Icon name="playNext" size={24} /></button>
        <button class="icon" aria-label="Add to queue" title="Add to queue" disabled={!ticked.length} onclick={() => actOnTicked('last')}><Icon name="listAdd" size={24} /></button>
        <button class="icon" class:fav={tickedFav} aria-pressed={tickedFav} aria-label="Favourite" title="Favourite" disabled={!ticked.length} onclick={favouriteTicked}
          ><Icon name="heart" size={24} /></button
        >
        <!-- The menu of what is ticked, at the far right (decision 0058: Add to playlist, Download…; Remove from
             or Exclude from where the rows' own menus have them). -->
        <button class="icon" aria-label="Menu of the ticked tracks" title="More" disabled={!ticked.length} onclick={() => (tickedMenu = { rows: ticked, tracks: tracksOf(ticked) })}
          ><Icon name="moreVert" size={24} /></button
        >
    </SelectBar>
  {/if}
</section>

<!-- An album's foot, under its tracks (a record not had's under its track list's place too, while it waits: PB1). -->
{#snippet albumFoot()}
  {#if album && albumHead && !offServer}
    <!-- As Symfonium's album: the artist's other albums, the similar ones, then About; seen through a search, its
         About only. -->
    {#if !own}
      <!-- One row per artist chip, in the chips' order, each leaving out what a row above shows (MORE, lib/albumMore). -->
      {@const by = moreArtists(albumChipsShown, listedHere?.a.artists?.[0]?.name ?? mainArtist(albumHead.artist))}
      {#each by as artist, i (artist.ask ?? artist.label)}<AlbumMore source={album.source} album={album.id} {artist} above={by.slice(0, i)} />{/each}
      {#if !notHad}<SimilarAlbums source={album.source} album={album.id} />{/if}
    {/if}
    {#if notHad}
      <AlbumAbout source={album.source} album={album.id} genres={listGenres ?? []} words={albumHead.words} year={albumHead.year} provider={null} more={albumHead} labels={albumHead.labels ?? []} sources={headSources} again={saved} onsaved={() => saved++} />
    {:else}
      <AlbumAbout source={album.source} album={album.id} genres={listGenres ?? []} words={albumHead.words} year={albumHead.year} added={albumHead.added} played={albumHead.played} plays={albumHead.plays} provider={provider} labels={albumHead.labels ?? []} sources={headSources} again={saved} onsaved={() => saved++} />
    {/if}
  {/if}
  {#if album && albumHead && album.source === BANDCAMP}
    <!-- A Bandcamp album's About (the owner, 2026-10-25: "as much as our own panel"): what its page says, its label opening
         the one label of its name (F9 (c)). -->
    <AlbumAbout
      source={album.source}
      album={album.id}
      genres={listGenres ?? []}
      year={albumHead.year}
      provider={{ server: 'Bandcamp', libraries: [] }}
      more={albumHead}
      labels={albumHead.labels ?? []}
    />
  {/if}
{/snippet}

<!-- The Info tab's part for one playlist: how focused it is, and its closest playlists as large rows (a tap views one). -->
<!-- A track's row: a tap plays its playlist (`name`, these rows) from it, a swipe right plays it next, a swipe left takes
     it out of its crate or playlist, a long-press is its menu, the heart adds it to playlists. -->
<!-- The list's column names over its tracks (decision 0042): a row of the same shape, so they line up. A tap on one
     orders the list by it where the list has an order of its own to change (`sorts`). -->
{#snippet columnHead(sorts = true)}
  <div class="column-head">
    <!-- Its end as wide as its rows' (rowEnd: the heart and the menu, the tick while selecting, nothing for the
         device's own music), so the columns share out the same room and line up (the owner, 2026-10-23). -->
    <Row size="large" as="div" head title="Title" count="Length" cells={sorts ? headCells : cols.map((c) => ({ ...c, text: c.label }))} sorts={sorts ? trackHeads : undefined} action={onDevice && !isServerSource(source) ? undefined : endSpace}>
      {#snippet lead()}<span class="cover-space"></span>{/snippet}
    </Row>
  </div>
{/snippet}

<!-- A crate's records as a table: their column names, as the Library's records table and every list's head. -->
{#snippet recordHead()}
  <div class="column-head">
    <Row size="large" as="div" head title="Title" cells={recordHeadCells} sorts={recordHeads}>
      {#snippet lead()}<span class="cover-space"></span>{/snippet}
      {#snippet action()}<span></span>{/snippet}
    </Row>
  </div>
{/snippet}

<!-- `columns`: its list's columns where it has room (a short list of top tracks has none). `name`: its list as shown;
     `listId`: its list as Cratarr knows it. -->
{#snippet trackRow(r: PlaylistRow, src: string, name: string, list: PlaylistRow[], i: number | null = null, columns = true, listId = id)}
  {@const ok = !!r.id && !r.missing}
  {@const here = ok && !!np && np.id === r.id}
  {@const out = selecting ? null : outOf(r, listId)}
  <li class:now={here} class:ticked={!!selecting && i !== null && selecting.has(i)} data-track={r.id || undefined}>
    <SwipeBehind right={ok ? PLAY_NEXT : null} left={out ? (crate ? OUT_OF_CRATE : OUT_OF_PLAYLIST) : null} />
    <Row
      size="large"
      title={r.name ?? r.file}
      active={ok && !selecting && isMarked(r)}
      count={r.duration_secs ? clockText(r.duration_secs) : undefined}
      cells={columns ? cellsOf(r) : undefined}
      off={!ok || awayDim(r, src)}
      disabled={!ok}
      onclick={() => (selecting && i !== null ? tick(i) : playAlone(name, src, r))}
      attach={fromAction(swipe, () => ({ enabled: !selecting, right: ok ? () => playNext(r, src) : null, left: out }))}
      attachMain={fromAction(longpress, () => () => {
        if (onDevice && !isServerSource(src)) return;
        // In select mode it asks what to tick; else the track's menu (decision 0058: Select is the header's), a line with no
        // playable file its line's (TK8).
        if (selecting && i !== null) selectSheet = ok;
        else if (ok) trackMenu = { track: asTrack(r, src), start: 'menu', outs: menuOuts(out, name), list: isPlaylist(listId) ? listId : undefined, startHere: () => playFrom(name, src, list, r) };
        else rowMenu(r, src, out, name, listId);
      })}
    >
      {#snippet lead()}{@render cover(r, src, here)}{/snippet}
      {#snippet badges()}{#if ok && album && r.has_versions && !selecting && offers('other_versions')}{@render versionsMark(r, src)}{/if}{/snippet}
      {#snippet sub()}
        {#if r.missing}Missing file{:else if !r.id}Not matched yet{:else if artist}{#if !(columns && shows('album'))}<span class="artist">{r.album ?? ''}</span>{/if}{#if r.year && !(columns && shows('year'))}<span class="album">{r.year}</span>{/if}{:else}<span class="artist">{r.artist ?? ''}</span>{#if r.album && !(columns && shows('album'))}<span class="album">{r.album}</span>{/if}{/if}
      {/snippet}
      {#snippet action()}{#if ok}{@render rowEnd(r, src, i, out, name, listId, () => playFrom(name, src, list, r))}{:else if isPlaylist(listId) && !selecting}<button class="tool" aria-label={`Menu of ${r.name ?? r.file}`} onclick={() => rowMenu(r, src, out, name, listId)}><Icon name="moreVert" size={22} /></button>{/if}{/snippet}
    </Row>
  </li>
{/snippet}

<!-- A track's row ends in its heart (as the queue's rows: a tap its playlists, a long press its sheet, lib/HeartSheet;
     not for the device's own music) and ⋮ (its menu, Symfonium's), or in select mode in its tick. -->
{#snippet endSpace()}<span class="end-space" class:ticking={!!selecting}></span>{/snippet}

{#snippet rowEnd(r: PlaylistRow, src: string, i: number | null, out: (() => 'away') | null = null, list = '', listId = '', startHere: (() => void) | undefined = undefined)}
  {#if suggestsFor && !selecting && r.id}
    <!-- A playlist's suggestions (lib/SuggestedTracks): turned down, or added to it. -->
    <button class="tool" aria-label="Not for {suggestsFor.name}" onclick={() => suggestion(r, src, false)}><Icon name="close" size={20} /></button>
    <button class="tool add" aria-label="Add to {suggestsFor.name}" onclick={() => suggestion(r, src, true)}><Icon name="plus" size={22} /></button>
  {:else if selecting && i !== null}
    <button class="tool tick" class:on={selecting.has(i)} role="checkbox" aria-checked={selecting.has(i)} aria-label={`Select ${r.name ?? r.file}`} onclick={() => tick(i)}
      ><ChoiceMark kind="several" on={selecting.has(i)} /></button
    >
  {:else if isServerSource(src)}
    <!-- A server's track (decision 0098): its menu, with its heart and that server's playlists. -->
    <button class="tool" aria-label={`Menu of ${r.name ?? r.file}`} onclick={() => (trackMenu = { track: asTrack(r, src), start: 'menu', startHere })}><Icon name="moreVert" size={22} /></button>
  {:else if !offServer}
    <RowHeart
      source={src}
      id={r.id!}
      name={r.name ?? r.file}
      artist={r.artist}
      album={r.album_id ?? null}
      outs={crateExcludes(out, r)}
      onopen={() => (trackMenu = { track: asTrack(r, src), start: 'lists' })}
    />
    <button class="tool" aria-label={`Menu of ${r.name ?? r.file}`} onclick={() => rowMenu(r, src, out, list, listId, startHere)}
      ><Icon name="moreVert" size={22} /></button
    >
  {/if}
{/snippet}

<!-- An album's track (Symfonium's album screen): its number (the playing one's dots instead), the title, and the artist
     only when it is not the album's; the cover is the header's. -->
<!-- A work's heading over its movements (0.12, decision 0086): its name, Play for the whole work, and its menu (a
     long-press, a right-click or ⋮: Play, Play next, Add to queue, Go to the work; the owner, 2026-10-30). -->
{#snippet workHead(work: { mbid: string; title: string }, list: PlaylistRow[])}
  <li class="work-head" use:longpress={() => (workMenu = { ...work, ids: workIds(list) })}>
    <span class="work-title">{work.title}</span>
    <button class="tool" aria-label="Play {work.title}" onclick={() => playWork(work.title, list)}><Icon name="play" size={22} /></button>
    <button class="tool" aria-label="{work.title}: its menu" onclick={() => (workMenu = { ...work, ids: workIds(list) })}><Icon name="moreVert" size={22} /></button>
  </li>
{/snippet}

<!-- `movement`: the track is a movement under its work's heading, named by its movement only. -->
{#snippet discHead(label: string)}
  <li class="disc-head"><span class="disc-title">{label}</span></li>
{/snippet}

{#snippet albumRow(r: PlaylistRow, i: number, list: PlaylistRow[], movement: string | null = null, n: number | null = null)}
  {@const ok = !!r.id && !r.missing}
  {@const here = ok && !!np && np.id === r.id}
  <li class:now={here} class:ticked={!!selecting && selecting.has(i)} class:movement={movement !== null} data-track={r.id || undefined}>
    <SwipeBehind right={PLAY_NEXT} />
    <Row
      size="large"
      title={movement ?? r.name ?? r.file}
      active={ok && !selecting && isMarked(r)}
      sub={albumRowSub(r, notHad, albumHead)}
      count={r.duration_secs ? clockText(r.duration_secs) : undefined}
      off={!ok}
      disabled={!ok}
      onclick={() => (selecting ? tick(i) : playAlone(title, source, r))}
      attach={fromAction(swipe, () => ({ enabled: ok && !selecting, right: () => playNext(r, source) }))}
      attachMain={fromAction(longpress, () => () => ok && !onDevice && (selecting ? (selectSheet = true) : startSelect(i)))}
    >
      {#snippet lead()}
        <span class="num">{#if here}<span class="dots" role="img" aria-label="Playing"><PlayingDots still={paused()} /></span>{:else}{n ?? i + 1}{/if}</span>
      {/snippet}
      {#snippet action()}{#if ok}{@render rowEnd(r, source, i, null, title, id, () => playFrom(title, source, list, r))}{/if}{/snippet}
    </Row>
  </li>
{/snippet}

<!-- A crate's record (0.10, lib/crateRecords): its album's cover, title, artist and how much of it the crate holds; a
     tap opens its crate tracks in a sheet (in select mode ticks them all), a long press or its menu button its menu. -->
{#snippet recordRow(rec: CrateRecord)}
  {@const first = rows![rec.at[0]]}
  {@const all = !!selecting && rec.at.every((i) => selecting!.has(i))}
  <li class:ticked={all}>
    <Row
      size="large"
      title={rec.title || 'Unknown album'}
      cells={recordCols.length ? recordCells(rec) : undefined}
      label={selecting ? `${all ? 'Untick' : 'Tick'} ${rec.title}` : `Open ${rec.title}`}
      onclick={() => (selecting ? tickRecord(rec) : (recordOpen = rec.key))}
      attachMain={fromAction(longpress, () => () => (selecting ? (selectSheet = true) : (recordMenu = rec)))}
    >
      {#snippet lead()}{#if first}{@render cover(first, source)}{/if}{/snippet}
      {#snippet sub()}<span class="artist">{rec.artist ?? ''}</span>{#if !recordCols.some((c) => c.id === 'tracks')}<span class="album">{holdsLine(rec.at.length, albumTotal(rec))}</span>{/if}{/snippet}
      {#snippet action()}
        {#if selecting}
          <button class="tool tick" class:on={all} role="checkbox" aria-checked={all} aria-label={`Select ${rec.title}`} onclick={() => tickRecord(rec)}
            ><ChoiceMark kind="several" on={all} /></button
          >
        {:else}
          <button class="tool" aria-label={`Menu of ${rec.title}`} onclick={() => (recordMenu = rec)}><Icon name="moreVert" size={22} /></button>
        {/if}
      {/snippet}
    </Row>
  </li>
{/snippet}

<!-- An album's track with other recordings of its work (0.10): a quiet mark after its title, a tap its track menu's
     Other versions (the menu's ⋮ reaches them too, for a keyboard). -->
{#snippet versionsMark(r: PlaylistRow, src: string)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <span
    class="versions-mark"
    role="img"
    aria-label="Other versions"
    title="Other versions"
    onclick={(e) => {
      e.stopPropagation();
      trackMenu = { track: asTrack(r, src), start: 'versions' };
    }}><Icon name="music" size={13} /></span
  >
{/snippet}

{#snippet cover(r: PlaylistRow, src: string, here = false)}
  <TrackCover src={r.id && !r.missing ? coverUrl({ source: src, id: r.id, album_id: r.album_id }) : null} playing={here} paused={paused()} />
{/snippet}

{#if menuOpen && selected.length}
  <PlaylistMenu
    playlists={selected}
    downloadable={inApp && selected.length === 1 && playable.length ? tracksOf(playable) : null}
    keepFrom={inApp && selected.length === 1 && source ? source : null}
    start={menuStart}
    ondeleted={() => (editing = null)}
    onedit={!album && !artist && !offServer && p && p.mine !== false && rows && !editWaits ? startEdit : null}
    onclose={() => {
      menuOpen = false;
      menuStart = 'menu';
    }}
  />
{/if}
{#if selectSheet}
  <SelectSheet onall={() => selectWhich('all')} onnone={() => selectWhich('none')} onothers={() => selectWhich('others')} onclose={() => (selectSheet = false)} />
{/if}
{#if tickedMenu}
  {@const away = tickedOuts(tickedMenu.rows)}
  <SelectionMenu title={plural(tickedMenu.tracks.length, 'track')} tracks={tickedMenu.tracks} outs={away} onclose={() => ((tickedMenu = null), (selecting = null))} />
{/if}
{#if openRecord}
  {@const rec = openRecord}
  <RecordSheet
    {source}
    title={rec.title || 'Unknown album'}
    by={rec.artist}
    chips={[rec.artist ?? '', holdsLine(rec.at.length, albumTotal(rec))].filter(Boolean)}
    items={recordShown}
    onmenu={(r) => (trackMenu = { track: asTrack(r, source), start: 'menu', outs: menuOuts(null, title) })}
    onclose={() => (recordOpen = null)}
  />
{/if}
{#if recordMenu}
  {@const rec = recordMenu}
  {@const rs = recordRows(rec)}
  {@const away = tickedOuts(rs)}
  <SelectionMenu
    title={rec.title || 'Unknown album'}
    chips={[rec.artist ?? '', holdsLine(rec.at.length, albumTotal(rec))].filter(Boolean)}
    tracks={tracksOf(rs.filter((r) => r.id && !r.missing))}
    album={rec.albumId ? () => viewOver(albumSubject(source, rec.albumId!)) : null}
    albumType={rs.find((r) => r.album_type)?.album_type ?? null}
    albumSecondary={rs.find((r) => r.album_type)?.album_secondary ?? []}
    outs={away}
    onclose={() => (recordMenu = null)}
  />
{/if}
{#if badgeMenu}
  <SubjectMenu subject={badgeMenu} from={badgeFrom} onclose={() => ((badgeMenu = null), (badgeFrom = null))} />
{/if}
{#if crateMenuOpen && crate}
  <CrateMenu id={crate} onclose={() => (crateMenuOpen = false)} onsave={() => (making = { name: '', saving: false })} />
{/if}
{#if trackMenu}
  <TrackMenu
    track={trackMenu.track}
    start={trackMenu.start}
    outs={trackMenu.outs}
    crate={crateEditing ? null : crate}
    opened={trackMenu.list ? { from: 'playlist', in: trackMenu.list } : album ? { from: 'library' } : null}
    line={trackMenu.line ?? null}
    startHere={trackMenu.startHere ?? null}
    onclose={() => (trackMenu = null)}
  />
{/if}
{#if workMenu}{@const w = workMenu}<WorkMenu mbid={w.mbid} title={w.title} ids={w.ids} onopen={() => (workOpen = { mbid: w.mbid, title: w.title })} onclose={() => (workMenu = null)} />{/if}
{#if workOpen}<WorkSheet mbid={workOpen.mbid} title={workOpen.title} onclose={() => (workOpen = null)} />{/if}
{#if excludedOpen}
  <ExcludedSheet onchange={() => saved++} onclose={() => (excludedOpen = false)} />
{/if}
{#if leftOutOpen && crate}
  <ExcludedSheet {crate} onchange={() => saved++} onclose={() => (leftOutOpen = false)} />
{/if}
{#if artistMenuOpen && artist}
  <ArtistMenu
    source={artist.source}
    name={artistName}
    id={artistHead?.id ?? null}
    cover={heroArt[0] ?? null}
    albums={artistHead?.albums.length ?? 0}
    tracks={tracksOf(playable)}
    favorite={artistFav}
    ontogglefavorite={toggleArtistFavorite}
    onact={(mode) => act(mode)}
    onradio={port().radio && artist.source === 'cratarr' ? artistRadio : undefined}
    onclose={() => (artistMenuOpen = false)}
  />
{/if}
{#if creditSheet}
  <HandCreditSheet {...creditSheet} onclose={() => (creditSheet = null)} />
{/if}
{#if labelMenuOpen && label}
  <LabelSheet id={label} from="label" onclose={() => (labelMenuOpen = false)} />
{/if}
{#if flowMenu}
  {@const m = flowMenu}
  {#if opensRecord(source)}<RecordMenu id={m.id} from="crate" title={m.title} credit={m.artist} onclose={() => (flowMenu = null)} />
  {:else}<AlbumMenu {source} album={m} onclose={() => (flowMenu = null)} />{/if}
{/if}
{#if bandcampCandidates}
  <!-- A Bandcamp credit's name shared on MusicBrainz (BCA.5): which artist it is, one tap keeping that one for every account
       (BCA.8) and opening them by their id. -->
  <MenuSheet label="Which artist" title="Which artist is it?" onclose={() => (bandcampCandidates = null)}>
    {#each bandcampCandidates as c (c.mbid)}
      <MenuEntry
        icon="user"
        label={candidateLine(c)}
        onclick={() => {
          bandcampCandidates = null;
          if (album)
            pickCredit(previewPage(album.id) ?? '', c.mbid)
              .then(() => openArtistPage({ mbid: c.mbid, name: c.name }))
              .catch((e) => toast.fail(e, "It couldn't be chosen"));
        }}
      />
    {/each}
  </MenuSheet>
{/if}
{#if bandcampMenuOpen && album && albumHead}
  <BandcampAlbumMenu album={{ id: album.id, title: albumHead.title, artist: albumHead.artist }} tracks={tracksOf((rows ?? []).filter((r) => r.id && !r.missing), BANDCAMP)} onclose={() => (bandcampMenuOpen = false)} />
{/if}
{#if problemOpen && problemFinding && album}
  <!-- Its health line opened in place (F28): mounted here, as its menu is. -->
  <RecordProblemSheet
    finding={problemFinding}
    problem={problemOpen.key}
    title={problemOpen.title}
    here={album.id}
    failed={recordHealth?.failed ?? null}
    onretry={() => healthAgain++}
    onclose={() => (problemOpen = null)}
    onchanged={() => healthAgain++}
  />
{/if}
{#if albumMenuOpen && album}
  {#if opensRecord(album.source)}<RecordMenu id={album.id} from="page" opener={openerOf(viewedBelow(), pageHere(), pageView.query.trim() !== '')} {title} credit={albumHead?.artist ?? null} onresumegone={() => (resumeAt = null)} onclose={() => (albumMenuOpen = false)} />
  {:else}<AlbumMenu
    source={album.source}
    album={listedHere?.a ?? { id: album.id, title, artist: albumHead?.artist ?? null }}
    cover={covers[0] ?? null}
    tracks={rows ? tracksOf(playable) : null}
    genres={listGenres}
    viewable={false}
    onresumegone={() => (resumeAt = null)}
    onclose={() => (albumMenuOpen = false)}
  />{/if}
{/if}


<style>
  .view {
    /* The top bar floats over the cover. */
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    /* As the navigation beside the page. */
    background: var(--surface);
  }

  /* Finamp's app bar: no title (the name is in the header), back on the left, the menu on the right. */
  .bar {
    flex: none;
    display: flex;
    justify-content: space-between;
    padding: 4px 4px 0;
  }

  .end {
    display: flex;
    align-items: center;
  }

  /* Another view's bar: back, its name over the playlists', the place. */
  .bar.sub {
    align-items: center;
    gap: 12px;
    padding: 8px 8px 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .subtitle {
    flex: 1;
    min-width: 0;
  }

  .subtitle h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .subtitle p {
    margin: 2px 0 0;
    overflow: hidden;
    color: var(--muted);
    font-size: 14px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Edit mode's Save (in its floating glass): the accent, as a filled round. Cancel in red once there is something to
     lose. */
  .icon.save {
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
  }

  .icon.destructive {
    color: var(--danger-ink);
  }

  /* Finamp's playlist heart: filled when it is a favourite; the pin filled when pinned. */
  .icon.fav :global(svg) {
    fill: currentColor;
  }

  /* The narrowest panel: the place button a little closer, so the bar's buttons fit on one line. */
  @container (max-width: 299px) {
    .bar :global(.place) {
      width: 42px;
    }
  }

  /* Edit mode's Cancel and Save, where ✕ and the menu are otherwise. */
  .barbtn {
    min-height: 40px;
    margin: 4px 8px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .barbtn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  /* Cancel and Save are icons (their labels on a long-press, lib/labels). */
  .barbtn.iconic {
    padding: 0 10px;
  }

  .barbtn.save {
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 600;
  }

  .barbtn:disabled {
    opacity: 0.6;
  }

  .versions-mark {
    display: flex;
    flex: none;
    padding: 4px;
    margin: -4px 0;
    opacity: 0.65;
  }

  .tool {
    flex: none;
    display: grid;
    place-items: center;
    width: 40px;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    cursor: pointer;
  }

  .grip {
    cursor: grab;
    touch-action: none;
  }

  .rows.edit.dragging li {
    transition: transform 200ms ease;
  }

  .rows.edit.dragging li.lifted {
    z-index: 1;
    transition: none;
  }

  /* The name in edit mode: the title as it is, with a caret once tapped (no field around it); all of it shows while
     it is being written. */
  h2.editable {
    cursor: text;
    outline: none;
  }

  /* A new crate's name before it has one. */
  h2.editable:empty::before {
    content: attr(data-placeholder);
    color: var(--muted);
  }

  .name-row {
    display: flex;
    align-items: flex-start;
    min-width: 0;
  }

  .name-row h2 {
    flex: 0 1 auto;
    min-width: 0;
  }

  .name-pen {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 24px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-ink);
    cursor: pointer;
  }

  /* While it saves the name is not written in. */
  h2.editable.saving {
    pointer-events: none;
  }

  h2.editable:focus {
    display: block;
    overflow: visible;
  }

  /* Make playlist's name field, in place of the info beside the cover. */
  .info.fields {
    justify-content: center;
    gap: 8px;
  }

  .field {
    display: grid;
    gap: 4px;
    padding: 0 6px;
    font-size: 13px;
    color: var(--muted);
  }

  .field input {
    min-height: 40px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: 15px;
  }

  .removed-head {
    margin: 16px 16px 4px;
    font-size: 14px;
    font-weight: 500;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: inherit;
    cursor: pointer;
  }

  /* On the pill's glass (its heart and menu once the row has scrolled away): the pill's own buttons' size, so its glass
     is the left one's height and the two line up (the owner, 2026-11-02: "not perfectly aligned vertically"). */
  .icon.on-glass {
    height: 44px;
    border-radius: 22px;
  }

  /* The pencil while the tracks load: in its place, not yet usable. */
  .icon:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .scroll {
    /* What the action bar's offset is measured in. */
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    /* On a phone the mini-player floats over the end of the list (as Finamp's now-playing bar): room to scroll past it. */
    padding-bottom: calc(32px + var(--mini-h, 0px) + env(safe-area-inset-bottom));
    /* What scrolls to a track stops clear of what is drawn over the list (lib/reveal): the bar and a mini-player along
       the top, the glass under them; the mini-player and the glass along the foot. */
    scroll-padding-top: calc(var(--bar-top, 0px) + var(--mini-top, 0px) + var(--glass-top) + var(--gutter-y));
    scroll-padding-bottom: calc(var(--mini-h, 0px) + var(--glass-bottom) + env(safe-area-inset-bottom) + var(--gutter-y));
  }

  /* Never wider than the panel (as the tabs and their content below): its one column is the panel's width at most,
     not what its widest part would like. */
  .head {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    padding: 0 8px 8px;
  }

  /* The cover beside the info, as Finamp's header: 125 px, corners 4. */
  .top {
    display: flex;
    gap: 4px;
  }

  .art {
    flex: none;
    width: 125px;
    height: 125px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--bg);
  }

  .art.mosaic {
    display: grid;
    grid-template: 1fr 1fr / 1fr 1fr;
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding-bottom: 2px;
  }

  h2 {
    display: -webkit-box;
    overflow: hidden;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    margin: 0;
    padding: 0 6px 6px;
    font-size: 17px;
    font-weight: 500;
    line-height: 1.25;
  }

  .genres button {
    display: inline-block;
    margin: 2px 4px 2px 0;
    padding: 1px 8px;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--text) 10%, transparent);
    color: inherit;
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .dead {
    color: var(--danger-ink);
  }

  .tool.add {
    color: var(--accent-ink);
  }

  /* The record's state line (decision 0092): its act in the accent, its meter beside while it writes. */
  .left-out .act {
    color: var(--accent-ink);
    font-weight: 600;
  }

  .left-out.warn {
    color: var(--warn, #e0a23a);
  }

  .left-out:disabled {
    cursor: default;
  }

  .files-meter {
    display: inline-block;
    width: 64px;
    height: 4px;
    margin-left: 6px;
    overflow: hidden;
    border-radius: 2px;
    background: color-mix(in srgb, var(--text) 12%, transparent);
  }

  .files-meter i {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .left-out {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    /* A button centres its text; a line that wraps reads from the left as the page's other lines do (F36). */
    text-align: start;
    cursor: pointer;
  }

  /* The list's column names (decision 0042): in from the sides as a track's row is, a cover's room in front. */
  .column-head {
    padding: 0 8px;
  }

  .cover-space {
    display: block;
    width: 60px;
  }

  /* The head's end: a row's heart (36 px), the gap (6 px) and its menu (40 px); while selecting, the tick (40 px). */
  .end-space {
    display: block;
    width: 82px;
  }

  .end-space.ticking {
    width: 40px;
  }

  /* The tempo spread in the header, under the genres (decision 0041), first in it for the wide panel's flow: last here by
     its order; what is missing stays under it. */
  .head-spread {
    order: 1;
    align-self: stretch;
    width: 100%;
    margin: 6px 0 2px;
  }

  .meta-main {
    display: contents;
  }

  .meta .missing {
    order: 1;
  }

  /* A wide panel (one over the page, or dragged wide): the spread at the header's right, its top level with the name's,
     so the header is no taller than what it says; it narrows with the panel (its widest: lib/Spread). */
  @container (min-width: 640px) {
    /* An artist's profile goes beside their albums there (lib/ArtistBody), not in the header. */
    .head-spread.artist-head {
      display: none;
    }

    /* With its profile, what it says flows around it (the owner: "Flow around"): the profile at the right, as wide as its
       column was, the lines beside it short and below it the whole width, again as it folds or the panel narrows. */
    .meta:has(.head-spread:not(.artist-head)) {
      display: flow-root;
    }

    /* Its rows the header's whole width, as a block's: the grids' start (justify-items, which a browser now applies to a block's
       children too) sized them to the widest row, so a row below a short profile ran no wider than one beside it. */
    .meta:has(.head-spread:not(.artist-head)),
    .meta:has(.head-spread:not(.artist-head)) .meta-main {
      justify-items: normal;
    }

    .meta:has(.head-spread:not(.artist-head)) .meta-main {
      display: block;
    }

    .meta:has(.head-spread:not(.artist-head)) .meta-main:not(:last-child) {
      margin-bottom: 8px;
    }

    .meta:has(.head-spread:not(.artist-head)) .meta-main > :not(:first-child) {
      margin-top: 8px;
    }

    /* What stood alone on its line still does, no wider than itself. */
    .meta:has(.head-spread:not(.artist-head)) .meta-main > :is(button, span) {
      display: flex;
      width: fit-content;
      max-width: 100%;
    }

    .meta-main {
      display: grid;
      justify-items: start;
      gap: 8px;
    }

    .head-spread {
      float: right;
      width: max(280px, calc(100% - clamp(220px, 28cqi, 400px) - 32px));
      margin: 4px 0 8px 32px;
    }

    /* Beside the name nothing is above the profile: no line over it (the owner, 2026-10-24). */
    .head-spread :global(.profile > .rule) {
      display: none;
    }
  }

  .note {
    margin: 4px 8px;
    color: var(--muted);
    font-size: 13px;
  }

  /* Several playlists on Tracks: a section each, its header folding it. */
  /* Finamp's track rows: 70 px (a 60 px tile and a gap), a 60 px cover with corners 8, two lines of title. */
  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li {
    position: relative;
    height: 70px;
    padding: 6px 8px 0;
    box-sizing: border-box;
    /* Only rows on screen are drawn (a 500-track playlist shows fast). */
    content-visibility: auto;
    contain-intrinsic-size: auto 70px;
    /* The row is opaque over what its swipe shows. */
    --row-bg: var(--surface);
  }

  /* The playing track: tinted in the cover's colour (Finamp: primary at 30–35 %). */
  .rows li.now {
    --row-bg: color-mix(in srgb, var(--art-accent, var(--accent)) 32%, var(--surface));
  }

  /* A ticked track: the whole row lighter, its tick included (edge to edge as the row is). */
  .rows li.ticked {
    --row-bg: color-mix(in srgb, var(--text) 10%, var(--surface));
  }

  /* Finamp's track line under the title: the artist, then the album lighter. */
  .rows :global(.row .sub) {
    color: inherit;
  }

  .artist {
    opacity: 0.75;
  }

  .album {
    margin-left: 10px;
    font-weight: 300;
    opacity: 0.6;
  }

  /* Symfonium's floating pills, over the cover and the list scrolling under them. */
  .pills {
    position: absolute;
    inset: 0 0 auto;
    z-index: 3;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    padding: 6px 8px 0;
    pointer-events: none;
  }

  /* Every part on it takes taps, another component's too (the left glass is lib/NavigationControls since 0.14: scoped,
     `*` matched only this component's own, and the glass let taps through on the tablet: the owner, 2026-11-03). */
  .pills > :global(*) {
    pointer-events: auto;
  }


  .pills .end {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  /* The row's actions once it is under the glass: an extension of the left glass beside Back and Home (lib/
     NavigationControls: the glass stretched), its buttons as theirs. */
  .gained {
    display: flex;
    flex: none;
    padding: 2px 2px 2px 0;
  }

  /* None of them shown (no room, the search open): no extension. */
  .gained:not(:has(button:not([data-row-gone]))) {
    display: none;
  }

  .gained button {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 22px;
    background: none;
    color: inherit;
    cursor: pointer;
  }

  /* Back and ✕ (lib/ContentControls's look). */
  .navpill {
    display: flex;
    padding: 2px;
    border-radius: 26px;
    background: var(--float-bg);
    -webkit-backdrop-filter: var(--float-blur);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--island-ring), 0 2px 12px rgb(0 0 0 / 0.3);
  }

  .navpill button {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 22px;
    background: none;
    color: inherit;
    cursor: pointer;
  }

  .pills .end :global(.place) {
    border-radius: 50%;
    background: var(--float-bg);
    -webkit-backdrop-filter: var(--float-blur);
    backdrop-filter: var(--float-blur);
  }

  /* The cover, edge to edge as Symfonium's; beside the page never so tall that the tracks drop out of sight. Its foot
     fades into the panel, where the action bar sits. */
  /* Its own search (`own`): the cover, the action bar and the title's header set aside while it narrows. */
  .scroll.own > .hero,
  .scroll.own > .actbar {
    display: none;
  }

  /* With no cover to start under, the list starts under the glass. */
  .scroll.own {
    padding-top: calc(var(--bar-room, 0px) + var(--mini-top, 0px) + var(--glass-top) + 4px);
    scroll-padding-top: calc(var(--bar-room, 0px) + var(--mini-top, 0px) + var(--glass-top) + var(--gutter-y));
  }

  .hero {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    max-height: 60vh;
    overflow: hidden;
    background: var(--bg);
  }

  /* The photo behind every flow, under a veil (Settings › Appearance; the owner, 2026-10-26), once it is in (App); till
     then the page's own ground, never a grey canvas (the owner, 2026-10-27). A crate's coverflow takes the whole header;
     the fade only under the action bar, so the front cover can use the height (lib/CoverFlow keeps it above). */
  :global(:root[data-flow-photo]) .hero.flowing {
    background:
      linear-gradient(to bottom, rgb(0 0 0 / 0.35), rgb(0 0 0 / 0.55)),
      var(--flow-photo) center 20% / cover no-repeat,
      var(--bg);
  }

  .hero.flowing::after {
    height: 72px;
  }

  .hero.mosaic {
    display: grid;
    grid-template: 1fr 1fr / 1fr 1fr;
  }

  /* Nothing with a cover (a new crate, say): a band with the stand-in (lib/Cover). */
  .hero.bare {
    aspect-ratio: auto;
    height: 168px;
  }

  /* Edit mode's Change image (and Remove), in the middle of the cover's place. */
  .art-tools {
    position: absolute;
    inset: 0;
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    align-content: center;
    gap: 8px;
    padding: 16px;
  }

  .art-tool {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 0 16px;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    color: var(--text);
    font: inherit;
    font-size: 14px;
    cursor: pointer;
    backdrop-filter: blur(6px);
  }

  .hero::after {
    content: '';
    position: absolute;
    inset: auto 0 0;
    height: 40%;
    background: linear-gradient(to bottom, transparent, var(--surface));
    pointer-events: none;
  }

  /* A Play under way: the shared ring where its icon was (lib/ProgressRing centres itself on what holds it). */
  .ring-in {
    position: relative;
    display: block;
    width: 24px;
    height: 24px;
  }

  /* The action bar, icons only: over the cover's foot, scrolling away with the rest. */
  .actbar {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    height: 52px;
    margin-top: -52px;
    padding: 0 4px;
  }


  .actbar .icon {
    flex: none;
    width: 44px;
    height: 44px;
  }

  .grow {
    flex: 1;
  }

  /* The narrowest panel: the bar's icons a little closer, so all of them fit on one line. */
  @container (max-width: 379px) {
    .actbar .icon {
      width: 38px;
    }
  }

  /* Under the cover: the name large, one line of what it is, the artist as a chip, the genres. */
  .meta {
    display: grid;
    justify-items: start;
    gap: 8px;
    padding: 10px 16px 12px;
  }

  .meta h2 {
    -webkit-line-clamp: 3;
    line-clamp: 3;
    padding: 0;
    font-size: 26px;
    font-weight: 400;
    line-height: 1.2;
  }

  .details {
    margin: 0;
    color: var(--muted);
    font-size: 15px;
  }

  /* A record's artists, a chip each, side by side (F39). */
  .by {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  /* The album's artist (Symfonium's chip): it opens the artist. */
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    max-width: 100%;
    padding: 0 16px 0 0;
    overflow: hidden;
    border: 0;
    border-radius: 8px;
    background: color-mix(in srgb, var(--text) 9%, transparent);
    color: inherit;
    font: inherit;
    font-size: 15px;
    cursor: pointer;
  }

  .chip:not(:has(img)) {
    padding-left: 16px;
  }

  .chip-art {
    flex: none;
    display: block;
    width: 36px;
    height: 36px;
  }

  .chip span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* A favourite artist: a heart after the name, filled as the panel's own heart is. */
  .chip .liked {
    display: flex;
    flex: none;
    margin-left: -4px;
  }

  .chip .liked :global(svg) {
    fill: currentColor;
  }

  /* Inline in a plain block, as lib/WordRows' rows, so they flow around the header's profile. */
  p.genres {
    margin: 0;
  }

  /* The artists row's heading (the owner, 2026-10-24: "typical artists"), so it reads apart from the genres. */
  .row-head {
    margin-right: 4px;
    color: var(--muted);
    font-size: 12px;
  }

  /* An album's rows (Symfonium's): no cover, the number in front, a little lower than a playlist's. */
  .rows.numbered li {
    height: 58px;
    contain-intrinsic-size: auto 58px;
  }

  .rows.numbered :global(.row.large) {
    min-height: 52px;
  }

  /* A work's heading over its movements (0.12, decision 0086), its movements set in under it. */
  /* A disc's heading on a record of several (0.19.1): small, as the works' heading, above its first track. */
  .rows li.disc-head {
    display: flex;
    align-items: flex-end;
    height: 40px;
    contain-intrinsic-size: auto 40px;
    padding: 12px 0 4px 12px;
  }
  .disc-title {
    color: var(--muted);
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .rows li.work-head {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    contain-intrinsic-size: auto 44px;
    padding: 8px 0 0 12px;
  }

  .work-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rows li.movement {
    padding-left: 32px;
  }

  .num {
    display: grid;
    place-items: center;
    width: 32px;
    color: var(--muted);
    font-size: 15px;
    font-variant-numeric: tabular-nums;
  }

  /* The playing track's dots in place of its number (lib/PlayingDots), in the cover's colour. */
  .dots {
    display: inline-flex;
    color: var(--art-accent, var(--accent));
  }

  /* A row's tick in select mode: an empty circle, filled with its check once ticked. */
  .tick :global(svg) {
    opacity: 0.7;
  }

  .tick.on {
    color: var(--art-accent, var(--accent));
  }

  .tick.on :global(svg) {
    opacity: 1;
  }

  /* The select bar: floating over the list's end, above the mini-player, in the cover's colour. */
  /* While ticking, the list scrolls clear of the bar. */
  .rows.selecting {
    padding-bottom: 96px;
  }

  .empty,
  .error {
    margin: 16px;
    color: var(--muted);
  }

  /* What a page's loader waits for, under its mark (lib/PageLoading's own line). */
  .opening {
    margin: 0;
    color: var(--muted);
  }

  .error {
    color: var(--danger-ink);
  }

  /* The loading sign, small, where more is coming (lib/Asking). */
  .loading {
    display: grid;
    place-items: center;
    padding: 16px 0;
  }

  /* The album's library's dot, as an album list's tile has it. */
  .details .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
    vertical-align: 1px;
  }

  /* A record's copies, a line each. The library's name gives way, never what tells them apart: those keep their room,
     and start from their widths, so they line up from line to line as a row's cells do. No wider than the head's column
     beside its spread, or on a wide panel they would stand far from the names. */
  .copies {
    width: 100%;
    max-width: 400px;
    min-width: 0;
  }

  .copy {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 32px;
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-variant-numeric: tabular-nums;
    text-align: left;
    white-space: nowrap;
  }

  button.copy {
    cursor: pointer;
  }

  button.copy:hover {
    color: var(--text);
  }

  .copy-name {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
