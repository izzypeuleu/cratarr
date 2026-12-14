<script lang="ts" module>
  import { openRadio } from './radioAsk.svelte';
  import type { IconName } from './Icon.svelte';
  import { port } from './player/port.svelte';
  import type { AlbumsSource, ListedAlbum } from './api';
  import { jobs } from './jobs.svelte';
  import { me } from './me.svelte';

  /** A question the list asks once the menu has closed (lib/settings/ConfirmSheet): Delete's, Move's. */
  export type Ask = { title: string; text?: string | null; label: string; icon: IconName; go: () => void };
</script>

<script lang="ts">
  // Several ticked albums' own entries in the selection's menu (lib/SelectionMenu's `extra`; the owner, 2026-10-27:
  // what one has, several have): as an album's menu (lib/AlbumMenu) has them, each offered when it applies to one of
  // them at least and done to those it applies to. Start radio; the rating, all to the same stars; Sync to this device
  // and Remove from this device (in the app); what their copies allow (Cancel conversion, Move to another, Delete;
  // administrators, decision 0034), Move and Delete asked once for them all, with one Undo. Of records with several
  // copies Delete is an entry per library, as Move's. No Play from: it starts one record's queue.
  import { deleteGroups, moveGroups, moveLabel, moveSheet, moveWords, offersFromActions, type AlbumOffer } from './copiesRule';
  import { ICON_OF, offeredTo } from './menuTable';
  import { albumOfDownload, albumRatings, copiesAdded, copiesGone, copiesMoved, library, loadAlbumRating, loadAlbumUses, rateAlbum, readLibrary, useOf } from './albums.svelte';
  import {
    ApiError,
    UNREACHED,
    cancelJob,
    deleteAlbum,
    moveAlbum,
    movePreview,
    recordsSeveral,
    type KeepPreview,
    type LibraryInfo,
    type SeveralRecord,
    type ShelfSource,
  } from './api';
  import { downloads, inApp, removeDownloads } from './app.svelte';
  import { DEVICE } from './deviceMusic.svelte';
  import { plural } from './insights.svelte';
  import { recordsWord } from './recordTypeRules';
  import { isKept, setKept } from './kept.svelte';
  import { type LocalTrack } from './localPlayer.svelte';
  import { askIfMany, fewAtATime } from './many.svelte';
  import MenuEntry from './MenuEntry.svelte';
  import MenuGroup from './MenuGroup.svelte';
  import { albumGone } from './panel.svelte';
  import RatingStars from './RatingStars.svelte';
  import { toast } from './toast.svelte';
  import { withUndo } from './undo.svelte';

  type Ticked = { s: ShelfSource; a: ListedAlbum };
  let {
    list,
    tracks,
    close,
    onask,
    onedit,
  }: { list: Ticked[]; tracks: LocalTrack[]; close: () => void; onask: (ask: Ask) => void; onedit: (albums: ListedAlbum[]) => void } = $props();

  // The device's own albums have none of these (local mode's menu is its own).
  const items = $derived(list.filter((x) => x.s.id !== DEVICE));
  // Named by their one type where they share it (3 EPs), else records (lib/recordTypeRules).
  const word = $derived(recordsWord(items.map((x) => x.a.type)));
  const n = $derived(plural(items.length, word));
  /** What each of its copies allows the viewer: the server's answer for them (SCENARIOS-SR RS15), asked as the menu opens (each
   *  time: a move may have been done meanwhile), nothing from the list's own fields. Until it answers, none; Cratarr out of reach,
   *  none and nothing said; refused, one line. */
  let answer = $state<Map<string, SeveralRecord>>(new Map());
  // Asked once, for the records ticked as it opened: the menu is made anew each time it opens.
  // svelte-ignore state_referenced_locally
  const asked = items.filter((x) => x.s.id === 'cratarr').map((x) => x.a.id);
  if (asked.length)
    recordsSeveral(asked).then(
      (records) => (answer = new Map(records.map((r) => [r.id, r]))),
      (e) => {
        if (!(e instanceof ApiError && e.message === UNREACHED)) toast.show({ text: 'Could not read what they allow', tone: 'error' });
      },
    );
  const offers = $derived(
    items.map((x) => {
      const r = x.s.id === 'cratarr' ? answer.get(x.a.id) : undefined;
      return { ...x, offers: r ? offersFromActions(r.actions, (x.s as Partial<AlbumsSource>).library_info ?? []) : ([] as AlbumOffer[]) };
    }),
  );

  // Start radio (as one album's, on this device): tracks like all of theirs.
  function radio() {
    const [seed, name] = [tracks.map((t) => t.id), n];
    close();
    navigator.vibrate?.(8);
    openRadio({ name, kind: 'selection', within: { kind: 'tracks', source: 'cratarr', ids: seed }, seed: async () => seed });
  }

  // The rating: the stars they share (none when they differ), a tap giving them all those, a tap on the shared one
  // taking it off. Only where their server keeps ratings, asked once per server (one album's rating says).
  const probe = $derived(new Map(items.map((x) => [x.s.id, x.a.id])));
  $effect(() => {
    for (const [source, id] of probe) {
      loadAlbumRating(source, id);
      loadAlbumUses(source);
    }
  });
  const rateable = $derived(items.filter((x) => albumRatings[`${x.s.id}/${probe.get(x.s.id)}`] != null));
  const ratingOf = (x: Ticked) => albumRatings[`${x.s.id}/${x.a.id}`] ?? useOf(x.s.id, x.a.id).rating;
  const shared = $derived(rateable.length && rateable.every((x) => ratingOf(x) === ratingOf(rateable[0])) ? ratingOf(rateable[0]) : 0);
  function rate(stars: number) {
    const to = shared === stars ? 0 : stars;
    // An album already at `to` is left alone (rateAlbum takes the rating it has off).
    const them = rateable.filter((x) => !to || albumRatings[`${x.s.id}/${x.a.id}`] !== to);
    const m = plural(them.length, word);
    askIfMany(them.length, { title: to ? `Give ${m} ${plural(to, 'star')}?` : `Take the rating off ${m}?`, label: to ? `Give ${plural(to, 'star')}` : 'Take it off', icon: 'star' }, () =>
      void fewAtATime(them, (x) => rateAlbum(x.s.id, x.a.id, to)),
    );
  }

  // Sync to this device (decision 0038): on for all, or off when all are.
  const allKept = $derived(items.length > 0 && items.every((x) => isKept('album', x.s.id, x.a.id)));
  function sync() {
    const on = !allKept;
    for (const x of items) if (isKept('album', x.s.id, x.a.id) !== on) setKept('album', x.s.id, x.a.id, on, x.a.title);
  }
  /** Their tracks kept on this device (the app's downloads), as one album's: Remove from this device. */
  const keys = $derived(new Set(items.map((x) => `${x.s.id}/${x.a.id}`)));
  const keptIds = $derived(inApp ? downloads.tracks.filter((t) => keys.has(`${t.source}/${albumOfDownload(t)}`)).map((t) => t.download.id) : []);

  // Edit (0.13, administrators'): the ticked records of Cratarr's own library, their values set by hand at once
  // (lib/RecordEdit), once the menu has closed.
  const editable = $derived(me.admin ? items.filter((x) => x.s.id === 'cratarr').map((x) => x.a) : []);
  function edit() {
    const them = editable;
    close();
    onedit(them);
  }

  // What their copies allow, by what the server says of each: a job in the conversion queue (administrators) only
  // Cancel, else Add to, Move and Delete.
  const converting = $derived([...new Set(offers.flatMap((x) => x.offers.flatMap((o) => o.job ?? [])))]);
  const deletes = $derived(deleteGroups(offers));
  /** One of them on its way into `to`: `add`, an Incoming record's (or one into own music), else a move. */
  type Moving = Ticked & { from: string | undefined; to: LibraryInfo; primary: boolean; add: boolean };
  /** Each library they can move into, with the copies that would go. */
  const moves = $derived(
    moveGroups(offers).map(({ name, adding, copying, them }) => ({
      name,
      adding,
      copying,
      them: them.map(({ item, offer, to, add }): Moving => ({ s: item.s, a: item.a, from: offer.library, to, primary: offer.from?.kind === 'main', add })),
    })),
  );

  const reread = () => readLibrary(true);
  /** "Moved 5 records", or "Moved 4 of 5 records" when some were refused. */
  const doneOf = (done: number, of: number) => (done === of ? plural(of, word) : `${done} of ${plural(of, word)}`);
  /** Names, the first few, then how many more. */
  const named = (titles: string[]) => (titles.length > 8 ? `${titles.slice(0, 8).join(', ')} and ${titles.length - 8} more` : titles.join(', '));

  function cancelAll() {
    const ids = converting;
    close();
    fewAtATime(ids, cancelJob).then((failed) => {
      if (failed.length) toast.fail(null, failed.length === ids.length ? 'Could not cancel them' : "Not all were cancelled");
      jobs.poke();
    });
  }

  function askDelete(group: (typeof deletes)[number]) {
    const them = group.them.map(({ item: x, offer: o }) => ({ source: x.s.id, id: x.a.id, from: o.library, title: x.a.title, main: o.from?.kind === 'main' ? o.name : null }));
    const days = library.view?.trash_days ?? 14;
    const mains = [...new Set(them.flatMap((x) => x.main ?? []))];
    const inMain = them.filter((x) => x.main).length;
    const m = plural(them.length, word);
    const where = group.name ? ` from ${group.name}` : '';
    close();
    // Asked once for them all; a main library's extra step said in it (decision 0034).
    onask({
      title: `Delete ${m}${where}?`,
      text: `They stay in the trash for ${plural(days, 'day')}.${inMain ? ` ${inMain === them.length ? (inMain === 1 ? 'It is' : 'All are') : `${inMain} are`} in ${mains.join(' and ')}, your main ${mains.length > 1 ? 'libraries' : 'library'}.` : ''}`,
      label: `Delete ${group.name ? `from ${group.name}` : m}`,
      icon: 'trash',
      go: async () => {
        const tokens: string[] = [];
        const gone: typeof them = [];
        // One at a time: each goes into its library's trash.
        await fewAtATime(
          them,
          async (x) => {
            tokens.push((await deleteAlbum(x.source, x.id, x.from)).undo);
            gone.push(x);
          },
          1,
        );
        // A record that stays stays open; one that went with its last copy closes.
        for (const x of copiesGone(gone)) albumGone(x.source, x.id);
        if (!gone.length) return toast.fail(null, `Could not delete the ${word}s`);
        withUndo(gone.length === 1 && them.length === 1 ? `Deleted ${gone[0].title}.` : `Deleted ${doneOf(gone.length, them.length)}.`, tokens, { after: reread });
      },
    });
  }

  // Move: what each would become asked first, then one question for them all (those refused named, left out).
  const NO_LIDARR = $derived(`Lidarr isn't set up in Settings, so it may fetch these ${word}s again.`);
  async function askMove(name: string, them: Moving[], adding: boolean, copying = false) {
    let w = moveWords(copying, adding);
    // Read before closing: the menu (and this) is gone by the time the previews are in.
    const ask = onask;
    close();
    const seen: { x: (typeof them)[number]; p: KeepPreview }[] = [];
    const unread = await fewAtATime(them, async (x) => void seen.push({ x, p: await movePreview(x.s.id, x.a.id, x.from, x.to.id) }));
    const go = them.flatMap((x) => seen.filter((y) => y.x === x && !y.p.refused));
    const refused = seen.filter((y) => y.p.refused);
    if (!go.length) return toast.fail(null, `None of them can be ${w.none} ${name}`);
    // The words as the previews say (T3: the server's `copy`, so a departed user's music moves).
    w = moveWords(go.every((y) => !!y.p.copy), adding);
    const convert = go.reduce((k, y) => k + y.p.convert, 0);
    const why = (p: KeepPreview) => (!p.refused ? '' : p.refused.kind === 'needs_year' ? 'no year in the tags' : p.refused.detail);
    const text = [
      `${named(go.map((y) => y.x.a.title))}.`,
      refused.length ? `${w.not}: ${refused.slice(0, 8).map((y) => `${y.x.a.title} (${why(y.p)})`).join(', ')}${refused.length > 8 ? ` and ${refused.length - 8} more` : ''}.` : '',
      unread.length ? `${plural(unread.length, word)} couldn't be looked at.` : '',
      convert ? `${plural(convert, 'lossless file')} above ${name}'s quality limit ${convert === 1 ? 'is' : 'are'} converted to FLAC first.` : '',
      go.some((y) => !y.p.acquisition && !y.x.primary) ? NO_LIDARR : '',
    ]
      .filter(Boolean)
      .join(' ');
    const m = plural(go.length, word);
    ask({
      title: `${w.verb} ${m} to ${name}?`,
      text,
      label: `${w.verb} to ${name}`,
      icon: 'intoBox',
      go: async () => {
        const tokens: (string | null)[] = [];
        const gone: { source: string; id: string; from?: string; to: string }[] = [];
        const added: typeof gone = [];
        let queued = false;
        await fewAtATime(
          go,
          async ({ x, p }) => {
            const r = await moveAlbum(x.s.id, x.a.id, x.from, x.to.id, undefined, moveSheet(p));
            // Queued (lossless files above the quality limit to convert first): its row shows the progress instead.
            // Its end is told to whoever asked, with its Undo (W13).
            if (r.queued) {
              queued = true;
              jobs.queued({ source: x.s.id, album_id: x.a.id, from: x.from });
            } else (tokens.push(r.undo), (p.copy ? added : gone).push({ source: x.s.id, id: x.a.id, from: x.from, to: x.to.id }));
          },
          1,
        );
        if (queued) jobs.poke();
        // A copy leaves its record's copy where it was and adds the new one (T3); a move moves it.
        copiesMoved(gone);
        copiesAdded(added);
        const done = gone.length + added.length;
        if (done) withUndo(`${w.past} ${doneOf(done, go.length)} to ${name}.`, tokens, { after: reread });
        else if (!queued) toast.fail(null, `Could not ${w.act} the ${word}s`);
      },
    });
  }
