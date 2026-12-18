import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

// Reads the Mac every few seconds, only while this window is on screen.
export function watch(done, failed) {
  const self = getCurrentWindow();
  let busy = false;
  let timer;
  async function read() {
    if (busy) return;
    busy = true;
    clearTimeout(timer);
    try {
      if (await self.isVisible()) {
        const [status, apps] = await Promise.all([invoke('status'), invoke('top_apps')]);
        done(JSON.parse(status), apps);
      }
    } catch (e) {
      failed(String(e));
    }
    busy = false;
    timer = setTimeout(read, 4000);
  }
  self.onFocusChanged(({ payload }) => payload && read());
  read();
}

// Light or dark: follows the Mac unless the user picked one in Settings.
export function applyLook(look, systemDark) {
  const night = look === 'night' || (look === 'auto' && systemDark);
  document.body.classList.remove('night', 'studio');
  document.body.classList.add(night ? 'night' : 'studio');
}
