<script lang="ts">
  // A record waiting in Incoming as its intake card (0.14; the owner, 2026-11-02: Health's "Records waiting for you",
  // checks on top, tracks under): where it came from and its format, each check with what it found (a slow one waiting
  // while its tracks are still heard: asked again), then its tracks, each its length beside the reference's, its peaks
  // and three parts of it to hear (start, middle, end). Keep, Replace and Delete stay in its album menu
  // (lib/HealthIncoming), Keep suggested here where every check agrees.
  import Asking from './Asking.svelte';
  import { getIntakeCard, type CardCheck, type IntakeCard, type IntakeTrack } from './api';
  import { plural } from './insights.svelte';
  import Notice from './Notice.svelte';
  import { clockText } from './remote.svelte';
  import Group from './settings/Group.svelte';
  import Item from './settings/Item.svelte';
  import { middleOf, peaksOf } from './intakeRows';
  import SnippetMark from './SnippetMark.svelte';
  import SnippetStrip from './SnippetStrip.svelte';
  import { heardShare, snippetAtOn, toggleSnippetAt } from './snippetPlayer.svelte';
  import { errorWords } from './said';

  let { source, album }: { source: string; album: string } = $props();

  let card = $state<IntakeCard | null>(null);
  let failed = $state<string | null>(null);
  let again = $state(0);
  $effect(() => {
    void again;
    let gone = false;
    let wait: ReturnType<typeof setTimeout> | undefined;
    getIntakeCard(source, album).then(
      (c) => {
        if (gone) return;
        card = c;
        failed = null;
        // Its tracks still being heard (one record at a time, in the background): asked again for the rest.
        if (c.checks.some((x) => x.state === 'waiting')) wait = setTimeout(() => again++, 3000);
      },
      (e) => !gone && (failed = errorWords(e, "Its checks couldn't be read.")),
    );
    return () => {
      gone = true;
      clearTimeout(wait);
    };
  });

  const NAME: Record<CardCheck['key'], string> = {
    reference: 'Reference',
    acoustid: 'AcoustID',
    sound: 'Sound',
    one_record: 'One record',
    folder_name: 'Folder name',
    one_user: 'One Soulseek user',
    in_library: 'In the library',
  };
  const LEAD: Record<CardCheck['state'], string> = { green: 'on', amber: 'warn', red: 'bad', waiting: 'off' };

  const time = (ms: number | null | undefined) => (ms ? clockText(ms / 1000) : '–');
  /** Its length against the reference's: said where they differ by more than two seconds. */
  const off = (t: IntakeTrack) => !!t.length_ms && !!t.reference_ms && Math.abs(t.length_ms - t.reference_ms) > 2000;
  const number = (t: IntakeTrack, discs: boolean) => (t.position ? `${discs && t.disc ? `${t.disc}-` : ''}${String(t.position).padStart(2, '0')}` : '');
</script>

{#if failed && !card}
  <Notice text={failed} onretry={() => again++} away="" />
{:else if !card}
  <!-- A part of Health's list, not the page: its own room, the mark in its middle, saying what it reads (the owner, 2026-11-19). -->
  <Asking said="Checking its files" />
{:else}
  {@const c = card}
  {@const discs = new Set(c.tracks.map((t) => t.disc ?? 1)).size > 1}
  <!-- This copy as the card's first row, not a heading over it (the owner, 2026-11-19: a card that starts with "A folder" is
       weird); where it came from only where that is known. -->
  <Group>
    <Item name="This copy" line={[c.format, c.from.kind === 'folder' ? null : `from ${c.from.said}`].filter(Boolean).join(' · ')} />
    {#if c.suggested === 'keep'}<Item lead="on" name="Adding suggested" line="Every check agrees" />{/if}
    {#each c.checks as x (x.key)}
      <Item lead={LEAD[x.state]} name={NAME[x.key] ?? x.key} line={x.said} tone={x.state === 'red' ? 'bad' : x.state === 'amber' ? 'warn' : null} busy={x.state === 'waiting'} wrap />
    {/each}
  </Group>
  <Group title={plural(c.tracks.length, 'track')}>
    <ol class="tracks">
      {#each c.tracks as t (t.id)}
        <!-- The copy waiting is what the card is about, whichever plays. -->
        {@const heard = { source: c.source, id: t.id, from: c.library, name: t.title, duration_secs: t.length_ms ? t.length_ms / 1000 : null }}
        <li>
          <span class="num">{number(t, discs)}</span>
          <span class="name">{t.title}</span>
          <span class="len" class:off={off(t)}
            >{time(t.length_ms)}{#if t.reference_ms && off(t)}<small> · MusicBrainz says {time(t.reference_ms)}</small>{/if}</span
          >
          <!-- Its whole track as the one snippet strip draws it, scaled to its own row (F52b). -->
          {#if t.peaks?.length}
            <span class="peaks"><SnippetStrip track={heard} bins={peaksOf(t)} stretch={middleOf(t)} playing={snippetAtOn(heard, t.snippets.middle)} /></span>
          {/if}
          <!-- One play a track, from its middle (the owner, 2026-11-19: three unnamed buttons a track were "just weird"), the snippet
               rows' button (lib/SnippetRows), in one column. -->
          <span class="parts">
            <button class="snip" aria-label={snippetAtOn(heard, t.snippets.middle) ? `Stop ${t.title}` : `Hear ${t.title}`} aria-pressed={snippetAtOn(heard, t.snippets.middle)} onclick={() => toggleSnippetAt(heard, t.snippets.middle)}
              ><SnippetMark open={snippetAtOn(heard, t.snippets.middle)} share={snippetAtOn(heard, t.snippets.middle) ? heardShare() : 0} /></button
            >
          </span>
        </li>
      {/each}
    </ol>
  </Group>
{/if}

<style>
  /* One grid for every row (F52b): number, title and waveform, then length and play in one column, whatever a track's length,
     its title or its reference's length (a row's own columns put each play button elsewhere, and its waveform at its own width). */
  .tracks {
    display: grid;
    grid-template-columns: 2.4em minmax(0, 1fr) auto;
    column-gap: 10px;
    margin: 0;
    padding: 4px 14px;
    list-style: none;
  }

  /* Number, title, length; its waveform and play under them, on the list's columns. */
  li {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
    grid-template-areas:
      'num name len'
      '. peaks parts';
    align-items: center;
    row-gap: 2px;
    padding: 8px 0;
  }

  .num {
    grid-area: num;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .name {
    grid-area: name;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .len {
    grid-area: len;
    justify-self: end;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .len.off {
    color: var(--warn-ink);
  }

  .peaks {
    grid-area: peaks;
    display: grid;
    min-width: 0;
  }

  .parts {
    grid-area: parts;
    justify-self: end;
  }

  /* The snippet rows' button (lib/SnippetRows), its mark at its size. */
  .snip {
    display: grid;
    place-items: center;
    padding: 4px;
    border: 0;
    background: none;
    color: var(--text);
    cursor: pointer;
  }
</style>
