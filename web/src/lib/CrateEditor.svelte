<script lang="ts">
  // A crate's conditions being made or changed (decision 0024), in the crate's panel in its edit mode, where its tracks
  // were (lib/PlaylistView.svelte): the same editor for a new crate and one's own. Its conditions all hold (AND), each
  // can be negated or muted; OR within an axis by choosing several values or a range. They are the Filter sheet's cards
  // (lib/ConditionList, decision 0061), on the whole library's tracks (no Any or All). The controls come from the
  // server's axis list (kind and domain), so a new axis needs nothing here. Below them, the unsaved crate itself
  // (lib/CrateResults, the list a crate being grabbed shows too); its size goes to the panel (`total`), which shows it
  // under the name.
  // One crate, two views (0.13, decision 0088; the owner, 2026-10-31): a Sentence / Conditions switch over the same
  // conditions. The sentence (lib/CrateSentence) says what it can of them (lib/quickCrate chipsOf, named by the server's
  // `names`), the rest as how many more; the conditions are the cards. An edit in either is the crate's conditions, so
  // the other shows it. It opens on the sentence where the sentence can say all of it.
  // The one place a crate is built (0.13; the owner, 2026-10-31: "one place where to show contents or building of a
  // crate, and that is in the panel"): a crate grabbed (a search's card, a menu's Sounds like this) opens here with its
  // sentence as it was read (`sentence`) or its words still to read (`words`); a new one empty, the caret in its field.
  import { untrack } from 'svelte';
  import { hiddenLibraries } from './listFilter.svelte';
  import { getCrateAxes, getLibraries, previewCrate, type Axis, type Condition, type LibrariesView, type ListProfileData } from './api';
  import { axesAsked } from './crateAxes';
  import LibraryChip from './LibraryChip.svelte';
  import { libraryRows, turned } from './crateRows';
  import ConditionList from './ConditionList.svelte';
  import CrateResults from './CrateResults.svelte';
  import CrateSentence from './CrateSentence.svelte';
  import { LIKE_MOST, chipsOf, conditionsOf, crateActions, nameOf, namesOf, type Chip, type Modes, type Named } from './quickCrate';
  import ListProfile from './ListProfile.svelte';
  import { excludedArtists, loadCrateArtists, setNotInCrate } from './excludedArtists.svelte';
  import Seg from './Seg.svelte';
  import { prefs, type FilterCondition } from './prefs.svelte';
  import { toast } from './toast.svelte';

  let {
    conditions = $bindable(),
    off = $bindable([]),
    total = $bindable(null),
    names = {},
    crate = null,
    name = '',
    sentence = null,
    words = '',
    named = $bindable(''),
  }: {
    conditions: FilterCondition[];
    /** Its library rows (SCENARIOS-DC1b CU20.1): the libraries it leaves out, its own; the switch narrows after them. */
    off?: string[];
    total?: number | null;
    /** The server's names for the ids its conditions hold (decision 0088). */
    names?: Readonly<Record<string, Named>>;
    /** The crate's id, one already made: its artists left out by hand show in both views. */
    crate?: string | null;
    /** Its name: a built-in crate's says its Sounds like briefly ("Sounds like your week"). */
    name?: string;
    /** A grabbed crate's terms as they were read, its sentence as it starts. */
    sentence?: { chips: Chip[]; min: number; modes: Modes } | null;
    /** Words to read into its sentence as it opens. */
    words?: string;
    /** The name its sentence gives it (lib/quickCrate nameOf), for a crate not named yet. */
    named?: string;
  } = $props();

  // Its artists left out by hand (Not in this crate, decision 0083): "but not <artist>" in the sentence, a row of them
  // under the cards, one tapped taken back. Their own mechanism; the views only say them.
  $effect(() => {
    if (crate) untrack(() => loadCrateArtists(crate));
  });
  const excluded = $derived(crate ? (excludedArtists.crates[crate] ?? []).map((a) => a.name) : []);
  const takeBack = (artist: string) => crate && setNotInCrate(crate, artist, false).catch((e) => toast.fail(e, `${artist} wasn't taken back`));

  /** Names learnt here: a seed added on a card, a term read in the sentence. */
  let added = $state<Record<string, Named>>({});
  const allNames = $derived({ ...names, ...added });

  const VIEWS = [
    { value: 'sentence', label: 'Sentence' },
    { value: 'conditions', label: 'Conditions' },
  ];
  // The sentence's terms, cut and joins while it shows, and what it cannot say, kept as it is.
  let chips = $state<Chip[]>([]);
  let min = $state(0);
  let count = $state(LIKE_MOST);
  let modes = $state<Modes>({});
  let rest = $state<Condition[]>([]);
  /** A Sounds like said briefly (a built-in crate's), kept as it is among the conditions. */
  let brief = $state<{ text: string; condition: Condition } | null>(null);
  function toSentence() {
    const r = chipsOf(conditions, allNames, name);
    [chips, min, count, modes, rest, brief] = [r.chips, r.min, r.count, r.modes, r.rest, r.brief];
    view = 'sentence';
  }
  let view = $state<'sentence' | 'conditions'>('conditions');
  untrack(() => {
    if (sentence) [chips, min, count, modes, view] = [sentence.chips, sentence.min, LIKE_MOST, sentence.modes, 'sentence'];
    else if (!chipsOf(conditions, allNames, name).rest.length) toSentence();
  });
  $effect(() => {
    named = nameOf(chips);
  });
  /** The sentence (lib/CrateSentence): its words read in, the caret put in its field. */
  let said = $state<{ add: (words: string) => Promise<void>; focus: () => void; pick: () => void }>();
  /** What is typed in it and not read yet. */
  let typed = $state('');
  // Its profile only when asked (0.17, the owner: "I don't want the profile always ... optional at the very least"): folded
  // until its pill opens it, and then asked again at each change, as the list is.
  let profileOpen = $state(false);
  let profile = $state<ListProfileData | null>(null);
  $effect(() => {
    // Its rows, the library mode's source and the libraries switched off read here, so a row turned or a library switched
    // asks again (the repository audit of 2026-12-10, item 5).
    const [open, k, rows, source, without] = [profileOpen, JSON.stringify(conditions), off, prefs.source || undefined, hiddenLibraries()];
    if (!open || !untrack(() => conditions.length)) return void (profile = null);
    let gone = false;
    const t = setTimeout(() => {
      previewCrate(JSON.parse(k), 1, source, { without, off: rows, profile: true }).then(
        (p) => !gone && (profile = p.profile ?? null),
        () => {},
      );
    }, 300);
    return () => {
      gone = true;
      clearTimeout(t);
    };
  });
  let started = false;
  $effect(() => {
    const s = said;
    if (!s || started) return;
    started = true;
    untrack(() => {
      if (words.trim()) void s.add(words);
      else if (!crate && !conditions.length) s.focus();
    });
  });
  // The sentence's edits are the crate's conditions (what it cannot say after them), its terms' names learnt.
  $effect(() => {
    if (view !== 'sentence') return;
    const next = [...conditionsOf(chips, min, modes, count), ...(brief ? [brief.condition] : []), ...rest];
    untrack(() => {
      const learnt = namesOf(chips);
      if (Object.keys(learnt).some((k) => allNames[k]?.name !== learnt[k].name)) added = { ...added, ...learnt };
      if (JSON.stringify(next) !== JSON.stringify(conditions)) conditions = next;
    });
  });

  // Its library rows (SCENARIOS-DC1b CU20.1): the libraries the account sees on Cratarr's own server, each the control's chip, a
  // switch of the crate's own, saved with it (`off`); the preview and the axes count its rows, then the switch.
  let libraries = $state<LibrariesView | null>(null);
  getLibraries().then(
    (v) => (libraries = v),
    (e) => toast.fail(e, "The libraries couldn't be loaded"),
  );
  const rows = $derived(libraryRows(libraries, 'cratarr'));

  // The axes: their kinds and domains in this library.
  let axes = $state<Axis[] | null>(null);
  // Each axis counted over what the crate's other conditions hold (disjunctive facets, the owner 2026-12-08): asked again when
  // those change, a moment after the last edit; the axes shown kept meanwhile, an older answer never over a newer one.
  const counted = $derived(JSON.stringify(axesAsked(conditions)));
  let asked = 0;
  $effect(() => {
    // Counted over the libraries switched on, in the library mode's source, both read here as the crate's preview reads them
    // (the owner, 2026-11-02: a mood said 18, the crate then 0: all 18 in Incoming, switched off).
    const [key, without, rowsOff, source, n] = [counted, hiddenLibraries(), off, prefs.source || undefined, ++asked];
    const t = setTimeout(
      () =>
        getCrateAxes(source, without, rowsOff, JSON.parse(key)).then(
          (a) => n === asked && (axes = a),
          (e) => {
            axes ??= [];
            toast.fail(e, "The crate's axes couldn't be loaded");
          },
        ),
      untrack(() => axes) ? 250 : 0,
    );
    return () => clearTimeout(t);
  });
