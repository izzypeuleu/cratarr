<script lang="ts">
  // Connections: the servers Cratarr works with, Lidarr, Last.fm and Discogs, and Home Assistant (the owner, 2026-10-24:
  // its own section, its key with it; it acts at once, lib/settings/HomeAssistantPart) and MCP after it (0.13,
  // lib/settings/McpPart, the same way); the rest saved with the Save bar.
  // Each is a row (its state in a line); its settings are on its own page behind it (`thing`: a server's id, `lidarr`,
  // `lastfm`, `discogs`): its fields as rows, a value typed or chosen in a sheet, its connection checked there, and
  // Remove last (the settings' North Star, 2026-10-19; the owner, 2026-10-25: Last.fm and Discogs the same way, no
  // longer rows of their own kind). Headed by what each is for, generic (the owner, 2026-10-25: Media servers, Download
  // stack, Discovery and metadata, Home automation), which the settings search finds too.
  import { offers } from '../capabilities.svelte';
  import type { Field } from '../api';
  import {
    getAcoustid,
    getBackground,
    getBandcamp,
    getConnectionStates,
    getDiscogs,
    getLastfmServerKey,
    getLidarrOptions,
    getMusicBrainz,
    getSlskd,
    getSources,
    missingCall,
    setAcoustid,
    setBackground,
    setBandcampEnabled,
    setDiscogs,
    setDiscogsEnabled,
    setLastfmEnabled,
    setLastfmServerKey,
    setMusicBrainzEnabled,
    setSlskd,
    setSlskdEnabled,
    setSourceOn,
    type AcoustidSetting,
    type DiscogsSetting,
    type MusicBrainzStatus,
    type SlskdSetting,
  } from '../api';
  import { when } from './when';
  import { connectionLine, stateTone, stateWord, type ConnectionStates } from '../connectionStates';
  import { paceLine, plainSources, type SourceSetting } from '../sources';
  import { backgroundPaused, bandcampHeld, bandcampRow, pausedBody, type BackgroundSetting, type BandcampSetting } from '../serverSwitches';
  import FormSheet from './FormSheet.svelte';
  import { toast } from '../toast.svelte';
  import { backFromThing, openThing } from '../panel.svelte';
  import { nameThing } from '../settingsSections.svelte';
  import ChoiceSheet from './ChoiceSheet.svelte';
  import ConfirmSheet from './ConfirmSheet.svelte';
  import { ed, str, type Draft } from './editor.svelte';
  import Group from './Group.svelte';
  import HomeAssistantPart from './HomeAssistantPart.svelte';
  import Item from './Item.svelte';
  import McpPart from './McpPart.svelte';
  import ValueSheet from './ValueSheet.svelte';
  import { errorWords } from '../said';

  let { thing = null }: { thing?: string | null } = $props();

  // Shown only once the settings are read (lib/SettingsPanel).
  const s = $derived(ed.s!);
  const LIDARR = 'lidarr';
  const HOME_ASSISTANT = 'home-assistant';
  const MCP = 'mcp';
  const LASTFM = 'lastfm';
  const DISCOGS = 'discogs';
  const MUSICBRAINZ = 'musicbrainz';
  const SLSKD = 'slskd';
  const ACOUSTID = 'acoustid';
  const BANDCAMP = 'bandcamp';
  // Every source the server asks (EQ1, EQ2; the owner, 2026-12-04: treated equally): its switch and its pace now, each a row and
  // a page; those with no page of their own (lib/sources' `plainSources`) share one.
  let srcs = $state<SourceSetting[] | null>(null);
  const loadSources = () =>
    getSources().then(
      (r) => (srcs = r.sources),
      () => (srcs = null),
    );
  if (offers('sources_settings')) loadSources();
  const sourceOf = (name: string) => srcs?.find((x) => x.name === name) ?? null;
  const paceOf = (name: string) => paceLine(sourceOf(name));
  const plainSourceOf = (t: string | null) => (t ? (plainSources(srcs).find((x) => x.name === t) ?? null) : null);
  const reachedLine = (name: string) => {
    const at = conn?.connections.find((c) => c.name === name)?.last_ok;
    return at ? `Reached ${when(at)}` : 'Not asked yet';
  };
  async function switchSource(name: string, on: boolean) {
    try {
      srcs = (await setSourceOn(name, on)).sources;
    } catch (e) {
      toast.fail(e, on ? "It wasn't switched on" : "It wasn't switched off");
    }
  }
  const SOURCE_MORE: Record<string, string> = {
    listenbrainz: "Similar artists for Discover and artist pages, asked without a key. Each person's own scrobbles and imports, in Listening, go on with it off.",
    wikimedia: 'Artist pictures and facts from Wikidata and Wikimedia Commons, asked without a key.',
    coverartarchive: "Release covers from MusicBrainz's Cover Art Archive, asked without a key.",
    theaudiodb: 'Artist biographies and pictures, asked with its free public key.',
    spotify: 'Asked only for those who connected their own Spotify, in Account › Spotify: no switch here.',
  };
  const own = (t: string) =>
    t === LIDARR || t === HOME_ASSISTANT || t === MCP || t === LASTFM || t === DISCOGS || t === MUSICBRAINZ || t === SLSKD || t === ACOUSTID || t === BANDCAMP || !!plainSourceOf(t);
  const FETCHERS_MORE =
    "What fetches the records asked for, either or both: Lidarr (it also watches your artists for new releases) and Soulseek, which Cratarr searches through slskd itself, each file checked. An approved request goes to each. Each brings its records into an Incoming library of its own (Libraries).";
  const WANT_MORE =
    "What Discover's Want adds an album to Lidarr with: its quality and metadata profiles, and the root folder it lands in (Incoming's). As your artists: the ones the artists Lidarr has already use.";
  const AS_ARTISTS = 'As your artists';
  // The server's own Last.fm key (Discover, decision 0069 amended, 0.9): everyone gets the artists like their own most
  // played, a Last.fm account or not. Saved at once, not with the Save bar.
  const LASTFM_MORE =
    "Discover asks Last.fm for artists like each person's most played. With a key here, everyone gets them, with a Last.fm account or without.";
  let fmKey = $state<{ set: boolean; saved: boolean; enabled?: boolean } | null>(null);
  const loadFmKey = () =>
    getLastfmServerKey().then(
      (k) => (fmKey = k),
      () => (fmKey = null),
    );
  loadFmKey();
  // The server's Discogs app (0.9.5, the owner): covers and artist photos where there are none, genres where the files
  // have none, and other covers to choose from. Its key and secret typed together; the secret never comes back.
  const DISCOGS_MORE =
    "Covers and artist photos where Cratarr has none, genres for albums whose files have none, and more covers to choose from. Made at discogs.com/settings/developers.";
  let discogs = $state<DiscogsSetting | null>(null);
  /** A server before Discogs (0.9.5) has no such setting: no group, rather than a key it cannot keep. */
  let discogsKnown = $state(false);
  const loadDiscogs = () =>
    getDiscogs().then(
      (d) => ((discogs = d), (discogsKnown = true)),
      (e) => ((discogs = null), (discogsKnown = !missingCall(e))),
    );
  // Asked only where the server's list says it has the setting (0.11, lib/capabilities); a server before it, as before.
  if (offers('discogs_settings')) loadDiscogs();
  let discogsForm = $state<{ key: string; secret: string; busy: boolean; error: string | null } | null>(null);
  // slskd and AcoustID (0.9.8: single-track replacement): a missing track fetched from Soulseek, fingerprinted
  // against the release, added to its album. Each saved at once, as Discogs; slskd's key never comes back, nor AcoustID's.
  const SLSKD_MORE = 'Soulseek through slskd: a single missing track found, fingerprinted with AcoustID against the release, and added to its album.';
  const ACOUSTID_MORE = 'Fingerprints a track fetched for an album, so only the right recording is added. A free key from acoustid.org/new-application.';
  const SLSKD_FOLDER = '/slskd';
  let slskd = $state<SlskdSetting | null>(null);
  /** A server before slskd (0.9.8) has no such setting: no row. */
  let slskdKnown = $state(false);
  const loadSlskd = () =>
    getSlskd().then(
      (d) => ((slskd = d), (slskdKnown = true)),
      (e) => ((slskd = null), (slskdKnown = !missingCall(e))),
    );
  if (offers('slskd_settings')) loadSlskd();
  type SlskdForm = { url: string; key: string; folder: string; busy: boolean; error: string | null };
  let slskdForm = $state<SlskdForm | null>(null);
  let acoustid = $state<AcoustidSetting | null>(null);
  let acoustidKnown = $state(false);
  const loadAcoustid = () =>
    getAcoustid().then(
      (d) => ((acoustid = d), (acoustidKnown = true)),
      (e) => ((acoustid = null), (acoustidKnown = !missingCall(e))),
    );
  if (offers('acoustid_settings')) loadAcoustid();
  let acoustidForm = $state<{ key: string; busy: boolean; error: string | null } | null>(null);
  // MusicBrainz (the owner, 2026-10-25: visible, without a key): how its questions stand, read as the part opens; a
  // server before it has no row.
  const MB_MORE =
    "Asked without a key, at its own pace: original years and release types for albums with a MusicBrainz release, search's Beyond, artists' links and Renumber's track order.";
  let mb = $state<MusicBrainzStatus | null>(null);
  // Asked again a few times when it did not answer (a busy server), so the row never just stays away; a server without
  // the call (missingCall) has none.
  let mbTries = 0;
  let mbRetry: ReturnType<typeof setTimeout> | undefined;
  const loadMb = () =>
    getMusicBrainz().then(
      (m) => (mb = m),
      (e) => {
        mb = null;
        if (!missingCall(e) && ++mbTries < 4) mbRetry = setTimeout(loadMb, 5000);
      },
    );
  if (offers('musicbrainz_settings')) loadMb();
  $effect(() => () => clearTimeout(mbRetry));
  // Each service's state as Health's own row says it (HS01 HL.1's One state, T-HS01-10; lib/connectionStates): the server's word,
  // read as the part opens; the page works out none of its own.
  let conn = $state<ConnectionStates | null>(null);
  getConnectionStates().then(
    (c) => (conn = c),
    (e) => toast.fail(e, "The connections' states couldn't be read"),
  );
  const mbWord = $derived(stateWord(conn, 'musicbrainz'));
  const mbLine = $derived(
    !mb
      ? null
      : !mb.enabled
        ? 'Off'
        : connectionLine(mbWord, [mb.last_ok ? `Reached ${when(mb.last_ok)}` : 'Not asked yet', mb.of ? `releases ${mb.asked.toLocaleString()} of ${mb.of.toLocaleString()}` : null].filter(Boolean).join(' · ')),
  );
  // Bandcamp (run 7d, O4; W13): on or off, and until when it is left alone after its browser check; switching it on again lifts
  // that (V8). "Pause background reading" (O5): on while Cratarr reads no outside service on its own. Both the administrators'.
  let bandcamp = $state<BandcampSetting | null>(null);
  let background = $state<BackgroundSetting | null>(null);
  getBandcamp().then(
    (b) => (bandcamp = b),
    () => (bandcamp = null),
  );
  getBackground().then(
    (b) => (background = b),
    () => (background = null),
  );
  const now = () => Math.floor(Date.now() / 1000);
  const bandcampShown = $derived(bandcamp ? bandcampRow(bandcamp, now(), when) : null);
  async function pause(paused: boolean) {
    try {
      background = await setBackground(pausedBody(paused));
    } catch (e) {
      toast.fail(e, paused ? "It wasn't paused" : "It wasn't let go on");
    }
  }
  // Each connection switched on or off (the owner, 2026-10-25: all of them), the key kept; a switch says it at once.
  async function turn(what: 'lastfm' | 'discogs' | 'musicbrainz' | 'slskd' | 'bandcamp', on: boolean) {
    try {
      if (what === 'bandcamp') bandcamp = await setBandcampEnabled(on);
      else if (what === 'lastfm') await setLastfmEnabled(on).then(loadFmKey);
      else if (what === 'discogs') discogs = await setDiscogsEnabled(on);
      else if (what === 'slskd') slskd = await setSlskdEnabled(on);
      else mb = await setMusicBrainzEnabled(on);
    } catch (e) {
      toast.fail(e, on ? "It wasn't switched on" : "It wasn't switched off");
    }
  }
  async function saveDiscogs(f: { key: string; secret: string; busy: boolean; error: string | null }) {
    f.busy = true;
    f.error = null;
    try {
      discogs = await setDiscogs(f.key.trim(), f.secret.trim());
      discogsForm = null;
    } catch (e) {
      f.error = errorWords(e, "Discogs wasn't saved.");
    } finally {
      f.busy = false;
    }
  }
  const openSlskdForm = () => (slskdForm = { url: slskd?.url ?? '', key: '', folder: slskd?.folder || SLSKD_FOLDER, busy: false, error: null });
  // Kept when slskd did not answer, its error in the sheet's line.
  async function saveSlskd(f: SlskdForm) {
    f.busy = true;
    f.error = null;
    try {
      const key = f.key.trim();
      slskd = await setSlskd({ url: f.url.trim(), folder: f.folder.trim() || SLSKD_FOLDER, ...(key ? { key } : {}) });
      if (slskd.error) f.error = slskd.error;
      else slskdForm = null;
    } catch (e) {
      f.error = errorWords(e, "Soulseek wasn't saved.");
    } finally {
      f.busy = false;
    }
  }
  async function saveAcoustid(f: { key: string; busy: boolean; error: string | null }) {
    f.busy = true;
    f.error = null;
    try {
      acoustid = await setAcoustid(f.key.trim());
      acoustidForm = null;
    } catch (e) {
      f.error = errorWords(e, "AcoustID wasn't saved.");
    } finally {
      f.busy = false;
    }
  }
  // Lidarr's own profiles and root folders, read when its page opens.
  let lidOptions = $state<{ quality: [number, string][]; metadata: [number, string][]; roots: string[] } | null>(null);
  $effect(() => {
    if (thing !== LIDARR || !s.lidarr) return;
    getLidarrOptions().then(
      (o) => (lidOptions = o),
      () => (lidOptions = null),
    );
  });
  const named = (list: [number, string][] | undefined, id: number | null) => (id === null ? AS_ARTISTS : (list?.find((x) => x[0] === id)?.[1] ?? `#${id}`));
  function chooseLidarr(which: 'quality' | 'metadata' | 'root') {
    const o = lidOptions;
    const options =
      which === 'root'
        ? (o?.roots ?? []).map((r) => ({ value: r, label: r }))
        : (o?.[which] ?? []).map(([id, name]) => ({ value: String(id), label: name }));
    const now = which === 'root' ? ed.lid.root : ed.lid[which];
    choosing = {
      title: which === 'quality' ? 'Quality profile' : which === 'metadata' ? 'Metadata profile' : 'Root folder',
      options: [{ value: '', label: AS_ARTISTS }, ...options],
      value: now === null ? '' : String(now),
      save: (v) => {
        if (which === 'root') ed.lid.root = v || null;
        else ed.lid[which] = v ? Number(v) : null;
      },
    };
  }

  // Its id only beside another server of its kind.
  const label = (d: Draft) => `${ed.kindOf(d)?.label ?? d.kind}${ed.drafts.filter((x) => x.kind === d.kind).length > 1 ? ` (${d.id})` : ''}`;
  const draft = $derived(thing && !own(thing) ? (ed.drafts.find((d) => d.id === thing) ?? null) : null);
  nameThing(() =>
    thing === LIDARR ? 'Lidarr' : thing === HOME_ASSISTANT ? 'Home Assistant' : thing === MCP ? 'MCP' : thing === LASTFM ? 'Last.fm' : thing === DISCOGS ? 'Discogs' : thing === MUSICBRAINZ ? 'MusicBrainz' : thing === SLSKD ? 'Soulseek' : thing === ACOUSTID ? 'AcoustID' : thing === BANDCAMP ? 'Bandcamp' : plainSourceOf(thing) ? plainSourceOf(thing)!.label : draft ? label(draft) : null,
  );
  // Last.fm's key and Discogs' app as rows say them.
  const fmOff = $derived(fmKey?.enabled === false);
  const fmLine = $derived(fmOff ? 'Off' : fmKey?.saved ? 'Set, for everyone' : fmKey?.set ? "From the container's settings" : 'Not set');
  const discogsOff = $derived(discogs?.enabled === false);
  const discogsLine = $derived(discogsOff ? 'Off' : discogs?.set ? (discogs.per_minute ? `Set · ${discogs.per_minute} a minute` : 'Set') : 'Not set');
  // slskd's (its address and what it answered) and AcoustID's.
  const slskdHas = $derived(!!slskd?.url || !!slskd?.set);
  const slskdOff = $derived(slskd?.enabled === false);
  const slskdState = $derived.by(() => {
    if (slskdOff) return { lead: 'off', line: 'Off' };
    const said = slskd?.version ? `slskd ${slskd.version}` : (slskd?.error ?? null);
    return { lead: slskd?.error ? 'bad' : slskd?.version ? 'on' : 'off', line: [slskd?.url, said].filter(Boolean).join(' · ') || 'Not set' };
  });
  const acoustidLine = $derived(acoustid?.set ? 'Set' : 'Not set');
  /** Discovery and metadata's rows, those switched off last (as the servers). */
  const metaRows = $derived(
    [
      { id: MUSICBRAINZ, shown: !!mb, off: mb?.enabled === false },
      { id: LASTFM, shown: true, off: fmOff },
      { id: DISCOGS, shown: discogsKnown, off: discogsOff },
      { id: ACOUSTID, shown: acoustidKnown, off: sourceOf(ACOUSTID)?.on === false },
      { id: BANDCAMP, shown: !!bandcamp, off: bandcamp?.enabled === false },
      ...plainSources(srcs).map((x) => ({ id: x.name, shown: true, off: x.on === false })),
    ]
      .filter((r) => r.shown)
      .sort((a, b) => Number(a.off) - Number(b.off)),
  );
  function typeFmKey() {
    typing = {
      title: 'Last.fm API key',
      type: 'password',
      value: '',
      help: 'Made at last.fm/api.',
      save: async (v) => {
        await setLastfmServerKey(v);
        await loadFmKey();
      },
    };
  }
  // A server removed (or never there): back to the list.
  $effect(() => {
    if (thing && !own(thing) && !draft) backFromThing('connections');
  });

  /** A server's state in a line: off, connected (to what), or what is wrong. */
  function stateOf(d: Draft) {
    const st = ed.statusLine(d.view);
    if (!d.enabled) return { lead: 'off', line: st?.ok ? `Off · ${st.text.replace(/^Connected to /, '')}` : 'Off' };
    if (!st) return { lead: 'off', line: 'Not checked yet' };
    return { lead: st.ok ? 'on' : 'bad', line: st.text };
  }
  const lidarrState = $derived.by(() => {
    const v = ed.lid.view;
    if (v && !v.enabled) return { lead: 'off', line: 'Off' };
    if (!v) return { lead: 'off', line: 'Not checked yet' };
    return v.version ? { lead: 'on', line: `Connected to Lidarr ${v.version}` } : { lead: 'bad', line: v.error ?? 'Not connected' };
  });

  // A value typed in its sheet, or one chosen of several.
  type Typing = { title: string; type: 'text' | 'url' | 'password'; value: string; placeholder?: string; help?: string | null; save: (v: string) => void };
  type Choosing = { title: string; options: { value: string; label: string }[]; value: string; save: (v: string) => void };
  let typing = $state<Typing | null>(null);
  let choosing = $state<Choosing | null>(null);
  // A connection's address, its user and its secrets go together (the owner, 2026-11-02: what Save does at once, no
  // Unsaved changes bar): one sheet, saved whole, never half of it. A secret left blank keeps the one kept, unless
  // what it is bound to changed.
  type ConnForm = { d: Draft; fields: Field[]; values: Record<string, string>; secrets: Record<string, string> };
  let connForm = $state<ConnForm | null>(null);
  function openConn(d: Draft, fields: Field[]) {
    connForm = {
      d,
      fields,
      values: Object.fromEntries(fields.filter((f) => f.kind !== 'secret').map((f) => [f.key, str(d.values[f.key])])),
      secrets: Object.fromEntries(fields.filter((f) => f.kind === 'secret').map((f) => [f.key, ''])),
    };
  }
  /** Whether the form's secret must be typed: not kept yet (and needed), or kept for what has changed. */
  function secretWanted(c: ConnForm, f: Field) {
    const before = ed.saved(c.d);
    if (!before || !before.secrets_set.includes(f.key)) return f.required;
    return f.bound_to.some((b) => (c.values[b] ?? str(c.d.values[b])) !== str(before.values[b]));
  }
  const connReady = (c: ConnForm) =>
    c.fields.every((f) => (f.kind === 'secret' ? !secretWanted(c, f) || !!c.secrets[f.key]?.trim() : !f.required || !!c.values[f.key]?.trim()));
  function saveConn(c: ConnForm) {
    for (const f of c.fields) {
      if (f.kind === 'secret') c.d.secrets[f.key] = c.secrets[f.key] ?? '';
      else c.d.values[f.key] = c.values[f.key] ?? '';
    }
    connForm = null;
  }
  /** Lidarr's address and key, together. */
  let lidForm = $state<{ url: string; key: string } | null>(null);
  const lidKeyWanted = (url: string) => !s.lidarr?.key_set || url.trim().replace(/\/+$/, '') !== (s.lidarr?.url ?? '');
  let removing = $state<'server' | 'lidarr' | 'discogs' | 'lastfm' | 'slskd' | 'acoustid' | null>(null);
  let addingKind = $state(false);

  function add(kind: string) {
    ed.addServer(kind);
    const d = ed.drafts.at(-1);
    if (d) openThing('connections', d.id);
  }

  /** A secret's line: saved, changed here, to be typed again, or none. */
  function secretLine(d: Draft, f: Field) {
    const isSaved = !!ed.saved(d)?.secrets_set.includes(f.key);
    const needed = ed.secretNeeded(d, f);
    if (d.secrets[f.key]?.trim()) return { line: 'Changed', tone: null };
    if (needed && isSaved) return { line: `Enter it again: you changed the ${ed.labelOf(d, f.bound_to)}`, tone: 'warn' as const };
    if (isSaved) return { line: 'Saved', tone: null };
    return { line: f.required ? 'Not set' : 'Optional', tone: f.required ? ('warn' as const) : null };
  }
  /** A connection's fields typed in: its address, user and secrets. */
  const plainOf = (d: Draft) => (ed.kindOf(d)?.fields ?? []).filter((f) => f.kind === 'text' || f.kind === 'url' || f.kind === 'secret');
  const choiceLabel = (d: Draft, f: Field) => {
    const v = str(d.values[f.key]);
    return ed.choicesFor(d, f).find((c) => c.value === v)?.label ?? (v || 'Choose…');
  };
