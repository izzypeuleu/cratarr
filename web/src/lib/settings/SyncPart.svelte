<script lang="ts">
  // Sync (decision 0038): how this device keeps music: the storage budget, what it does on mobile data (CU13), only while
  // charging, and in which quality. This device's own; it acts at once. Only in the app. Its Reset: all four back to their
  // defaults (lib/settings/reset); what is kept stays. With more than one account's downloads here (decision 0101: one
  // budget for the device, a file two hold stored once), each account's share, and its Remove.
  import ChoiceRow from './ChoiceRow.svelte';
  import ConfirmSheet from './ConfirmSheet.svelte';
  import { appInfo, inApp, setDevice, toApp, type MobileData } from '../app.svelte';
  import { kept, sharesShow } from '../kept.svelte';
  import { downloadedSize } from './editor.svelte';
  import Group from './Group.svelte';
  import Item from './Item.svelte';
  import { offerReset, pref } from './reset.svelte';
  import ChoiceSheet from './ChoiceSheet.svelte';
  import { installed, keptBytes, offline } from '../offline.svelte';
  import { prefs } from '../prefs.svelte';

  const BUDGETS: { value: string; label: string }[] = [
    { value: '20', label: '20 GB' },
    { value: '50', label: '50 GB' },
    { value: '100', label: '100 GB' },
    { value: '0', label: 'No limit' },
  ];
  // Mobile data (CU13; Q4 (a)): one choice in place of the download switch. None: on mobile data Cratarr is out of reach, and
  // what plays and shows comes from this device.
  const MOBILE: { value: MobileData; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'notDownloads', label: 'Not downloads' },
    { value: 'none', label: 'None' },
  ];
  const QUALITY: { value: 'original' | 'smaller'; label: string }[] = [
    { value: 'original', label: 'Originals' },
    { value: 'smaller', label: 'Smaller copies' },
  ];

  // What Reset puts back (lib/settings/reset): the four choices, each its default once here; what is kept stays.
  offerReset('sync', () =>
    inApp
      ? [
          { name: 'Storage', now: () => appInfo.syncBudgetGb, def: 20, set: (v: number) => setDevice({ syncBudgetGb: v }), say: (v: number) => BUDGETS.find((b) => b.value === String(v))?.label ?? `${v} GB` },
          { name: 'Quality', now: () => appInfo.downloadQuality, def: 'smaller', set: (v: string) => setDevice({ downloadQuality: v }), say: (v: string) => (v === 'original' ? 'Original' : v) },
          { name: 'Mobile data', now: () => appInfo.mobileData, def: 'notDownloads', set: (v: MobileData) => setDevice({ mobileData: v }), say: (v: MobileData) => MOBILE.find((m) => m.value === v)?.label ?? v },
          { name: 'Only while charging', now: () => !!appInfo.syncOnlyCharging, def: false, set: (v: boolean) => setDevice({ syncOnlyCharging: v }) },
        ]
      : null,
  );
  let choosingStorage = $state(false);
  let removing = $state<string | null>(null);
  const accountName = (a: string) => a || 'This server';
</script>

{#if inApp}
  <Group>
    <!-- Four choices: the row says it, the choice sheet picks it (the owner, 2026-10-25). -->
    <Item
      name="Storage"
      line={kept.known ? `${downloadedSize(kept.used)} used` : null}
      more="When it runs out, what was kept longest ago shrinks first: its tracks furthest from its start go."
      value={BUDGETS.find((b) => b.value === String(appInfo.syncBudgetGb))?.label ?? null}
      onclick={() => (choosingStorage = true)}
    />
    <ChoiceRow
      name="Quality"
      more="Originals: the files as they are. Smaller copies: Cratarr makes 160 kbps Opus copies of lossless files; lossy files come as they are."
      options={QUALITY}
      value={appInfo.downloadQuality}
      onchange={(v) => setDevice({ downloadQuality: v })}
    />
    <ChoiceRow
      name="Mobile data"
      more="All: everything, downloads too. Not downloads: everything but downloads, which wait for Wi-Fi. None: on mobile data Cratarr is out of reach, and only what is on this device plays."
      options={MOBILE}
      value={appInfo.mobileData}
      onchange={(v) => setDevice({ mobileData: v })}
    />
    <Item name="Only while charging" toggle={{ checked: appInfo.syncOnlyCharging, onchange: (on) => setDevice({ syncOnlyCharging: on }) }} />
  </Group>
  {#if sharesShow()}
    <Group title="By account">
      {#each kept.accounts as a (a.account)}
        <Item name={accountName(a.account)} line={a.here ? 'Signed in here' : null} value={downloadedSize(a.bytes)}>
          <button onclick={() => (removing = a.account)}>Remove</button>
        </Item>
      {/each}
    </Group>
  {/if}
{/if}
{#if removing !== null}
  {@const a = removing}
  <ConfirmSheet title={`Remove ${accountName(a)}'s downloads?`} label="Remove" onconfirm={() => toApp({ type: 'account-downloads-remove', account: a })} onclose={() => (removing = null)} />
{/if}
{#if !inApp && installed}
  <!-- The installed page's own downloads (0.9.8, lib/offline): what it holds, and in which quality (the owner,
       2026-10-26: Opus in the options too). -->
  <Group>
    <Item name="Kept in this browser" value={`${Object.keys(offline.kept).length} tracks · ${downloadedSize(keptBytes())}`} />
    <ChoiceRow
      name="Quality"
      more="Smaller copies: Cratarr makes Opus copies of lossless files (AAC where this browser plays no Opus), about a fifth of the size; lossy files come as they are. Originals: the files as they are, where this browser plays them."
      options={QUALITY}
      value={prefs.offlineQuality}
      onchange={(v) => (prefs.offlineQuality = v)}
    />
  </Group>
{/if}
{#if choosingStorage}
  <ChoiceSheet title="Storage" options={BUDGETS} value={String(appInfo.syncBudgetGb)} onchange={(v) => setDevice({ syncBudgetGb: Number(v) })} onclose={() => (choosingStorage = false)} />
{/if}
