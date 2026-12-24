// Kept outside the screens, so a scan is still there after switching menus.
import { invoke } from '@tauri-apps/api/core';
import { begin } from './progress.svelte.js';

export const settings = $state({ never: [], meter: true, loaded: false });
export const loadSettings = () => invoke('settings_get').then((s) => Object.assign(settings, s, { loaded: true }));
export async function saveSettings(change) {
  Object.assign(settings, change);
  await invoke('settings_set', { settings: { never: [...settings.never], meter: settings.meter } });
}

// Marks something as always kept, so no screen suggests it again. Returns how to undo that.
export async function keep(path) {
  if (settings.never.includes(path)) return () => {};
  await saveSettings({ never: [...settings.never, path] });
  return () => saveSettings({ never: settings.never.filter((p) => p !== path) });
}

// Every screen's slot is made up front: creating one while drawing would stop Svelte.
const empty = () => ({ items: null, busy: false, working: false, error: '', note: '', failed: [], cat: '', at: 0 });
const scans = $state(Object.fromEntries(['clean', 'purge', 'installers', 'devai', 'leftovers'].map((k) => [k, empty()])));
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
    s.at = Date.now();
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

// Lists and measures that are not scans for things to remove. They keep going, and keep their result, between screens.
const slot = () => ({ data: null, busy: false, error: '', stopped: false, at: 0 });
export const looks = $state(Object.fromEntries(['uninstall', 'removed', 'updates', 'startup', 'machine', 'analyze', 'trash', 'forgotten', 'snapshots'].map((k) => [k, slot()])));
const TASK = { uninstall: 'apps' };
const turns = {};
// Returns whether it finished with something new. What was there before stays until then.
export async function look(key, get) {
  const l = looks[key];
  if (l.busy) return false;
  const mine = (turns[key] = (turns[key] ?? 0) + 1);
  begin(TASK[key] ?? key);
  Object.assign(l, { busy: true, error: '', stopped: false });
  try {
    const data = await get();
    if (mine !== turns[key]) return false;
    Object.assign(l, { data, busy: false, at: Date.now() });
    return true;
  } catch (e) {
    if (mine === turns[key]) Object.assign(l, String(e) === 'cancelled' ? { busy: false, stopped: true } : { busy: false, error: String(e) });
    return false;
  }
}
export function stopLook(key) {
  turns[key] = (turns[key] ?? 0) + 1;
  Object.assign(looks[key], { busy: false, stopped: true });
  invoke('cancel', { task: TASK[key] ?? key });
}

// Where the person was on a screen, so coming back is not starting over.
export const place = $state({
  apps: { tab: 'uninstall', chosen: null, ask: false, quick: false, marked: [], gone: [] },
  devai: 'storage', trail: [], updating: '', tasks: null, step: 0, binning: '',
  forgotten: { tab: 'large', age: 0, marked: [], working: false }, care: 'tasks', thinning: false, logins: { list: null, busy: false, error: '' },
});

// A clock for "4 minutes ago". Results older than half an hour are scanned again before anything goes.
export const clock = $state({ now: Date.now() });
setInterval(() => (clock.now = Date.now()), 20000);
export const STALE = 29 * 60000;
export const forget = () => look('forgotten', () => invoke('forgotten'));
export const since = (at) => {
  const m = Math.floor(Math.max(0, clock.now - at) / 60000);
  return !at ? '' : m < 1 ? 'just now' : m < 60 ? `${m} min ago` : m < 120 ? 'over an hour ago' : `${Math.floor(m / 60)} hours ago`;
};
