<script>
  import { invoke } from '@tauri-apps/api/core';
  import { bytes } from './format.js';
  import { begin } from './progress.svelte.js';
  import Check from './Check.svelte';
  import ListHead from './ListHead.svelte';
  import Segmented from './Segmented.svelte';
  import Busy from './Busy.svelte';
  import { finished } from './results.svelte.js';
  let { back, trash } = $props();
  let entries = $state(null);
  let note = $state('');
  let find = $state('');
  let since = $state('all');
  let marked = $state([]);
  const START = { month: () => new Date(new Date().getFullYear(), new Date().getMonth(), 1), year: () => new Date(new Date().getFullYear(), 0, 1), all: () => 0 };
  let shown = $derived((entries ?? []).filter((e) => e.id >= +START[since]() && `${e.label} ${e.items.map((i) => i.from).join(' ')}`.toLowerCase().includes(find.trim().toLowerCase())));
  const size = (e) => e.items.reduce((n, i) => n + i.size, 0);
  const sum = (list) => list.reduce((n, e) => n + size(e), 0);
  let waiting = $derived(shown.filter((e) => e.left));
  // Older entries only have a label, some from before the screens were renamed.
  const KIND = { clean: 'System junk', devai: 'Developer & AI', purge: 'Old project files', installers: 'Installers', forgotten: 'Forgotten files', analyze: 'Disk space map', startup: 'Startup files' };
  const OLD = { 'Developer and AI': 'Developer & AI', 'Dev and AI': 'Developer & AI', 'Project junk': 'Old project files', 'Disk map': 'Disk space map', Clean: 'System junk' };
  const kindOf = (e) => KIND[e.kind] ?? (e.label.startsWith('Uninstall') ? 'Uninstalled apps' : e.kind === 'leftovers' || e.label.startsWith('What ') ? 'App leftovers' : OLD[e.label] ?? e.label);
  const add = (list, what) => list.reduce((n, e) => n + e[what], 0);
  let freed = $derived(add(shown, 'freed'));
  let inTrash = $derived(add(shown, 'waiting'));
  let kinds = $derived([...Map.groupBy(shown.filter((e) => e.freed), kindOf)].map(([k, l]) => [k, add(l, 'freed')]).sort((a, b) => b[1] - a[1]).slice(0, 6));
  let canGo = $derived(waiting.map((e) => e.id));
  let picked = $derived(waiting.filter((e) => marked.includes(e.id)));
  const load = () => invoke('history').then((h) => (entries = h)).catch((e) => (note = String(e)));
  load();
  let working = $state(false);
  async function putBack(ids) {
    if (working) return;
    working = true;
    begin('history');
    try {
      finished({ title: 'Put back', detail: await invoke('put_back', { ids }), summary: false });
      note = '';
      await load();
    } catch (e) {
      note = String(e);
    }
    working = false;
  }
</script>

<div class="head">
  <div><h1>History</h1><div class="lead">What Cleanflow moved to the Trash.</div></div>
  <div class="actions">
    <button class="btn" onclick={back}>Back</button>
    <button class="btn" onclick={trash}>See the Trash</button>
  </div>
</div>
{#if entries?.length}<div class="bar-top"><input class="search" type="search" placeholder="Search history" aria-label="Search history" bind:value={find} /><span class="grow"></span>
  <Segmented label="Period" value={since} options={[['month', 'This month'], ['year', 'This year'], ['all', 'All time']]} onchange={(v) => (since = v)} /></div>{/if}
<div class="content">
  {#if working}<div style="display:flex;min-height:200px"><Busy task="history" text="Putting items back…" sub="Please leave Cleanflow open." /></div>{/if}
  {#if note}<div class="guard" role="status">{note}</div>{/if}
  {#if entries?.length}
    <div class="card pad freed">
      <div><div class="sub">Space freed</div><strong class="num">{bytes(freed)}</strong><div class="sub">{inTrash ? `${bytes(inTrash)} more is still in the Trash` : 'Nothing from Cleanflow is in the Trash'}</div></div>
      <ul>{#each kinds as [k, n]}<li><span>{k}</span><i><u style="width:{(n / kinds[0][1]) * 100}%"></u></i><b class="num">{bytes(n)}</b></li>{:else}<li class="sub">Nothing freed in this period.</li>{/each}</ul>
    </div>
  {/if}
  <div class="card list">
    {#if canGo.length}<ListHead what="clean-ups" shown={shown.length} total={shown.length} ticked={picked.length === canGo.length ? shown.length : picked.length} size={bytes(sum(shown))} onchange={(v) => (marked = v ? canGo : [])} />{/if}
    {#each shown as e (e.id)}
      <div class="line app"><Check label={`Select ${e.label}, ${new Date(e.id).toLocaleDateString()}`} disabled={!e.left} checked={marked.includes(e.id)} onchange={(v) => (marked = v ? [...marked, e.id] : marked.filter((m) => m !== e.id))} /><span class="grow"><b class="trunc">{e.label} · {e.items.length} {e.items.length === 1 ? 'item' : 'items'} · {bytes(size(e))}</b>
        <div class="sub trunc">{new Date(e.id).toLocaleString()} · {e.items[0].from}</div></span>
        {#if e.left}<button class="btn sm" onclick={() => putBack([e.id])}>Put back</button>{:else}<span class="sub">{e.freed ? 'No longer in the Trash' : 'Put back'}</span>{/if}</div>
    {:else}<div class="empty">{entries?.length ? 'Nothing matches.' : 'Nothing has been moved to the Trash yet.'}</div>{/each}
  </div>
</div>
{#if picked.length}
  <div class="foot"><div class="grow"><b>{picked.length} selected · {bytes(add(picked, 'waiting'))}</b><div class="sub">Everything still in the Trash goes back where it was.</div></div>
    <button class="btn" onclick={() => (marked = [])}>Clear selection</button><button class="btn primary" onclick={() => { const ids = picked.map((e) => e.id); marked = []; putBack(ids); }}>Put back</button></div>
{/if}
<style>
  .freed{display:flex;flex-wrap:wrap;gap:16px 40px;align-items:center}
  strong{display:block;text-align:left;font-size:34px;line-height:1.2}
  ul{list-style:none;margin:0;padding:0;flex:1 1 320px;display:grid;gap:8px;font-size:13px}
  li{display:grid;grid-template-columns:130px 1fr 72px;gap:12px;align-items:center}
  li.sub{display:block}
  li i{height:6px;border-radius:4px;background:color-mix(in srgb,currentColor 14%,transparent)} u{display:block;height:100%;border-radius:4px;background:linear-gradient(90deg,#4A6BE0,#8B35A8)} li b{text-align:right}
</style>
