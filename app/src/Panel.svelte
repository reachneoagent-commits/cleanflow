<script>
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Tiles from './Tiles.svelte';
  import Detail from './Detail.svelte';
  import Live from './Live.svelte';
  import Segmented from './Segmented.svelte';
  import { panels } from './panels.js';
  import { watch, applyLook } from './read.js';
  import { bytes } from './format.js';

  let data = $state(null);
  let apps = $state({ memory: [], cpu: [] });
  let error = $state('');
  let picked = $state('mem');
  let tab = $state('all');
  let all = $derived(data ? panels(data, apps) : []);
  let v = $derived(all.find((p) => p.k === picked) ?? all[0]);

  const go = (screen) => invoke('open_main', { screen });
  // One suggestion, from what was just read. It only opens a screen; nothing is removed here.
  let tip = $derived.by(() => {
    if (!data) return null;
    const disk = data.disks?.find((d) => d.mount === '/') ?? data.disks?.[0];
    if (disk?.used_percent >= 85) return { title: 'Free up disk space', text: `Your disk is ${Math.round(disk.used_percent)}% full. See which caches and logs can go.`, button: 'Review caches', run: () => go('clean') };
    if (data.memory && data.memory.pressure !== 'normal') return { title: 'Memory is under pressure', text: 'Quitting apps you are not using will help.', button: 'See what is using it', run: () => go('status') };
    if (data.trash_size > 1e9) return { title: 'Check your Trash', text: `It holds ${bytes(data.trash_size)}. Look inside before emptying it.`, button: 'Open Trash', run: () => invoke('open_trash').catch((e) => (error = String(e))) };
    return { title: 'Look for old installers', text: 'Downloaded installers often stay after the app is installed.', button: 'Review installers', run: () => go('installers') };
  });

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
    <div>
      <div>
        <h2 class="mh">Mac health: <span>{data?.health_score ?? '…'}</span></h2>
        <div class="sub">{data ? data.health_score_msg.replace(/[,\s]+$/, '') : 'Reading your Mac…'}</div>
      </div>
    </div>
    {#if error}<div class="advice" role="alert">Could not read this Mac: {error}</div>{/if}
    <Segmented label="What to show" value={tab} options={[['all', 'Overview'], ['gpu', 'GPU'], ['cpu', 'CPU'], ['mem', 'Memory']]} onchange={(v) => (tab = v)} />
    {#if tab !== 'all'}<Live kind={tab} {apps} />{/if}
    {#if tip && tab === 'all'}
      <div class="card tip">
        <div class="sub">Recommended</div>
        <b>{tip.title}</b>
        <div class="sub">{tip.text}</div>
        <button class="btn sm" onclick={tip.run}>{tip.button}</button>
      </div>
    {/if}
    {#if v && tab === 'all'}
      <Tiles {all} picked={v.k} pick={(k) => (picked = k)} />
      <div class="free">
        <button class="btn sm" onclick={() => go('clean')}>Free up disk</button>
        <button class="btn sm" onclick={() => go('status')}>Free up memory</button>
      </div>
      <Detail v={v.list ? { ...v, list: { ...v.list, rows: v.list.rows.slice(0, 4) } } : v} />
    {/if}
    <button class="btn primary wide" onclick={() => invoke('open_main')}>Open Cleanflow</button>
  </main>
</div>
