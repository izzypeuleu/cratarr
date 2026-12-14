<script lang="ts">
  // An album in a panel's page (an album's More from, an artist's Albums and Appears on; as Symfonium's): its cover,
  // title and year (or the `lines` given: Home's artist and when it came). A tap views it over the page (back returns); a long-press or a right-click opens its menu (decision
  // 0058). Not in the library (an artist's missing albums, a record not had, W9): its `cover`, and its record's page, or its
  // own `onopen`; no Play, its menu what needs no copy (`notHad`). A library album's cover has Play in its upper right corner, which alone plays,
  // and dims with the ring while it opens, when that takes long (lib/CoverPlay, lib/CoverWait; the owner, 2026-10-27).
  import { albumCoverUrl, type ListedAlbum, type RequestMark } from './api';
  import CoverBusy from './CoverBusy.svelte';
  import CoverStatus from './CoverStatus.svelte';
  import AlbumMenu from './AlbumMenu.svelte';
  import RecordMenu, { opensRecord } from './sheet/Record.svelte';
  import type { PlaceWord } from './sheet/record';
  import BandcampAlbumMenu from './BandcampAlbumMenu.svelte';
  import { BANDCAMP } from './bandcampPreview';
  import Cover from './Cover.svelte';
  import { longpress } from './longpress';
  import { albumSubject, opening, viewOver } from './panel.svelte';
  import { albumPlay, libraryDots, playListedAlbum } from './albums.svelte';
  import CoverPlay from './CoverPlay.svelte';
  import { albumAway } from './away.svelte';
  import { DEVICE } from './deviceMusic.svelte';
  import CoverWait from './CoverWait.svelte';
  import { editionsMark } from './recordPage';

  let {
    source,
    album,
    lines = null,
    cover = undefined,
    onopen = null,
    busy = false,
    request = undefined,
    notHad = false,
    from = 'library',
  }: {
    source: string;
    /** `request`: a card not the library's (a Bandcamp album) asked for, where it stands (lib/CoverStatus). */
    album: Pick<ListedAlbum, 'id' | 'title' | 'year'> & Partial<ListedAlbum> & { request?: RequestMark | null };
    lines?: string[] | null;
    /** Not the library's cover (an album not in it): its own, or none. */
    cover?: string | null;
    /** Not the library's album: what a tap does instead of viewing it. */
    onopen?: (() => void) | null;
    /** Its tap is at work (looking on Bandcamp): the busy round on its cover (lib/CoverBusy). */
    busy?: boolean;
    /** Not in the library, asked for: where it stands, on its cover (lib/CoverStatus); else the album's own. */
    request?: RequestMark | null;
    /** A record not had (W9): it opens its own page, and its menu holds only what needs no copy of it. */
    notHad?: boolean;
    /** Where its record's sheet opens from (the when-table's place): the Library's, More from, Similar; an artist's page. */
    from?: PlaceWord;
  } = $props();
  let menu = $state(false);
  // Its libraries, as dots before its title (0.9.3): as the Library's lists show them.
  const dots = $derived(libraryDots(source, album));
  /** The library's album: it plays from its cover, and opens in the panel. */
  const own = $derived(!onopen && cover === undefined && source !== BANDCAMP);
  /** Out of reach, none of it on this device (lib/away): dimmed, no Play; it still opens, as last seen. */
  const gone = $derived(own && albumAway(source, album.id));
</script>

{#if menu && source === BANDCAMP}<BandcampAlbumMenu album={{ id: album.id, title: album.title, artist: album.artist ?? null }} onclose={() => (menu = false)} />
{:else if menu && opensRecord(source)}<RecordMenu id={album.id} from={from} title={album.title} credit={album.artist ?? null} onclose={() => (menu = false)} />
{:else if menu}<AlbumMenu {source} album={{ ...album, artist: album.artist ?? null }} onclose={() => (menu = false)} />{/if}
<div class="card-box">
<button
  class="card"
  class:gone
  onclick={() => (onopen ? onopen() : viewOver(albumSubject(source, album.id)))}
  aria-label="{onopen ? 'Open' : 'View'} {album.title}"
  use:longpress={() => !onopen && source !== DEVICE && (menu = true)}
>
  <span class="cover"
    ><Cover src={cover === undefined ? albumCoverUrl(source, album.id) : cover} /><CoverStatus mark={request ?? album.request} />{#if busy}<CoverBusy />{/if}<CoverWait
      waiting={own && opening(albumSubject(source, album.id))}
    /></span
  >
  <span class="title">{#each dots as dot (dot.id)}<i class="dot" style:background={dot.colour} role="img" aria-label={dot.name}></i>{/each}{album.title}</span>
  <!-- Its year; a card standing for several editions of one album says how many (F12). -->
  {#if lines}{#each lines.filter(Boolean) as l, i (i)}<span class="year">{l}</span>{/each}{:else}{#if album.year}<span class="year">{album.year}</span>{/if}{#if editionsMark(album.editions)}<span class="year">{editionsMark(album.editions)}</span>{/if}{/if}
</button>
{#if own && !gone}<CoverPlay label={album.title} album={album.id} busy={albumPlay.starting === album.id} disabled={albumPlay.starting !== null} onplay={() => playListedAlbum(source, album)} />{/if}
</div>

<style>
  /* A library's dot, as an album list's tile has it. */
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: 6px;
    border-radius: 50%;
    vertical-align: 2px;
  }

  /* The card and its Play, over the cover's corner (the cover fills the card's width at its top). */
  .card-box {
    position: relative;
    min-width: 0;
  }

  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .cover {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 1;
    /* Square whatever the image's shape: without it a portrait cover stretched its box, and its card (the owner,
       2026-10-24). */
    overflow: hidden;
    margin-bottom: 6px;
    border-radius: 8px;
  }

  /* Out of reach and not on this device: it cannot play (as a panel's rows, lib/PlaylistView). */
  .card.gone {
    opacity: 0.45;
  }

  .title,
  .year {
    width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-size: 15px;
  }

  .year {
    color: var(--muted);
    font-size: 13px;
  }
</style>
