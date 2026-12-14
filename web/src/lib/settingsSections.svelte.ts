// The parts of the settings (decided 2026-10-16): the Settings page's cards, each opening its part in the panel
// (lib/SettingsPanel). `settingsSaved` counts the saves, so the cards read what they say again. `settingsRead` is the
// last answer the server gave: it checks every connection, which takes seconds, so a part opens on that at once.
// Since several users (decision 0051) the parts are each user's own first, then the server's, which only its
// administrators see (`admin`).
import type { SettingsView } from './api';
import type { IconName } from './Icon.svelte';
import { listedInBasic } from './settings/tiers';

export type SettingsSection =
  | 'device'
  | 'network'
  | 'sync'
  | 'account'
  | 'import'
  | 'serverimport'
  | 'appearance'
  | 'layout'
  | 'player'
  | 'taste'
  | 'radio'
  | 'tracking'
  | 'content'
  | 'connections'
  | 'libraries'
  | 'players'
  | 'users'
  | 'auth'
  | 'diagnostics';

/** Where a part is kept, its group on the Settings page (the owner, 2026-10-25): the account's own (Personal), this
 *  device's (Device: kept here, every device its own), the server's (Server). `admin`: the server's, its administrators'
 *  only; `everyone` as well: a part anyone opens, showing them only their own (Connections' listening services,
 *  decision 0068), Personal for someone not an administrator. */
export type SettingsKept = 'personal' | 'device' | 'server';
export const SECTIONS: { id: SettingsSection; title: string; icon: IconName; kept: SettingsKept; app?: true; admin?: true; everyone?: true }[] = [
  // Personal: who is signed in (their role, their password for OpenSubsonic apps, their devices and sign-ins), and what
  // they have said they do not want (the owner, 2026-10-23: every exclusion, in one place).
  { id: 'account', title: 'Account', icon: 'user', kept: 'personal' },
  { id: 'taste', title: 'Taste', icon: 'music', kept: 'personal' },
  // What Radio and Autoplay play and draw from, and whether plays are kept at all, with one's listening services (the
  // owner, 2026-10-25).
  { id: 'radio', title: 'Radio and Autoplay', icon: 'radio', kept: 'personal' },
  { id: 'tracking', title: 'Tracking', icon: 'resume', kept: 'personal' },
  // One's own listening from elsewhere (ListenBrainz, Last.fm, files) into one's own history, beside what is kept of it
  // (the owner, 2026-10-26: importing is a personal concern, not the server's).
  { id: 'import', title: 'Import', icon: 'intoBox', kept: 'personal' },
  // Device, in the owner's order: the device itself (named as Play On knows it; in a browser too), then how it reaches
  // Cratarr, what it keeps, and how it looks and lays out.
  { id: 'device', title: 'This device', icon: 'speaker', kept: 'device' },
  { id: 'network', title: 'Network', icon: 'wifi', kept: 'device', app: true },
  { id: 'sync', title: 'Sync', icon: 'arrowDownToLine', kept: 'device', app: true },
  { id: 'appearance', title: 'Appearance', icon: 'swatch', kept: 'device' },
  { id: 'layout', title: 'Layout', icon: 'layoutGrid', kept: 'device' },
  { id: 'player', title: 'Player', icon: 'play', kept: 'device' },
  // Home's sections and the music profiles (the owner, 2026-10-25).
  { id: 'content', title: 'Content', icon: 'home', kept: 'device' },
  { id: 'connections', title: 'Connections', icon: 'server', kept: 'server', admin: true },
  { id: 'libraries', title: 'Libraries', icon: 'library', kept: 'server', admin: true },
  // The server's devices (the owner, 2026-10-25: "players should be called devices"), its line still how many players. Anyone's
  // own: their speaker delay, their sharing and Remove are an owner's right, the rest of it the administrators'.
  { id: 'players', title: 'Devices', icon: 'speakers', kept: 'server', admin: true, everyone: true },
  { id: 'users', title: 'Users', icon: 'users', kept: 'server', admin: true },
  { id: 'auth', title: 'Authentication', icon: 'key', kept: 'server', admin: true },
  // Another server's plays and favourites into an account: its administrators' (listening is private).
  { id: 'serverimport', title: 'Import from a server', icon: 'intoBox', kept: 'server', admin: true },
  // What happened, as Cratarr keeps it (decision 0045).
  { id: 'diagnostics', title: 'Diagnostics', icon: 'list', kept: 'server', admin: true },
];

/** Personal, Device, Server: Settings' groups, in order. */
export const SETTINGS_GROUPS = [
  { kept: 'personal', title: 'Personal' },
  { kept: 'device', title: 'Device' },
  { kept: 'server', title: 'Server' },
] as const;
/** The group a part is in for someone: a part of the server's that anyone opens (Connections) is Personal for someone
 *  not an administrator. */
export const keptFor = (x: (typeof SECTIONS)[number], admin: boolean): SettingsKept => (x.admin && !admin ? 'personal' : x.kept);
/** The parts someone sees, in their groups' order: the app's in the app (Sync in the installed page too: 0.9.8, its own
 *  downloads), the server's for administrators (and those anyone opens). */
export function partsFor(admin: boolean, app: boolean, installed: boolean): (typeof SECTIONS)[number][] {
  const allowed = SECTIONS.filter((x) => (!x.app || app || (x.id === 'sync' && installed)) && (!x.admin || admin || x.everyone));
  return SETTINGS_GROUPS.flatMap((g) => allowed.filter((x) => keptFor(x, admin) === g.kept));
}
/** The parts listed (CU23: one decision for the five places that each made their own: Settings' list and its search, the
 *  pickers in a part's glass, a part's search through the others, the part opened beside the list, and the global search):
 *  `partsFor`'s, and in Basic (`basic`, lib/settings/basic) only those with a Basic row (lib/settings/tiers). A part opened by
 *  its address is not asked here: it shows whole. */
export function partsShown(admin: boolean, app: boolean, installed: boolean, basic: boolean): (typeof SECTIONS)[number][] {
  const parts = partsFor(admin, app, installed);
  return basic ? parts.filter((x) => listedInBasic(x.id)) : parts;
}

export const settingsSaved = $state({ n: 0 });
/** The name of the thing whose own page a part shows (lib/SettingsPanel's title there). */
export const thingTitle = $state({ text: null as string | null });
/** A part names the thing its page shows, as long as it shows it (called while the part is made). */
export function nameThing(name: () => string | null) {
  $effect(() => {
    thingTitle.text = name();
  });
}
export const settingsRead = $state({ s: null as SettingsView | null });
