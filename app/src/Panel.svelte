<script>
  // The menu bar panel: a glance at this Mac, one suggestion, and the way into the app.
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Live from './Live.svelte';
  import { ART } from './art.js';
  import { ICONS } from './icons.js';
  import { watch, applyLook } from './read.js';
  import { bytes, rate, pct, fahrenheit, title } from './format.js';

  let data = $state(null);
  let apps = $state({ memory: [], cpu: [] });
  let gpu = $state(null);
  let error = $state('');
  let open = $state('');
  let bin = $state('');
  const NAMES = { mem: 'Memory', cpu: 'Processor', gpu: 'Graphics' };

  const go = (screen) => invoke('open_main', { screen });
  // "Good: High CPU" is a word, then the reasons.
  let [word, why] = $derived((data?.health_score_msg ?? '').split(/:\s*/));
  let disk = $derived(data?.disks?.find((d) => d.mount === '/') ?? data?.disks?.[0]);
  let bat = $derived(data?.batteries?.[0]);
  let temp = $derived(fahrenheit(data?.thermal?.cpu_temp));
  let net = $derived((data?.network ?? []).reduce((t, n) => ({ rx: t.rx + n.rx_rate_mbs, tx: t.tx + n.tx_rate_mbs }), { rx: 0, tx: 0 }));
  let near = $derived((data?.bluetooth ?? []).filter((d) => d.connected));
  const left = (t) => (/^\d+:\d\d$/.test(t ?? '') ? t.replace(/^0:/, '').replace(/^(\d+):0?(\d+)$/, '$1h $2m').replace(/^0?(\d+)$/, '$1m') : t);

  let cards = $derived(!data ? [] : [
    disk && { k: 'disk', icon: 'disk', name: 'Disk', line: `${bytes(disk.total - disk.used)} free`, act: 'Free up', run: () => go('home') },
    data.memory && { k: 'mem', icon: 'mem', name: 'Memory', line: `Pressure: ${title(data.memory.pressure)}`, value: pct(data.memory.used_percent), act: 'See apps', run: () => (open = 'mem') },
    bat && { k: 'bat', icon: 'bat', name: 'Battery', line: left(bat.time_left) ? `${left(bat.time_left)} ${bat.status === 'charging' ? 'to full' : 'left'}` : title(bat.status), value: pct(bat.percent), run: () => go('status') },
    data.cpu && { k: 'cpu', icon: 'cpu', name: 'Processor', line: `Load: ${pct(data.cpu.usage)}`, value: temp, run: () => (open = 'cpu') },
    { k: 'net', icon: 'net', name: 'Network', line: `↑ ${rate(net.tx)}`, line2: `↓ ${rate(net.rx)}`, run: () => go('status') },
    { k: 'gpu', icon: 'gpu', name: 'Graphics', line: gpu == null ? 'No reading yet' : `Load: ${pct(gpu)}`, line2: near.length ? `${near.length} ${near.length === 1 ? 'device' : 'devices'} connected` : '', run: () => (open = 'gpu') },
  ].filter(Boolean));

  // One suggestion, from what was just read. It only opens a screen; nothing is removed here.
  async function empty() {
    bin = 'busy';
    try { await invoke('trash_empty'); bin = 'done'; } catch (e) { bin = ''; error = String(e); }
  }

  let tip = $derived.by(() => {
    if (!data) return null;
    if (disk?.used_percent >= 85) return { art: 'clean', title: 'Free up disk space', text: `Your disk is ${Math.round(disk.used_percent)}% full. See which caches and logs can go.`, button: 'Review caches', run: () => go('clean') };
    if (data.memory && data.memory.pressure !== 'normal') return { art: 'status', title: 'Memory is under pressure', text: 'Quitting apps you are not using will help.', button: 'See what is using it', run: () => (open = 'mem') };
    if (data.trash_size > 1e9) return { art: 'clean', title: 'Check your Trash', text: `It holds ${bytes(data.trash_size)}. Look inside before emptying it.`, button: 'See the Trash', run: () => go('trash') };
    return { art: 'installers', title: 'Look for old installers', text: 'Downloaded installers often stay after the app is installed.', button: 'Review installers', run: () => go('installers') };
  });

  const dark = matchMedia('(prefers-color-scheme: dark)');
  const look = () => applyLook(localStorage.getItem('look') ?? 'auto', dark.matches);
  look();
  dark.addEventListener('change', look);
  addEventListener('storage', look);
  addEventListener('keydown', (e) => { if (e.key === 'Escape') open ? (open = '') : getCurrentWindow().hide(); });
  document.body.classList.add('panel');

  watch((status, top) => {
    data = status; apps = top; error = '';
    invoke('readings').then((r) => (gpu = r?.history?.at(-1)?.gpu ?? null)).catch(() => {});
  }, (e) => (error = e));
</script>

{#snippet icon(d)}<svg class="i" viewBox="0 0 24 24" aria-hidden="true">{@html d}</svg>{/snippet}

<div class="win">
  <main>
    {#if open}
      <header class="p-top"><button class="btn sm" onclick={() => (open = '')}>‹ Back</button><h2>{NAMES[open]}</h2></header>
      <div class="p-body"><Live kind={open} {apps} /></div>
    {:else}
      <header class="p-top">
        <div class="grow"><h2>Mac health: <span>{word || '…'}</span></h2><div class="sub">{data ? why || data.hardware?.model || 'No problems found' : 'Reading your Mac…'}</div></div>
        <img src={ART.status} alt="" />
      </header>
      <div class="p-body">
        {#if error}<div class="advice" role="alert">{error}</div>{/if}
        <div class="p-grid">
          {#each cards as c (c.k)}
            <button class="p-card" onclick={c.run}>
              <img src={ART[c.icon]} alt="" />
              <span class="p-text"><b>{c.name}</b><small>{c.line}</small>{#if c.line2}<small>{c.line2}</small>{/if}</span>
              {#if c.value}<em>{c.value}</em>{/if}
              {#if c.act}<i>{c.act}</i>{/if}
            </button>
          {/each}
        </div>
        <div class="p-bin"><img src={ART.trash} alt="" />
          {#if bin === 'ask'}<span class="p-text"><b>Empty the Trash?</b><small>This can’t be undone.</small></span><button class="btn sm" onclick={() => (bin = '')}>Cancel</button><button class="btn sm primary" onclick={empty}>Empty</button>
          {:else}<span class="p-text" role="status"><b>Trash</b><small>{bin === 'busy' ? 'Emptying…' : bin === 'done' ? 'Emptied' : data?.trash_size > 0 ? bytes(data.trash_size) : 'Look inside, or empty it'}</small></span>
            <button class="btn sm" onclick={() => go('trash')}>Look</button><button class="btn sm" disabled={bin === 'busy'} onclick={() => (bin = 'ask')}>Empty…</button>{/if}
        </div>
        {#if tip}
          <h3>Today’s suggestion</h3>
          <div class="p-tip"><img src={ART[tip.art]} alt="" />
            <div><b>{tip.title}</b><p class="sub">{tip.text}</p><button class="btn sm" onclick={tip.run}>{tip.button}</button></div>
          </div>
        {/if}
      </div>
    {/if}
    <footer class="p-foot">
      <button class="p-open" onclick={() => invoke('open_main')}>Open Cleanflow</button>
      <button class="p-gear" title="Settings" aria-label="Settings" onclick={() => go('settings')}>{@render icon(ICONS.gear)}</button>
    </footer>
  </main>
</div>