</script>

{#snippet fieldRow(d: Draft, f: Field)}
  {#if f.kind === 'secret'}
    {@const sl = secretLine(d, f)}
    <Item
      name={f.label}
      line={sl.line}
      tone={sl.tone}
      more={f.help}
      onclick={() => openConn(d, plainOf(d))}
    />
  {:else if f.kind === 'choice' && ed.choicesFor(d, f).length}
    <Item
      name={f.label}
      value={choiceLabel(d, f)}
      more={f.help}
      onclick={() => (choosing = { title: f.label, options: ed.choicesFor(d, f), value: str(d.values[f.key]), save: (v) => (d.values[f.key] = v) })}
    />
  {:else}
    {@const v = str(d.values[f.key])}
    <Item
      name={f.label}
      line={v || (f.kind === 'choice' ? 'Check the connection first' : f.required ? 'Not set' : 'Optional')}
      tone={!v && f.required ? 'warn' : null}
      wrap={!!v}
      more={f.help}
      onclick={() => openConn(d, plainOf(d))}
    />
  {/if}
{/snippet}

{#if draft}
  {@const d = draft}
  {@const k = ed.kindOf(d)}
  {@const st = ed.statusLine(d.view)}
  {@const fields = k?.fields ?? []}
  {@const plain = fields.filter((f) => f.kind === 'text' || f.kind === 'url' || f.kind === 'secret')}
  {@const choices = fields.filter((f) => f.kind === 'choice')}
  <Group>
    <Item name="Use this server" toggle={{ checked: d.enabled, onchange: (on) => (d.enabled = on) }} />
  </Group>
  <Group title="Connection">
    {#each plain as f (f.key)}{@render fieldRow(d, f)}{/each}
    <Item
      lead={st ? (st.ok ? 'on' : 'bad') : 'off'}
      name={st ? (st.ok ? 'Connected' : 'Not connected') : 'Not checked yet'}
      line={st ? st.text.replace(/^Connected to /, '') : null}
      tone={st && !st.ok ? 'bad' : null}
      wrap
    >
      <button disabled={d.busy} aria-busy={d.busy} onclick={() => ed.check(d)}>Check</button>
    </Item>
  </Group>
  {#if choices.length}
    <Group>
      {#each choices as f (f.key)}{@render fieldRow(d, f)}{/each}
    </Group>
  {/if}
  {#each fields.filter((f) => f.kind === 'multi_choice') as f (f.key)}
    {@const chosen = Array.isArray(d.values[f.key]) ? (d.values[f.key] as string[]) : []}
    <Group title={f.label} more={f.help}>
      {#each ed.choicesFor(d, f) as c (c.value)}
        <Item
          name={c.label}
          toggle={{ checked: chosen.includes(c.value), onchange: (on) => (d.values[f.key] = on ? [...chosen, c.value] : chosen.filter((x) => x !== c.value)) }}
        />
      {:else}
        <Item name="Check the connection first" />
      {/each}
    </Group>
  {/each}
  <Group>
    <Item name={`Remove ${label(d)}`} kind="danger" onclick={() => (removing = 'server')} />
  </Group>
  {#if removing === 'server'}
    <ConfirmSheet
      title={`Remove ${label(d)}?`}
      label="Remove"
      onconfirm={() => {
        ed.drafts = ed.drafts.filter((x) => x !== d);
        backFromThing('connections');
      }}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if thing === HOME_ASSISTANT}
  <HomeAssistantPart page />
{:else if thing === MCP}
  <McpPart page />
{:else if thing === LIDARR}
  {#if s.lidarr}
    <Group>
      <Item name="Use Lidarr" toggle={{ checked: ed.lid.enabled, onchange: (on) => (ed.lid.enabled = on) }} />
    </Group>
  {/if}
  <Group title="Connection">
    <Item
      name="Server address"
      line={ed.lid.url || 'Not set'}
      wrap={!!ed.lid.url}
      onclick={() => (lidForm = { url: ed.lid.url, key: '' })}
    />
    <Item
      name="API key"
      line={ed.lidarrKeyNeeded ? 'Enter it again: you changed the server address' : ed.lid.key ? 'Changed' : s.lidarr?.key_set ? 'Saved' : 'Not set'}
      tone={ed.lidarrKeyNeeded ? 'warn' : null}
      more="In Lidarr under Settings, General."
      onclick={() => (lidForm = { url: ed.lid.url, key: '' })}
    />
    <Item lead={lidarrState.lead} name={ed.lid.view?.version ? 'Connected' : ed.lid.view ? 'Not connected' : 'Not checked yet'} line={ed.lid.view ? lidarrState.line : null} tone={lidarrState.lead === 'bad' ? 'bad' : null} wrap>
      <button disabled={ed.lid.busy || !ed.lid.url.trim()} aria-busy={ed.lid.busy} onclick={ed.checkLidarr}>Check</button>
    </Item>
  </Group>
  {#if s.lidarr && ed.lid.url}
    <!-- What Discover's Want adds an album with, as Seerr asks of each server (the owner, 2026-10-24). -->
    <Group title="Adding albums" more={WANT_MORE}>
      <Item name="Quality profile" value={named(lidOptions?.quality, ed.lid.quality)} onclick={() => chooseLidarr('quality')} />
      <Item name="Metadata profile" value={named(lidOptions?.metadata, ed.lid.metadata)} onclick={() => chooseLidarr('metadata')} />
      <Item name="Root folder" value={ed.lid.root ?? AS_ARTISTS} wrap onclick={() => chooseLidarr('root')} />
    </Group>
    <Group>
      <Item name="Remove Lidarr" kind="danger" onclick={() => (removing = 'lidarr')} />
    </Group>
  {/if}
  {#if removing === 'lidarr'}
    <ConfirmSheet
      title="Remove Lidarr?"
      label="Remove"
      onconfirm={() => {
        ed.lid.url = '';
        ed.lid.key = '';
        ed.lid.view = null;
        backFromThing('connections');
      }}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if thing === BANDCAMP}
  {#if bandcamp}
    {@const b = bandcamp}
    <Group>
      <Item name="Use Bandcamp" line={bandcampHeld(b, now()) ? bandcampShown?.line : null} toggle={{ checked: b.enabled, onchange: (on) => turn('bandcamp', on) }} />
    </Group>
  {/if}
  <Group title="Connection">
    <Item name="Pace" value={paceOf(BANDCAMP)} />
  </Group>
{:else if thing === MUSICBRAINZ}
  {#if mb}
    <Group>
      <Item name="Use MusicBrainz" line={mb.enabled ? null : 'Nothing is asked of it until it is on again'} toggle={{ checked: mb.enabled, onchange: (on) => turn('musicbrainz', on) }} />
    </Group>
    <Group title="Connection" more={MB_MORE}>
      <Item lead={!mb.enabled ? 'off' : (stateTone(mbWord) ?? (mb.last_ok ? 'on' : 'off'))} name={mb.last_ok ? `Reached ${when(mb.last_ok)}` : 'Not reached yet'} line={connectionLine(mb.enabled ? mbWord : null, mb.last_error ? `${when(mb.last_error.at)}: ${mb.last_error.message}` : null)} tone={mb.enabled ? stateTone(mbWord) : null} wrap />
      <Item name="Pace" value={paceOf(MUSICBRAINZ)} />
    </Group>
    {#if mb.passes.length}
      <Group title="In the background">
        <Item name="Pace" value={`One question every ${mb.pace_secs} s`} />
        {#each mb.passes as x (x.name)}
          <Item
            name={x.name}
            line={`${x.done.toLocaleString()} of ${x.total.toLocaleString()}${x.running ? '' : x.next_at ? ` · next ${when(x.next_at)}` : ''}`}
            progress={x.total ? x.done / x.total : null}
          />
        {/each}
      </Group>
    {/if}
  {/if}
{:else if thing === LASTFM}
  {#if fmKey?.saved || fmKey?.set}
    <Group>
      <Item name="Use Last.fm" line={fmOff ? 'Its key is kept, and not used until it is on again' : null} toggle={{ checked: !fmOff, onchange: (on) => turn('lastfm', on) }} />
    </Group>
  {/if}
  <Group title="Connection" more={LASTFM_MORE}>
    <Item name="API key" line={fmLine} onclick={typeFmKey} />
    <Item name="Pace" value={paceOf(LASTFM)} />
  </Group>
  {#if fmKey?.saved}
    <Group>
      <Item name="Remove Last.fm" kind="danger" onclick={() => (removing = 'lastfm')} />
    </Group>
  {/if}
  {#if removing === 'lastfm'}
    <ConfirmSheet
      title="Remove Last.fm?"
      label="Remove"
      onconfirm={() =>
        setLastfmServerKey('').then(
          () => (loadFmKey(), backFromThing('connections')),
          (e) => toast.fail(e, "Last.fm wasn't removed"),
        )}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if thing === DISCOGS}
  {#if discogs?.set || discogsOff}
    <Group>
      <Item name="Use Discogs" line={discogsOff ? 'Its keys are kept, and nothing is asked of it until it is on again' : null} toggle={{ checked: !discogsOff, onchange: (on) => turn('discogs', on) }} />
    </Group>
  {/if}
  <Group title="Connection" more={DISCOGS_MORE}>
    <Item name="App key and secret" line={discogsLine} onclick={() => (discogsForm = { key: '', secret: '', busy: false, error: null })} />
    <Item name="Pace" value={paceOf(DISCOGS)} />
  </Group>
  {#if discogs?.set || discogsOff}
    <Group>
      <Item name="Remove Discogs" kind="danger" onclick={() => (removing = 'discogs')} />
    </Group>
  {/if}
  {#if removing === 'discogs'}
    <ConfirmSheet
      title="Remove Discogs?"
      label="Remove"
      onconfirm={() =>
        setDiscogs('', '').then(
          (d) => ((discogs = d), backFromThing('connections')),
          (e) => toast.fail(e, "Discogs wasn't removed"),
        )}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if thing === SLSKD}
  {#if slskdHas}
    <Group>
      <Item name="Use Soulseek" line={slskdOff ? 'Its key is kept, and nothing is asked of it until it is on again' : null} toggle={{ checked: !slskdOff, onchange: (on) => turn('slskd', on) }} />
    </Group>
  {/if}
  <Group title="Connection" more={SLSKD_MORE}>
    <Item name="slskd's address" line={slskd?.url || 'Not set'} wrap={!!slskd?.url} onclick={openSlskdForm} />
    <Item name="API key" line={slskd?.set ? 'Set' : 'Not set'} onclick={openSlskdForm} />
    <Item name="Folder" line={slskd?.folder || SLSKD_FOLDER} wrap more="Its completed downloads as Cratarr sees them." onclick={openSlskdForm} />
    {#if slskd?.url && !slskdOff}
      <Item lead={slskdState.lead} name={slskd.version ? 'Connected' : 'Not connected'} line={slskd.version ? `slskd ${slskd.version}` : (slskd.error ?? null)} tone={slskd.error ? 'bad' : null} wrap />
    {/if}
  </Group>
  {#if slskdHas}
    <Group>
      <Item name="Remove Soulseek" kind="danger" onclick={() => (removing = 'slskd')} />
    </Group>
  {/if}
  {#if removing === 'slskd'}
    <ConfirmSheet
      title="Remove Soulseek?"
      label="Remove"
      onconfirm={() =>
        setSlskd({ url: '', key: '', folder: slskd?.folder || SLSKD_FOLDER }).then(
          (d) => ((slskd = d), backFromThing('connections')),
          (e) => toast.fail(e, "Soulseek wasn't removed"),
        )}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if thing === ACOUSTID}
  {#if acoustid?.set && sourceOf(ACOUSTID)}
    {@const on = sourceOf(ACOUSTID)?.on !== false}
    <Group>
      <Item name="Use AcoustID" line={on ? null : 'Its key is kept, and nothing is asked of it until it is on again'} toggle={{ checked: on, onchange: (v) => switchSource(ACOUSTID, v) }} />
    </Group>
  {/if}
  <Group title="Connection" more={ACOUSTID_MORE}>
    <Item name="API key" line={acoustidLine} onclick={() => (acoustidForm = { key: '', busy: false, error: null })} />
    <Item name="Pace" value={paceOf(ACOUSTID)} />
  </Group>
  {#if acoustid?.set}
    <Group>
      <Item name="Remove AcoustID" kind="danger" onclick={() => (removing = 'acoustid')} />
    </Group>
  {/if}
  {#if removing === 'acoustid'}
    <ConfirmSheet
      title="Remove AcoustID?"
      label="Remove"
      onconfirm={() =>
        setAcoustid('').then(
          (d) => ((acoustid = d), backFromThing('connections')),
          (e) => toast.fail(e, "AcoustID wasn't removed"),
        )}
      onclose={() => (removing = null)}
    />
  {/if}
{:else if plainSourceOf(thing)}
  {@const x = plainSourceOf(thing)!}
  {@const w = x.on === false ? null : stateWord(conn, x.name)}
  {#if x.on !== null}
    <Group>
      <Item name={`Use ${x.label}`} line={x.on ? null : 'Nothing is asked of it until it is on again'} toggle={{ checked: x.on, onchange: (v) => switchSource(x.name, v) }} />
    </Group>
  {/if}
  <Group title="Connection" more={SOURCE_MORE[x.name]}>
    <Item lead={x.on === false ? 'off' : (stateTone(w) ?? 'on')} name={reachedLine(x.name)} line={x.on === false ? 'Off' : connectionLine(w, null)} />
    <Item name="Pace" value={paceOf(x.name)} />
  </Group>
{:else}
  <Group title="Media servers" more="Shared by everyone who uses Cratarr, not this device's own.">
    {#if s.origin === 'env'}<Item name="From the container's settings" line="Until you save here" />{/if}
    <!-- Those switched off last (the owner, 2026-10-24), each side in its own order. -->
    {#each [...ed.drafts.filter((d) => d.enabled), ...ed.drafts.filter((d) => !d.enabled)] as d (d)}
      {@const st = stateOf(d)}
      <Item lead={st.lead} name={label(d)} line={st.line} tone={st.lead === 'bad' ? 'bad' : null} onclick={() => openThing('connections', d.id)} />
    {:else}
      <Item name="No server yet" />
    {/each}
    {#if s.kinds.length === 1}
      <Item name={`Add ${s.kinds[0].label} server`} kind="add" onclick={() => add(s.kinds[0].id)} />
    {:else if s.kinds.length > 1}
      <Item name="Add server" kind="add" onclick={() => (addingKind = true)} />
    {/if}
  </Group>
  {#if ed.showLidarr || slskdKnown}
    <!-- The fetchers, siblings (decision 0099's amendment; the owner, 2026-11-03): Lidarr, and Soulseek through slskd,
         either or both; an approved request goes to each. -->
    <Group title="Fetchers" more={FETCHERS_MORE}>
      {#if ed.showLidarr}
        {#if s.lidarr || ed.lid.url}
          <Item lead={lidarrState.lead} name="Lidarr" line={lidarrState.line} tone={lidarrState.lead === 'bad' ? 'bad' : null} onclick={() => openThing('connections', LIDARR)} />
        {:else}
          <Item name="Add Lidarr" kind="add" onclick={() => openThing('connections', LIDARR)} />
        {/if}
      {/if}
      {#if slskdKnown}
        {#if slskdHas}
          {@const w = slskdOff ? null : stateWord(conn, 'slskd')}
          <Item lead={stateTone(w) ?? slskdState.lead} name="Soulseek" line={connectionLine(w, slskdState.line)} tone={stateTone(w) ?? (slskdState.lead === 'bad' ? 'bad' : null)} onclick={() => openThing('connections', SLSKD)} />
        {:else}
          <Item name="Add Soulseek" kind="add" onclick={() => openThing('connections', SLSKD)} />
        {/if}
      {/if}
    </Group>
  {/if}
  <!-- Last.fm for Discover's artists, Discogs for covers, photos and genres: both bring what is known about music. -->
  <Group title="Discovery and metadata">
    {#each metaRows as r (r.id)}
      {#if r.id === MUSICBRAINZ && mb}
        <Item lead={!mb.enabled ? 'off' : (stateTone(mbWord) ?? 'on')} name="MusicBrainz" line={mbLine} tone={mb.enabled ? stateTone(mbWord) : null} onclick={() => openThing('connections', MUSICBRAINZ)} />
      {:else if r.id === LASTFM}
        {#if fmKey?.saved || fmKey?.set}
          {@const w = fmOff ? null : stateWord(conn, 'lastfm')}
          <Item lead={fmOff ? 'off' : (stateTone(w) ?? 'on')} name="Last.fm" line={connectionLine(w, fmLine)} tone={stateTone(w)} onclick={() => openThing('connections', LASTFM)} />
        {:else}
          <Item name="Add Last.fm" kind="add" onclick={() => openThing('connections', LASTFM)} />
        {/if}
      {:else if r.id === DISCOGS}
        {#if discogs?.set || discogsOff}
          {@const w = discogsOff ? null : stateWord(conn, 'discogs')}
          <Item lead={discogsOff ? 'off' : (stateTone(w) ?? 'on')} name="Discogs" line={connectionLine(w, discogsLine)} tone={stateTone(w)} onclick={() => openThing('connections', DISCOGS)} />
        {:else}
          <Item name="Add Discogs" kind="add" onclick={() => openThing('connections', DISCOGS)} />
        {/if}
      {:else if r.id === ACOUSTID}
        {#if acoustid?.set}
          {@const off = sourceOf(ACOUSTID)?.on === false}
          {@const w = off ? null : stateWord(conn, 'acoustid')}
          <Item lead={off ? 'off' : (stateTone(w) ?? 'on')} name="AcoustID" line={off ? 'Off' : connectionLine(w, acoustidLine)} tone={stateTone(w)} onclick={() => openThing('connections', ACOUSTID)} />
        {:else}
          <Item name="Add AcoustID" kind="add" onclick={() => openThing('connections', ACOUSTID)} />
        {/if}
      {:else if r.id === BANDCAMP && bandcampShown}
        {@const w = bandcampShown.lead === 'off' ? null : stateWord(conn, 'bandcamp')}
        <Item lead={stateTone(w) ?? bandcampShown.lead} name="Bandcamp" line={connectionLine(w, bandcampShown.line)} tone={stateTone(w)} onclick={() => openThing('connections', BANDCAMP)} />
      {:else if plainSourceOf(r.id)}
        {@const x = plainSourceOf(r.id)!}
        {@const w = x.on === false ? null : stateWord(conn, x.name)}
        <Item lead={x.on === false ? 'off' : (stateTone(w) ?? 'on')} name={x.label} line={x.on === false ? 'Off' : connectionLine(w, reachedLine(x.name))} tone={stateTone(w)} onclick={() => openThing('connections', x.name)} />
      {/if}
    {/each}
    {#if background}
      {@const g = background}
      <Item name="Pause background reading" toggle={{ checked: backgroundPaused(g), onchange: pause }} />
    {/if}
  </Group>
  <HomeAssistantPart />
  <McpPart />
  {#if addingKind}
    <ChoiceSheet title="Add server" options={s.kinds.map((k) => ({ value: k.id, label: k.label }))} value={''} onchange={add} onclose={() => (addingKind = false)} />
  {/if}
{/if}

{#if discogsForm}
  {@const f = discogsForm}
  <FormSheet title="Discogs" submitLabel="Save" canSubmit={!!f.key.trim() && !!f.secret.trim()} busy={f.busy} error={f.error} onsubmit={() => saveDiscogs(f)} onclose={() => (discogsForm = null)}>
    <!-- svelte-ignore a11y_autofocus -->
    <label>Consumer key<input bind:value={f.key} autocomplete="off" spellcheck="false" autofocus /></label>
    <label>Consumer secret<input type="password" bind:value={f.secret} autocomplete="off" /></label>
  </FormSheet>
{/if}
{#if slskdForm}
  {@const f = slskdForm}
  <!-- The key typed again only to change it: blank keeps the one kept. -->
  <FormSheet title="Soulseek" submitLabel="Save" canSubmit={!!f.url.trim() && (!!f.key.trim() || !!slskd?.set)} busy={f.busy} error={f.error} onsubmit={() => saveSlskd(f)} onclose={() => (slskdForm = null)}>
    <!-- svelte-ignore a11y_autofocus -->
    <label>slskd's address<input type="url" bind:value={f.url} placeholder="http://slskd:5030" autocomplete="off" spellcheck="false" autofocus /></label>
    <label>API key<input type="password" bind:value={f.key} placeholder={slskd?.set ? 'Kept' : ''} autocomplete="off" /></label>
    <label>Folder<input bind:value={f.folder} placeholder={SLSKD_FOLDER} autocomplete="off" spellcheck="false" /></label>
  </FormSheet>
{/if}
{#if acoustidForm}
  {@const f = acoustidForm}
  <FormSheet title="AcoustID" submitLabel="Save" canSubmit={!!f.key.trim()} busy={f.busy} error={f.error} onsubmit={() => saveAcoustid(f)} onclose={() => (acoustidForm = null)}>
    <!-- svelte-ignore a11y_autofocus -->
    <label>API key<input type="password" bind:value={f.key} autocomplete="off" autofocus /></label>
  </FormSheet>
{/if}
{#if connForm}
  {@const c = connForm}
  <FormSheet title={label(c.d)} submitLabel="Save" canSubmit={connReady(c)} onsubmit={() => saveConn(c)} onclose={() => (connForm = null)}>
    {#each c.fields as f, i (f.key)}
      {#if f.kind === 'secret'}
        <!-- svelte-ignore a11y_autofocus -->
        <label>{f.label}<input type="password" bind:value={c.secrets[f.key]} placeholder={ed.saved(c.d)?.secrets_set.includes(f.key) && !secretWanted(c, f) ? 'Kept' : ''} autocomplete="off" autofocus={i === 0} /></label>
      {:else}
        <!-- svelte-ignore a11y_autofocus -->
        <label>{f.label}<input type={f.kind === 'url' ? 'url' : 'text'} bind:value={c.values[f.key]} autocomplete="off" spellcheck="false" autofocus={i === 0} /></label>
      {/if}
    {/each}
  </FormSheet>
{/if}
{#if lidForm}
  {@const f = lidForm}
  <FormSheet
    title="Lidarr"
    submitLabel="Save"
    canSubmit={!!f.url.trim() && (!!f.key.trim() || !lidKeyWanted(f.url))}
    onsubmit={() => ((ed.lid.url = f.url.trim()), (ed.lid.key = f.key.trim()), (lidForm = null))}
    onclose={() => (lidForm = null)}
  >
    <!-- svelte-ignore a11y_autofocus -->
    <label>Server address<input type="url" bind:value={f.url} placeholder="http://lidarr:8686" autocomplete="off" spellcheck="false" autofocus /></label>
    <label>API key<input type="password" bind:value={f.key} placeholder={lidKeyWanted(f.url) ? '' : 'Kept'} autocomplete="off" /></label>
  </FormSheet>
{/if}
{#if typing}
  {@const t = typing}
  <ValueSheet title={t.title} type={t.type} value={t.value} placeholder={t.placeholder ?? ''} help={t.help ?? null} onsave={(v) => t.save(v)} onclose={() => (typing = null)} />
{/if}
{#if choosing}
  {@const c = choosing}
  <ChoiceSheet title={c.title} options={c.options} value={c.value} onchange={(v) => c.save(v)} onclose={() => (choosing = null)} />
{/if}
