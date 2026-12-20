<script lang="ts">
  // Play on an album's cover (the owner, 2026-10-27: every cover that plays has it, in its upper right corner, and only
  // it plays; a tap on the rest of the cover opens the album). Decision 0071's Bandcamp suggestions had it first ("a tad
  // larger", it plays at once). The accent's round button, beside the cover's own (a button cannot hold another), over
  // it; what holds it is positioned. Starting (`busy`): the ring turning in it. `small`: on a list's small cover.
  // `album`: the album it plays; while that plays, it is the cover's one sign of it (the owner, 2026-10-27: one playing
  // sign on covers, lib/PlayingDots), and a tap pauses; paused, a tap goes on. `shuffle`: it shuffles what it is on,
  // and shows Shuffle's icon (a crate's card, the owner 2026-10-27). `at`: its zone of the cover, where a record's card puts it
  // (lib/cardLayout, #9): a corner, or the middle as a larger button.
  import type { Spot } from './cardLayout';
  import Icon from './Icon.svelte';
  import { playing as nowPlaying, playPause, shownPaused } from './remote.svelte';
  import PlayingDots from './PlayingDots.svelte';
  import ProgressRing from './ProgressRing.svelte';

  /** `problem`: why it last failed to play: a red "!" in its place, a tap on it `onproblem` (the owner, 2026-10-26).
   *  `disabled`: another is starting. `bandcamp`: it plays a Bandcamp preview, and says so. `deezer`: it plays an album's
   *  thirty seconds from Deezer, the same corner for a card with no Bandcamp page (the owner, 2026-12-20), and says so.
   *  `playing`: a preview this page plays itself, which is no queue's (Deezer's): it sounds (and a tap stops it). */
  let {
    label,
    busy = false,
    disabled = false,
    bandcamp = false,
    deezer = false,
    playing = false,
    shuffle = false,
    small = false,
    at = 'upperRight',
    problem = null,
    album = null,
    onplay,
    onproblem = null,
  }: {
    label: string;
    busy?: boolean;
    disabled?: boolean;
    bandcamp?: boolean;
    deezer?: boolean;
    playing?: boolean;
    shuffle?: boolean;
    small?: boolean;
    at?: Spot;
    problem?: string | null;
    album?: string | null;
    onplay: () => void;
    onproblem?: (() => void) | null;
  } = $props();
  const current = $derived(album !== null && nowPlaying()?.album_id === album);
  /** What sounds: the player's album (paused as it says), or a preview of the page's own (`playing`). */
  const sounding = $derived(current ? !shownPaused() : playing);
</script>

<button
  class="cover-play"
  class:small
  class:problem={!!problem}
  data-at={at}
  aria-label={problem ? `${label} did not play: ${problem}` : sounding ? `Pause ${label}` : bandcamp ? `Play ${label} on Bandcamp` : deezer ? `Play thirty seconds of ${label}` : shuffle ? `Shuffle ${label}` : `Play ${label}`}
  title={problem ? 'It did not play' : sounding ? 'Playing' : bandcamp ? 'Play on Bandcamp' : deezer ? 'Hear 30 s' : shuffle ? 'Shuffle' : 'Play'}
  disabled={busy || disabled}
  aria-busy={busy}
  onclick={(e) => {
    e.stopPropagation();
    if (problem && onproblem) onproblem();
    else if (current) playPause();
    else onplay();
  }}
  >{#if busy}<ProgressRing progress={null} size={small ? 16 : 22} spin onAccent />{:else}{#if sounding}<PlayingDots count={3} {small} />{:else}<Icon
        name={problem ? 'bang' : shuffle ? 'shuffle' : 'play'}
        size={problem ? (small ? 15 : 20) : small ? 13 : 17}
      />{/if}{/if}</button
>

<style>
  .cover-play.problem {
    background: var(--danger) !important;
    color: #fff !important;
  }

  .cover-play {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-text);
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.35);
    cursor: pointer;
  }

  .cover-play.small {
    top: 3px;
    right: 3px;
    width: 22px;
    height: 22px;
  }

  /* Its zone on a record's card (lib/cardLayout; the owner, 2026-12-14): the upper right unless the card puts it elsewhere; the
     middle a larger button, its icon larger with it. */
  .cover-play[data-at='upperLeft'] {
    right: auto;
    left: 6px;
  }

  .cover-play[data-at='lowerLeft'] {
    top: auto;
    right: auto;
    bottom: 6px;
    left: 6px;
  }

  .cover-play[data-at='lowerRight'] {
    top: auto;
    bottom: 6px;
  }

  .cover-play.small[data-at='upperLeft'] {
    left: 3px;
  }

  .cover-play.small[data-at='lowerLeft'] {
    bottom: 3px;
    left: 3px;
  }

  .cover-play.small[data-at='lowerRight'] {
    bottom: 3px;
  }

  .cover-play[data-at='middle'] {
    top: 50%;
    right: auto;
    left: 50%;
    width: 48px;
    height: 48px;
    transform: translate(-50%, -50%);
  }

  .cover-play.small[data-at='middle'] {
    width: 32px;
    height: 32px;
  }

  .cover-play[data-at='middle'] :global(svg) {
    width: 26px;
    height: 26px;
  }

  .cover-play.small[data-at='middle'] :global(svg) {
    width: 18px;
    height: 18px;
  }

  /* Its own ring, not the page's busy one (app.css) over it. */
  .cover-play[aria-busy='true']::after {
    content: none;
  }

  .cover-play:disabled {
    cursor: progress;
  }

  .cover-play:disabled:not([aria-busy='true']) {
    opacity: 0.7;
  }
</style>
