<script lang="ts">
  // A list of Requests in the panel (the owner, 2026-10-24: the page an index, as Downloads, Insights, Health and
  // Settings; the lists in panels): opened from the page's index, beside it on a roomy window (no ✕ there), over it on a
  // phone. Its bar: where it is (Requests › Your requests). No request waits for anyone's yes (AL02; SD3: no approval word).
  // Your requests: each with where it stands, a waiting one taken back from its menu, or many at once in Select (the owner,
  // 2026-10-27: what one has, several have), over them one's room (AL01: a user's, none for an administrator or out of
  // reach). Monitor (the owner, 2026-10-26: not Lidarr's name, so another downloader fits): what it fetches now (how far),
  // then what it watches for and has not found yet.
  import ChoiceMark from './ChoiceMark.svelte';
  import { askIfMany, fewAtATime } from './many.svelte';
  import { rowRoot } from './glassRow.svelte';
  import { hrefOf, viewOn } from './addresses';
  import { toast } from './toast.svelte';
  import { plural } from './insights.svelte';
  import { glass, handGlass } from './glass.svelte';
  import GlobalResults from './GlobalResults.svelte';
  import { everywhere } from './globalSearch.svelte';
  import { albumCoverUrl, approveSoulseek, cancelRequest, getRequestStory, soulseekNow, type AlbumRequest, type RequestStory, type WatchedAlbum } from './api';
  import Icon from './Icon.svelte';
  import { me, readRoom } from './me.svelte';
  import { reach } from './reach.svelte';
  import { lineOfRoom } from './room';
  import MenuEntry from './MenuEntry.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import Notice from './Notice.svelte';
  import PageLoading from './PageLoading.svelte';
  import ReleaseRow from './ReleaseRow.svelte';
  import { matchesSearch, searchNone } from './pageView.svelte';
  import ContentControls from './ContentControls.svelte';
  import { albumSubject, backOne, REQUESTS, upToPage, viewOver, viewPlaylist, viewSibling } from './panel.svelte';
  import { keepsPlace } from './keepsPlace';
  import Crumbs from './Crumbs.svelte';
  import { acceptArrived, answersRequests, askLidarr as askLidarrAgain, listsShown, loadRequests, lookAtLidarr, readOlderMine, REQUESTS_LISTS, requests, takeBack, type RequestsList } from './requests.svelte';
  import ChoiceList from './ChoiceList.svelte';
  import { dropSoulseek, fetchFound, letGoSoulseekTrack, loadSoulseek, searchSoulseekNow, soulseek, takeSoulseekTrack } from './soulseek.svelte';
  import { approvePayload, folderLine, grouped, itemLine, itemTone, recordOf, searchable, tickable, trackLines, underWay, type SoulseekItem } from './soulseekRules';
  import Section from './Section.svelte';
  import { fillOf, mayTakeBack, standing, standingTone } from './requestState';
  import { requestStory, storyAgainIn, tickOf } from './requestStory';
  import SelectBar from './SelectBar.svelte';
  import SelectSheet from './SelectSheet.svelte';
  import Group from './settings/Group.svelte';
  import Item from './settings/Item.svelte';
  import { when } from './settings/when';
  import { errorWords } from './said';

  let { list, beside = false }: { list: RequestsList; beside?: boolean } = $props();

  const L = $derived(REQUESTS_LISTS.find((x) => x.id === list) ?? REQUESTS_LISTS[1]);
  $effect(() => void loadRequests());
  $effect(() => {
    if (list !== 'lidarr') return;
    lookAtLidarr();
    const t = setInterval(lookAtLidarr, 30_000);
    return () => clearInterval(t);
  });

  const view = $derived(requests.view);
  // One's room over one's requests, read again as they show (it fills as music arrives).
  $effect(() => {
    if (list === 'mine') void readRoom();
  });
  const roomSaid = $derived(lineOfRoom(me.room, reach.away));

  // Soulseek (decision 0099): read while it shows, every few seconds while a search or a fetch is under way, else every
  // half minute (Lidarr's Wanted is read every six hours, a search may find something any time). Found records ticked
  // here, none until the administrator ticks them; Fetch sends the ticked ones, each from the folder picked for it.
  $effect(() => {
    if (list !== 'soulseek') return;
    let gone = false;
    let t: ReturnType<typeof setTimeout>;
    const again = () => loadSoulseek().then(() => !gone && (t = setTimeout(again, underWay(soulseek.view) ? 3000 : 30_000)));
    void again();
    return () => ((gone = true), clearTimeout(t));
  });
  let slskTicks = $state(new Set<string>());
  let slskPicks = $state<Record<string, number>>({});
  let slskOpen = $state<SoulseekItem | null>(null);
  let fetching = $state(false);
  const slskItems = $derived(soulseek.view?.items ?? []);
  // The pill's search: a record whose title or artist holds every word.
  const slskShown = $derived(slskItems.filter((i) => matchesSearch(i.record.album, i.record.artist)));
  // Done (placed) folded at first, as the list polls.
  let slskDoneOpen = $state(false);
  const slskFound = $derived(slskItems.filter(tickable));
  const slskPayload = $derived(approvePayload(slskItems, slskTicks, slskPicks));
  // A tick kept only where it can still be (a record fetched or gone loses it).
  $effect(() => {
    const can = new Set(slskFound.map((i) => i.id));
    if ([...slskTicks].some((id) => !can.has(id))) slskTicks = new Set([...slskTicks].filter((id) => can.has(id)));
  });
  function slskTick(id: string) {
    const next = new Set(slskTicks);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    slskTicks = next;
  }
  async function fetchTicked() {
    if (!slskPayload.length || fetching) return;
    fetching = true;
    await fetchFound(slskPayload);
    slskTicks = new Set();
    fetching = false;
  }
  const answers = $derived(answersRequests());

  /** What a row says: the artist, then where it stands, as the server's state says (W5, lib/requestState), and who asked, among
   *  everyone's. */
  function line(r: AlbumRequest, who: boolean): string {
    const parts = [r.artist];
    if (who) parts.push(`asked by ${r.user}`);
    parts.push(standing(r, when));
    return parts.join(' · ');
  }
  const tone = (r: AlbumRequest) => standingTone(r);
  const fill = (r: AlbumRequest) => fillOf(r.state);
  /** A release group's cover, as Discover's (the Cover Art Archive). */
  const coverOf = (w: WatchedAlbum) => (w.release_group ? `https://coverartarchive.org/release-group/${w.release_group}/front-250` : null);
  const watchLine = (w: WatchedAlbum) =>
    [w.artist, w.year, w.done !== null ? `${Math.round(w.done * 100)}%${w.status && w.status !== 'downloading' ? ` · ${w.status}` : ''}` : null]
      .filter(Boolean)
      .join(' · ');

  // --- A row's menu ---
  let opened = $state<AlbumRequest | null>(null);
  const canTakeBack = (r: AlbumRequest) => mayTakeBack(r, me.name, answers);
  // Its story (RQ01, lib/requestStory): read when its sheet opens, again while it shows (storyAgainIn: every 3 s while Soulseek's
  // part is under way, else every 30 s), and no more once it closes. Its asker's and the administrators', as the server answers
  // it: someone who answers requests opening another's waiting one keeps the row's own line and its answers.
  let story = $state<RequestStory | null>(null);
  let storyError = $state<string | null>(null);
  let storyNow = $state(0);
  let storyPick = $state<number | null>(null);
  let storyGen = 0;
  let storyTimer: ReturnType<typeof setTimeout> | undefined;
  const readsStory = (r: AlbumRequest) => me.admin || r.user === me.name;
  function readStory(id: number, gen: number) {
    clearTimeout(storyTimer);
    getRequestStory(id).then(
      (s) => {
        if (gen !== storyGen) return;
        story = s;
        storyError = null;
        storyNow = Math.floor(Date.now() / 1000);
        storyTimer = setTimeout(() => readStory(id, gen), storyAgainIn(s, storyNow));
      },
      (e) => gen === storyGen && (storyError = errorWords(e, "Its story couldn't be read.")),
    );
  }
  $effect(() => {
    const r = opened;
    const gen = ++storyGen;
    story = null;
    storyError = null;
    storyPick = null;
    if (r && readsStory(r)) readStory(r.id, gen);
    return () => (storyGen++, clearTimeout(storyTimer));
  });
  /** An administrator's call on a story's Soulseek item, then the story read again (a refusal, such as a source gone since, in
   *  the server's words). */
  async function onSoulseek(s: RequestStory, act: () => Promise<unknown>, failed: string) {
    try {
      await act();
    } catch (e) {
      toast.fail(e, failed);
    }
    if (opened?.id === s.id) readStory(s.id, storyGen);
  }
  /** Its found record fetched from the source picked, named by its user and folder (RQ01.8 (b): one gone since is refused). */
  function fetchStory(s: RequestStory) {
    const tick = s.soulseek && tickOf(s.soulseek, storyPick);
    if (tick) void onSoulseek(s, () => approveSoulseek([tick]), "It wasn't fetched");
  }
  /** Lidarr asked again (0.19.9 fix 15), its sheet read again after. */
  async function askLidarr(s: RequestStory) {
    await askLidarrAgain(s.id);
    if (opened?.id === s.id) readStory(s.id, storyGen);
  }
  /** Accepted as delivered where it arrived short (K7), its sheet read again after. */
  async function accept(s: RequestStory) {
    await acceptArrived(s.id);
    if (opened?.id === s.id) readStory(s.id, storyGen);
  }
  /** Its record searched for now, whatever its wait. */
  function searchStory(s: RequestStory) {
    const id = s.soulseek?.id;
    if (id) void onSoulseek(s, () => soulseekNow(id), "It isn't being searched");
  }
  // --- Select (one's own that can be taken back) ---
  let selecting = $state<Set<number> | null>(null);
  let selectSheet = $state(false);
  // The pill's search (the owner, 2026-10-25): a request whose album, artist or asker holds every word.
  const found = (r: AlbumRequest) => matchesSearch(r.album, r.artist, r.user);
  const mine = $derived((view?.mine ?? []).filter(found));
  /** Near the list's end (400 px before it shows, as lib/LabelBody's): its next page. */
  function nearEnd(el: Element) {
    const io = new IntersectionObserver((es) => es.some((e) => e.isIntersecting) && void readOlderMine(), { rootMargin: '400px' });
    io.observe(el);
    return () => io.disconnect();
  }
  const seen = (a: { album: string; artist: string | null }) => matchesSearch(a.album, a.artist);
  // The page's words leaving none of the list (decision 0095): said from the magnifier, not the list's "None waiting".
  searchNone(() => {
    if (list === 'mine') return !mine.length && { n: view?.totals.mine ?? 0, one: 'request' };
    const w = requests.watching;
    return !!w && !w.fetching.some(seen) && !w.looking.some(seen) && { n: w.fetching.length + w.looking.length, one: 'record' };
  }, 'panel');
  /** What Select can tick in this list. */
  const selectable = $derived(list === 'mine' ? mine.filter(canTakeBack) : []);
  const ticked = $derived(selecting ? selectable.filter((r) => selecting!.has(r.id)).map((r) => r.id) : []);
  function tick(id: number) {
    if (!selecting) return;
    const s = new Set(selecting);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    selecting = s;
  }
  function selectWhich(which: 'all' | 'none' | 'others') {
    const all = selectable.map((r) => r.id);
    selecting = new Set(which === 'all' ? all : which === 'none' ? [] : all.filter((i) => !selecting?.has(i)));
  }
  $effect(() => {
    void list;
    selecting = null;
  });
  /** The ticked ones of one's own taken back, as one is from its menu; many ask first (lib/many). */
  function takeBackTicked() {
    const ids = [...ticked];
    const n = plural(ids.length, 'request');
    askIfMany(ids.length, { title: `Take back ${n}?`, label: `Take back ${n}`, icon: 'undo' }, async () => {
      selecting = null;
      const failed = await fewAtATime(ids, cancelRequest);
      if (failed.length) toast.fail(null, failed.length === ids.length ? 'Could not take them back' : "Not all were taken back");
      loadRequests();
    });
  }
  // On a phone this panel's glass is App's (lib/glass, the owner 2026-10-25: one glass, page's and panel's): handed over,
  // its own bar not drawn, its list under the glass.
  const handed = $derived(glass.one && !beside);
  // The top bar's glass, one rule on every page (plans.md 0.19): Select is the list's own button, in the pill's slot for it,
  // never a glass of its own beside the pill; beside the page's list on a roomy window, where this panel has no pill, its bar's.
  const pill = () => (!beside ? { filter: false, view: false, search: 'requests', extra: selectButton } : null);
  handGlass(() => handed, { left: glassLeft, pill, extra: glassExtra });
