<script>
  // Live GPU, processor or memory: the figure now, the last five minutes, and what is running.
  import { invoke } from '@tauri-apps/api/core';
  import { bytes, ram, pct } from './format.js';
  let { kind, apps, quit = null } = $props();

  let data = $state({ history: [], now: {} });
  $effect(() => {
    const read = () => invoke('readings').then((r) => r && (data = r)).catch(() => {});
    read();
    const t = setInterval(read, 2000);
    return () => clearInterval(t);
  });

  const KEY = { gpu: 'gpu', cpu: 'cpu', mem: 'ram' };
  const NAME = { gpu: 'GPU in use', cpu: 'Processor in use', mem: 'Memory in use' };
  let values = $derived(data.history.map((s) => s[KEY[kind]]).filter((v) => v != null));
  let last = $derived(values.at(-1));
  let peak = $derived(values.length ? Math.max(...values) : null);
  // Newest at the right edge; 150 readings fill the width.
  let line = $derived(values.map((v, i) => `${150 - values.length + i},${100 - Math.min(v, 100)}`).join(' '));

  const show = (v, how) => (v == null ? '—' : how(v));
  let rows = $derived.by(() => {
    const n = data.now;
    if (kind === 'gpu') return [['Rendering', show(n.renderer, pct)], ['Geometry (tiler)', show(n.tiler, pct)], ['Graphics memory', show(n.gpu_memory, ram)], ['GPU cores', show(n.gpu_cores, String)]];
    if (kind === 'cpu') return [['Your apps', show(n.user, pct)], ['macOS', show(n.system, pct)], ['Load, last minute', show(n.load, (v) => v.toFixed(2))], ['Cores', show(n.cores, String)]];
    return [['Apps', show(n.app, ram)], ['Wired (held by macOS)', show(n.wired, ram)], ['Compressed', show(n.compressed, ram)], ['Swap on disk', show(n.swap, bytes)], ['Installed', show(n.total, ram)]];
  });
  let running = $derived(kind === 'gpu' ? (data.now.gpu_apps ?? []).map(([name, share]) => [name, `${share.toFixed(1)}%`]) : kind === 'cpu' ? apps.cpu.map((a) => [a.name, `${a.cpu.toFixed(1)}%`]) : kind === 'mem' ? apps.memory.map((a) => [a.name, ram(a.memory)]) : []);
</script>

<div class="readings">
  <div class="card graph">
    <div class="between"><span>{NAME[kind]}</span><b class="now num">{show(last, pct)}</b></div>
    <svg viewBox="0 0 150 100" preserveAspectRatio="none" role="img" aria-label={`${NAME[kind]} over the last five minutes, highest ${show(peak, pct)}`}>
      {#if values.length > 1}<polygon points={`${150 - values.length},100 ${line} 149,100`} /><polyline points={line} />{/if}
    </svg>
    <div class="between sub"><span>Last 5 minutes</span><span>Highest {show(peak, pct)}</span></div>
  </div>
  <div class="card">
    {#each rows as [name, value]}<div class="between row"><span class="sub">{name}</span><b class="num">{value}</b></div>{/each}
  </div>
  <div class="card tc">
    <h3>Using the most {kind === 'gpu' ? 'GPU' : kind === 'cpu' ? 'processor' : 'memory'}</h3>
    <table>
      <thead><tr><th>Name</th><th>{kind === 'gpu' ? 'GPU' : kind === 'cpu' ? 'CPU' : 'Memory'}</th>{#if quit && kind !== 'gpu'}<th><span class="vh">Action</span></th>{/if}</tr></thead>
      <tbody>
        {#each running as [name, value]}<tr><td>{name}</td><td>{value}</td>
          {#if quit && kind !== 'gpu'}<td><button class="btn sm" aria-label={`Quit ${name}`} onclick={() => quit(name)}>Quit</button></td>{/if}</tr>
        {:else}<tr><td class="sub">Nothing is using it right now.</td><td></td></tr>{/each}
      </tbody>
    </table>
  </div>
</div>
