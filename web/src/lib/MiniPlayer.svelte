<script lang="ts">
  import StartStopSheet from './StartStopSheet.svelte';
  import { port } from './player/port.svelte';
  // The mini-player along the bottom (decision 0018), as Finamp's now-playing bar: a floating bar with the cover and
  // play/pause on it, the title (scrolling when it does not fit), artist and time, and the heart. The whole bar fills
  // from the left as the track plays, in the cover's colour. Tap or swipe up: the full player (beside the page when
  // there is room, else over it). Swipe left or right: next or previous; the bar follows the finger and springs
  // back. Swipe down does nothing (Finamp stops and clears the queue; not on a remote across the room). The title does
  // not scroll (Finamp's default). Skip buttons beside the text and a thin strip along the bottom edge (tap or drag it
  // to seek) mean the track can be skipped or jumped without first opening the full player.
  // Where it plays sits on the bar, as Spotify's device button beside the heart (the owner, 2026-10-17): it opens the
  // output's sheet, and is in the accent while the music plays on another player. The pills at the top give it up
  // while the bar is there (lib/ContentControls). Left of it, where the bar has room, the queue (the owner, 2026-10-24): it opens
  // the queue's sheet, and answers tracks put in from elsewhere (lib/queueCue): list-start a moment for Play next,
  // list-end for Add to queue.
  import { tick } from 'svelte';
  import { BANDCAMP } from './bandcampPreview';
  import { portal } from './portal';
  import Icon from './Icon.svelte';
  import OutputSheet from './OutputSheet.svelte';
  import { playsHere } from './output.svelte';
  import { drivenName } from './playOn.svelte';
  import QueueSheet from './QueueSheet.svelte';
  import { queueCue } from './queueCue.svelte';
  import { playingCrateOuts } from './crates.svelte';
  import TrackMenu from './TrackMenu.svelte';
  import { longpress } from './longpress';
  import { player } from './live.svelte';
  import { panel } from './panel.svelte';
  import { prefs } from './prefs.svelte';
  import Cover from './Cover.svelte';
  import { art, clockText, coverFailed, coverSrc, shownCover, duration, favorite, paused, pending, playing, shownPlaying, position, seekTo, send, toggleFavorite, playPause, rampInert, shownPaused, waveStill, playingKey, hasNext } from './remote.svelte';
  import SeekWave from './SeekWave.svelte';
  import { Seek } from './seekState.svelte';
  import { askedOf, playerShown } from './following.svelte';
  import { loadWaveform, waveformOf, waveLoading } from './waveforms.svelte';

  // As shown: the new track's words with its cover, one commit (lib/remote shownPlaying).
  const np = $derived(shownPlaying());
  const src = $derived(shownCover());
  // A long press on the heart: the one track sheet at its Feel step (lib/TrackMenu, TK1), its crate Excludes included.
  let heartMenu = $state(false);
  const dur = $derived(duration());
  // A long press anywhere but on a button grabs the waveform (the owner, 2026-10-26: as the full player's,
  // lib/SeekWave): the bar is the waveform alone while held, its usual self again once let go.
  const seek = new Seek(position, () => dur, seekTo);
  const pos = $derived(seek.pos);
  const canSeek = $derived(port().seekable && !!dur);
  $effect(() => {
    if (np) loadWaveform(np.source, np.id);
  });
  const wave = $derived(np ? waveformOf(np.source, np.id) : null);
  let grabbing = $state(false);
  /** The extra long press under way: the bar's words and buttons fade out over its second (the owner, 2026-10-26). */
  let arming = $state(false);
  let seekWave = $state<ReturnType<typeof SeekWave>>();
  let grabTimer: ReturnType<typeof setTimeout> | undefined;
  /** Where the finger is, for the grab. */
  let finger = { pointerId: 0, clientX: 0 };
  /** An extra long press (the owner, 2026-10-26): the bar is swiped too, so twice a menu's long press, held still. */
  const GRAB_MS = 1000;
  $effect(() => () => clearTimeout(grabTimer));
  const share = $derived(dur ? Math.min(1, pos / dur) : 0);
  let outputOpen = $state(false);
  /** Where it would play: this device, or the player it plays on. */
  const whereName = $derived(playsHere() ? 'This device' : (drivenName() ?? 'This device'));
  /** The bar's width from which the queue button has room beside the title. */
  const QUEUE_ROOM = 420;
  /** The bar's width from which the skip buttons have room beside the title, before the queue's asks for more. */
  const SKIP_ROOM = 340;
  /** How long the queue button shows what went in. */
  const ANSWER_MS = 1400;
  let queueOpen = $state(false);
  /** The bar's width: the queue button shows where there is room for it beside the title. */
  let barWidth = $state(0);
  const roomForQueue = $derived(barWidth >= QUEUE_ROOM);
  /** The skip buttons show where there is room for them beside the title, as the queue button does (the same
   *  mechanism, a narrower bar). */
  const roomForSkips = $derived(barWidth >= SKIP_ROOM);
  /** What the queue button answers now: a Play next or an Add to queue a moment ago, else nothing. */
  let answer = $state<'next' | 'last' | null>(null);
  let answered: ReturnType<typeof setTimeout> | undefined;
  let seen = queueCue.n;
  $effect(() => {
    if (queueCue.n === seen) return;
    seen = queueCue.n;
    answer = queueCue.how;
    clearTimeout(answered);
    answered = setTimeout(() => (answer = null), ANSWER_MS);
  });

  /** The full player: beside the page when the window has room and that is the chosen place, else over it. */
  // Tapping it brings the player: into the panel beside the page (over a viewed playlist there), or over everything.
  function openPlayer() {
    if (player.roomy && prefs.sidebar) {
      player.min = false;
      panel.playerTop = true;
    } else player.full = true;
  }

  // Swipes, as Finamp's Dismissible: horizontal ones move the bar with the finger and skip past 40 % of its width or on
  // a flick (700 px/s), springing back in 200 ms; upward ones open the player past 15 % of its height; a tap opens
  // it too.
  let dx = $state(0);
  let dragging = $state(false);
  let from: { x: number; y: number; id: number; t: number } | null = null;
  let last: { x: number; t: number } = { x: 0, t: 0 };
  let speed = 0; // px per ms, horizontal, from the last two moves
  let moved = false;
  let el = $state<HTMLElement>();

  function down(e: PointerEvent) {
    if (grabbing) return;
    if ((e.target as Element).closest('.own')) return; // the play button, the device and the heart act on their own
    from = { x: e.clientX, y: e.clientY, id: e.pointerId, t: e.timeStamp };
    last = { x: e.clientX, t: e.timeStamp };
    speed = 0;
    moved = false;
    finger = { pointerId: e.pointerId, clientX: e.clientX };
    clearTimeout(grabTimer);
    // Anywhere but on a button (those return above), the words included (the owner, 2026-10-26).
    if (canSeek) {
      grabTimer = setTimeout(grab, GRAB_MS);
      arming = true;
    }
  }
  /** Held still long enough: the waveform takes the bar and the finger (the swipe and the tap are off). */
  async function grab() {
    arming = false;
    if (!from || moved) return;
    from = null;
    grabbing = true;
    navigator.vibrate?.(8);
    await tick();
    seekWave?.grab(finger);
  }
  function move(e: PointerEvent) {
    if (!from || e.pointerId !== from.id) return;
    finger = { pointerId: e.pointerId, clientX: e.clientX };
    const [mx, my] = [e.clientX - from.x, e.clientY - from.y];
    if (Math.abs(mx) > 8 || Math.abs(my) > 8) (clearTimeout(grabTimer), (arming = false));
    if (!dragging && Math.abs(mx) > 8 && Math.abs(mx) > Math.abs(my)) {
      dragging = true;
      el?.setPointerCapture(e.pointerId);
    }
    if (dragging) dx = mx;
    if (e.timeStamp > last.t) speed = (e.clientX - last.x) / (e.timeStamp - last.t);
    last = { x: e.clientX, t: e.timeStamp };
    if (Math.abs(mx) > 8 || Math.abs(my) > 8) moved = true;
  }
  /** Opened by a tap or a swipe: the bar is gone at once, so the click that follows the same tap would land on what
   *  lay under it (a playlist's chip, ticking it in Select). That one click is swallowed. */
  function swallowTheTapsClick() {
    const stop = (e: Event) => {
      e.stopPropagation();
      e.preventDefault();
    };
    addEventListener('click', stop, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', stop, { capture: true }), 500);
  }

  function up(e: PointerEvent) {
    clearTimeout(grabTimer);
    arming = false;
    if (!from || e.pointerId !== from.id) return;
    const [mx, my] = [e.clientX - from.x, e.clientY - from.y];
    const width = el?.clientWidth ?? 300;
    from = null;
    const flick = Math.abs(speed) > 0.7 && Math.sign(speed) === Math.sign(mx);
    if (dragging && (Math.abs(mx) > width * 0.4 || flick)) send(mx < 0 ? 'next' : 'previous');
    else if ((!dragging && my < -64 * 0.15 && -my > Math.abs(mx)) || !moved) {
      swallowTheTapsClick();
      // Opened by a finger or the mouse, it keeps no focus: none to show when the player closes again.
      el?.blur();
      openPlayer();
    }
    dragging = false;
    dx = 0;
  }

  /** A long press on the play button: Start and stop's controls (lib/StartStopSheet; the owner, 2026-10-26). */
  let startStopOpen = $state(false);

  // Seeking on the strip: a tap seeks at once and a drag keeps seeking while the pointer moves, so a jump needs no
  // trip through the full player (decision 0019's slider, simplified onto the bar's edge). Stopped here, the swipe and
  // the grab on the bar's body never see the touch; while the waveform holds the bar (lib/SeekWave) the strip gives
  // way to it, and without a seekable player it takes no touches at all.
  let strip = $state<HTMLElement>();
  let stripPointer: number | null = null;
  /** Where the pointer is on the strip, as seconds of the track, kept inside it and the track's length. */
  function stripAt(e: PointerEvent): number {
    if (!dur) return 0;
    const rect = strip!.getBoundingClientRect();
    const frac = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    return Math.max(0, Math.min(dur, frac * dur));
  }
  function stripDown(e: PointerEvent) {
    if (!canSeek || grabbing) return;
    e.stopPropagation();
    stripPointer = e.pointerId;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    seekTo(stripAt(e));
  }
  function stripMove(e: PointerEvent) {
    if (stripPointer === null || e.pointerId !== stripPointer || !canSeek || grabbing) return;
    e.stopPropagation();
    seekTo(stripAt(e));
  }
  function stripUp(e: PointerEvent) {
    if (stripPointer === e.pointerId) stripPointer = null;
  }
</script>

{#if np}
  <div
    class="mini"
    class:dragging
    class:arming
    class:grabbing
    style:--art-accent={(prefs.coverColourMini && art.accent) || 'var(--accent)'}
    style:--share={share}
    style:transform="translateX({dx}px)"
    bind:this={el}
    bind:clientWidth={barWidth}
    role="button"
    tabindex="0"
    aria-label="Open the player: {np.name}"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={() => (clearTimeout(grabTimer), (arming = false), (from = null), (dragging = false), (dx = 0))}
    onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), openPlayer())}
  >
    <div class="cover-wrap">
      <!-- the stand-in only when there is no cover to load (lib/Cover), not while one loads -->
      {#if src || !coverSrc()}
        {#key src}<Cover {src} lazy={false} whole onfail={coverFailed} />{/key}
      {/if}
      <button class="own play" aria-label={shownPaused() ? 'Play' : 'Pause'} aria-disabled={rampInert()} onclick={playPause} use:longpress={() => (startStopOpen = true)}
        ><Icon name={shownPaused() ? 'play' : 'pause'} size={32} /></button
      >
    </div>
    <div class="body">
      {#if grabbing}
        <!-- The waveform alone while it is held (lib/SeekWave), the rest of the bar back once let go. -->
        <div class="grab">
          <SeekWave bind:this={seekWave} {seek} bins={wave} loading={waveLoading(np.source, np.id)} {dur} {canSeek} paused={waveStill()} room={el} track={playingKey(playing())} ownColours={prefs.coverColourMini} onend={() => (grabbing = false)} />
        </div>
      {:else}
      <div class="fill" aria-hidden="true"></div>
      <div class="text">
        <div class="title">{np.name}</div>
        <div class="sub">
          <span class="artist">{np.artist ?? ''}</span>
          {#if np.progress}<span class="time">{clockText(pos)} / {dur ? clockText(dur) : '–:––'}</span>{/if}
        </div>
      </div>
      {#if roomForSkips}
        <button class="own skip" aria-label="Previous track" onclick={() => send('previous')}
          ><Icon name="previous" size={24} /></button
        >
        <button class="own skip" aria-label="Next track" disabled={!hasNext()} onclick={() => send('next')}
          ><Icon name="next" size={24} /></button
        >
      {/if}
      {#if roomForQueue}
        <button class="own queue" class:answer={!!answer} aria-haspopup="dialog" aria-label="Queue" onclick={() => (queueOpen = true)}
          >{#key answer}<Icon name={answer === 'next' ? 'listStart' : answer === 'last' ? 'listEnd' : 'playlists'} size={24} />{/key}{#if askedOf(playerShown())}<span class="asked-count"
              >{askedOf(playerShown())}</span
            >{/if}</button
        >
      {/if}
      <button class="own device" class:elsewhere={!!np.player} aria-haspopup="dialog"
        aria-label={np.player ? `Playing on ${np.player}; play on` : 'Where it plays'} onclick={() => (outputOpen = true)}
        ><Icon name="speaker" size={24} /></button
      >
      <!-- No heart for the device's own music (local mode, decision 0052); a Bandcamp track's crossed out, said so. -->
      {#if np.source === BANDCAMP}
        <span class="own fav off" role="img" aria-label="On Bandcamp" title="On Bandcamp"><Icon name="heartOff" size={28} /></span>
      {:else if np.favorite !== null && np.source !== 'device'}
        <button
          class="own fav"
          class:on={favorite()}
          disabled={pending()}
          aria-label={favorite() ? 'Favourite' : 'Not a favourite'}
          aria-pressed={favorite()}
          onclick={toggleFavorite}
          use:longpress={() => (heartMenu = true)}><Icon name="heart" size={28} /></button
        >
      {/if}
      {/if}
      <!-- The strip along the bottom edge: tap or drag it to seek (decision 0019's slider on the bar). Not while the
           waveform holds the bar (lib/SeekWave): the bar belongs to the grab, not the strip. -->
      {#if !grabbing}
        <div
          class="strip"
          class:live={canSeek}
          bind:this={strip}
          role="slider"
          tabindex={canSeek ? 0 : -1}
          aria-label="Seek in {np.name}"
          aria-valuemin={0}
          aria-valuemax={dur || 0}
          aria-valuenow={Math.round(pos)}
          aria-valuetext={clockText(pos)}
          onpointerdown={stripDown}
          onpointermove={stripMove}
          onpointerup={stripUp}
          onpointercancel={stripUp}
          onkeydown={(e) => {
            if (!canSeek || !dur) return;
            const step = e.shiftKey ? 30 : 5;
            const at = pos ?? 0;
            if (e.key === 'ArrowLeft') (e.preventDefault(), e.stopPropagation(), seekTo(Math.max(0, at - step)));
            else if (e.key === 'ArrowRight') (e.preventDefault(), e.stopPropagation(), seekTo(Math.min(dur, at + step)));
          }}
        >
          <div class="strip-fill" aria-hidden="true"></div>
        </div>
      {/if}
    </div>
  </div>
{:else}
  <!-- Nothing playing: in its place, as tall as it, where it would play (the owner, 2026-11-03: the top right glass has
       no room for it). -->
  <div class="idle">
    <!-- Round, as tall as the bar, the bar's icon with its words under it (the owner, 2026-11-03). -->
    <button class="where" aria-haspopup="dialog" aria-label={`Play on: ${whereName}`} title={`Play on: ${whereName}`} onclick={() => (outputOpen = true)}
      ><Icon name="speaker" size={24} /><span>Play on</span></button
    >
  </div>
{/if}
{#if outputOpen}
  <OutputSheet onclose={() => (outputOpen = false)} />
{/if}
{#if queueOpen && np}
  <!-- At the page's end, not in the mini-player's dock (its own layer order): over the bar and the floating controls,
       as the other sheets (the owner, 2026-10-25). -->
  <div use:portal><QueueSheet {src} screen onclose={() => (queueOpen = false)} /></div>
{/if}
{#if heartMenu && np}
  <!-- The one track sheet at its Feel step (SCENARIOS-DC1b TK1): Favourite, the playing crate's Excludes, Exclude everywhere. -->
  <TrackMenu start="feel" feelOuts={playingCrateOuts()} onclose={() => (heartMenu = false)} />
{/if}

{#if startStopOpen}<StartStopSheet onclose={() => (startStopOpen = false)} />{/if}

<style>
  /* Finamp's bar: 64 px high, 12 px from the edges, corners 12 px, a soft shadow; the cover square at the start. */
  .mini {
    position: relative;
    display: flex;
    height: 64px;
    overflow: hidden;
    border-radius: 12px;
    background: var(--surface);
    box-shadow: 0 4px 20px rgb(0 0 0 / 0.45);
    cursor: pointer;
    /* Every swipe the bar's own (the owner, 2026-10-26): with pan-y the browser took the upward ones to scroll and
       cancelled them, so Swipe up never opened the player; and a hold drifting a little would lose its grab. */
    touch-action: none;
    user-select: none;
    -webkit-touch-callout: none;
    transition: transform 200ms linear, --art-accent 1s linear;
  }

  /* Focus shows only from the keyboard, as a ring in the cover's colour (never the browser's black one). */
  .mini:focus {
    outline: none;
  }

  .mini:focus-visible {
    outline: 2px solid var(--art-accent, var(--accent));
    outline-offset: 2px;
  }

  .mini.dragging {
    transition: --art-accent 1s linear;
  }

  .cover-wrap {
    position: relative;
    flex: none;
    width: 64px;
    height: 64px;
  }

  /* Play/pause on the cover: a white icon with a dark shadow. */
  .play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 0;
    background: rgb(0 0 0 / 0.15);
    border: 0;
    color: #fff;
    cursor: pointer;
  }

  .play :global(svg) {
    filter: drop-shadow(0 0 5px rgb(0 0 0 / 0.8));
  }

  /* The text area fills from the left as the track plays: the played part in the cover's colour, the rest that
     colour darkened (Finamp blends it at 75 % over black; light theme over white). */
  .body {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
    background: color-mix(in srgb, var(--art-accent) 25%, var(--bg));
  }

  /* The extra long press under way: the words and buttons fade out over its second, after a moment (a tap does not
     flicker); let go or swiped, they are back at once. */
  .body > :global(*) {
    transition: opacity 120ms ease-out;
  }

  .mini.arming .body > :global(*) {
    opacity: 0;
    transition: opacity 850ms linear 150ms;
  }

  /* Held, the waveform's lens stands over the bar, outside it (the owner, 2026-10-26: it was cut off): nothing is
     clipped, the cover and the bar keeping the rounded corners themselves. */
  .mini.grabbing {
    overflow: visible;
  }

  .mini.grabbing .cover-wrap {
    overflow: hidden;
    border-radius: 12px 0 0 12px;
  }

  .mini.grabbing .body {
    border-radius: 0 12px 12px 0;
  }

  /* The waveform alone across the bar while it is held (lib/SeekWave), clear of the cover. */
  .grab {
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
    padding: 0 14px;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: calc(var(--share) * 100%);
    border-radius: 0 12px 12px 0;
    background: color-mix(in srgb, var(--art-accent) 55%, var(--bg));
  }

  .text {
    position: relative;
    flex: 1;
    min-width: 0;
    padding: 0 8px 0 12px;
  }

  /* One line, cut off with an ellipsis: Finamp's default (its scrolling title is an option, off by default). */
  .title {
    overflow: hidden;
    font-size: 0.92rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    display: flex;
    gap: 8px;
    margin-top: 2px;
    color: color-mix(in srgb, var(--text) 80%, transparent);
    font-size: 0.82rem;
    white-space: nowrap;
  }

  .artist {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .time {
    flex: none;
    font-variant-numeric: tabular-nums;
  }

  .fav,
  .queue,
  .device {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 48px;
    height: 64px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    cursor: pointer;
  }

  .queue,
  .device {
    width: 40px;
  }

  /* The skip buttons sit with the other bar buttons; too little room and they give way, the queue before them. */
  .skip {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 40px;
    height: 64px;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text);
    cursor: pointer;
  }

  .skip:disabled {
    opacity: 0.4;
    cursor: default;
  }

  /* The strip: a few pixels along the bottom edge, the played part in the cover's colour. Not seekable, it takes no
     touches or keys (pointer-events none) and reads as nothing but a line. */
  .strip {
    position: absolute;
    inset: auto 0 0 0;
    /* A line of three pixels, with room to hit it: the bar's own tap opens the player, so anything thinner than this
       was missed and the tap went to the bar (the owner, 2026-12-19: "ik kan daar in die balk niet in een track klikken"). */
    height: 14px;
    background: transparent;
    box-shadow: inset 0 -3px 0 0 color-mix(in srgb, var(--text) 22%, transparent);
    cursor: pointer;
    touch-action: none;
  }

  .strip:not(.live) {
    pointer-events: none;
  }

  .strip-fill {
    position: absolute;
    left: 0;
    bottom: 0;
    width: calc(var(--share) * 100%);
    height: 3px;
    background: var(--art-accent);
  }

  .strip:focus-visible {
    outline: 2px solid var(--art-accent, var(--accent));
    outline-offset: -2px;
  }

  /* Tracks went in: the queue's answer, in the accent, with a small pop. */
  .queue.answer {
    color: var(--accent-ink);
  }

  .queue.answer :global(svg) {
    animation: pop 0.35s ease-out;
  }

  @keyframes pop {
    0% {
      transform: scale(1);
    }
    40% {
      transform: scale(1.25);
    }
    100% {
      transform: scale(1);
    }
  }

  .device.elsewhere {
    color: var(--accent-ink);
  }

  .fav.on :global(svg) {
    fill: currentColor;
  }

  .fav:disabled {
    opacity: 0.5;
  }

  @media (prefers-reduced-motion: reduce) {
    .mini {
      transition: none;
    }

    .queue.answer :global(svg) {
      animation: none;
    }
  }

  /* Animations off on this device (Display): the same as the system's reduced motion. */
  :global(:root[data-motion='off']) .mini {
    transition: none;
  }

  :global(:root[data-motion='off']) .queue.answer :global(svg) {
    animation: none;
  }

  .fav.off {
    color: var(--muted);
    cursor: default;
  }

  /* Tracks asked for of this player (0.10): how many, on the queue button's corner. */
  .asked-count {
    position: absolute;
    top: 12px;
    right: 0;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-text);
    font-size: 11px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
  }

  /* Nothing playing: the glass with where it plays, at the end of the mini-player's place; only it takes taps. */
  .idle {
    display: flex;
    justify-content: flex-end;
    pointer-events: none;
  }

  .where {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    width: 64px;
    height: 64px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    /* The mini-player's own colour and shadow (the owner, 2026-11-03), as its bar's (.body) with no cover playing. */
    background: color-mix(in srgb, var(--accent) 25%, var(--bg));
    box-shadow: 0 4px 20px rgb(0 0 0 / 0.45);
    color: var(--text);
    font: inherit;
    font-size: 10.5px;
    font-weight: 600;
    line-height: 1.1;
    pointer-events: auto;
    cursor: pointer;
  }
</style>
