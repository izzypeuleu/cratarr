<script lang="ts">
  // An artist's page under their name (decided 2026-10-16, as Symfonium's): About (the owner, 2026-10-23: TheAudioDB's
  // description, from the server's artist store; a tap opens all of it; their photo is the page's header, not here too), their albums, the albums they
  // appear on (others', credited on a track), both newest first as covers, and their most played tracks (the panel's
  // rows, `top`), whose › shows all their tracks; then related artists to explore (lib/RelatedArtists, 0.9.2); last
  // their albums not in the library (0.9.5). The sections read in the background show the section's loader while they are
  // read, fill by themselves, and say why they have none (F8).
  import ProblemSheet from './ProblemSheet.svelte';
  import MenuSheet from './MenuSheet.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import type { BandcampFoundBy } from './generated/BandcampFoundBy';
  import { choosesAgain, foundLine } from './bandcampFoundBy';
  import { candidateLine } from './artistIds';
  import type { Snippet } from 'svelte';
  import { setContext, tick } from 'svelte';
  import { bandcampFound, getArtistAbout, getArtistDiscogs, getArtistMissing, pickCredit, type ArtistDiscogs, type ListedAlbum, type ListRead, type MissingAlbum } from './api';
  import type { ArtistAboutAnswer } from './generated/ArtistAboutAnswer';
  import { HOLD } from './holdPlace.svelte';
  import PageLoading from './PageLoading.svelte';
  import { sectionPlace } from './recordPage';
  import { namesArtist } from './artistCache';
  import { missingRefused } from './artistSections';
  import type { Changed } from './entityCache';
  import { on } from './events.svelte';
  import { pageAsked } from './artistAbout.svelte';
  import AlbumCard from './AlbumCard.svelte';
  import RelatedArtists from './RelatedArtists.svelte';
  import CoverPlay from './CoverPlay.svelte';
  import { bandcampPlay, playOnBandcamp, bandcampFailed } from './bandcampFound.svelte';
  import SectionHead from './SectionHead.svelte';
  import FilterSheet from './FilterSheet.svelte';
  import { ARTIST_APPEARS, ARTIST_MISSING, ARTIST_RECORDS } from './filterKinds';
  import { filtersOn, passing } from './listFilter.svelte';
  import { nothingBy, recordsTitle } from './recordTypeRules';
  import { matchesSearch, searchNone } from './pageView.svelte';
  import { missingKey, missingOpenable, versionsLine } from './missingRows';
  import { openArtistPage, openNotHad } from './albums.svelte';
  import type { FactView } from './generated/FactView';
  import type { RelatedArtist } from './generated/RelatedArtist';
  import type { ArtistOpen } from './artistIds';
  import { relationRows } from './relationChips';
  import { toast } from './toast.svelte';

  let {
    source,
    name,
    id = null,
    mbid = null,
    albums,
    appearsOn,
    top,
    ontracks,
    profile,
    profileComing = false,
    searching = false,
    judged = false,
    relations = [],
  }: {
    source: string;
    name: string;
    /** Cratarr's own artist's id for life (W10): what their About, related artists and missing albums are asked by. */
    id?: string | null;
    /** Their MusicBrainz id, where known: Discogs is found by it. */
    mbid?: string | null;
    albums: ListedAlbum[];
    appearsOn: ListedAlbum[];
    top?: Snippet;
    ontracks: () => void;
    profile?: Snippet;
    /** The profile is on its way: its column is kept from the start, so the albums do not narrow when it comes. */
    profileComing?: boolean;
    /** The panel's own search is on (the owner, 2026-10-25): only hits; the about if it has the words (whole), the
     *  albums that have them, no profile, no related artists (they lead off the panel). */
    searching?: boolean;
    /** Their records are judged by the server that holds them (not the device's, a server the page reads itself, or Bandcamp):
     *  their lists have their funnels then (0.19.2). */
    judged?: boolean;
    /** Their relations as the server gives them (`properties.relations`): the About facts' Members, In and Also as. */
    relations?: FactView<RelatedArtist>[];
  } = $props();
  const hit = (...texts: (string | null | undefined)[]) => !searching || matchesSearch(...texts);
  // Its sections' reads never hold the panel (lib/holdPlace: what is asked later follows): the page shows at once, each
  // section's loader in its place until its read ends (F8).
  setContext(HOLD, undefined);
  // A funnel per list (0.19.2, the owner 2026-12-07: a panel with several lists has a funnel per list, each its own conditions and
  // count): their records and those they appear on as the Library's records on their cards (`artist_records`), those the library
  // lacks as their cards (`artist_missing`, Cratarr's own); each list's cards kept by the keys the server answers.
  const recordsPass = passing(() => ARTIST_RECORDS, () => (judged ? { list: { kind: 'artist_records', source, name, appears: false }, source } : null));
  const appearsPass = passing(() => ARTIST_APPEARS, () => (judged ? { list: { kind: 'artist_records', source, name, appears: true }, source } : null));
  const missingPass = passing(() => ARTIST_MISSING, () => (source === 'cratarr' ? { list: { kind: 'artist_missing', artist: id ?? name } } : null));
  const kept = (p: { keys: Set<string> | null }, key: string) => !p.keys || p.keys.has(key);
  const albumsShown = $derived(albums.filter((a) => hit(a.title, a.artist) && kept(recordsPass, a.id)));
  const appearsShown = $derived(appearsOn.filter((a) => hit(a.title, a.artist) && kept(appearsPass, a.id)));
  /** A list its filter leaves empty: said, its funnel kept in sight to change it. */
  const FILTERED = { line: 'None of these pass the filter.' };
  // The page's words leave none of what they have (the owner, 2026-11-02: the panel said its own "Nothing of …
  // matches." and nothing pointed at the words): said from the magnifier, the words a chip whose ✕ clears.
  searchNone(() => searching && !albumsShown.length && !appearsShown.length && !top && !(bio && hit(bio)) && { n: albums.length + appearsOn.length, one: 'record' }, 'panel');

  // About: Cratarr's own library only (the store knows its artists).
  let about = $state<ArtistAboutAnswer | null>(null);
  /** The photo's credit, an artist found's only. */
  const credit = $derived(about && about.id !== null ? about.photo_credit : null);
  let whole = $state(false);
  // How Bandcamp albums' lookups found them (BCA.5, BCA.8): said here alone, a shared name's offering Choose again.
  let foundBy = $state<BandcampFoundBy[]>([]);
  let choosing = $state<BandcampFoundBy | null>(null);
  $effect(() => {
    const m = mbid;
    let gone = false;
    foundBy = [];
    if (m && source === 'cratarr') bandcampFound(m).then((f) => !gone && (foundBy = f), () => {});
    return () => (gone = true);
  });
  $effect(() => {
    const [s, n, ask] = [source, name, id ?? name];
    let gone = false;
    about = null;
    whole = false;
    if (s === 'cratarr')
      getArtistAbout(ask).then(
        async (a) => {
          if (gone) return;
          about = a;
          // Asked for from Home's description: unfolded, and in view.
          if (pageAsked.name === n && pageAsked.section === 'about') {
            pageAsked.name = null;
            whole = true;
            await tick();
            aboutEl?.scrollIntoView({ block: 'start', behavior: 'smooth' });
          }
        },
        () => {},
      );
    return () => (gone = true);
  });
  // Not in your library (the owner, 2026-10-25; the server's lookup since 0.9.3): the artist's albums their sources list that the
  // library lacks, as stored, asked when the page opens; read by the artist's open's job (3a-4), whose end, found nothing or failed,
  // the stream tells (`changed { store: "catalogue", ids: [ar-<n>] }`, LVA.4): read again then, never by a timer. A tap opens its
  // record's page (W9: a record not had, Want in its header). Cratarr's own artists, by their id (W10).
  let missing = $state<({ albums: MissingAlbum[]; artist?: string | null } & ListRead) | null>(null);
  /** Asked by a name no artist here has (LK.D4): the server's words in the section's place. */
  let refused = $state<{ line: string } | null>(null);
  $effect(() => {
    const [s, who] = [source, id ?? name];
    missing = null;
    refused = null;
    if (s !== 'cratarr') return;
    let gone = false;
    // The artist the answer is of: by their id, or the one a name answered as.
    let told = id ?? '';
    const ask = () =>
      getArtistMissing(who).then(
        (r) => {
          if (gone) return;
          missing = r;
          told = r.artist ?? told;
        },
        (e) => !gone && (refused = missingRefused(e, !id)),
      );
    void ask();
    const stop = on<Changed>('changed', (c) => namesArtist(c, told) && void ask());
    return () => {
      gone = true;
      stop();
    };
  });
  /** Their records not had that the panel's words leave; of those, what the filter lets through. */
  const missingHit = $derived((missing?.albums ?? []).filter((a) => hit(a.title)));
  const missingShown = $derived(missingHit.filter((m) => kept(missingPass, missingKey(m))));
  /** What the section shows (F8): its records; while read, the loader naming what it reads; once read, why it has none. While
   *  the panel's search is on, its hits alone. */
  const missingPlace = $derived(
    searching
      ? missingShown.length
        ? 'rows'
        : null
      : (refused ?? (filtersOn(ARTIST_MISSING) && missingHit.length && !missingShown.length ? FILTERED : missing && sectionPlace(missing, missingShown.length))),
  );
  /** The list whose Filter sheet is open, and its count. */
  let filtering = $state<typeof ARTIST_RECORDS | typeof ARTIST_APPEARS | typeof ARTIST_MISSING | null>(null);
  const counted = $derived(
    filtering === ARTIST_RECORDS
      ? { shown: albumsShown.length, total: albums.length, pending: recordsPass.pending }
      : filtering === ARTIST_APPEARS
        ? { shown: appearsShown.length, total: appearsOn.length, pending: appearsPass.pending }
        : { shown: missingShown.length, total: missing?.albums.length ?? 0, pending: missingPass.pending },
  );
  /** A list's funnel where it has records to filter (and the server judges them). */
  const funnel = (list: typeof filtering, has: boolean) => (has ? () => (filtering = list) : undefined);
  let aboutEl = $state<HTMLElement>();

  // Discogs (0.9.8, the owner: "Yes to all"): their profile where TheAudioDB has none, and who they are there: their
  // real name, members, the groups they are in, the names they also go by, and their page. Cratarr's own library only.
  let discogs = $state<ArtistDiscogs | null>(null);
  $effect(() => {
    const [s, n, m, i] = [source, name, mbid, id];
    discogs = null;
    if (s !== 'cratarr') return;
    let gone = false;
    // REL.9: the stored facts of the artist by their id (the name where the page has none).
    getArtistDiscogs(n, m, i).then(
      (d) => !gone && (discogs = d),
      () => {},
    );
    return () => (gone = true);
  });
  const bio = $derived(about?.bio || discogs?.profile || null);
  const bioFrom = $derived(about?.bio ? 'TheAudioDB' : discogs?.profile ? 'Discogs' : null);
  /** Who they are (the owner, 2026-12-07): Real name, Discogs' fact; Members, In and Also as their relations, each a chip that opens,
   *  bright where the artist has records in the library, a former member or group struck through (lib/relationChips). */
  const facts = $derived(relationRows(relations, discogs?.real_name ?? null, name));
  const openChip = (o: ArtistOpen) => openArtistPage(o).catch((e) => toast.fail(e, "Their page couldn't be opened"));
  // Asked for from Home's fanned albums: Albums in view (once the page above it has its height).
  let albumsEl = $state<HTMLElement>();
  $effect(() => {
    if (!albumsEl || pageAsked.name !== name || pageAsked.section !== 'albums') return;
    pageAsked.name = null;
    const el = albumsEl;
    setTimeout(() => el.scrollIntoView({ block: 'start', behavior: 'smooth' }), 400);
  });
  /** A play that failed, said in its sheet (its button a red "!"; the owner, 2026-10-26). */
  let playProblem = $state<{ title: string; text: string; retry: () => void } | null>(null);
  /** The discography fold (the owner, 2026-12-08): a card of several versions, opened to show them side by side. */
  let versionsOpen = $state<MissingAlbum | null>(null);
