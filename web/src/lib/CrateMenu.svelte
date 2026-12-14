<script lang="ts">
  // A crate's menu (decision 0058; a genre is a crate of one condition): a long-press on its card on the Crates page, a
  // right-click there, or the ⋮ in its panel. The crate on the card (its picture or its albums' mosaic), Play, Shuffle
  // and Start radio as the large actions (no Play next or Add to queue: a crate's or a playlist's make no sense, the
  // owner) (its tracks as its favourites settings have them),
  // then the shared groups in the table's order (lib/menuTable): View; Save as playlist (a genre: Start a crate from
  // it); Download…, Sync to this device and Share; Edit (one's own); Delete (one's own, last). A word's (a genre, style,
  // mood or tag; decision 0097, administrators'): the sources that say it in its header, Rename everywhere and Merge
  // into… (its spelling, everywhere: the kind's spellings in Catalogue), and, opened from a record's words (`from`),
  // Remove from this record (the record's words of that kind set by hand without it).
  // One crate sheet for every kind (SCENARIOS-DC1b CT1, CT7): its facts and its entries are its entity's (`GET /api/crates/{id}`,
  // `?record=al-n` where a record's chip opened it): its name, count and word's sources, each entry drawn only where it is sent.
  import { hiddenLibraries } from './listFilter.svelte';
  import Asking from './Asking.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import ConfirmSheet from './settings/ConfirmSheet.svelte';
  import { crateEntity, getCrate, getCrateAxes, offlineCrate, setAlbumOverrides, type CrateEntity, type WordSource } from './api';
  import { offered, sends as sendsOf } from './subjectSheet';
  import { me } from './me.svelte';
  import { WORD_FIELD_OF, mergeInto, sourceNames } from './words.svelte';
  import { inApp, type Downloadable } from './app.svelte';
  import DownloadStep from './DownloadStep.svelte';
  import { ICON_OF, inOrder, viewName, type EntryId, type MenuKind } from './menuTable';
  import MenuTable from './MenuTable.svelte';
  import { CRATE, EDIT_CRATE, WORD_LABEL, crateArt, crateName, crateRadio, crates, deleteOwnCrate, genreOf, likeOf, playCrate, seeded, shuffleCrate, startCrate, wordOf, withoutFor } from './crates.svelte';
  import { isKept, setKept } from './kept.svelte';
  import { panel, viewPlaylist } from './panel.svelte';
  import { work } from './panelWork.svelte';
  import { prefs } from './prefs.svelte';
  import { linkTo } from './addresses';
  import { share } from './share';
  import { toast } from './toast.svelte';
  import { plural } from './insights.svelte';
  import { wordChip } from './quickCrate';
  import { grabCrate } from './quickCrates.svelte';
  import { genreAliases, wordsFound } from './search';

  let {
    id,
    onclose,
    onsave,
    from = null,
  }: {
    id: string;
    onclose: () => void;
    /** Its panel's own Make playlist, where it shows. */
    onsave?: () => void;
    /** A word's opened from a record's words: the record, and its words of that kind as it shows them. */
    from?: { album: string; words: string[] } | null;
  } = $props();

  const name = $derived(crateName(id));
  const genre = $derived(genreOf(id));
  /** A style's, a mood's or a tag's (0.9.7): named by its kind, as a genre is. */
  const word = $derived(wordOf(id));
  const crate = $derived(crates.list?.find((c) => c.id === id) ?? null);
  const like = $derived(likeOf(id));
  /** One's own (a permanent crate, a genre and what sounds like a track or an album are the library's). */
  const own = $derived(!!crate && !crate.permanent && !seeded(id));
  const viewed = $derived(panel.viewed === CRATE + id);
  // Its entity (CT1): asked as the sheet opens, with the record whose chip opened it (CT7); nothing else is asked for its facts.
  let entity = $state<CrateEntity | null>(null);
  $effect(() => {
    const c = id;
    entity = null;
    if (!c) return;
    let gone = false;
    crateEntity(c, from?.album ?? null).then(
      (e) => !gone && (entity = e),
      (e) => !gone && toast.fail(e, "The crate's sheet couldn't be read"),
    );
    return () => (gone = true);
  });
  /** The entity's offer named `name`, and whether it sends it. */
  const sends = (name: string) => !!sendsOf(entity, name);
  const titleOf = (e: EntryId, or: string) => offered(entity, e)[0]?.title ?? or;
  // Every kind shows its count (CT1), the server's.
  const tracks = $derived(entity?.count ?? crate?.stats?.tracks ?? null);
  // Sync to this device follows Cratarr's own crates' library.
  const source = $derived(prefs.source || 'cratarr');
  const saidBy = $derived<WordSource[]>(entity?.word?.sources ?? []);

  // A word of 0097's kinds (not a label): who says it, and its spelling changed by an administrator.
  const kindWord = $derived(word && word.kind !== 'label' ? { kind: word.kind, word: word.word } : null);
  const wordAdmin = $derived(kindWord !== null);
  let typed = $state('');
  let known = $state<string[]>([]);
  let knownWait = $state(false);
  function openRename() {
    typed = kindWord?.word ?? '';
    step = 'rename';
  }
  function openMerge() {
    typed = '';
    step = 'merge';
    const k = kindWord?.kind;
    if (!k || known.length) return;
    knownWait = true;
    getCrateAxes(prefs.source || undefined)
      .then(
        (axes) => (known = axes.find((x) => x.key === k)?.values ?? []),
        () => {},
      )
      .finally(() => (knownWait = false));
  }
  // Found as every search finds (lib/search's wordsFound: one way to match words, plans.md 0.19), a genre or a style by its
  // other names too.
  const mergeChips = $derived.by(() => {
    const aliased = kindWord?.kind === 'genre' || kindWord?.kind === 'style' ? genreAliases : undefined;
    const found = wordsFound(typed, known.filter((w) => w !== kindWord?.word), (w) => w, aliased);
    return found.slice(0, typed.trim() ? 60 : 24);
  });
  /** Its spelling becomes `into` everywhere; the panel showing it shows `into`'s. */
  async function spellAs(into: string) {
    const w = kindWord;
    const to = into.trim().replace(/\s+/g, ' ');
    if (!w || !to || to === w.word || working) return;
    working = true;
    const shown = viewed;
    const ok = await mergeInto(w.kind, w.word, to);
    working = false;
    if (!ok) return;
    onclose();
    if (shown) viewPlaylist(`${CRATE}${w.kind}:${to}`);
  }
  function removeHere() {
    const [w, f] = [kindWord, from];
    if (!w || !f) return;
    void run(() => setAlbumOverrides([f.album], { [WORD_FIELD_OF[w.kind]]: f.words.filter((x) => x !== w.word) }), null, "It wasn't removed");
  }

  let working = $state(false);
  /** Delete asked: it asks first (0.18.12), as a playlist's does; confirmed, the crate goes and every view of it closes. */
  let deleting = $state(false);
  async function run(what: () => Promise<unknown>, done: string | null, fail: string) {
    navigator.vibrate?.(8);
    working = true;
    try {
      await what();
      if (done) toast.show({ text: done, tone: 'done' });
      onclose();
    } catch (e) {
      toast.fail(e, fail);
    } finally {
      working = false;
    }
  }
  // Each reads what it needs before closing: closing lets go of `id` (its opener's state), so a view after it read null.
  function view() {
    const c = id;
    onclose();
    viewPlaylist(CRATE + c);
  }
  // Save as playlist: its panel, asking for the new playlist's name (its Make playlist).
  function saveAsPlaylist() {
    const c = id;
    const save = onsave;
    onclose();
    if (save) return save();
    work.making = { for: CRATE + c, state: { name: '', saving: false } };
    viewPlaylist(CRATE + c);
  }
  /** A word's crate (a genre, style, mood, tag or label) as the crate search's term, to refine (0.12: one way to make a
   *  crate; its Edit is the builder). */
  function grabWord() {
    const w = word;
    if (w === null) return;
    onclose();
    grabCrate([wordChip(w.kind, w.word)]);
  }
  /** Sounds like's own crate: its seeds and how alike, as the server made them. */
  function fromLike() {
    const [c, n] = [id, name];
    onclose();
    getCrate(c)
      .then((d) => startCrate(n, d.conditions))
      .catch((e) => toast.fail(e, "The crate couldn't be started"));
  }
  function edit() {
    const c = id;
    onclose();
    viewPlaylist(EDIT_CRATE + c);
  }
  function shareIt() {
    const [c, n] = [id, name];
    onclose();
    share(n, n, linkTo('crates', CRATE + c));
  }

  // Download… (0.10): its tracks as the server lists them for offline listening, the very list Sync keeps (SCENARIOS-DC1b CT2,
  // T-DC1b-24: every one, no cap of the page's), read when the step opens; as files, the crate itself (`what: {kind: 'crate'}`).
  let step = $state<'menu' | 'download' | 'rename' | 'merge'>('menu');
  let all = $state<Downloadable[] | null>(null);
  async function download() {
    step = 'download';
    if (all) return;
    try {
      const r = await offlineCrate(id, prefs.source || undefined, withoutFor(id));
      all = r.tracks.map((t) => ({ source: t.source, id: t.id, name: t.name, artist: t.artist, album: t.album, album_id: t.album_id ?? null }));
    } catch (e) {
      step = 'menu';
      toast.fail(e, "Its tracks couldn't be read");
    }
  }
  // One crate kind for every crate (CT1): a genre's is a crate's, its entries as its entity sends them.
  const kind: MenuKind = 'crate';