</script>

<!-- This panel's glass: its own bar's parts, or App's on a phone (lib/glass). -->
{#snippet glassLeft()}
  <Crumbs
    back={beside ? null : backOne}
    trail={beside ? [] : [{ label: 'Requests', go: () => upToPage('requests') }]}
    here={L.name}
    siblings={beside ? null : { menuLabel: 'Requests shows', options: listsShown(me.admin, view?.fetchers ?? []).map((l) => ({ id: l.id, label: l.name })), chosen: L.id, onchoose: (id) => viewSibling(REQUESTS + id) }}
  />
{/snippet}
{#snippet selectButton()}
  {#if selectable.length}<button class="own" aria-label="Select" title="Select" aria-pressed={!!selecting} onclick={() => (selecting = selecting ? null : new Set())}><Icon name="listChecks" size={22} /></button>{/if}
{/snippet}
{#snippet glassExtra()}
  {#if beside && selectable.length}<span class="navpill">{@render selectButton()}</span>{/if}
{/snippet}

{#snippet row(r: AlbumRequest, who: boolean, tickable: boolean)}
  {#if tickable && selecting}
    <ReleaseRow cover={r.cover} title={r.album} line={line(r, who)} tone={tone(r)}>
      <button class="tick" class:on={selecting.has(r.id)} role="checkbox" aria-checked={selecting.has(r.id)} aria-label={`Select ${r.album}`} onclick={() => tick(r.id)}
        ><ChoiceMark kind="several" on={selecting.has(r.id)} /></button
      >
    </ReleaseRow>
  {:else}
    <ReleaseRow cover={r.cover} title={r.album} line={line(r, who)} tone={tone(r)} fill={fill(r)} onclick={() => (opened = r)} />
  {/if}
{/snippet}

{#snippet slskRow(i: SoulseekItem)}
  <ReleaseRow cover={recordOf(i) ? albumCoverUrl('cratarr', recordOf(i)!) : null} title={i.record.album} line={itemLine(i, undefined, slskItems)} tone={itemTone(i)} fill={i.state === 'fetching' ? i.percent / 100 : undefined} onclick={() => (slskOpen = i)}>
    {#if tickable(i)}
      {@const on = slskTicks.has(i.id)}
      <button class="tick" class:on role="checkbox" aria-checked={on} aria-label={`Tick ${i.record.album}`} onclick={() => slskTick(i.id)}
        ><ChoiceMark kind="several" on={on} /></button
      >
    {:else if searchable(i)}
      <button onclick={() => void searchSoulseekNow(i.id)}>Search now</button>
    {/if}
  </ReleaseRow>
{/snippet}

<div class="view" class:handed>
  {#if !handed}
    <div class="bar" {@attach rowRoot()} class:beside>
      {@render glassLeft()}
      {#if pill()}<ContentControls {...pill()!} />{/if}
      {@render glassExtra()}
    </div>
  {/if}
  <div class="scroll" class:away={handed && everywhere()} {@attach keepsPlace()}>
    {#if requests.error && !view}
      <Notice text={requests.error} onretry={loadRequests} away="Requests need Cratarr." />
    {:else if !view}
      <PageLoading />
    {:else if list === 'soulseek'}
      {#if soulseek.error && !soulseek.view}
        <Notice text={soulseek.error} onretry={loadSoulseek} away="Soulseek needs Cratarr." />
      {:else if !soulseek.view}
        <PageLoading />
      {:else}
        {#if !soulseek.view.library}
          <!-- Nothing is searched until an Incoming library takes Soulseek's records (decision 0099). -->
          <p class="note">Soulseek's records need an Incoming library to come into: choose one in <a href={viewOn('settings', 'settings:libraries')}>Libraries</a>.</p>
        {/if}
        <!-- The owner's groups (lib/soulseekRules, 2026-11-20): Looking for it at the top; what Found's ticks fetch over Found;
             Done folded at the end, kept as history (nothing is cleared). -->
        {#each grouped(slskShown) as g (g.title)}
          {#if g.title === 'Found' && slskFound.length}
            <Group>
              <Item name={`${slskTicks.size} of ${slskFound.length} ticked`}>
                <button onclick={() => (slskTicks = slskTicks.size === slskFound.length ? new Set() : new Set(slskFound.map((i) => i.id)))}
                  >{slskTicks.size === slskFound.length ? 'None' : 'Tick all found'}</button
                >
                <button class="primary" disabled={!slskPayload.length || fetching} aria-busy={fetching || undefined} onclick={() => void fetchTicked()}
                  >{slskPayload.length ? `Fetch ${slskPayload.length}` : 'Fetch'}</button
                >
              </Item>
            </Group>
          {/if}
          {#if g.folded}
            <Section title={g.title} count={plural(g.items.length, 'record')} bind:open={slskDoneOpen}>
              <Group>
                {#each g.items as i (i.id)}{@render slskRow(i)}{/each}
              </Group>
            </Section>
          {:else}
            <Group title={g.title}>
              {#each g.items as i (i.id)}{@render slskRow(i)}{/each}
            </Group>
          {/if}
        {/each}
        {#if !slskItems.length}<Group><Item name="Nothing asked for" /></Group>{/if}
      {/if}
    {:else if list === 'mine'}
      {#if roomSaid}<Group><Item name="Room" value={roomSaid} /></Group>{/if}
      <Group>
        {#each mine as r (r.id)}{@render row(r, false, canTakeBack(r))}{:else}
          {#if !view.mine.length}<Item name="None yet" line="Want an album in Discover to ask for it." onclick={() => (location.hash = hrefOf('discover'))} />{/if}
        {/each}
      </Group>
      <!-- The rest as it scrolls (0.19.8: the newest 200 come first), the next page asked before its end shows. -->
      {#if !requests.mineEnd && view.mine.length}{#key view.mine.length}<div class="more" {@attach nearEnd}></div>{/key}{/if}
    {:else if !requests.watching}
      {#if requests.watchError}<Notice text={requests.watchError} onretry={lookAtLidarr} away="Lidarr needs Cratarr." />{:else if view.fetchers.includes('lidarr')}<PageLoading />{:else}<p class="note">Lidarr is not connected: {#if me.admin}<a href={viewOn('settings', 'settings:connections/lidarr')}>connect it</a>{:else}an administrator can connect it{/if}.</p>{/if}
    {:else}
      {@const w = requests.watching}
      {#if w.fetching.length}
        <Group title="Fetching now">
          {#each w.fetching.filter(seen) as a (`f:${a.release_group ?? a.album}`)}<ReleaseRow cover={coverOf(a)} title={a.album} line={watchLine(a)} fill={a.done} />{/each}
        </Group>
      {/if}
      <Group title="Not found yet" more="What Lidarr watches for and has not found yet (its Wanted).">
        {#each w.looking.filter(seen) as a (`l:${a.release_group ?? a.album}`)}<ReleaseRow cover={coverOf(a)} title={a.album} line={watchLine(a)} />{:else}{#if !w.looking.length}<Item name="Nothing" />{/if}{/each}
        {#if w.more}<Item name="{w.more.toLocaleString()} more" line="In Lidarr's Wanted" />{/if}
      </Group>
    {/if}
      <!-- On a phone, over the page: the global results at the end of this list (decision 0072). -->
    {#if handed && everywhere()}<GlobalResults />{/if}
  </div>
</div>

{#if selecting}
  <SelectBar label="Selected requests" count="{ticked.length}/{selectable.length}" onclose={() => (selecting = null)} every={{ all: !!selectable.length && ticked.length === selectable.length, onall: () => selectWhich('all'), onnone: () => selectWhich('none') }}>
    <button aria-label="Select which" title="Select…" onclick={() => (selectSheet = true)}><Icon name="listChecks" size={24} /></button>
    <button aria-label="Take back" title="Take back" disabled={!ticked.length} onclick={takeBackTicked}><Icon name="undo" size={24} /></button>
  </SelectBar>
{/if}
{#if selectSheet}
  <SelectSheet onall={() => selectWhich('all')} onnone={() => selectWhich('none')} onothers={() => selectWhich('others')} onclose={() => (selectSheet = false)} />
{/if}

{#if opened}
  {@const r = opened}
  {@const st = story?.id === r.id ? requestStory(story, me.admin, storyNow) : null}
  <MenuSheet
    label={r.album}
    title={r.album}
    images={r.cover ? [r.cover] : []}
    chips={[r.artist, ...(r.year ? [String(r.year)] : [])]}
    item={{ title: r.album, by: r.artist }}
    onclose={() => (opened = null)}
  >
    <!-- Its story (RQ01, lib/requestStory): where it stands, each fetcher's part, what was set aside, when it was asked and
         delivered and where; until it is read, or with Cratarr out of reach, the row's own line. Only administrators act. -->
    <Group><Item name={st?.head ?? standing(r, when)} lead={st?.tone ?? standingTone(r)} /></Group>
    {#if st}
      {#each st.groups as g (g.title)}
        <Group title={g.title}>
          {#each g.rows as x, n (n)}
            {#if 'choice' in x}
              <ChoiceList label={x.choice.label} options={x.choice.options} value={storyPick === null ? x.choice.chosen : String(storyPick)} onchange={(v) => (storyPick = Number(v))} />
            {:else}
              <Item name={x.name} line={x.line} value={x.value} tone={x.tone} lead={x.lead ?? null} progress={x.progress ?? null} wrap={x.wrap} />
            {/if}
          {/each}
        </Group>
      {/each}
    {:else if storyError}
      <Notice text={storyError} onretry={() => readStory(r.id, storyGen)} away="Requests need Cratarr." />
    {/if}
    <div role="menu">
      {#if st && story}
        {@const s = story}
        {#each st.actions as a (a)}
          {#if a === 'fetch'}
            <MenuEntry icon="download" label="Fetch" onclick={() => fetchStory(s)} />
          {:else if a === 'searchNow'}
            <MenuEntry icon="search" label="Search now" onclick={() => searchStory(s)} />
          {:else if a === 'askLidarr'}
            <MenuEntry icon="refresh" label="Ask Lidarr again" onclick={() => askLidarr(s)} />
          {:else if a === 'accept'}
            <MenuEntry icon="check" label="Accept" onclick={() => accept(s)} />
          {:else if a === 'handOverAgain'}
            <!-- No route acts on it since `/api/requests/decide` went (SD3): DC2 run 8's, with the Soulseek item's actions. -->
          {:else if a === 'view'}
            <!-- Its record's page (W12), merges followed. -->
            <MenuEntry icon="squareArrowOutUpRight" label="View" onclick={() => ((opened = null), viewOver(albumSubject('cratarr', s.opens ?? '')))} />
          {:else}
            <MenuEntry icon="undo" label="Take back" danger onclick={() => (takeBack(r), (opened = null))} />
          {/if}
        {/each}
      {:else if !readsStory(r) && canTakeBack(r)}
        <MenuEntry icon="undo" label="Take back" danger onclick={() => (takeBack(r), (opened = null))} />
      {/if}
    </div>
  </MenuSheet>
{/if}

{#if slskOpen}
  {@const i = soulseek.view?.items.find((x) => x.id === slskOpen?.id) ?? slskOpen}
  <!-- A Soulseek record (decision 0099): its folders to pick from (the best first), what was set aside and why, Search
       now, out of the list. -->
  <MenuSheet label={i.record.album} title={i.record.album} chips={[i.record.artist, ...(i.record.year ? [String(i.record.year)] : [])]} onclose={() => (slskOpen = null)}>
    {#if tickable(i)}
      <Group title="Folders" more="Each holds every track of the record, by title and length where its list has lengths. The ticked record is fetched from the one chosen.">
        <ChoiceList
          label="Folder"
          options={i.folders.map((f, n) => ({ value: String(n), label: f.dir.split(/[\\/]/).pop() || f.dir, line: folderLine(f) }))}
          value={String(slskPicks[i.id] ?? i.chosen ?? 0)}
          onchange={(n) => (slskPicks = { ...slskPicks, [i.id]: Number(n) })}
        />
      </Group>
    {/if}
    {#if trackLines(i).length}
      <!-- Each track's standing (SKR3.2): held, taken by hand, or refused with its own reason; a refused copy kept waits for an
           administrator's word (SKR3.3, SKR3.7), other copies still looked for meanwhile. -->
      <Group title="Tracks">
        {#each trackLines(i) as t (`${t.disc}-${t.position}`)}
          <Item lead={t.state === 'held' || t.state === 'taken' ? 'on' : 'warn'} name={t.title} line={t.line} tone={t.state === 'waits' || t.state === 'refused' ? 'warn' : null} wrap />
          {#if t.state === 'waits'}
            <div role="menu">
              <MenuEntry icon="check" label="Take this track anyway" onclick={() => void takeSoulseekTrack(i.id, t.disc, t.position)} />
              <MenuEntry icon="search" label="Look for another copy" onclick={() => void letGoSoulseekTrack(i.id, t.disc, t.position)} />
            </div>
          {/if}
        {/each}
      </Group>
    {/if}
    {#if i.set_aside.length}
      <Group title="Set aside">
        {#each i.set_aside as a (a.user + a.path)}
          <Item lead="warn" name={a.path.split(/[\\/]/).pop() || a.path} line={[a.user, ...Object.entries(a.why).map(([f, w]) => `${f}: ${w}`)].join(' · ')} tone="warn" wrap />
        {/each}
      </Group>
    {/if}
    <div role="menu">
      <!-- Its record's page (W12): the album it fetches, had or not. -->
      {#if recordOf(i)}{@const rec = recordOf(i)!}<MenuEntry icon="squareArrowOutUpRight" label="View" onclick={() => ((slskOpen = null), viewOver(albumSubject('cratarr', rec)))} />{/if}
      {#if searchable(i)}<MenuEntry icon="search" label="Search now" onclick={() => (void searchSoulseekNow(i.id), (slskOpen = null))} />{/if}
      <MenuEntry icon="trash" label="Out of the list" danger onclick={() => (void dropSoulseek(i.id), (slskOpen = null))} />
    </div>
  </MenuSheet>
{/if}

<style>
  /* As Insights' view in the panel (lib/InsightsPanel): its bar on top, what it holds under it. */
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 65px;
    padding: 8px 8px 8px 12px;
    border-bottom: 1px solid var(--border);
  }

  .bar.beside {
    padding-left: clamp(12px, 2vw, 24px);
  }

  .scroll {
    display: grid;
    flex: 1;
    align-content: start;
    gap: 24px;
    min-height: 0;
    overflow-y: auto;
    padding: 16px clamp(12px, 2vw, 24px) calc(var(--mini-h, 0px) + 16px);
  }

  .note {
    margin: 0;
    color: var(--muted);
    font-size: 14px;
  }

  .note a {
    color: var(--accent-ink);
  }

  .navpill {
    display: flex;
    padding: 2px;
    border-radius: 26px;
    background: var(--float-bg);
    -webkit-backdrop-filter: var(--float-blur);
    backdrop-filter: var(--float-blur);
    box-shadow: var(--island-ring), 0 2px 12px rgb(0 0 0 / 0.3);
  }

  /* The list's own button (Select), in the pill or in its own glass beside the list: the pill's buttons' size. */
  .own {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--text);
    cursor: pointer;
  }

  .own[aria-pressed='true'] {
    color: var(--accent);
  }

  .tick {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }

  .tick.on {
    color: var(--accent);
  }

  /* Done's rows under its folding heading (lib/Section), as a group's under its title. */
  .scroll :global(.sect > .group) {
    margin-top: 6px;
  }

  /* Its glass handed to App's row on a phone (lib/glass): the list starts under it, its first heading where the page's
     is (the glass's room, then its own 16 px; it began 12 px higher, the owner 2026-10-25). */
  .view.handed .scroll {
    padding-top: calc(var(--bar-room, 0px) + var(--mini-top, 0px) + var(--glass-top) + 16px);
    padding-bottom: calc(var(--mini-h, 0px) + var(--glass-bottom) + 16px);
  }
</style>
