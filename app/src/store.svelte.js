// Kept outside the screens, so a scan is still there after switching menus.
import { invoke } from '@tauri-apps/api/core';
import { begin } from './progress.svelte.js';

export const settings = $state({ never: [], meter: true, loaded: false });
export const loadSettings = () => invoke('settings_get').then((s) => Object.assign(settings, s, { loaded: true }));
export async function saveSettings(change) {
  Object.assign(settings, change);
  await invoke('settings_set', { settings: { never: [...settings.never], meter: settings.meter } });
}

// Every screen's slot is made up front: creating one while drawing would stop Svelte.
const empty = () => ({ items: null, busy: false, error: '', note: '', failed: [], cat: '' });
const scans = $state(Object.fromEntries(['clean', 'purge', 'installers', 'devai', 'leftovers', 'slim'].map((k) => [k, empty()])));
export const scanOf = (key) => scans[key];
export async function runScan(key, command, args) {
  const s = scanOf(key);
  if (s.busy) return;
  begin(key);
  Object.assign(s, { busy: true, error: '', note: '', failed: [] });
  try {
    const items = await invoke(command, args);
    s.items = items.map((i) => ({ ...i }));
    s.cat = items[0]?.group ?? '';
  } catch (e) {
    // Cancelling already reset the screen.
    if (String(e) === 'cancelled') return;
    s.error = String(e);
  }
  s.busy = false;
}
export function cancelScan(key) {
  scanOf(key).busy = false;
  invoke('cancel', { task: key });
}
