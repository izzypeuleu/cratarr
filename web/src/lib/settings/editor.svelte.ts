// The settings as the Settings panel edits them (decided 2026-10-16: one small file per part, lib/settings/*Part): one
// editor for every part, so what is changed in one part shows the Save bar in all of them and nothing is lost going
// from one part to another. What it saves goes through the Save bar; Authentication's accounts and Import act at once.
import {
  ApiError,
  changeSubsonicPassword,
  checkNaming,
  createSubsonicAccount,
  getImport,
  getImportSources,
  getSettings,
  getSubsonicAccounts,
  previewLidarr,
  previewSource,
  saveSettings,
  startImport,
  type CatalogueStatus,
  type Choice,
  type Field,
  type ImportJob,
  type ImportSource,
  type ImportWhat,
  type KindView,
  type LibrarySetting,
  type LibraryUse,
  type LidarrView,
  type NamingView,
  type Quality,
  type SettingsView,
  type SourceConfig,
  type SourceView,
  type TagAlias,
  type TagEncoding,
  type TagRules,
} from '../api';
import { settingsRead, settingsSaved } from '../settingsSections.svelte';
import { toast } from '../toast.svelte';
import { encodingOf, textOf } from './tagRules';
import { libraryOf, openedWith } from './libraryIds';
import { errorWords } from '../said';

/** A server (a source, in the code) as the page edits it. Secrets typed here are kept apart: the server never sends saved ones. */
export type Draft = SourceConfig & { secrets: Record<string, string>; view: SourceView | null; busy: boolean };
type ImportChoice = { user: string; account: string; what: ImportWhat };

const clone = <T>(x: T): T => JSON.parse(JSON.stringify(x));
/** Aliases as typed, a line each: "Hip-Hop → Hip Hop", "Electronica, Electronic Music → Electronic" (-> or = will do). */
const fromAliases = (text: string): TagAlias[] =>
  text
    .split('\n')
    .map((l) => l.split(/\s*(?:→|->|=>|=)\s*/))
    .filter((p) => p.length === 2 && !!p[0].trim() && !!p[1].trim())
    .map(([from, to]) => ({ from: from.split(',').map((f) => f.trim()).filter(Boolean), to: to.trim() }));