</script>

<MenuGroup>
  {#if port().radio && tracks.length && items.length}<MenuEntry icon="radio" label="Start radio" onclick={radio} />{/if}
</MenuGroup>
<!-- Feel: the rating (the heart is the select bar's). -->
<MenuGroup>
  {#if rateable.length}
    <div class="entry rating">
      <span>Rating</span>
      <RatingStars value={shared} onrate={rate} />
    </div>
  {/if}
</MenuGroup>
<MenuGroup>
  {#if inApp && items.length && offeredTo('keep', me.permissions)}
    <!-- Kept on this device (decision 0038), each of them; with "Offline" alone (RI3). -->
    <MenuEntry icon="download" label="Sync to this device" switched={allKept} onclick={sync} />
  {/if}
  {#if keptIds.length}
    {@const ids = keptIds}
    <MenuEntry
      icon="trash"
      label="Remove from this device"
      danger
      onclick={() => {
        close();
        removeDownloads(ids);
      }}
    />
  {/if}
</MenuGroup>
<MenuGroup>
  {#if editable.length}<MenuEntry icon="pencil" label="Edit" onclick={edit} />{/if}
</MenuGroup>
<MenuGroup label="Library">
  {#if converting.length}<MenuEntry icon="close" label="Cancel conversion" onclick={cancelAll} />{/if}
  {#each moves as mv (mv.name)}{@const verb = mv.copying ? 'save' : mv.adding ? 'add' : 'move'}<MenuEntry
      icon={ICON_OF[`${verb}To`]}
      label={moveLabel(verb, mv.name)}
      onclick={() => askMove(mv.name, mv.them, mv.adding, mv.copying)}
    />{/each}
</MenuGroup>
<!-- Remove, last. -->
<MenuGroup>
  {#each deletes as g (g.name)}<MenuEntry icon="trash" label={g.name ? `Delete from ${g.name}` : `Delete ${word}s`} danger onclick={() => askDelete(g)} />{/each}
</MenuGroup>

<style>
  /* The rating's card, as an album's menu has it: its word, then five stars. */
  .rating {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 60px;
    padding: 0 12px 0 20px;
    border-radius: 20px;
    background: color-mix(in srgb, var(--text) 8%, transparent);
    font-size: 16px;
  }

  .rating > span:first-child {
    flex: 1;
  }
</style>
