<script lang="ts">
  // Layout (the owner, 2026-10-25: Display's concerns apart): where things sit below 1024 px, where the bar of pages
  // runs along an edge: the bar's edge and when it slides away, the sticky action bar, the mini-player's edge and its Previous
  // and Next buttons, and where each of the two kinds of controls floats (App reads them all).
  import ChoiceRow from './ChoiceRow.svelte';
  import { glass } from '../glass.svelte';
  import { prefs } from '../prefs.svelte';
  import Group from './Group.svelte';
  import Item from './Item.svelte';
  import { offerReset, pref } from './reset.svelte';

  const EDGES: { value: 'top' | 'bottom'; label: string }[] = [
    { value: 'top', label: 'Top' },
    { value: 'bottom', label: 'Bottom' },
  ];

  // From 1024 px the pages are in the sidebar on the left (App: one glass only below it): the bar's own rows (its edge, when it
  // slides away) apply below that width only, so they are dimmed above it, each its (i) saying why (the owner, 2026-10-25).
  // The sidebar's "Keep the sidebar section open" is the other way round: it needs a sidebar, so it is dimmed below 1024 px
  // and its (i) says why there. The mini-player's and the controls' edges apply at any width, beside the sidebar too
  // (0.19.1, the owner, 2026-12-08).
  const side = $derived(!glass.one);
  const WHY = 'With a window this wide the pages are in the sidebar on the left, so this applies only to a narrower window (under 1024 px), where the bar of pages runs along the top or the bottom.';
  const why = $derived(side ? WHY : null);
  /** The other way round: a section of the sidebar to keep open means nothing where the pages are in a bar along an edge. */
  const NARROW = 'With a window this narrow the pages are in the bar along an edge, so there is no sidebar section to keep open.';

  // What Reset puts back (lib/settings/reset): each as its row names it, its default the prefs'.
  const EDGE = (v: string) => (v === 'bottom' ? 'Bottom' : 'Top');
  offerReset('layout', () => [
    pref('navAt', 'Navigation bar', EDGE),
    pref('navHidesOnItem', 'Hide when opening a library item'),
    pref('navHides', 'Hide when scrolling'),
    pref('miniAt', 'Mini player', EDGE),
    pref('miniPrevious', 'Previous button'),
    pref('miniNext', 'Next button'),
    pref('sidebarStaysOpen', 'Keep the sidebar section open'),
    pref('navControlsAt', 'Navigation controls', EDGE),
    pref('contentControlsAt', 'Content controls', EDGE),
  ]);
</script>

<!-- Where the bar of pages runs along an edge (below 1024 px; the owner, 2026-10-25): which edge, whether it slides
     away while scrolling (panels open under it either way); the mini-player's edge; where each of the two kinds of
     controls floats. Along an edge, from it inwards: the bar, the mini-player, the controls. -->
<Group>
  <ChoiceRow name="Navigation bar" more={why} disabled={side} options={EDGES} value={prefs.navAt} onchange={(v) => (prefs.navAt = v)} />
  <Item
    name="Hide when opening a library item"
    line={prefs.navAt === 'bottom' ? 'Not along the bottom' : null}
    more={why}
    disabled={side || prefs.navAt === 'bottom'}
    toggle={{ checked: prefs.navHidesOnItem && prefs.navAt !== 'bottom', onchange: (on) => (prefs.navHidesOnItem = on) }}
  />
  <!-- Along the bottom it never slides away (the owner, 2026-10-25). -->
  <Item
    name="Hide when scrolling"
    line={prefs.navAt === 'bottom' ? 'Not along the bottom' : null}
    more={why}
    disabled={side || prefs.navAt === 'bottom'}
    toggle={{ checked: prefs.navHides && prefs.navAt !== 'bottom', onchange: (on) => (prefs.navHides = on) }}
  />
  <ChoiceRow name="Mini player" options={EDGES} value={prefs.miniAt} onchange={(v) => (prefs.miniAt = v)} />
  <!-- The mini player's own Previous and Next, at its right end (the owner, 2026-12-14: for tablets and desktops); its swipe
       skips either way. -->
  <Item
    name="Previous button"
    line="On the mini player"
    toggle={{ checked: prefs.miniPrevious, onchange: (on) => (prefs.miniPrevious = on) }}
  />
  <Item
    name="Next button"
    line="On the mini player"
    toggle={{ checked: prefs.miniNext, onchange: (on) => (prefs.miniNext = on) }}
  />
  <!-- A section the person opened stays expanded through picking its links and page changes (App); off, it folds as soon
       as a link is chosen, which is the default (why: lib/prefs sidebarStaysOpen). It applies only beside the sidebar,
       which only a wide window has: the rows of the bar above it are the other way round. -->
  <Item
    name="Keep the sidebar section open"
    line={side ? 'Library, Discover' : 'Only on a wide window'}
    more={side ? null : NARROW}
    disabled={!side}
    toggle={{ checked: prefs.sidebarStaysOpen && side, onchange: (on) => (prefs.sidebarStaysOpen = on) }}
  />
  <ChoiceRow name="Navigation controls" line="Back, Home and the title" options={EDGES} value={prefs.navControlsAt} onchange={(v) => (prefs.navControlsAt = v)} />
  <ChoiceRow name="Content controls" line="The search, the filter and View" options={EDGES} value={prefs.contentControlsAt} onchange={(v) => (prefs.contentControlsAt = v)} />
</Group>
