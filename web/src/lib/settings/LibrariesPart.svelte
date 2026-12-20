<script lang="ts">
  // Libraries: each server library (Cratarr's own: each folder, decision 0044) a row with its use and where it is;
  // its own page behind it (`thing`: `lib:<server>:<library>`) with its use and, for a used one, its quality limit, its
  // tag splitting (OQ-GEN-22: its own, a page of its own, `tags:<server>:<library>`) and dot (decision 0034); Music's names,
  // how long deleted records are kept, the disk floor (AL03), the catalogue and the tag splitting new libraries and own
  // music start from (its own page, `tags`). Saved as they change (the owner, 2026-11-02: no Unsaved changes bar).
  import ChoiceRow from './ChoiceRow.svelte';
  import { loadRuntime, runtime, saveRuntime } from '../serverRuntime.svelte';
  import { KIND_NAMES, readWords, words } from '../words.svelte';
  import { folderStatus, getCatalogue, getUsers, type FolderStatus, type CatalogueKind, type LibrarySetting, type PlacedLibrary } from '../api';
  type Fetcher = NonNullable<LibrarySetting['fetcher']>;
  import { floor, loadFloor, saveFloor } from '../floor.svelte';
  import { reach } from '../reach.svelte';
  import { floorRow } from '../room';
  import { ownMusicOff, withOwnMusic } from '../ownMusic';
  import MenuSheet from '../MenuSheet.svelte';
  import { backFromThing, openThing } from '../panel.svelte';
  import { nameThing } from '../settingsSections.svelte';
  import ChoiceSheet from './ChoiceSheet.svelte';
  import ConfirmSheet from './ConfirmSheet.svelte';
  import { count, ed, QUALITIES, USES, type Draft } from './editor.svelte';
  import FolderBrowser from './FolderBrowser.svelte';
  import { folderMoved, libraryOf } from './libraryIds';
  import Group from './Group.svelte';
  import Item from './Item.svelte';
  import ValueSheet from './ValueSheet.svelte';
  import WordsPart from './WordsPart.svelte';
  import { artistSeparatorsRefused, encodingOf, genreSeparatorsRefused, splittingLine, textOf, type SplitText } from './tagRules';
  import WrittenSheet from './WrittenSheet.svelte';
  import { beatThisRow } from '../runtimeRows';
  import { Said } from '../said';

  let { thing = null }: { thing?: string | null } = $props();

  // The choice sheets' choices: a use, a quality limit.
  const USE_OPTIONS = USES.map((x) => ({ value: x.id, label: x.label }));
  const QUALITY_OPTIONS = QUALITIES.map((q) => ({ value: q.id, label: q.label }));
  // An Incoming library's fetcher (decision 0099's amendment; the owner, 2026-11-03: Lidarr and Soulseek siblings): whose
  // records come into it, one library per fetcher (decision 0096), chosen here; another library that had it, none.
  const FETCHER_OPTIONS: { value: 'none' | Fetcher; label: string }[] = [
    { value: 'none', label: 'Nothing' },
    { value: 'lidarr', label: 'Lidarr' },
    { value: 'soulseek', label: 'Soulseek' },
  ];
  const fetcherLabel = (f: Fetcher | null | undefined) => FETCHER_OPTIONS.find((o) => o.value === (f ?? 'none'))!.label;
  function setFetcher(l: Lib, v: 'none' | Fetcher) {
    const f = v === 'none' ? null : v;
    if (f) for (const x of libsOf(l.d)) if (x.id !== l.id && ed.policyOf(l.d, x.id).fetcher === f) ed.setPolicy(l.d, x.id, { fetcher: null });
    ed.setPolicy(l.d, l.id, { fetcher: f });
  }
  let choosingFetcher = $state<Lib | null>(null);
  // An Incoming library's Add to by default (0101 point 2): one of its server's main libraries, the first unless chosen.
  let choosingAddTo = $state<Lib | null>(null);
  const mainsOf = (d: Draft) => libsOf(d).filter((x) => ed.useOf(d, x.id) === 'main');
  const useLabel = (id: string) => USES.find((u) => u.id === id)?.label ?? id;
  const qualityLabel = (id: string) => QUALITIES.find((q) => q.id === id)?.label ?? id;
  // The Catalogue's words (decision 0097): what is written into the files, in its sheet; sources and spellings, a page
  // per kind (lib/settings/WordsPart).
  $effect(() => readWords());
  let writtenOpen = $state(false);
  const writtenLine = $derived.by(() => {
    const on = (words.value?.kinds ?? []).filter((k) => k.write && k.kind !== 'year').map((k) => (k.kind === 'type' ? 'Types and years' : KIND_NAMES[k.kind]));
    return on.length ? on.join(', ') : 'Nothing';
  });
  const USE_MORE =
    "Main library: the music everyone here shares, every one equal; the first in this list is where music goes when nothing else is said. Incoming: new music waiting to be heard and added.";
  const QUALITY_MORE =
    "As albums move into this library or are added to it, only lossless files above the limit are converted, to FLAC at the limit; lossy files and those within it stay as they are. Sync and Export don't follow it.";
  const TAGS_MORE =
    'How tags with several artists or genres in one value are read. The files are never changed: this is only how Cratarr reads them.\n\nArtist separators: "&", "," and "feat." are never split on, as they are part of credits.';

  // A server's name; its id only beside another of its kind.
  const serverLabel = (d: Draft) => `${ed.kindOf(d)?.label ?? d.kind}${ed.drafts.filter((x) => x.kind === d.kind).length > 1 ? ` (${d.id})` : ''}`;

  // Cratarr's own folders (decision 0044): the chosen ones, kept in its settings (`folders`); from before there was a
  // choice, the libraries it found.
  const chosenOf = (d: Draft): string[] =>
    Array.isArray(d.values.folders) ? (d.values.folders as string[]) : (d.view?.server_libraries.map((l) => l.id) ?? []);
  const folderName = (p: string) => p.split('/').filter(Boolean).pop() ?? p;
  let browsing = $state<Draft | null>(null);
  // The own-music folder (decision 0101 point 9): one setting, a subfolder per account in it, made at its first use.
  let browsingOwn = $state<Draft | null>(null);
  const ownOf = (d: Draft) => (typeof d.values.own_music === 'string' ? d.values.own_music.trim() : '');
  // Own music per account, on or off (0.17, the owner): off, no Your music anywhere for it and no Add to Your music. Every account
  // a switch, on unless switched off.
  let accounts = $state<string[]>([]);
  $effect(() => {
    getUsers().then(
      (u) => (accounts = u.filter((x) => x.active).map((x) => x.name)),
      () => {},
    );
  });

  function addFolder(d: Draft, path: string) {
    const now = chosenOf(d);
    if (!now.includes(path)) d.values.folders = [...now, path];
  }

  function removeFolder(l: Lib) {
    ed.setUse(l.d, l.id, 'unused');
    l.d.values.folders = chosenOf(l.d).filter((p) => p !== l.where);
  }
  // Change folder (CU18): the same library, its id, use, name, dot and switches kept, in another folder; the server reads a path
  // changed on an id as a move (CU17), not as one library gone and another come.
  let moving = $state<Lib | null>(null);
  function moveFolder(l: Lib, to: string) {
    moving = null;
    const folders = folderMoved(chosenOf(l.d), l.where, to);
    if (!folders) return;
    l.d.values.folders = folders;
    ed.setPath(l.d, l.id, to);
  }

  // Each chosen folder's state, asked for as the list shows.
  let statuses = $state<Record<string, FolderStatus>>({});
  $effect(() => {
    const paths = ed.drafts.filter((d) => d.enabled && d.kind === 'cratarr').flatMap(chosenOf);
    for (const p of paths) {
      if (statuses[p]) continue;
      folderStatus(p).then(
        (st) => (statuses[p] = st),
        () => {},
      );
    }
  });

  const size = (b: number) => (b >= 1e12 ? `${(b / 1e12).toFixed(1)} TB` : `${Math.round(b / 1e9)} GB`);
  const tracksOf = (n: number | null) => (n ? `${count(n)} ${n === 1 ? 'track' : 'tracks'}` : null);
  /** A folder's line: its tracks, its disk's free space, and read only where that matters. */
  const statusLine = (st: FolderStatus, use: string) =>
    [tracksOf(st.tracks), st.free !== null ? `${size(st.free)} free` : null, !st.writable && use !== 'unused' ? 'read only' : null].filter(Boolean).join(' · ');
  /** Another server's library: its path as the server sees it, and where that is in Cratarr's folders. */
  const mapping = (l: { paths: string[]; folders: string[] }) =>
    l.paths.length && l.paths.join(', ') !== l.folders.join(', ') ? `${l.paths.join(', ')} → ${l.folders.join(', ')}` : l.folders.join(', ');

  /** One library as a row and a page show it: its name, where, and what is wrong with it. */
  type Lib = { d: Draft; id: string; name: string; where: string; problem: string | null; status: string | null; folder: boolean };
  function libsOf(d: Draft): Lib[] {
    if (d.kind === 'cratarr')
      return chosenOf(d).map((path) => {
        const st = statuses[path];
        // By its library's id (CU18): the server's for the folder, its path until the server has read it.
        const id = libraryOf(d.view?.server_libraries ?? [], path);
        const u = ed.useOf(d, id);
        return {
          d,
          id,
          // Its own name where given (the owner, 2026-11-02), else its folder's.
          name: ed.policyOf(d, id).name?.trim() || folderName(path),
          where: path,
          problem: st && !st.exists ? 'Not found. Mount it into Cratarr and restart it.' : st && !st.writable && u !== 'unused' ? 'Read only' : null,
          status: st && st.exists ? statusLine(st, u) : null,
          folder: true,
        };
      });
    return (d.view?.server_libraries ?? []).map((l: PlacedLibrary) => {
      const u = ed.useOf(d, l.id);
      const problem = l.folders.length
        ? l.read_only && u !== 'unused'
          ? `Cratarr can't write here, so records can’t be ${u === 'main' ? 'added or deleted' : 'deleted'}. Mount it writable and give Cratarr's user write access.`
          : null
        : u !== 'unused'
          ? `Cratarr can't see these files.${l.paths.length ? ` Mount ${ed.kindOf(d)?.label ?? d.kind}'s folder ${l.paths.join(', ')} into Cratarr and restart it.` : ''}`
          : null;
      return { d, id: l.id, name: l.name, where: l.folders.length ? mapping(l) : l.paths.join(', '), problem, status: null, folder: false };
    });
  }

  const libThing = (l: Lib) => `lib:${l.d.id}:${l.id}`;
  const libTagsThing = (l: Lib) => `tags:${l.d.id}:${l.id}`;
  /** The library `<server>:<library>` names, while it is there. */
  function libNamed(rest: string): Lib | null {
    const at = rest.indexOf(':');
    const d = ed.drafts.find((x) => x.id === rest.slice(0, at));
    return d ? (libsOf(d).find((l) => l.id === rest.slice(at + 1)) ?? null) : null;
  }
  const open = $derived(thing?.startsWith('lib:') ? libNamed(thing.slice(4)) : null);
  // A library's own tag splitting (OQ-GEN-22): its own page, a step below the library's.
  const tagsOf = $derived(thing?.startsWith('tags:') ? libNamed(thing.slice(5)) : null);
  /** A library's tag splitting as its editors show it: its own, else (not saved yet) the default it will start from. */
  const libText = (l: Lib): SplitText => textOf(ed.policyOf(l.d, l.id).tag_rules ?? ed.rules);
  const setLibText = (l: Lib, key: keyof SplitText, v: string) => ed.setPolicy(l.d, l.id, { tag_rules: encodingOf({ ...libText(l), [key]: v }) });
  const wordsThing = $derived(thing === 'words' || !!thing?.startsWith('words:'));
  nameThing(() =>
    thing === 'tags'
      ? 'For new libraries and own music'
      : tagsOf
        ? 'Tag splitting'
        : thing === 'words'
        ? 'Sources and spellings'
        : thing?.startsWith('words:')
          ? (KIND_NAMES[thing.slice(6) as CatalogueKind] ?? null)
          : open
            ? open.name
            : null,
  );
  // A library gone (removed, or its server's): back to the list.
  $effect(() => {
    if (thing && thing !== 'tags' && !wordsThing && !open && !tagsOf) backFromThing('libraries');
  });

  // The catalogue's progress, while this part shows.
  $effect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      try {
        ed.cat = await getCatalogue();
      } catch {
        /* the status line keeps its last value */
      }
      if (!stopped) timer = setTimeout(poll, 5000);
    }
    timer = setTimeout(poll, 5000);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  // A value typed in its sheet: Names (measured as it is typed, put back on Cancel), the days, the tag rules. `refuse`: why
  // what is typed can't be taken (genre separators holding "&", OQ-GEN-21), said under the field; Done keeps the sheet then.
  type Typing = {
    title: string;
    value: string;
    type?: 'text' | 'number';
    help?: string;
    placeholder?: string;
    lines?: boolean;
    suffix?: string;
    refuse?: (v: string) => string | null;
    save: (v: string) => void;
  };
  let typing = $state<Typing | null>(null);
  let refused = $state<string | null>(null);
  let naming = $state<string | null>(null);
  let namingTaken = false;
  let colouring = $state<Lib | null>(null);
  /** The library whose use is being chosen (the choice sheet). */
  let choosingUse = $state<Lib | null>(null);
  /** The library whose quality limit is being chosen (the choice sheet). */
  let choosingQuality = $state<Lib | null>(null);
  let removing = $state<Lib | null>(null);
  const lines = (t: string) => t.split('\n').map((l) => l.trim()).filter(Boolean);
  // The server's own settings (lib/serverRuntime), read once here.
  loadRuntime();
  const ANALYSIS: { value: 'keep' | 'all' | 'off'; label: string }[] = [
    { value: 'keep', label: 'New music' },
    { value: 'all', label: 'All' },
    { value: 'off', label: 'Off' },
  ];
  const ANALYSIS_MORE =
    "Cratarr's own analysis of the music: waveforms, tempo, loudness and the visuals' signals.\n\nNew music: what comes in, once half the library has an analysis (the first pass made elsewhere, or all of it here). All: everything, here. Off: none here.";
  const BEAT_THIS_MORE =
    'Beats and downbeats as the Beat This! model hears them, for the visuals: heard here as new music comes in (about 650 MB while it hears). Off, they come from tools/beat_this_pass.py on another computer, or the visuals keep the beat grid of the analysis.';
  // The disk floor (AL03): read as the part shows, set at once in its sheet; none out of reach (AL04.5).
  loadFloor();
  let flooring = $state(false);
  const floorShown = $derived(floorRow(floor.value, reach.away));
  const FLOOR_MORE = "Below this much free space where users' music lands, their new Wants wait. Administrators' go on.";
