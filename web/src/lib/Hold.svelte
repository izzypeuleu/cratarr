<script lang="ts">
  // A place that shows one thing at a time (the panel, the page), switching in one commit (lib/holdPlace.svelte): when `key`
  // changes, what it showed goes at once (the owner, 2026-10-27: never old content on navigation, always responsive):
  // the new content gets ready unseen, the place's own background showing meanwhile, the shared loading sign over it
  // after LOADER_AFTER_MS (lib/loader: the one loading rule's 300 ms, the owner 2026-10-31); once what it shows is ready (holdUntil), its pictures are in and the whole of it shows at once
  // (what comes from elsewhere may follow). Nothing claimed: at once, as before. After HOLD_GIVE_UP_MS as it is. A
  // place opening (the app starting, the phone's panel coming up) holds its first content the same way. `shown`: the key
  // whose content shows (what a page marks as open follows it, not the key asked for).
  import { mount, setContext, tick, unmount, untrack, type Snippet } from 'svelte';
  import { HOLD, type HoldPlace } from './holdPlace.svelte';
  import { LOADER_AFTER_MS, loaderSizeIn } from './loader';
  import { signBox } from './holdSign';
  import Asking from './Asking.svelte';

  // `seeThrough`: opening, the place is not there at all until its content is ready (the phone's panel over the page):
  // what was tapped shows the loading sign meanwhile (lib/panel `opening`); after HOLD_MAX_MS the place, empty, with the
  // sign. `onshown`: each time what it holds shows (its opening too), after the frame it shows in has been drawn: where
  // a place hands over to another (lib/handover), the one it took over from may go then.
  let {
    key,
    shown = $bindable(),
    seeThrough = false,
    onshown,
    children,
  }: { key: unknown; shown?: unknown; seeThrough?: boolean; onshown?: () => void; children: Snippet } = $props();

  /** How long a see-through place opening stays away before its background and the sign show. */
  const HOLD_MAX_MS = 3000;
  const HOLD_GIVE_UP_MS = 10000;
  /** How long the new content's big pictures may take to be drawn, once it is ready; the small ones (a row's) may follow. */
  const PICTURE_MS = 400;
  const BIG_PICTURE = 96 * 96;

  let box: HTMLElement;
  /** What is not ready yet, this hold's (HOLD_GIVE_UP_MS lets them all go). */
  const claims = new Set<object>();
  let holding = $state(false);
  /** Where the sign shows: over the place, nothing of its own (no copy of anything, the owner 2026-10-27). */
  let signAt: HTMLElement | null = null;
  let sign: ReturnType<typeof mount> | null = null;
  let signTimer: ReturnType<typeof setTimeout> | undefined;
  let maxTimer: ReturnType<typeof setTimeout> | undefined;
  let giveUpTimer: ReturnType<typeof setTimeout> | undefined;
  let round = 0;

  const place: HoldPlace = {
    claim() {
      const c = {};
      claims.add(c);
      return () => {
        if (claims.delete(c) && !claims.size) void release(round);
      };
    },
  };
  setContext(HOLD, place);

  /** The loading sign after LOADER_AFTER_MS, in the middle of what can be seen of the place, below a held backdrop
   *  (lib/holdSign: where the next step's content comes, never over the held layer), once per hold. */
  function showSign() {
    if (signAt || signTimer || !box) return;
    signTimer = setTimeout(() => {
      signTimer = undefined;
      const frame = box?.parentElement;
      const r = frame?.getBoundingClientRect();
      if (!holding || !frame || !r?.width || !r.height) return;
      const b = signBox(r, held ? heldBottom : null, innerHeight);
      if (!b) return;
      const at = document.createElement('div');
      at.className = 'hold-sign';
      at.setAttribute('aria-hidden', 'true');
      Object.assign(at.style, { left: `${b.left}px`, width: `${b.width}px`, top: `${b.top}px`, height: `${b.height}px` });
      // On the place's own layer (a page is lifted above what is behind it).
      const z = getComputedStyle(frame).zIndex;
      if (z !== 'auto') at.style.zIndex = z;
      // After a held backdrop in the place's layer (above), beside it rather than over it.
      (held ?? frame).after(at);
      signAt = at;
      // The one loader, which says what it waits for (lib/waiting): a busy Cratarr, the library on this device opening.
      sign = mount(Asking, { target: at, props: { size: loaderSizeIn(frame), now: true, room: 'given' } });
    }, LOADER_AFTER_MS);
  }

  /** How long a held backdrop takes to give way to the next step's. */
  const CROSS_MS = 200;
  /** The old step's backdrop, kept in its place while the next gets ready (0.19, the owner: a photo behind a header is
   *  not content; it stays until the next step shows, then crosses over to it). Content marks it `data-held-backdrop`:
   *  what it draws behind itself, copied as it was seen, where it was, cut to the place: its background and what its
   *  ::before and ::after draw over it (the hero's fade into the panel, 0.19.1: without it a straight foot showed). */
  let held: HTMLElement | null = null;
  /** The held layer's foot as seen (cut to the place and the window): the sign goes below it. */
  let heldBottom = 0;
  /** What a pseudo-element draws (`content` not none, a picture or a colour), as a child of the held layer, where it stood. */
  function pseudoLayer(el: HTMLElement, which: '::before' | '::after'): HTMLElement | null {
    const p = getComputedStyle(el, which);
    if (p.content === 'none' || p.display === 'none') return null;
    if (p.backgroundImage === 'none' && (p.backgroundColor === 'transparent' || p.backgroundColor === 'rgba(0, 0, 0, 0)')) return null;
    const c = document.createElement('div');
    c.className = 'hold-backdrop-part';
    // Laid out as it was: its resolved place within the element (position absolute in the hero, as the hold layer's child).
    Object.assign(c.style, {
      position: 'absolute',
      top: p.top,
      right: p.right,
      bottom: p.bottom,
      left: p.left,
      width: p.width,
      height: p.height,
      backgroundColor: p.backgroundColor,
      backgroundImage: p.backgroundImage,
      backgroundPosition: p.backgroundPosition,
      backgroundSize: p.backgroundSize,
      backgroundRepeat: p.backgroundRepeat,
      opacity: p.opacity,
    });
    return c;
  }
  function holdBackdrop() {
    dropBackdrop(true);
    const frame = box?.parentElement;
    const f = frame?.getBoundingClientRect();
    const el = box?.querySelector<HTMLElement>('[data-held-backdrop]');
    if (!frame || !f || !el) return;
    const cs = getComputedStyle(el);
    if (cs.visibility !== 'visible' || !cs.backgroundImage.includes('url(')) return;
    const r = el.getBoundingClientRect();
    const top = Math.max(r.top, f.top, 0);
    const bottom = Math.min(r.bottom, f.bottom, innerHeight);
    const left = Math.max(r.left, f.left);
    const right = Math.min(r.right, f.right);
    if (bottom <= top || right <= left) return;
    const at = document.createElement('div');
    at.className = 'hold-backdrop';
    at.setAttribute('aria-hidden', 'true');
    Object.assign(at.style, {
      left: `${r.left}px`,
      top: `${r.top}px`,
      width: `${r.width}px`,
      height: `${r.height}px`,
      clipPath: `inset(${top - r.top}px ${r.right - right}px ${r.bottom - bottom}px ${left - r.left}px)`,
      backgroundColor: cs.backgroundColor,
      backgroundImage: cs.backgroundImage,
      backgroundPosition: cs.backgroundPosition,
      backgroundSize: cs.backgroundSize,
      backgroundRepeat: cs.backgroundRepeat,
      transition: `opacity ${CROSS_MS}ms ease`,
    });
    for (const which of ['::before', '::after'] as const) {
      const part = pseudoLayer(el, which);
      if (part) at.append(part);
    }
    const z = getComputedStyle(frame).zIndex;
    if (z !== 'auto') at.style.zIndex = z;
    frame.after(at);
    held = at;
    heldBottom = bottom;
  }
  /** The held backdrop let go: crossing over to what shows now, or at once (another hold, the place gone). */
  function dropBackdrop(now = false) {
    const at = held;
    held = null;
    if (!at) return;
    if (now) return at.remove();
    at.style.opacity = '0';
    setTimeout(() => at.remove(), CROSS_MS + 50);
  }

  /** A see-through opening's place, hidden until then. */
  let away: HTMLElement | null = null;

  function dropSign() {
    clearTimeout(signTimer);
    signTimer = undefined;
    if (away) away.style.visibility = '';
    away = null;
    if (sign) void unmount(sign);
    sign = null;
    signAt?.remove();
    signAt = null;
  }

  /** The new content's pictures in the place's view, drawn (or PICTURE_MS). */
  function picturesIn(): Promise<unknown> {
    const frame = box?.parentElement?.getBoundingClientRect();
    if (!frame) return Promise.resolve();
    const imgs = [...box.querySelectorAll('img')].filter((i) => {
      const r = i.getBoundingClientRect();
      return r.width * r.height >= BIG_PICTURE && r.bottom > frame.top && r.top < frame.bottom && r.right > frame.left && r.left < frame.right;
    });
    const drawn = Promise.all(imgs.map((i) => i.decode().catch(() => {})));
    return Promise.race([drawn, new Promise((r) => setTimeout(r, PICTURE_MS))]);
  }

  /** `waited`: something claimed, and its pictures are waited for too; nothing claimed shows at once. */
  async function release(r: number, waited = true) {
    if (r !== round || !holding) return;
    if (waited) await picturesIn();
    if (r !== round || claims.size) return;
    clearTimeout(maxTimer);
    clearTimeout(giveUpTimer);
    holding = false;
    shown = key;
    dropSign();
    dropBackdrop();
    // Once the frame that shows it is drawn: what it took over from goes in the next (never a frame between).
    if (onshown) requestAnimationFrame(() => requestAnimationFrame(() => r === round && onshown?.()));
  }

  /** A hold begins: the place empty but for its background, the sign on it, until ready. */
  function begin(opening = false) {
    const r = ++round;
    if (!opening) holdBackdrop();
    holding = true;
    if (opening && seeThrough && box?.parentElement) {
      away = box.parentElement;
      away.style.visibility = 'hidden';
    } else showSign();
    clearTimeout(maxTimer);
    clearTimeout(giveUpTimer);
    maxTimer = setTimeout(() => {
      if (r !== round) return;
      if (!away) return;
      away.style.visibility = '';
      away = null;
      showSign();
    }, HOLD_MAX_MS);
    giveUpTimer = setTimeout(() => {
      if (r !== round) return;
      claims.clear();
      void release(r, false);
    }, HOLD_GIVE_UP_MS);
    // What shows says in this same update whether it is ready; nothing said: at once.
    void tick().then(() => {
      if (!claims.size) void release(r, false);
    });
  }

  let last = untrack(() => key);
  $effect.pre(() => {
    const k = key;
    if (k === last) return;
    last = k;
    untrack(() => begin());
  });
  // Opening: hidden from the start, the picture (its background only) once the place is there.
  holding = true;
  $effect(() => untrack(() => begin(true)));
  $effect(() => () => {
    clearTimeout(maxTimer);
    clearTimeout(giveUpTimer);
    dropSign();
    dropBackdrop(true);
  });
</script>

<div class="hold" class:holding bind:this={box} inert={holding || undefined}>{@render children()}</div>

<style>
  .hold {
    display: contents;
  }

  /* Getting ready unseen (laid out, its pictures loading); the place's own background shows meanwhile. */
  .holding {
    visibility: hidden;
  }

  :global(.hold-backdrop) {
    position: fixed;
    pointer-events: none;
  }
  :global(.hold-backdrop-part) {
    pointer-events: none;
  }
  :global(.hold-sign) {
    position: fixed;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
</style>