</script>

{#snippet grid(list: ListedAlbum[])}
  <ul class="grid">
    {#each list as a (a.id)}<li><AlbumCard {source} album={a} from="artist" /></li>{/each}
  </ul>
{/snippet}

{#if searching ? !!bio && hit(bio) : !!(bio || credit || facts.length || discogs?.url || foundBy.length)}
  <section aria-label="About" bind:this={aboutEl}>
    <SectionHead title="About" />
    <div class="about">
      {#if bio}
        <button class="bio" class:whole={whole || searching} onclick={() => (whole = !whole)} aria-expanded={whole || searching}>{bio}</button>
      {/if}
    </div>
    {#if bioFrom}<small class="credit">{bioFrom}</small>{/if}
    <!-- A free photo's credit, as its licence asks (Wikimedia Commons', 0.9.3). -->
    {#if credit}<small class="credit"><a href={credit.url} target="_blank" rel="noopener noreferrer">Photo: {credit.author} · {credit.licence}</a></small>{/if}
    {#if !searching}
      {#each foundBy as f (f.page)}<small class="credit">{foundLine(f)}{#if choosesAgain(f)} <button class="link" onclick={() => (choosing = f)}>Choose again</button>{/if}</small>{/each}
    {/if}
    {#if !searching && (facts.length || discogs?.url)}
      <div class="facts">
        {#each facts as f (f.label)}
          <h3>{f.label}</h3>
          <p class="chips">
            {#each f.chips as x, i (i)}
              {#if x.open}
                {@const open = x.open}
                <button class="chip" class:past={x.past} class:dim={!x.bright} onclick={() => openChip(open)}>{x.name}</button>
              {:else}
                <span class="chip">{x.name}</span>
              {/if}
            {/each}
          </p>
        {/each}
        {#if discogs?.url}
          <h3>Elsewhere</h3>
          <p class="chips"><a class="chip" href={discogs.url} target="_blank" rel="noopener noreferrer">Discogs</a></p>
        {/if}
      </div>
    {/if}
  </section>
{/if}
<!-- On a wide panel the albums and the artist's profile side by side, the profile all open (the owner, 2026-10-23); on
     a narrow one the profile stays in the header, to fold. -->
<div class="beside" class:with-profile={!searching && (!!profile || profileComing)}>
  {#if albumsShown.length || (albums.length && filtersOn(ARTIST_RECORDS))}
    {@const heading = recordsTitle((albumsShown.length ? albumsShown : albums).map((a) => a.type))}
    <section aria-label={heading} bind:this={albumsEl}>
      <SectionHead title={heading} onfilter={funnel(ARTIST_RECORDS, judged)} filters={filtersOn(ARTIST_RECORDS)} />
      {#if albumsShown.length}{@render grid(albumsShown)}{:else}<p class="empty">{FILTERED.line}</p>{/if}
    </section>
  {/if}
  {#if searching}<!-- no profile while searching -->{:else if profile}<aside class="profile" aria-label="Profile">{@render profile()}</aside>{:else if profileComing}<aside class="profile" aria-hidden="true"></aside>{/if}
</div>
{#if appearsShown.length || (appearsOn.length && filtersOn(ARTIST_APPEARS))}
  <section aria-label="Appears on">
    <SectionHead title="Appears on" onfilter={funnel(ARTIST_APPEARS, judged)} filters={filtersOn(ARTIST_APPEARS)} />
    {#if appearsShown.length}{@render grid(appearsShown)}{:else}<p class="empty">{FILTERED.line}</p>{/if}
  </section>
{/if}
{#if top}
  <section aria-label="Top recommendations">
    <SectionHead title="Top recommendations" onmore={ontracks} />
    {@render top()}
  </section>
{/if}
<!-- Related artists to explore (0.9.2): Cratarr's own library only (the server knows its artists' MusicBrainz ids). -->
{#if !searching && source === 'cratarr'}<RelatedArtists ask={id ?? name} />{/if}
<!-- Their albums the library lacks, last on the page (the owner, 2026-10-25: "at the very bottom"); the section's loader while
     they are read, why there are none where the read failed (F8). -->
{#if missingPlace}
  <section aria-label="Not in your library">
    <SectionHead title="Not in your library" onfilter={funnel(ARTIST_MISSING, missingHit.length > 0)} filters={filtersOn(ARTIST_MISSING)} />
    {#if missingPlace === 'rows'}
    <ul class="grid">
      {#each missingShown as m (missingKey(m))}
        {@const many = versionsLine(m)}
        {#if many}
          <!-- Several versions of one title, kind and date (the discography fold): one card saying how many, none chosen over
               another; it opens them side by side. -->
          <li class="missing">
            <AlbumCard source="cratarr" album={{ id: missingKey(m), title: m.title, year: m.year, artist: m.credit }} cover={m.cover} lines={[m.year ? String(m.year) : '', many]} notHad from="artist"
              onopen={() => (versionsOpen = m)} />
          </li>
        {:else}{@render missingCard(m)}{/if}
      {/each}
    </ul>
    {:else if 'reading' in missingPlace}<PageLoading held={false}><p class="opening">{missingPlace.reading}</p></PageLoading>{:else}<p class="empty">{missingPlace.line}</p>{/if}
  </section>
{/if}
{#snippet missingCard(m: MissingAlbum)}
  {@const key = missingKey(m)}
  {@const page = m.bandcamp}
  <li class="missing">
    <!-- Its record's page (W9): a record not had, Want in its header. -->
    <!-- A list row no record holds (no id): opened by its references, its record made first (as a label's rows). -->
    <AlbumCard source="cratarr" album={{ id: m.id ?? key, title: m.title, year: m.year, artist: m.credit }} cover={m.cover} request={m.request ?? null} notHad from="artist"
      onopen={m.id ? null : () => openNotHad(missingOpenable(m), null, missing?.artist ?? id).catch((e) => toast.fail(e, "It couldn't be opened"))} />
    <!-- On Bandcamp: Play on its cover, as Discover's cards have it (beside the card's button, over its cover). -->
    {#if page}<CoverPlay bandcamp
        label={m.title}
        busy={bandcampPlay.key === key}
        problem={bandcampFailed[key] ?? null}
        onplay={() => playOnBandcamp(key, page, m.title)}
        onproblem={() => (playProblem = { title: `${m.title} did not play`, text: bandcampFailed[key], retry: () => playOnBandcamp(key, page, m.title) })}
      />{/if}
  </li>
{/snippet}
{#if choosing}{@const f = choosing}
  <!-- Choose again (BCA.8): which artist of the name the album's credit is, kept for every account; the one picked opened. -->
  <MenuSheet label={`Which “${f.credit}”`} title={`Which “${f.credit}” is it?`} onclose={() => (choosing = null)}>
    {#each f.candidates as c (c.mbid)}
      <MenuEntry
        icon="user"
        label={candidateLine(c)}
        checked={c.mbid === mbid}
        onclick={() => {
          choosing = null;
          pickCredit(f.page, c.mbid).then(() => openArtistPage({ mbid: c.mbid, name: c.name })).catch((e) => toast.fail(e, "It couldn't be chosen"));
        }}
      />
    {/each}
  </MenuSheet>
{/if}
{#if versionsOpen}{@const v = versionsOpen}
  <MenuSheet label={`${v.title}: ${versionsLine(v)}`} icon="copy" title={v.title} onclose={() => (versionsOpen = null)}>
    <ul class="grid versions">
      {#each v.versions ?? [] as m (missingKey(m))}{@render missingCard(m)}{/each}
    </ul>
  </MenuSheet>
{/if}
{#if playProblem}{@const x = playProblem}<ProblemSheet title={x.title} text={x.text} retry={x.retry} onclose={() => (playProblem = null)} />{/if}
{#if searching}<!-- what the words leave none of: the pill says it (searchNone) -->
{:else if nothingBy({ had: albums.length, appears: appearsOn.length, top: !!top, missing, rows: missingHit.length })}
  <p class="empty">Nothing by {name} on this server.</p>
{/if}
{#if filtering}<FilterSheet kind={filtering} {counted} onclose={() => (filtering = null)} />{/if}

<style>
  /* A missing album's card with Play over its cover (lib/CoverPlay is placed by it). */
  .missing {
    position: relative;
  }

  section {
    margin-top: 16px;
  }

  /* A card's versions, side by side in its sheet. */
  .versions {
    padding-bottom: 16px;
  }

  .beside > .profile {
    display: none;
  }

  @container (min-width: 640px) {
    .beside.with-profile {
      display: grid;
      grid-template-columns: minmax(0, 1fr) clamp(280px, 45cqi, 480px);
      align-items: start;
      column-gap: 24px;
    }

    .beside > .profile {
      display: block;
      margin-top: 16px;
      padding-right: 16px;
    }

    /* No records of their own beside it (one track on another's record): the panel's gutter on its left too, as the
       sections' (the owner's tablet, 2026-12-04: the facts flush against the panel's edge). */
    .beside > .profile:first-child {
      padding-left: 16px;
    }

    /* Beside the albums nothing is above it: no line over it (the owner, 2026-10-24). */
    .beside > .profile :global(.profile > .rule) {
      display: none;
    }
  }

  .about {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    padding: 4px 16px 0;
  }

  /* Four lines; a tap shows all of it (its paragraphs as written). */
  .bio {
    display: -webkit-box;
    overflow: hidden;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 0.95rem;
    line-height: 1.5;
    text-align: left;
    white-space: pre-line;
    cursor: pointer;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
  }

  .bio.whole {
    display: block;
  }

  /* Who they are on Discogs: as an album's About writes its facts (lib/AlbumAbout). */
  .facts {
    padding: 0 16px;
  }

  .facts h3 {
    margin: 14px 0 8px;
    color: var(--muted);
    font-size: 17px;
    font-weight: 400;
  }

  .facts .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding-left: 8px;
  }

  .facts .chip {
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    padding: 0 12px;
    box-sizing: border-box;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: none;
    color: inherit;
    font-family: inherit;
    font-size: 14px;
    text-decoration: none;
  }

  .facts button.chip {
    cursor: pointer;
  }

  .facts .chip.past {
    text-decoration: line-through;
  }

  .facts .chip.dim {
    color: var(--muted);
  }

  .credit .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    text-decoration: underline;
  }

  .credit {
    display: block;
    padding: 4px 16px 0;
    color: var(--muted);
    font-size: 11px;
    text-align: right;
  }

  /* Three across on a phone, more as the panel widens. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(100px, 1fr));
    gap: 20px 12px;
    margin: 0;
    padding: 4px 16px 0;
    list-style: none;
  }

  li {
    min-width: 0;
  }

  .empty {
    padding: 24px 16px;
    color: var(--muted);
  }

  /* What a section's loader waits for, under its mark (lib/PageLoading's own line). */
  .opening {
    margin: 0;
    color: var(--muted);
  }
</style>