</script>

<div class="editor">
  <div class="views">
    <Seg label="Show the crate as" options={VIEWS} bind:value={() => view, (v) => (v === 'sentence' ? toSentence() : (view = 'conditions'))} />
  </div>
  {#if view === 'sentence'}
    <div class="sentence">
      <CrateSentence bind:this={said} bind:chips bind:min bind:count bind:modes bind:text={typed} {rest} brief={brief?.text ?? null} {excluded} onexcluded={takeBack} onmore={() => (view = 'conditions')} />
    </div>
  {:else}
    <ConditionList bind:conditions {axes} crate names={allNames} onnamed={(id, n) => (added = { ...added, [id]: n })} />
    {#if excluded.length}
      <p class="left">
        <span class="row-head">Not in this crate</span>
        {#each excluded as artist (artist)}<button aria-label="Take {artist} back into this crate" onclick={() => takeBack(artist)}>{artist}</button>{/each}
      </p>
    {/if}
  {/if}

  {#if rows.length > 1}
    <ul class="rows" aria-label="Libraries">
      {#each rows as r (r.key)}
        {@const on = !off.includes(r.key)}
        <li><LibraryChip name={r.name} use={r.use} {on} last={on && rows.filter((x) => !off.includes(x.key)).length === 1} onturn={(v) => (off = turned(off, r.key, v))} /></li>
      {/each}
    </ul>
  {/if}

  {#if conditions.length}<div class="profile"><ListProfile data={profile} bind:open={profileOpen} /></div>{/if}

  <div class="results">
    <CrateResults
      {conditions}
      {off}
      name={name || 'New crate'}
      bind:total
      views={crate ?? 'quick'}
      onnames={(n) => (added = { ...added, ...n })}
      pick={view === 'sentence' && crateActions(typed) === 'pick' ? () => said?.pick() : null}
    />
  </div>
</div>

<style>
  .editor {
    padding: 0 12px;
  }

  .views {
    display: flex;
    padding: 4px 0 12px;
  }

  .sentence {
    display: grid;
    gap: 10px;
  }

  /* As the crate's own "Not in this crate" row (lib/PlaylistView .genres). */
  .left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 12px 0 0;
  }

  .left .row-head {
    color: var(--muted);
    font-size: 13px;
  }

  .left button {
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 14px;
    text-decoration: line-through;
    cursor: pointer;
  }

  /* Its library rows, as the Filter sheet's chips. */
  .rows {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 12px 0 0;
    padding: 0;
    list-style: none;
  }

  /* Its fold's pill on a divider, as in a list's header (lib/ListProfile), room kept below it. */
  .profile {
    margin: 18px 0 12px;
  }

  .results {
    display: grid;
    /* Its column no wider than the pane (0.19.9): a grid's column takes its content's widest line by default, so a row's
       artists as one long line widened the pane and shifted it left; the row cuts that line with an ellipsis instead. */
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    margin: 18px 0 0;
  }
</style>