</script>

{#snippet entry(e: EntryId)}
  {#if e === 'view'}
    {#if !viewed && sends('view')}<MenuEntry icon={ICON_OF.view} label={titleOf(e, viewName(genre !== null ? 'genre' : 'crate'))} onclick={view} />{/if}
  {:else if e === 'startCrate'}
    {#if like !== null && sends('start_crate')}<MenuEntry icon="crates" label={titleOf(e, 'Start a crate from it')} onclick={fromLike} />{/if}
  {:else if e === 'grabCrate'}
    {#if word !== null && sends('grab_crate')}<MenuEntry icon="crates" label={titleOf(e, 'Grab a crate')} onclick={grabWord} />{/if}
  {:else if e === 'saveAsPlaylist'}
    {#if sends('save_as_playlist')}<MenuEntry icon="intoBox" label={titleOf(e, 'Save as playlist')} onclick={saveAsPlaylist} />{/if}
  {:else if e === 'download'}
    {#if sends('download')}<MenuEntry icon="arrowDownToLine" label={titleOf(e, 'Download…')} onclick={download} />{/if}
  {:else if e === 'keep'}
    {#if inApp && sends('sync')}
      {@const s = source}
      {@const on = isKept('crate', s, id)}
      <MenuEntry icon="download" label={titleOf(e, 'Sync to this device')} switched={on} onclick={() => setKept('crate', s, id, !on, name)} />
    {/if}
  {:else if e === 'share'}
    {#if sends('share')}<MenuEntry icon="share" label={titleOf(e, 'Share')} onclick={shareIt} />{/if}
  {:else if e === 'edit'}
    {#if own && sends('edit')}<MenuEntry icon="pencil" label={titleOf(e, 'Edit')} onclick={edit} />{/if}
  {:else if e === 'renameWord'}
    {#if wordAdmin && sends('rename_word')}<MenuEntry icon="pencil" label={titleOf(e, 'Rename everywhere')} onclick={openRename} />{/if}
  {:else if e === 'mergeWord'}
    {#if wordAdmin && sends('merge_word')}<MenuEntry icon="arrowRight" label={titleOf(e, 'Merge into…')} onclick={openMerge} />{/if}
  {:else if e === 'removeWord'}
    <!-- CT7: offered by the record's own Edit right (CN5), as the entity asked with the record says. -->
    {#if kindWord && from && sends('remove_from_record')}<MenuEntry icon="minus" label={titleOf(e, 'Remove from this record')} disabled={working} onclick={removeHere} />{/if}
  {:else if e === 'deleteCrate'}
    {#if own && sends('delete')}<MenuEntry icon="trash" label={titleOf(e, 'Delete crate')} danger disabled={working} onclick={() => (deleting = true)} />{/if}
  {/if}
{/snippet}

{#if deleting}
  <ConfirmSheet
    title={`Delete ${name}?`}
    label="Delete"
    onconfirm={() => void run(() => deleteOwnCrate(id), null, "The crate wasn't deleted").finally(() => (deleting = false))}
    onclose={() => !working && (deleting = false)}
  />
{:else}
<MenuSheet
  label={name}
  {onclose}
  images={crateArt(id)}
  title={name}
  item={{ title: name }}
  chips={[
    word !== null ? WORD_LABEL[word.kind] : like !== null ? 'Sounds like' : 'Crate',
    ...(tracks !== null ? [plural(tracks, 'track')] : []),
    ...(kindWord && saidBy.length ? [sourceNames(saidBy)] : []),
  ]}
  actions={step !== 'menu'
    ? []
    : inOrder(kind, [
        { icon: 'play', label: 'Play', disabled: working, onclick: () => run(() => playCrate(id, name, 'play'), null, 'Could not start playing') },
        { icon: 'shuffle', label: 'Shuffle', disabled: working, onclick: () => run(() => shuffleCrate(id, name), null, 'Could not start playing') },
        { icon: 'radio', label: 'Start radio', disabled: working, onclick: () => run(async () => crateRadio(id, name), null, "The radio didn't start") },
      ])}
  onback={step === 'menu' ? null : () => (step = 'menu')}
  {step}
>
  {#if step === 'download'}
    {#if all}<DownloadStep what={{ kind: 'crate', id, ...(prefs.source ? { source: prefs.source } : {}), without: withoutFor(id) ?? [] }} tracks={all} {onclose} />{:else}<Asking />{/if}
  {:else if step === 'rename'}
    <div class="step field">
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" aria-label="Spelled as" autofocus bind:value={typed} onkeydown={(e) => e.key === 'Enter' && void spellAs(typed)} />
    </div>
    <MenuEntry icon="check" label="Done" disabled={working || !typed.trim() || typed.trim() === kindWord?.word} onclick={() => void spellAs(typed)} />
  {:else if step === 'merge'}
    <div class="step field">
      <input type="search" placeholder="Find a word" aria-label="Find a word" bind:value={typed} />
    </div>
    {#if knownWait}
      <Asking />
    {:else}
      <div class="step chips">
        {#each mergeChips as w (w)}
          <button class="chip" disabled={working} onclick={() => void spellAs(w)}>{w}</button>
        {/each}
      </div>
    {/if}
  {:else}
    <!-- The shared groups, in the table's order (decision 0058, lib/menuTable). -->
    <MenuTable {kind} {entry} />
  {/if}
</MenuSheet>
{/if}

<style>
  .step {
    padding: 0 16px 8px;
  }

  .field {
    display: grid;
  }

  /* Record Edit's field and chips (lib/RecordEdit). */
  input {
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: 15px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--bg);
    color: inherit;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }
</style>
