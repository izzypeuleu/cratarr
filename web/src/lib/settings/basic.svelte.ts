// Basic and Advanced in Settings (CU22's page side, CU23; Q5, Q6): one switch for Settings' page and one for its panel, kept
// apart as their search and filter are, each this device's (0.19.1, the owner, 2026-12-08; it was one per account, 2026-11-06),
// an icon in the glass that lights while on Advanced. Basic only hides: Personal's and This device's rows that are not Basic (lib/settings/tiers), and the parts left with
// none. A part opened by its address shows whole: only one reached from Settings' own list, or its pickers, is narrowed.
import { prefs } from '../prefs.svelte';
import type { SettingsSection } from '../settingsSections.svelte';

/** Where Settings shows: its page, or the panel. */
export type ModeWhere = 'page' | 'panel';
const field = (where: ModeWhere) => (where === 'page' ? 'settingsAdvanced' : 'settingsAdvancedPanel');

/** Basic on there: this device said so. None held yet is Advanced: nothing hides before it says (Q5). */
export const settingsBasic = (where: ModeWhere) => prefs[field(where)] === false;

/** Basic or Advanced as the mode in the pill (the top bar's glass, plans.md 0.19): lit while on Advanced; a tap opens a
 *  sheet saying what each shows (lib/settings/ChoiceSheet), and the choice is the account's. */
export const MODE_LABEL = 'Basic or Advanced';
export const MODE_CHOICES: { value: 'basic' | 'advanced'; label: string; line: string }[] = [
  { value: 'basic', label: 'Basic', line: 'The settings most need' },
  { value: 'advanced', label: 'Advanced', line: 'Every one' },
];
export const modeChosen = (where: ModeWhere): 'basic' | 'advanced' => (settingsBasic(where) ? 'basic' : 'advanced');
export function chooseMode(where: ModeWhere, v: 'basic' | 'advanced') {
  prefs[field(where)] = v === 'advanced';
}

/** The part last reached from Settings' list or a part's pickers (lib/Settings, lib/SettingsPanel, App's part beside the list):
 *  only that one is narrowed by Basic; any other way there (a link, the address, Back from elsewhere) shows a part whole. */
export const settingsListed = $state({ part: null as SettingsSection | null });
