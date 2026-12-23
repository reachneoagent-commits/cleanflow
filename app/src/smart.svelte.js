// One scan over every area, and what it found. Each area keeps its own slot, so its screen shows the same result.
import { invoke } from '@tauri-apps/api/core';
import { begin } from './progress.svelte.js';
import { results } from './results.svelte.js';
import { scanOf, runScan, cancelScan } from './store.svelte.js';

export const AREAS = [
  { id: 'clean', name: 'System junk', what: 'Caches and logs macOS and apps rebuild' },
  { id: 'devai', name: 'Developer and AI', what: 'Package caches, models and downloads' },
  { id: 'purge', name: 'Project junk', what: 'Build folders in your code projects' },
  { id: 'installers', name: 'Installers', what: 'Disk images and packages you downloaded' },
];

export const smart = $state({ busy: false, done: false, gone: null, goneBusy: false });
let round = 0;

export async function smartScan() {
  if (smart.busy) return;
  const mine = ++round;
  results.notes = [];
  Object.assign(smart, { busy: true, done: false, gone: null });
  // The engine's long scan runs beside the short ones.
  await Promise.all([
    runScan('clean', 'scan', { kind: 'clean' }),
    (async () => {
      for (const { id } of AREAS.slice(1)) {
        if (mine !== round) return;
        await runScan(id, 'scan', { kind: id });
      }
      if (mine === round) await findGone();
    })(),
  ]);
  if (mine === round) Object.assign(smart, { busy: false, done: true });
}
export function smartCancel() {
  round += 1;
  smart.busy = false;
  for (const { id } of AREAS) if (scanOf(id).busy) cancelScan(id);
  if (smart.goneBusy) invoke('cancel', { task: 'removed' });
}
export async function findGone() {
  if (smart.goneBusy) return;
  smart.goneBusy = true;
  begin('removed');
  try {
    smart.gone = await invoke('removed_apps');
  } finally {
    smart.goneBusy = false;
  }
}

// Two areas can list the same folder, or one inside another's. Each is counted once.
// Inside one area the sizes already leave out what has its own row.
export function once(items) {
  const area = new Map();
  for (const i of items) if (!area.has(i.path)) area.set(i.path, i.area);
  const seen = new Set();
  return items.filter((i) => {
    if (seen.has(i.path)) return false;
    seen.add(i.path);
    for (let at = i.path.lastIndexOf('/'); at > 0; at = i.path.lastIndexOf('/', at - 1)) {
      const holder = area.get(i.path.slice(0, at));
      if (holder && holder !== i.area) return false;
    }
    return true;
  });
}
const found = () => AREAS.flatMap(({ id, name }) => (scanOf(id).items ?? []).map((i) => ({ ...i, area: id, group: name })));
export const removable = () => once(found().filter((i) => i.advice !== 'keep'));
// Build folders are left out: they belong to the person's own projects, so they are picked by hand.
export const safeNow = () => once(found().filter((i) => i.advice === 'safe' && i.area !== 'purge'));
export const sum = (list) => list.reduce((n, i) => n + i.size, 0);
