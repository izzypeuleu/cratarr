<script lang="ts">
  // This device (decision 0031): the app's own settings, this device's only; they act at once. How it keeps music
  // (quality, mobile data, the budget) is under Sync (decision 0038), how it reaches Cratarr under Network. In a
  // browser: its name as a Play On player (lib/playOnTarget), this browser's only.
  // Local music (decision 0052, local mode): Android's permission while it is not given, then the folders Android found
  // music in, each with its track count and a switch; local mode reads only those on, and with one on the switcher shows.
  // How it plays (the owner, 2026-10-24: a play affair, kept with the device): where its music plays (the device
  // sheet, lib/OutputSheet), and levelling (decision 0035: in the app its own player's, here this browser's). On a
  // phone's browser: Lossless, off by default (lossless tracks stream as Opus there, the owner 2026-10-24).
  // Servers (decision 0098): the Jellyfin and Subsonic servers signed in to, each a mode; `thing` a server's own page.
  import { allowBackground, appInfo, backgroundSettings, inApp, setDevice } from '../app.svelte';
  import { startStopNow } from '../device.svelte';
  import { isPhone } from '../localPlayer.svelte';
  import LevelItems from './LevelItems.svelte';
  import VisualsAutoGroup from './VisualsAutoGroup.svelte';
  import OutputSheet from '../OutputSheet.svelte';
  import { outputName } from '../playOn.svelte';
  import { allowDeviceMusic, askFolders, device, deviceMusicSettings, setFolder } from '../deviceMusic.svelte';
  import { askForPlace } from '../momentHere.svelte';
  import { indexWord } from '../deviceIndexRule';
  import { indexSync, tryIndexAgain } from '../deviceSync.svelte';
  import { plural } from '../insights.svelte';
  import { switchable } from '../deviceMusic.svelte';
  import { ownMode } from '../serverMode.svelte';
  import { prefs } from '../prefs.svelte';
  import { defaultBrowserName } from '../playOnTarget.svelte';
  import { cutName, NAME_MOST } from '../playerName';
  import Group from './Group.svelte';
  import Item from './Item.svelte';
  import { offerReset } from './reset.svelte';
  import { deviceItems } from './resetItems.svelte';
  import ValueSheet from './ValueSheet.svelte';
  import StartStopSheet from '../StartStopSheet.svelte';
  import { askServers, servers } from '../servers.svelte';
  import { nameThing } from '../settingsSections.svelte';
  import ServerPage from './ServerPage.svelte';
  import ServersGroup from './ServersGroup.svelte';

  let { thing = null }: { thing?: string | null } = $props();
  const server = $derived(thing ? (servers.list?.find((s) => s.id === thing) ?? null) : null);
  nameThing(() => server?.name ?? null);
  $effect(() => {
    if (inApp) askServers();
  });

  // What Reset puts back: the part's declaration (lib/settings/resetItems): the app's Stay ready and the tape (they
  // disagreed: the owner, 2026-11-02).
  offerReset('device', deviceItems);

  $effect(() => {
    if (inApp && appInfo.deviceMusic === 'granted') askFolders();
  });
  let naming = $state(false);
  let where = $state(false);
  const name = $derived(inApp ? (appInfo.player ?? '') : prefs.browserName || defaultBrowserName());
  // What is kept is what the server takes (lib/playerName): a name past its 64 characters is refused on every connect,
  // and a refused connect says nothing of why (an EventSource reports no status), so a stored name like that is a
  // player this browser can never be. The field is kept to the same rule rather than told a new one.
  function rename(v: string) {
    if (!v) return;
    if (inApp) setDevice({ player: v });
    else prefs.browserName = cutName(v, NAME_MOST);
  }
  let tapeOpen = $state(false);
</script>

