<script>
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Tiles from './Tiles.svelte';
  import Detail from './Detail.svelte';
  import { panels } from './panels.js';
  import { watch, applyLook } from './read.js';

  let data = $state(null);
  let apps = $state({ memory: [], cpu: [] });
  let error = $state('');
  let picked = $state('mem');
  let all = $derived(data ? panels(data, apps) : []);
  let v = $derived(all.find((p) => p.k === picked) ?? all[0]);

  const dark = matchMedia('(prefers-color-scheme: dark)');
  const look = () => applyLook(localStorage.getItem('look') ?? 'auto', dark.matches);
  look();
  dark.addEventListener('change', look);
  addEventListener('storage', look);
  addEventListener('keydown', (e) => e.key === 'Escape' && getCurrentWindow().hide());
  document.body.classList.add('panel');

  watch((status, top) => { data = status; apps = top; error = ''; }, (e) => (error = e));
</script>

<div class="win">
  <main>
    <div class="head">
      <div>
        <h2 class="mh">Mac health: <span>{data?.health_score ?? '…'}</span></h2>
        <div class="sub">{data ? data.health_score_msg.replace(/[,\s]+$/, '') : 'Reading your Mac…'}</div>
      </div>
    </div>
    {#if error}<div class="advice c" role="alert">Could not read this Mac: {error}</div>{/if}
    {#if v}
      <Tiles {all} picked={v.k} pick={(k) => (picked = k)} />
      <Detail v={v.list ? { ...v, list: { ...v.list, rows: v.list.rows.slice(0, 4) } } : v} />
    {/if}
    <button class="btn wide" onclick={() => invoke('open_main')}>Open Cleanflow</button>
  </main>
</div>
