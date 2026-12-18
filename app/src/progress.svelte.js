// What long tasks are doing, so a wait survives switching menus and never looks stuck.
import { listen } from '@tauri-apps/api/event';

export const progress = $state({});
export function begin(task) {
  progress[task] = { started: Date.now(), heard: Date.now(), step: '', done: 0, total: 0, detail: '' };
}
listen('progress', ({ payload }) => {
  const { task, ...now } = payload;
  progress[task] = { started: progress[task]?.started ?? Date.now(), heard: Date.now(), ...now };
});
