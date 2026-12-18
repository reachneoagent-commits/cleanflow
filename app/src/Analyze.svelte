<script>
  import Segmented from './Segmented.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Ring from './Ring.svelte';
  import Busy from './Busy.svelte';
  import Confirm from './Confirm.svelte';
  import Explain from './Explain.svelte';
  import { bytes } from './format.js';
  import { begin } from './progress.svelte.js';
  import { settings } from './store.svelte.js';

  const COLORS = ['#ED6082', '#7aa7f0', '#2fae9a', '#e0a040', '#8d9db0', '#a27ae0'];
  let trail = $state([]);
  let data = $state(null);
  let busy = $state(false);
  let error = $state('');
  let note = $state('');
  let view = $state('rings');
  let asking = $state(null);
  let explaining = $state(null);

  let entries = $derived([...(data?.entries ?? [])].sort((a, b) => b.size - a.size));
  let total = $derived(data?.total_size ?? 0);
  let parts = $derived(entries.slice(0, 6).map((e, i) => [total ? (e.size / total) * 100 : 0, COLORS[i]]));

  async function load(path) {
    busy = true;
    begin('analyze');
    error = '';
    try {
      data = JSON.parse(await invoke('analyze', { path }));
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
  const into = (e) => { if (e.is_dir) { trail.push(data.path); load(e.path); } };
  const up = () => load(trail.pop());

  async function trash() {
    const item = asking;
    asking = null;
    try {
      const r = await invoke('remove', { kind: 'analyze', paths: [item.path], label: 'Analyze' });
      if (r.failed.length) error = `${item.name}: ${r.failed[0].reason}`;
      else if (r.practice) note = `Practice mode: ${item.name} would move to the Trash. Nothing changed.`;
      else {
        note = `Moved ${item.name} to the Trash.`;
        data.entries = data.entries.filter((e) => e.path !== item.path);
        data.total_size -= item.size;
      }
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="head">
  <div><h1>Analyze</h1><div class="lead">{data ? data.path : 'See what is using your disk.'}</div></div>
  <div class="actions">
    {#if data}
      <Segmented label="Chart" value={view} options={[['rings', 'Rings'], ['blocks', 'Blocks']]} onchange={(v) => (view = v)} />
    {/if}
    {#if trail.length && !busy}<button class="btn" onclick={up}>Back</button>{/if}
  </div>
</div>
<div class="content">
  {#if error}<div class="advice" role="alert">{error}</div>{/if}
  {#if note}<div class="guard" role="status">{note}</div>{/if}
  {#if busy}
    <Busy task="analyze" text="Measuring folders…" sub="Large folders can take a minute." />
  {:else if !data}
    <div class="center"><h2>Look at your home folder</h2><div class="sub">Scanning only looks.</div><button class="btn primary" onclick={() => load(null)}>Start scan</button></div>
  {:else}
    <div class="split">
      <div class="card chart-side">
        {#if view === 'rings'}
          <Ring {parts} big={bytes(total)} small="in this folder" />
        {:else}
          <div class="blocks">
            {#each entries.slice(0, 12) as e, i}
              <button class="block" style="flex:{Math.max(e.size / (total || 1) * 100, 4)} 1 {Math.max(e.size / (total || 1) * 300, 60)}px;background:{COLORS[i % 6]}" onclick={() => into(e)}>
                <b>{e.name}</b><small>{bytes(e.size)}</small>
              </button>
            {/each}
          </div>
        {/if}
      </div>
      <div class="card">
        {#each entries as e, i (e.path)}
          <div class="frow">
            <i style="background:{COLORS[i] ?? 'var(--off)'}"></i>
            <span>{#if e.is_dir}<button class="plain" onclick={() => into(e)}>{e.name} ›</button>{:else}{e.name}{/if}</span>
            <span class="num">{bytes(e.size)}</span>
            <button class="btn sm" aria-label={`Explain ${e.name}`} onclick={() => (explaining = { name: e.name, path: e.path, group: e.is_dir ? 'Folder' : 'File', size: bytes(e.size), advice: 'none', why: '' })}>Explain</button>
            <button class="btn sm" aria-label={`Show ${e.name} in Finder`} onclick={() => invoke('reveal', { path: e.path }).catch((x) => (error = String(x)))}>Show</button>
            <button class="btn sm" aria-label={`Move ${e.name} to the Trash`} onclick={() => (asking = e)}>Trash</button>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</div>
{#if asking}
  <Confirm title={`Move ${asking.name} to the Trash?`}
    body={settings.practice ? 'Practice mode is on, so nothing will change.' : `${asking.path} (${bytes(asking.size)}). Check that you do not need it. You can put it back from History.`}
    yes="Move to Trash" ok={trash} cancel={() => (asking = null)} />
{/if}
{#if explaining}<Explain subject={explaining} close={() => (explaining = null)} />{/if}
