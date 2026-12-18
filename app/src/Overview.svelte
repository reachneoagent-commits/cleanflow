<script>
  import { invoke } from '@tauri-apps/api/core';
  import { scanOf } from './store.svelte.js';
  import { bytes, pct, ram, found } from './format.js';
  let { data, go } = $props();

  let disk = $derived(data?.disks?.find((d) => d.mount === '/') ?? data?.disks?.[0]);
  let junk = $derived(scanOf('clean').items);
  let safe = $derived((junk ?? []).filter((i) => i.advice === 'safe').reduce((n, i) => n + i.size, 0));
  let recent = $state([]);
  invoke('history').then((h) => (recent = [...h].sort((a, b) => b.id - a.id).slice(0, 3))).catch(() => {});
  const size = (e) => e.items.reduce((n, i) => n + i.size, 0);
  const next = [
    ['purge', 'Project junk', 'Old build folders in your code projects'],
    ['installers', 'Installers', 'Downloaded installer files'],
  ];
</script>

<div class="head">
  <div><h1>Overview</h1><div class="lead">{data ? data.health_score_msg.replace(/[,\s]+$/, '') : 'Reading your Mac…'}</div></div>
  <div class="actions">
    <button class="btn" onclick={() => go('status')}>View status</button>
    <button class="btn primary" onclick={() => go('clean')}>{junk ? 'Review junk' : 'Scan my Mac'}</button>
  </div>
</div>
<div class="content">
  <div class="stats">
    <div class="card stat hero"><div>Health</div><div class="fig">{data?.health_score ?? '…'}</div><div class="sub">out of 100</div></div>
    <div class="card stat"><div class="lead">Junk found</div><div class="fig">{junk ? bytes(found(junk)) : '—'}</div><div class="sub">{junk ? `${junk.length} items` : 'Not scanned yet'}</div></div>
    <div class="card stat"><div class="lead">Memory in use</div><div class="fig">{data?.memory ? pct(data.memory.used_percent) : '—'}</div><div class="sub">{data?.memory ? `${ram(data.memory.used)} of ${ram(data.memory.total)}` : ''}</div></div>
    <div class="card stat"><div class="lead">Free space</div><div class="fig">{disk ? bytes(disk.total - disk.used) : '—'}</div><div class="sub">{disk ? `of ${bytes(disk.total)}` : ''}</div></div>
  </div>
  {#if disk}
    <div class="card pad">
      <h2>Storage</h2>
      <div class="bar" role="img" aria-label={`${pct(disk.used_percent)} of the disk is used`}><i style="width:{disk.used_percent}%"></i></div>
      <div class="legend sub"><span><i style="background:#6a4bc4"></i>Used {bytes(disk.used)}</span><span><i style="background:var(--off)"></i>Free {bytes(disk.total - disk.used)}</span></div>
    </div>
  {/if}
  <div class="two">
    <div class="card">
      <div class="cardhead"><h2>Suggested next</h2></div>
      <div class="line"><span class="grow"><b>Caches and logs</b><div class="sub">{junk ? `${bytes(safe)} marked safe` : 'Scan to see what can go'}</div></span>
        <button class="btn sm" aria-label="Review caches and logs" onclick={() => go('clean')}>Review</button></div>
      {#each next as [id, name, what]}
        <div class="line"><span class="grow"><b>{name}</b><div class="sub">{what}</div></span>
          <button class="btn sm" aria-label={`Review ${name}`} onclick={() => go(id)}>Review</button></div>
      {/each}
    </div>
    <div class="card">
      <div class="cardhead"><h2 class="grow">Recent activity</h2><button class="btn sm" onclick={() => go('history')}>History</button></div>
      {#each recent as e (e.id)}
        <div class="line"><span class="grow"><b>{e.label}</b><div class="sub">{new Date(e.id).toLocaleDateString()} · {e.items.length} {e.items.length === 1 ? 'item' : 'items'} to the Trash</div></span><span class="num">{bytes(size(e))}</span></div>
      {:else}
        <div class="line"><span class="sub">Nothing has been moved to the Trash yet.</span></div>
      {/each}
    </div>
  </div>
</div>