{#if server}
  <ServerPage {server} />
{:else}
<Group title="Playing">
  <Item name="Player name" value={name} onclick={() => (naming = true)} />
  <Item name="Where music plays" value={outputName()} onclick={() => (where = true)} />
  <!-- Car mode (lib/carMode; the owner, 2026-12-22): the player a glance's worth, and the screen kept awake while it
       shows. -->
  <Item
    name="Car mode"
    more="The player for a glance: the track's name and artist large, three big controls, the progress and what comes next. The screen stays awake while the player shows, so the music does not stop when it would sleep."
    toggle={{ checked: prefs.carMode, onchange: (on) => (prefs.carMode = on) }}
  />
  <!-- Level the volume (lib/settings/LevelItems: the same rows as the Level button's long press). -->
  <LevelItems />
  <!-- The tape (the owner, 2026-10-27: one page in order): Start and stop, the tape, its four motions, the deck, on its
       own page (lib/StartStopSheet, as the play button's long press opens it). -->
  {@const tape = startStopNow()}
  <Item name="Tape" value={[tape.mode === 'off' ? 'No effect' : tape.mode === 'vinyl' ? 'Vinyl' : 'Fade', tape.rewind ? 'winding' : null].filter(Boolean).join(' · ')} onclick={() => (tapeOpen = true)} />
  <!-- Snippets (0.12, lib/snippetPlayer): a track's menu plays its liveliest 20 s; off, menus stay silent. -->
  <Item
    name="Snippets in menus"
    more="Opening a track's menu plays its liveliest 20 seconds, with what plays here quieter meanwhile."
    toggle={{ checked: prefs.snippetsInMenus, onchange: (on) => (prefs.snippetsInMenus = on) }}
  />
  {#if !inApp && isPhone}
    <Item
      name="Lossless"
      line="More data and battery"
      more={"On a phone, lossless tracks stream as Opus: about a sixth of the data, and transparent to most ears.\n\nOn: the original files instead, from the next track."}
      toggle={{ checked: prefs.phoneLossless, onchange: (on) => (prefs.phoneLossless = on) }}
    />
  {/if}
  {#if inApp}
    <Item
      name="Stay ready"
      line="Keeps listening for Play On while idle"
      more="While nothing plays, the app keeps its connection to Cratarr up (a wake lock and a Wi-Fi lock), so Play On from Home Assistant or another device starts music here with the screen locked. It uses some battery."
      toggle={{ checked: appInfo.stayReady, onchange: (on) => setDevice({ stayReady: on }) }}
    />
    <!-- A switch (the owner, 2026-10-25: not an Allow button): on asks Android's dialog, off opens Android's list, where
         only the user takes it back; the switch follows what Android says when the app comes back. -->
    <Item
      name="Background"
      line={appInfo.batteryAllowed ? 'Allowed to run' : 'Android may stop Cratarr'}
      tone={appInfo.batteryAllowed ? null : 'warn'}
      more="Android may stop an app in the background to save battery. Allowed, Cratarr keeps playing and stays ready with the screen off. Turned off, Android's own settings open, where it is taken back."
      toggle={{ checked: appInfo.batteryAllowed, onchange: (on) => (on ? allowBackground() : backgroundSettings()) }}
    />
  {/if}
</Group>

<!-- The visuals by themselves (0.10): this device's, not in local mode (no visuals there, decision 0052). -->
{#if !ownMode()}<VisualsAutoGroup />{/if}

<!-- The moment's weather (decision 0101, point 18; lib/momentHere): the one thing here that sends where the device is. -->
<Group title="Away from Cratarr">
  <!-- The library kept here (lib/deviceSync). Only what waits on someone can be tapped. -->
  <Item
    name="Library on this device"
    value={indexWord(indexSync.shows, indexSync.at, (ms) => new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }))}
    onclick={indexSync.shows === 'wifi' || indexSync.shows === 'stopped' ? tryIndexAgain : null}
  />
  <Item
    name="Weather for the moment crate"
    line="Sends a rough location to Open-Meteo"
    more="While Cratarr can't be reached and the internet can, every half hour at most. Never to Cratarr. Off, the moment goes by the time and day alone."
    toggle={{
      checked: prefs.momentWeather,
      onchange: (on) => {
        prefs.momentWeather = on;
        if (on) askForPlace();
      },
    }}
  />
</Group>

{#if inApp}
  <Group title="Local music">
    <!-- A switch (the owner, 2026-10-25): on asks Android (or opens its settings, refused before), off opens Android's
         settings, where a permission is taken back; the folders under it once allowed. -->
    <Item
      name="This device's music"
      line={appInfo.deviceMusic === 'granted' ? null : appInfo.deviceMusic === 'denied' ? 'Not allowed' : 'Not read'}
      tone={appInfo.deviceMusic === 'denied' ? 'warn' : null}
      more="Allowed, the app finds the music on this device, and the folders you turn on here play in Local, beside Cratarr. Turned off, Android's own settings open, where it is taken back."
      toggle={{ checked: appInfo.deviceMusic === 'granted', onchange: (on) => (on ? allowDeviceMusic() : deviceMusicSettings()) }}
    />
    {#if appInfo.deviceMusic !== 'granted'}
      <!-- Nothing read yet. -->
    {:else if device.folders?.length}
      {#each device.folders as f (f.path)}
        <Item name={f.name} line={plural(f.tracks, 'track')} toggle={{ checked: f.on, onchange: (on) => setFolder(f.path, on) }} />
      {/each}
    {:else if device.folders}
      <Item name="No music found on this device" />
    {/if}
    {#if switchable()}
      <Item
        name="Mode switch in the bar"
        more="Cratarr, each server and Local, over the bar's pages. Off, it is at the top of Settings."
        toggle={{ checked: prefs.modeSwitchInBar, onchange: (on) => (prefs.modeSwitchInBar = on) }}
      />
    {/if}
  </Group>
  <ServersGroup />
{/if}
{/if}

{#if where}
  <OutputSheet onclose={() => (where = false)} />
{/if}
{#if naming}
  <ValueSheet title="Player name" value={name} placeholder={inApp ? '' : defaultBrowserName()} allowEmpty={false} onsave={rename} onclose={() => (naming = false)} />
{/if}
{#if tapeOpen}<StartStopSheet onclose={() => (tapeOpen = false)} />{/if}