</script>

{#if open}
  {@const l = open}
  {@const u = ed.useOf(l.d, l.id)}
  {@const pol = ed.policyOf(l.d, l.id)}
  <Group>
    {#if l.folder}
      <!-- Cratarr's own library: its name, the folder's until another is given (the owner, 2026-11-02: it could not be
           changed, "It just picks the path"); emptied, the folder's again. -->
      <Item
        name="Name"
        value={l.name}
        onclick={() =>
          (typing = { title: 'Name', value: l.name, placeholder: folderName(l.where), save: (v) => ed.setPolicy(l.d, l.id, { name: v.trim() && v.trim() !== folderName(l.where) ? v.trim() : null }) })}
      />
    {/if}
    <!-- The row says it, the choice sheet picks it (the owner, 2026-10-25). -->
    <Item name="Use" more={USE_MORE} value={useLabel(u)} onclick={() => (choosingUse = l)} />
    {#if u !== 'unused'}
      <!-- Four steps, so the choice sheet (the owner, 2026-11-02: a quality limit in place of CD format or as it is). -->
      <Item
        name="Quality limit"
        line="Lossless files above it become FLAC as they come in"
        more={QUALITY_MORE}
        value={qualityLabel(pol.quality)}
        onclick={() => (choosingQuality = l)}
      />
      <!-- How its files write several artists or genres in one tag (OQ-GEN-22: the library's own). -->
      <Item name="Tag splitting" line={splittingLine(libText(l))} onclick={() => openThing('libraries', libTagsThing(l))} />
    {/if}
    {#if u === 'incoming'}
      <Item
        name="Fetched by"
        more="Whose records come into this library: Lidarr's, or Soulseek's that Cratarr fetches. One library each."
        value={fetcherLabel(pol.fetcher)}
        onclick={() => (choosingFetcher = l)}
      />
      {#if mainsOf(l.d).length > 1}
        <Item
          name="Adds to"
          more="Where its records go when they're added and nothing else is said. Someone's own request goes to their own music."
          value={mainsOf(l.d).find((m) => m.id === pol.keep_to)?.name ?? mainsOf(l.d)[0].name}
          onclick={() => (choosingAddTo = l)}
        />
      {/if}
    {/if}
    {#if u !== 'unused'}
      <Item name="Dot colour" swatch={pol.colour ?? ed.palette[0] ?? '#e0a23a'} onclick={() => (colouring = l)} />
    {/if}
  </Group>
  <Group title={l.folder ? 'Folder' : 'Where'}>
    <Item lead={l.problem ? 'warn' : 'on'} name={l.where || l.name} line={l.problem ?? l.status} tone={l.problem ? 'warn' : null} wrap />
    {#if l.folder}<Item name="Change folder" onclick={() => (moving = l)} />{/if}
  </Group>
  {#if l.folder}
    <Group>
      <Item name="Remove folder" kind="danger" onclick={() => (removing = l)} />
    </Group>
  {/if}
{:else if wordsThing && thing}
  <WordsPart {thing} />
{:else if tagsOf}
  {@const l = tagsOf}
  {@render splitting(libText(l), (key, v) => setLibText(l, key, v))}
{:else if thing === 'tags'}
  <!-- What new libraries and own music start from (OQ-GEN-22): each library has its own, on its page. -->
  {@render splitting(ed.ruleText, (key, v) => (ed.ruleText[key] = v))}
  <!-- Names given otherwise (0.9.7; the owner, 2026-10-26: decided once, for the library, what arrives and the harvest):
       one name for several, written into the files through Health's fixes. -->
  <Group title="Named otherwise">
    <Item
      name="Genres"
      line={lines(ed.ruleText.genreAliases).join(' · ') || 'None'}
      onclick={() =>
        (typing = {
          title: 'Genres named otherwise',
          value: ed.ruleText.genreAliases,
          help: 'One per line: the names, then → and the one name',
          placeholder: 'Hip-Hop, Hip Hop Music → Hip Hop',
          lines: true,
          save: (v) => (ed.ruleText.genreAliases = v),
        })}
    />
    <Item
      name="Artists"
      line={lines(ed.ruleText.artistAliases).join(' · ') || 'None'}
      onclick={() =>
        (typing = {
          title: 'Artists named otherwise',
          value: ed.ruleText.artistAliases,
          help: 'One per line: the names, then → and the one name',
          placeholder: 'Beatles → The Beatles',
          lines: true,
          save: (v) => (ed.ruleText.artistAliases = v),
        })}
    />
  </Group>
{:else}
  {#if ed.drafts.some((d) => d.enabled && d.view) && !ed.drafts.some((d) => d.enabled && d.libraries.some((l) => l.kind === 'main'))}
    <Group><Item lead="warn" name="Choose a main library" /></Group>
  {/if}
  {#each ed.drafts.filter((d) => d.enabled) as d (d)}
    <Group title={serverLabel(d)}>
      {#if d.kind !== 'cratarr' && !d.view}
        <Item name="Check the connection to see this server's libraries" />
      {:else}
        {#each libsOf(d) as l (l.id)}
          {@const u = ed.useOf(d, l.id)}
          {@const colour = u !== 'unused' ? ed.policyOf(d, l.id).colour : null}
          <Item
            lead={colour ?? (libsOf(d).some((x) => ed.useOf(d, x.id) !== 'unused' && ed.policyOf(d, x.id).colour) ? '' : null)}
            name={l.name}
            line={l.problem ?? [useLabel(u), l.where, l.status].filter(Boolean).join(' · ')}
            tone={l.problem ? 'warn' : null}
            onclick={() => openThing('libraries', libThing(l))}
          />
        {:else}
          <Item name={d.kind === 'cratarr' ? 'No folders yet' : 'No music libraries on this server'} />
        {/each}
        {#if d.kind === 'cratarr'}<Item name="Add folder" kind="add" onclick={() => (browsing = d)} />{/if}
      {/if}
    </Group>
    {#if d.kind === 'cratarr'}
      <Group title="Own music" more="Everyone's own music: a folder for each person lies in this one, made the first time something is added to it. Keep it outside the folders above.">
        <Item name="Folder" value={ownOf(d) || 'Not set'} onclick={() => (browsingOwn = d)} />
        {#if ownOf(d)}
          {#each accounts as a (a)}
            <Item name={a} toggle={{ checked: !ownMusicOff(d.values).includes(a), onchange: (on) => (d.values.own_music_off = withOwnMusic(ownMusicOff(d.values), a, on)) }} />
          {/each}
          <Item name="No own music" kind="danger" onclick={() => (d.values.own_music = '')} />
        {/if}
      </Group>
    {/if}
  {:else}
    <Group><Item name="Add a server under Connections first" /></Group>
  {/each}

  {#if ed.namingInUse}
    <Group title="Main libraries">
      <Item
        name="Names"
        line={ed.naming}
        tone={ed.namingError ? 'bad' : null}
        wrap
        onclick={() => {
          naming = ed.naming;
          namingTaken = false;
        }}
      />
    </Group>
  {/if}
  <!-- How long what is deleted is kept, from any library (the owner, 2026-11-02: "we can delete from any library, so
       this should probably be called retention instead of incoming"). -->
  <Group title="Retention">
      <Item
        name="Keep deleted records"
        value={`${ed.trashDays} ${ed.trashDays === 1 ? 'day' : 'days'}`}
        onclick={() =>
          (typing = {
            title: 'Keep deleted records',
            value: String(ed.trashDays),
            type: 'number',
            suffix: 'days',
            save: (v) => (ed.trashDays = Math.min(3650, Math.max(1, Math.round(Number(v)) || 1))),
          })}
      />
  </Group>
  {#if floorShown || (floor.error && !reach.away)}
    <Group title="Disk space">
      {#if floorShown}
        <Item name="Floor" more={FLOOR_MORE} value={floorShown.value} line={floorShown.line} tone={floorShown.tone} onclick={() => (flooring = true)} />
      {/if}
      {#if floor.error}<Item lead="bad" name={floor.error} />{/if}
    </Group>
  {/if}
  <Group title="Catalogue">
    {#if ed.cat}
      {@const c = ed.catalogueLine(ed.cat)}
      <Item
        lead={c.doing ? 'off' : ed.cat.progress.problems.length ? 'warn' : 'on'}
        name={c.parts[0]}
        line={c.doing ? `Working: ${c.doing}…` : c.when ? `Up to date · checked ${c.when}` : 'Starting…'}
        more={c.parts.length > 1 ? c.parts.slice(1).join('\n\n') : null}
      />
      {#each ed.cat.progress.problems as p (p)}<Item lead="bad" name={p} />{/each}
    {:else}
      <Item name="Not available" />
    {/if}
    <Item name="For new libraries and own music" line={splittingLine(ed.ruleText)} onclick={() => openThing('libraries', 'tags')} />
    {#if words.value}
      <Item name="Written to files" line={writtenLine} onclick={() => (writtenOpen = true)} />
      <Item name="Sources and spellings" onclick={() => openThing('libraries', 'words')} />
    {/if}
    <!-- The analysis on this server and Beat This! (0.9.8: the environment's until then; lib/serverRuntime). -->
    {#if runtime.value}
      {@const r = runtime.value}
      <ChoiceRow
        name="Analysis here"
        more={ANALYSIS_MORE}
        line={r.from_env?.analysis ? 'Set by the environment until changed here' : null}
        options={ANALYSIS}
        value={r.analysis}
        onchange={(v) => void saveRuntime({ analysis: v })}
      />
      <!-- Off-limits where the server says it never fits (AN1.2), in its words (lib/runtimeRows). -->
      {@const beat = beatThisRow(r)}
      <Item
        name="Beats with Beat This!"
        more={BEAT_THIS_MORE}
        line={beat.line}
        disabled={beat.disabled}
        toggle={{ checked: r.beat_this, onchange: (on) => void saveRuntime({ beat_this: on }) }}
      />
      {#if r.restart?.some((x) => x === 'analysis' || x === 'beat_this')}<Item lead="warn" name="Takes effect when Cratarr restarts" />{/if}
    {/if}
    {#if runtime.error}<Item lead="bad" name={runtime.error} />{/if}
  </Group>
{/if}

<!-- Tag splitting's editors, a library's own and the default's alike: separators, then what is never split. -->
{#snippet splitting(text: SplitText, set: (key: keyof SplitText, v: string) => void)}
  <Group title="Separators" more={TAGS_MORE}>
    <Item
      name="Artist separators"
      line={text.artistSeps || 'None'}
      onclick={() =>
        (typing = { title: 'Artist separators', value: text.artistSeps, help: 'Separated by spaces', refuse: artistSeparatorsRefused, save: (v) => set('artistSeps', v) })}
    />
    <Item
      name="Genre separators"
      line={text.genreSeps || 'None'}
      onclick={() =>
        (typing = { title: 'Genre separators', value: text.genreSeps, help: 'Separated by spaces', refuse: genreSeparatorsRefused, save: (v) => set('genreSeps', v) })}
    />
  </Group>
  <Group title="Never split">
    <Item
      name="Artists"
      line={lines(text.artistKeep).join(' · ') || 'None'}
      onclick={() => (typing = { title: 'Artists never split', value: text.artistKeep, help: 'One per line', placeholder: 'AC/DC', lines: true, save: (v) => set('artistKeep', v) })}
    />
    <Item
      name="Genres"
      line={lines(text.genreKeep).join(' · ') || 'None'}
      onclick={() => (typing = { title: 'Genres never split', value: text.genreKeep, help: 'One per line', placeholder: 'Funk / Soul', lines: true, save: (v) => set('genreKeep', v) })}
    />
  </Group>
{/snippet}

{#if writtenOpen}
  <WrittenSheet onclose={() => (writtenOpen = false)} />
{/if}
{#if browsing}
  {@const d = browsing}
  <FolderBrowser chosen={chosenOf(d)} onadd={(p) => addFolder(d, p)} onclose={() => (browsing = null)} />
{/if}
{#if moving}
  {@const l = moving}
  <!-- The browser every folder is chosen in (decision 0044), its choice this library's folder. -->
  <FolderBrowser chosen={chosenOf(l.d)} choose="Use this folder" onadd={(p) => moveFolder(l, p)} onclose={() => (moving = null)} />
{/if}
{#if browsingOwn}
  {@const d = browsingOwn}
  <FolderBrowser
    chosen={ownOf(d) ? [ownOf(d)] : []}
    choose="Use this folder"
    onadd={(p) => {
      d.values.own_music = p;
      browsingOwn = null;
    }}
    onclose={() => (browsingOwn = null)}
  />
{/if}
{#if typing}
  {@const t = typing}
  <ValueSheet
    title={t.title}
    value={t.value}
    type={t.type ?? 'text'}
    help={t.help ?? null}
    placeholder={t.placeholder ?? ''}
    lines={t.lines ?? false}
    suffix={t.suffix ?? null}
    min={t.type === 'number' ? 1 : null}
    max={t.type === 'number' ? 3650 : null}
    oninput={t.refuse ? (v) => (refused = t.refuse?.(v) ?? null) : null}
    onsave={(v) => {
      // Refused: nothing taken, the sheet stays, and why is said under the field.
      refused = t.refuse?.(v) ?? null;
      if (refused) throw new Said(refused);
      t.save(v);
    }}
    onclose={() => {
      typing = null;
      refused = null;
    }}
  >
    {#snippet extra()}
      {#if refused}<p class="check bad">{refused}</p>{/if}
    {/snippet}
  </ValueSheet>
{/if}
{#if flooring && floor.value}
  <ValueSheet
    title="Floor"
    value={String(floor.value.gb)}
    type="number"
    suffix="GB"
    min={0}
    allowEmpty={false}
    onsave={(v) => saveFloor(Number(v))}
    onclose={() => (flooring = false)}
  />
{/if}
{#if naming !== null}
  {@const before = naming}
  <ValueSheet
    title="Names"
    value={before}
    allowEmpty={false}
    oninput={(v) => {
      ed.naming = v;
      ed.typedNaming();
    }}
    onsave={(v) => {
      namingTaken = true;
      ed.naming = v;
    }}
    onclose={() => {
      // Cancel puts the names back as they were.
      if (!namingTaken) {
        ed.naming = before;
        ed.typedNaming();
      }
      naming = null;
    }}
  >
    {#snippet extra()}
      {#if ed.namingError}
        <p class="check bad">{ed.namingError}</p>
      {:else if ed.namingCheck}
        <p class="check">
          Matches {count(ed.namingCheck.folders.matched)} of {count(ed.namingCheck.folders.total)} folders and
          {count(ed.namingCheck.files.matched)} of {count(ed.namingCheck.files.total)} files.
        </p>
        {#if ed.namingCheck.example}<code class="check">{ed.namingCheck.example}</code>{/if}
      {/if}
    {/snippet}
  </ValueSheet>
{/if}
{#if choosingUse}
  {@const l = choosingUse}
  <ChoiceSheet title={`Use of ${l.name}`} options={USE_OPTIONS} value={ed.useOf(l.d, l.id)} onchange={(v) => ed.setUse(l.d, l.id, v)} onclose={() => (choosingUse = null)} />
{/if}
{#if choosingFetcher}
  {@const l = choosingFetcher}
  <ChoiceSheet
    title={`What fetches into ${l.name}`}
    options={FETCHER_OPTIONS}
    value={ed.policyOf(l.d, l.id).fetcher ?? 'none'}
    onchange={(v) => setFetcher(l, v)}
    onclose={() => (choosingFetcher = null)}
  />
{/if}
{#if choosingAddTo}
  {@const l = choosingAddTo}
  {@const mains = mainsOf(l.d)}
  <ChoiceSheet
    title={`Where ${l.name} adds to`}
    options={mains.map((m) => ({ value: m.id, label: m.name }))}
    value={ed.policyOf(l.d, l.id).keep_to ?? mains[0]?.id}
    onchange={(v) => ed.setPolicy(l.d, l.id, { keep_to: v === mains[0]?.id ? null : v })}
    onclose={() => (choosingAddTo = null)}
  />
{/if}
{#if choosingQuality}
  {@const l = choosingQuality}
  <ChoiceSheet
    title={`Quality limit of ${l.name}`}
    options={QUALITY_OPTIONS}
    value={ed.policyOf(l.d, l.id).quality}
    onchange={(v) => ed.setPolicy(l.d, l.id, { quality: v })}
    onclose={() => (choosingQuality = null)}
  />
{/if}
{#if colouring}
  {@const l = colouring}
  {@const pol = ed.policyOf(l.d, l.id)}
  <MenuSheet label="Dot" title={`Dot of ${l.name}`} onclose={() => (colouring = null)}>
    <div class="swatches" role="radiogroup" aria-label={`Colour of ${l.name}`}>
      {#each ed.palette as c (c)}
        <button
          class="swatch"
          role="radio"
          aria-checked={pol.colour === c}
          aria-label={c}
          style:background={c}
          onclick={() => {
            ed.setPolicy(l.d, l.id, { colour: c });
            colouring = null;
          }}
        ></button>
      {/each}
      <label class="swatch own" class:on={!!pol.colour && !ed.palette.includes(pol.colour)} style:background={pol.colour && !ed.palette.includes(pol.colour) ? pol.colour : null}>
        <span class="sr">Another colour</span>
        <input type="color" value={pol.colour ?? ed.palette[0] ?? '#e0a23a'} onchange={(e) => ed.setPolicy(l.d, l.id, { colour: e.currentTarget.value })} />
      </label>
    </div>
  </MenuSheet>
{/if}
{#if removing}
  {@const l = removing}
  <ConfirmSheet
    title={`Remove ${l.name}?`}
    text="Its files stay where they are."
    label="Remove"
    onconfirm={() => {
      removeFolder(l);
      backFromThing('libraries');
    }}
    onclose={() => (removing = null)}
  />
{/if}

<style>
  .check {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .check.bad {
    color: var(--danger-ink);
  }

  code.check {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    padding: 4px 24px 20px;
  }

  .swatch {
    position: relative;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    cursor: pointer;
  }

  .swatch[aria-checked='true'],
  .swatch.own.on {
    border-color: var(--text);
    box-shadow: inset 0 0 0 2px var(--surface);
  }

  .swatch.own {
    background: conic-gradient(#e0a23a, #d65c7a, #9b6ad6, #4f8fe0, #3bb39b, #e0a23a);
  }

  .swatch.own input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }

  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