const toAliases = (list: TagAlias[] | undefined) => (list ?? []).map((a) => `${a.from.join(', ')} → ${a.to}`).join('\n');
export const str = (v: unknown) => (typeof v === 'string' ? v : '');
export const count = (n: number) => n.toLocaleString();
export const downloadedSize = (bytes: number) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`);
export const since = (epoch: number) => new Date(epoch * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export const USES: { id: Exclude<LibraryUse, 'own'>; label: string }[] = [
  { id: 'main', label: 'Main library' },
  { id: 'incoming', label: 'Incoming' },
  { id: 'unused', label: 'Not used' },
];
// A library's quality limit, highest first (the owner, 2026-11-02: four steps in place of CD format or as it is).
export const QUALITIES: { id: Quality; label: string }[] = [
  { id: 'none', label: 'No limit' },
  { id: 'hr96', label: 'Up to 24-bit/96 kHz' },
  { id: 'hr48', label: 'Up to 24-bit/48 kHz' },
  { id: 'cd', label: 'CD quality' },
];
export const IMPORT_WHAT: { key: keyof ImportWhat; label: string }[] = [
  { key: 'plays', label: 'Plays' },
  { key: 'favorites', label: 'Favourites' },
  { key: 'ratings', label: 'Ratings' },
  { key: 'added', label: 'Added dates' },
];
const STEPS = { tracks: 'Tracks', groups: 'Favourite albums and artists', added: 'Added dates' };

class SettingsEditor {
  s = $state<SettingsView | null>(null);
  drafts = $state<Draft[]>([]);
  loadError = $state<string | null>(null);
  saving = $state(false);
  removing = $state<string | null>(null);
  addKind = $state('');

  // Saved with the servers: how tags are split for new libraries and own music (each library has its own, in its
  // settings: OQ-GEN-22), and the names given otherwise. Edited as text (so Enter and spaces can be typed) and parsed when
  // compared or saved.
  ruleText = $state({ artistSeps: '', genreSeps: '', artistKeep: '', genreKeep: '', genreAliases: '', artistAliases: '' });
  cat = $state<CatalogueStatus | null>(null);
  trashDays = $state(14);

  // Music's naming template (decision 0013): the saved one, else the one the library follows, measured as it is typed.
  naming = $state('');
  namingInUse = $state('');
  namingCheck = $state<NamingView | null>(null);
  namingError = $state<string | null>(null);
  #namingTimer: ReturnType<typeof setTimeout> | undefined;

  // Subsonic apps' accounts (decision 0030): acted on at once, not through the Save bar. `known`: asked once (the
  // accounts null after it: they could not be read), so Import says nothing until then (the owner, 2026-10-24).
  sub = $state({ accounts: null as string[] | null, known: false, user: '', current: '', password: '', busy: false });

  // Importing plays and favourites from a server into an account: the choices per server, and the import running now
  // or the last one (one at a time), followed while it runs. `known`: the servers asked once (until then no "No server").
  imp = $state({ sources: [] as ImportSource[], accounts: [] as string[], choice: {} as Record<string, ImportChoice>, job: null as ImportJob | null, known: false });
  importing = $derived(!!this.imp.job && this.imp.job.finished === null);

  // Lidarr as the page edits it; the saved key is never sent here.
  lid = $state({
    url: '',
    key: '',
    enabled: true,
    // What Discover's Want adds an album with (null: as the artists Lidarr has).
    quality: null as number | null,
    metadata: null as number | null,
    root: null as string | null,
    view: null as LidarrView | null,
    busy: false,
    removing: false,
  });

  rules = $derived<TagRules>({
    ...encodingOf(this.ruleText),
    genre_aliases: fromAliases(this.ruleText.genreAliases),
    artist_aliases: fromAliases(this.ruleText.artistAliases),
  });
  lidarrChanged = $derived(
    !!this.s &&
      (this.lid.url.trim().replace(/\/+$/, '') !== (this.s.lidarr?.url ?? '') ||
        this.lid.key.trim() !== '' ||
        (!!this.s.lidarr &&
          (this.lid.enabled !== this.s.lidarr.enabled ||
            this.lid.quality !== this.s.lidarr.quality_profile ||
            this.lid.metadata !== this.s.lidarr.metadata_profile ||
            this.lid.root !== this.s.lidarr.root_folder))),
  );
  /** The saved key is only reused for the same address. */
  lidarrKeyNeeded = $derived(!!this.s?.lidarr?.key_set && this.lid.url.trim().replace(/\/+$/, '') !== this.s.lidarr.url && this.lid.url.trim() !== '');
  /** Lidarr only matters to Incoming. */
  showLidarr = $derived(!!this.s?.lidarr || this.drafts.some((d) => d.enabled && d.libraries.some((l) => l.kind === 'incoming')));
  /** The colours to choose from (none from a server before it sent them: only the system's picker then). */
  palette = $derived(this.s?.palette ?? []);

  dirty = $derived(
    !!this.s &&
      (this.drafts.some((d) => Object.values(d.secrets).some((v) => v.trim())) ||
        this.lidarrChanged ||
        JSON.stringify(this.rules) !== JSON.stringify(this.s.tag_rules) ||
        this.trashDays !== this.s.trash_days ||
        (!!this.namingInUse && this.naming.trim() !== this.namingInUse) ||
        JSON.stringify(this.drafts.map((d) => this.payload(d))) !==
          JSON.stringify(this.s.sources.map((v) => this.payload({ ...v, libraries: openedWith(v.libraries), secrets: {}, view: v, busy: false })))),
  );

  /** Whether what is changed can be saved: every server with its required fields and the secrets they need, Lidarr's
   *  key where its address changed. A server just added waits for its connection sheet (lib/settings/ConnectionsPart). */
  complete = $derived(
    this.drafts.every((d) =>
      (this.kindOf(d)?.fields ?? []).every((f) =>
        f.kind === 'secret' ? !this.secretNeeded(d, f) || !!d.secrets[f.key]?.trim() : f.kind === 'multi_choice' || !f.required || !!str(d.values[f.key]).trim(),
      ),
    ) &&
      (!this.lidarrKeyNeeded || !!this.lid.key.trim()),
  );

  /** Reads everything: the last answer at once (the cards' read), then the server's latest, unless something was
   *  edited meanwhile; the accounts and the imports. */
  load = () => {
    if (settingsRead.s && !this.s) this.fill(settingsRead.s);
    getSettings()
      .then((v) => {
        this.loadError = null;
        settingsRead.s = v;
        if (!this.s || !this.dirty) this.fill(v);
      })
      .catch((e) => (this.loadError = errorWords(e, "The settings couldn't be read.")));
    getSubsonicAccounts()
      .then((a) => (this.sub.accounts = a.accounts))
      .catch(() => (this.sub.accounts = null))
      .finally(() => (this.sub.known = true));
    this.loadImports();
  };

  fill = (next: SettingsView) => {
    this.s = next;
    this.ruleText = {
      ...textOf(next.tag_rules),
      genreAliases: toAliases(next.tag_rules.genre_aliases),
      artistAliases: toAliases(next.tag_rules.artist_aliases),
    };
    this.cat = next.catalogue;
    this.lid = {
      url: next.lidarr?.url ?? '',
      key: '',
      enabled: next.lidarr?.enabled ?? true,
      quality: next.lidarr?.quality_profile ?? null,
      metadata: next.lidarr?.metadata_profile ?? null,
      root: next.lidarr?.root_folder ?? null,
      view: next.lidarr,
      busy: false,
      removing: false,
    };
    this.trashDays = next.trash_days;
    if (next.music_folder) this.loadNaming();
    this.drafts = next.sources.map((v) => ({
      id: v.id,
      kind: v.kind,
      enabled: v.enabled,
      libraries: openedWith(clone(v.libraries)),
      values: clone(v.values),
      secrets: {},
      view: v,
      busy: false,
    }));
    this.addKind = next.kinds[0]?.id ?? '';
  };

  loadNaming = async () => {
    try {
      const v = await checkNaming();
      this.namingInUse = v.template;
      this.naming = v.template;
      this.namingCheck = v;
      this.namingError = null;
    } catch {
      /* no Music yet: the field stays hidden */
    }
  };

  typedNaming = () => {
    clearTimeout(this.#namingTimer);
    this.#namingTimer = setTimeout(async () => {
      const typed = this.naming;
      try {
        const v = await checkNaming(typed);
        if (typed !== this.naming) return;
        this.namingCheck = v;
        this.namingError = null;
      } catch (e) {
        if (typed !== this.naming) return;
        this.namingCheck = null;
        this.namingError = errorWords(e, "The naming couldn't be checked.");
      }
    }, 300);
  };

  createAccount = async () => {
    this.sub.busy = true;
    try {
      this.sub.accounts = (await createSubsonicAccount(this.sub.user.trim(), this.sub.password)).accounts;
      this.sub.password = '';
      this.loadImports();
    } catch (e) {
      toast.fail(e, 'Could not create the account');
    } finally {
      this.sub.busy = false;
    }
  };

  changePassword = async () => {
    if (!this.sub.accounts?.length) return;
    this.sub.busy = true;
    try {
      await changeSubsonicPassword(this.sub.accounts[0], this.sub.current, this.sub.password);
      this.sub.current = '';
      this.sub.password = '';
    } catch (e) {
      toast.fail(e, 'Could not change the password');
    } finally {
      this.sub.busy = false;
    }
  };

  loadImports = async () => {
    try {
      const [srcs, last] = await Promise.all([getImportSources(), getImport()]);
      this.imp.accounts = srcs.accounts;
      for (const src of srcs.sources) {
        // Kept while the page is open, unless it had no account to go into yet.
        if (this.imp.choice[src.id]?.account) continue;
        // Its choices made last time; none where its accounts could not be read.
        const last = 'error' in src ? null : src;
        this.imp.choice[src.id] = {
          user: last?.user ?? src.users[0]?.id ?? '',
          account: last?.account ?? srcs.accounts[0] ?? '',
          what: { plays: true, favorites: true, ratings: true, added: true, ...last?.what },
        };
      }
      this.imp.sources = srcs.sources;
      this.imp.job = last.job;
    } catch {
      /* no servers to import from: the part says so */
    }
    this.imp.known = true;
  };

  runImport = async (source: string, preview: boolean, password?: string) => {
    const c = this.imp.choice[source];
    try {
      this.imp.job = (await startImport({ source, user: c.user, account: c.account, what: { ...c.what }, preview, password })).job;
    } catch (e) {
      toast.fail(e, 'Could not start the import');
    }
  };

  /** While an import runs, its progress (Import's effect calls it). */
  followImport = async () => {
    try {
      this.imp.job = (await getImport()).job;
    } catch {
      /* the last known progress stays */
    }
  };

  importLine = (j: ImportJob) => {
    const c = j.counts;
    const parts = [
      c.plays && `${count(c.plays)} plays on ${count(c.songs)} ${c.songs === 1 ? 'song' : 'songs'}`,
      c.starred && `${count(c.starred)} ${c.starred === 1 ? 'favourite' : 'favourites'}`,
      c.unstarred && `${count(c.unstarred)} no longer ${c.unstarred === 1 ? 'a favourite' : 'favourites'}`,
      c.rated && `${count(c.rated)} ${c.rated === 1 ? 'rating' : 'ratings'}`,
      c.added && `${count(c.added)} added ${c.added === 1 ? 'date' : 'dates'}`,
      c.skipped && `${count(c.skipped)} not in the library`,
    ].filter(Boolean);
    const line = parts.length ? parts.join(' · ') : 'Nothing new';
    return j.preview ? `Preview: ${line}` : line;
  };

  stepLine = (j: ImportJob) => {
    const st = j.step;
    if (!st) return { label: 'Starting', value: 0 };
    const of = st.total ? ` · ${count(st.read)} of ${count(st.total)}` : st.read ? ` · ${count(st.read)}` : '';
    return { label: `${STEPS[st.name]}${of}`, value: st.total ? st.read / st.total : 0 };
  };

  kindOf = (d: { kind: string }): KindView | undefined => this.s?.kinds.find((k) => k.id === d.kind);
  saved = (d: Draft) => this.s?.sources.find((v) => v.id === d.id && v.kind === d.kind);

  /** What is sent: blank secrets are left out, so the saved ones are kept (where the server allows). The libraries in
   *  the order Libraries lists them (the owner, 2026-11-04: lean on that order), so the first main library there takes
   *  every fallback. */
  payload = (d: Draft): SourceConfig => {
    const values = { ...d.values };
    for (const [k, v] of Object.entries(d.secrets)) if (v.trim()) values[k] = v.trim();
    const order = this.libraryOrder(d);
    const at = (id: string) => (order.indexOf(id) < 0 ? order.length : order.indexOf(id));
    const libraries = clone(d.libraries).sort((x, y) => at(x.id) - at(y.id));
    return { id: d.id, kind: d.kind, enabled: d.enabled, libraries, values };
  };

  /** A server's libraries in the order Libraries lists them: Cratarr's own folders as chosen (decision 0044), each by its
   *  library's id (CU18, lib/settings/libraryIds), another server's as it has them. */
  libraryOrder = (d: Draft): string[] =>
    d.kind === 'cratarr' && Array.isArray(d.values.folders)
      ? (d.values.folders as string[]).map((p) => libraryOf(d.view?.server_libraries ?? [], p))
      : (d.view?.server_libraries.map((l) => l.id) ?? []);

  // A server's library is never one's own music (that is an account's); none is offered as such.
  useOf = (d: Draft, id: string): Exclude<LibraryUse, 'own'> => {
    const kind = d.libraries.find((l) => l.id === id)?.kind;
    return kind === undefined || kind === 'own' ? 'unused' : kind;
  };

  /** A library's settings while it is not used, for this visit: switched on again, it has them back. */
  private setAside = new Map<string, LibrarySetting>();
  setUse = (d: Draft, id: string, use: Exclude<LibraryUse, 'own'>) => {
    const was = d.libraries.find((l) => l.id === id);
    if (use === 'unused') {
      if (was) this.setAside.set(`${d.id}/${id}`, was);
      d.libraries = d.libraries.filter((l) => l.id !== id);
    } else if (was) was.kind = use;
    else d.libraries.push({ ...this.setAside.get(`${d.id}/${id}`), id, kind: use });
    // A fetcher and Add to's default are an Incoming library's, and Add to's default is a main library.
    const mains = d.libraries.filter((l) => l.kind === 'main').map((l) => l.id);
    for (const l of d.libraries) {
      if (l.kind === 'main') l.fetcher = l.keep_to = null;
      else if (l.keep_to && !mains.includes(l.keep_to)) l.keep_to = null;
    }
  };

  // A used library's own settings (decision 0034): its quality limit (the owner, 2026-11-02: only lossless files above
  // it convert, to FLAC, on a move or Keep into it; not Sync or Export), and for one other than the primary its dot's
  // colour. Shown as they apply (the server's), changed here with the rest and saved as they change.
  policyOf = (d: Draft, id: string) => ({
    quality: 'none' as Quality,
    colour: null as string | null,
    /** Cratarr's own library's name (the owner, 2026-11-02); none: its folder's. */
    name: null as string | null,
    /** An Incoming library's fetcher (decision 0099's amendment): whose records come into it; none: nobody's. */
    fetcher: null as NonNullable<LibrarySetting['fetcher']> | null,
    /** An Incoming library's Add to by default (0101 point 2): a main library; none: the first. */
    keep_to: null as string | null,
    /** How its files write several values in one tag (OQ-GEN-22); none until saved, the default's then. */
    tag_rules: null as TagEncoding | null,
    ...d.view?.policies?.[id],
    ...Object.fromEntries(Object.entries(d.libraries.find((l) => l.id === id) ?? {}).filter(([k, v]) => k !== 'id' && k !== 'kind' && v !== undefined)),
  });
  setPolicy = (d: Draft, id: string, change: { quality?: Quality; colour?: string; name?: string | null; fetcher?: NonNullable<LibrarySetting['fetcher']> | null; keep_to?: string | null; tag_rules?: TagEncoding }) => {
    const l = d.libraries.find((x) => x.id === id);
    if (l) Object.assign(l, change);
  };
  /** Cratarr's own library in another folder (CU18): its id and everything set on it kept, its folder `path` (CU17: a move). */
  setPath = (d: Draft, id: string, path: string) => {
    const l = d.libraries.find((x) => x.id === id);
    if (l) l.path = path;
  };

  checkLidarr = async () => {
    this.lid.busy = true;
    try {
      this.lid.view = await previewLidarr({ url: this.lid.url, api_key: this.lid.key });
      // The answer to a check is a toast, either way.
      if (this.lid.view?.error) toast.show({ text: `Lidarr: ${this.lid.view.error}`, tone: 'error' });
      else if (this.lid.view) toast.show({ text: `Connected to Lidarr${this.lid.view.version ? ` ${this.lid.view.version}` : ''}.` });
    } catch (e) {
      toast.fail(e, 'Could not check Lidarr');
    } finally {
      this.lid.busy = false;
    }
  };

  /** A secret must be typed again when the source is new, has none saved, or a field it is bound to changed. */
  secretNeeded = (d: Draft, f: Field) => {
    const before = this.saved(d);
    if (!before || !before.secrets_set.includes(f.key)) return f.required;
    return f.bound_to.some((b) => str(d.values[b]) !== str(before.values[b]));
  };

  /** The choices for a field, always including the current value so nothing is silently dropped. */
  choicesFor = (d: Draft, f: Field): Choice[] => {
    const list = d.view?.choices[f.key] ?? [];
    const cur = str(d.values[f.key]);
    return cur && !list.some((c) => c.value === cur) ? [{ value: cur, label: cur }, ...list] : list;
  };

  check = async (d: Draft) => {
    d.busy = true;
    try {
      d.view = await previewSource(this.payload(d));
      // The answer to a check is a toast, either way.
      const st = d.view.status;
      if (st.connected) {
        const name = [st.server_name ?? this.kindOf(d)?.label ?? d.kind, st.version].filter(Boolean).join(' ');
        toast.show({ text: `Connected to ${name}.` });
      } else {
        toast.show({ text: st.error ?? d.view.error ?? 'Not connected', tone: 'error' });
      }
    } catch (e) {
      toast.fail(e, 'Could not check the connection');
    } finally {
      d.busy = false;
    }
  };

  addServer = (kind: string) => {
    const k = this.s?.kinds.find((x) => x.id === kind);
    if (!k) return;
    let id = k.id;
    for (let n = 2; this.drafts.some((d) => d.id === id); n++) id = `${k.id}-${n}`;
    this.drafts.push({ id, kind: k.id, enabled: true, libraries: [], values: {}, secrets: {}, view: null, busy: false });
  };

  save = async () => {
    this.saving = true;
    try {
      const lidarr = this.lidarrChanged
        ? {
            url: this.lid.url.trim(),
            api_key: this.lid.key.trim(),
            enabled: this.lid.enabled,
            quality_profile: this.lid.quality,
            metadata_profile: this.lid.metadata,
            root_folder: this.lid.root,
          }
        : undefined;
      const namingChanged = !!this.namingInUse && this.naming.trim() !== this.namingInUse;
      this.fill(
        await saveSettings(
          this.drafts.map((d) => this.payload(d)),
          { tag_rules: this.rules, lidarr, trash_days: this.trashDays, naming: namingChanged ? this.naming.trim() : undefined },
        ),
      );
      settingsRead.s = this.s;
      settingsSaved.n++;
    } catch (e) {
      // Saved as it is changed (the owner, 2026-11-02: no Unsaved changes bar): refused, the server's settings stand
      // again, and why is said.
      toast.fail(e, 'Could not save');
      if (this.s) this.fill(this.s);
    } finally {
      this.saving = false;
    }
  };

  statusLine = (v: SourceView | null) => {
    if (!v) return null;
    const st = v.status;
    if (st.connected) return { ok: true, text: ['Connected to', st.server_name ?? v.label, st.version, st.detail].filter(Boolean).join(' ') };
    return { ok: false, text: st.error ?? v.error ?? 'Not connected' };
  };

  serverName = (id: string) => {
    // A Subsonic server imported from (decision 0067): its address, without the scheme.
    if (id.startsWith('subsonic:')) return id.slice('subsonic:'.length).replace(/^https?:\/\//, '');
    const v = this.s?.sources.find((x) => x.id === id);
    return v ? (this.s!.sources.length > 1 ? `${v.label} (${id})` : v.label) : id;
  };

  catalogueLine = (c: CatalogueStatus) => {
    const read = c.files - c.tags_pending;
    const parts = [`${count(c.files)} tracks`];
    if (c.tags_pending > 0) parts.push(`tags read for ${count(read)} (${Math.floor((100 * read) / Math.max(c.files, 1))}%)`);
    for (const [id, n] of Object.entries(c.linked)) parts.push(`${count(n)} known to ${this.serverName(id)}`);
    const problems = Object.values(c.issues).reduce((a, b) => a + (b ?? 0), 0);
    if (problems > 0) parts.push(`${count(problems)} with problems (see Repairs)`);
    const when = c.progress.last_pass ? new Date(c.progress.last_pass * 1000).toLocaleTimeString(undefined, { timeStyle: 'short' }) : null;
    return { parts, doing: c.progress.doing, when };
  };

  /** The labels of the given fields, for "you changed the server address". */
  labelOf = (d: Draft, keys: string[]) => keys.map((k) => this.kindOf(d)?.fields.find((f) => f.key === k)?.label.toLowerCase() ?? k).join(' and ');
}

/** The one editor: every part of the Settings panel edits it. */
export const ed = new SettingsEditor();
