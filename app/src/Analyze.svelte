<script>
  import Segmented from './Segmented.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Stage from './Stage.svelte';
  import { ART } from './art.js';
  import Ring from './Ring.svelte';
  import Busy from './Busy.svelte';
  import Confirm from './Confirm.svelte';
  import Explain from './Explain.svelte';
  import { bytes } from './format.js';
  import { looks, look, stopLook, place, since } from './store.svelte.js';
  import Check from './Check.svelte';
  import ListHead from './ListHead.svelte';
  import Review from './Review.svelte';
  import { finished } from './results.svelte.js';

  const COLORS = ['#ED6082', '#7aa7f0', '#2fae9a', '#e0a040', '#8d9db0', '#a27ae0'];
  let slot = looks.analyze;
  let data = $derived(slot.data);
  let busy = $derived(slot.busy);
  let error = $state('');
  let find = $state('');
  let marked = $state([]);
  let several = $state(null);
  let view = $state('rings');
  let asking = $state(null);
  let explaining = $state(null);

  let entries = $derived([...(data?.entries ?? [])].sort((a, b) => b.size - a.size));
  let shown = $derived(entries.filter((e) => e.name.toLowerCase().includes(find.trim().toLowerCase())));
  let free = $derived(shown.filter((e) => !e.stays));
  let picked = $derived(entries.filter((e) => marked.includes(e.path)));
  const colour = $derived(new Map(entries.slice(0, 6).map((e, i) => [e.path, COLORS[i]])));
  let total = $derived(data?.total_size ?? 0);
  let parts = $derived(entries.slice(0, 6).map((e, i) => [total ? (e.size / total) * 100 : 0, COLORS[i]]));

  async function load(path) {
    error = '';
    const ok = await look('analyze', async () => JSON.parse(await invoke('analyze', { path })));
    if (ok) { marked = []; find = ''; }
    return ok;
  }
  const into = async (e) => { if (e.is_dir) { const from = data.path; if (await load(e.path)) place.trail.push(from); } };
  const up = async () => { if (await load(place.trail.at(-1))) place.trail.pop(); };

  async function trash(list) {
    asking = several = null;
    try {
      const r = await invoke('remove', { kind: 'analyze', paths: list.map((e) => e.path), label: 'Disk space map' });
      const kept = new Set(r.failed.map((f) => f.path));
      const gone = new Set(list.map((e) => e.path).filter((p) => !kept.has(p)));
      finished({ title: r.count ? 'Moved to the Trash' : 'Nothing was removed', detail: `${list.length === 1 ? list[0].name : `${r.count} items`} (${bytes(r.bytes)}) moved to the Trash. Space is freed once you empty it.`, failed: r.failed, trash: r.count > 0, stay: true });
      slot.data.total_size -= entries.filter((e) => gone.has(e.path)).reduce((n, e) => n + e.size, 0);
      slot.data.entries = slot.data.entries.filter((e) => !gone.has(e.path));
      marked = marked.filter((p) => !gone.has(p));
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="head">
  {#if data && !busy}<img class="mini" src={ART.analyze} alt="" /><div class="grow"><h1>Disk space map</h1><div class="lead">{data.path} · Measured {since(slot.at)}</div></div>{/if}
  <div class="actions">
    {#if data && !busy}
      <Segmented label="Chart" value={view} options={[['rings', 'Rings'], ['blocks', 'Blocks']]} onchange={(v) => (view = v)} />
    {/if}
    {#if place.trail.length && !busy}<button class="btn" onclick={up}>Back</button>{/if}
    {#if data && !busy}<button class="btn" onclick={() => load(data.path)}>Rescan</button>{/if}
  </div>
</div>
{#if data && !busy}<div class="bar-top"><input class="search" type="search" placeholder="Search this folder" aria-label="Search this folder" bind:value={find} /></div>{/if}
<div class="content">
  {#if error || slot.error}<div class="advice" role="alert">{error || slot.error}</div>{/if}
  {#if busy}
    <Busy task="analyze" text="Measuring folders…" sub="Large folders can take a minute. You can use other screens while this runs." cancel={() => stopLook('analyze')} />
  {:else if !data}
    <Stage art="analyze" title="Disk space map" text="See which folders use the most space, starting with your home folder." button="Scan" onclick={() => load(null)} />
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
        <ListHead what="items" shown={free.length} total={entries.filter((e) => !e.stays).length} ticked={free.filter((e) => marked.includes(e.path)).length} size={bytes(shown.reduce((n, e) => n + e.size, 0))}
          onchange={(on) => { const ids = free.map((e) => e.path); marked = on ? [...new Set([...marked, ...ids])] : marked.filter((p) => !ids.includes(p)); }} />
        {#each shown as e (e.path)}
          <div class="frow">
            <Check label={`Select ${e.name}`} disabled={e.stays} checked={marked.includes(e.path)} onchange={(on) => (marked = on ? [...marked, e.path] : marked.filter((p) => p !== e.path))} />
            <i style="background:{colour.get(e.path) ?? 'var(--off)'}"></i>
            <span>{#if e.is_dir}<button class="plain" onclick={() => into(e)}>{e.name} ›</button>{:else}{e.name}{/if}</span>
            <span class="num">{bytes(e.size)}</span>
            <button class="btn sm" aria-label={`Explain ${e.name}`} onclick={() => (explaining = { name: e.name, path: e.path, group: e.is_dir ? 'Folder' : 'File', size: bytes(e.size), advice: 'none', why: '' })}>Explain</button>
            <button class="btn sm" aria-label={`Show ${e.name} in Finder`} onclick={() => invoke('reveal', { path: e.path }).catch((x) => (error = String(x)))}>Show</button>
            {#if e.stays}<span class="sub stays">Protected</span>{:else}<button class="btn sm" aria-label={`Move ${e.name} to the Trash`} onclick={() => (asking = e)}>Trash</button>{/if}
          </div>
        {:else}<div class="empty">{entries.length ? `Nothing here matches “${find}”.` : 'This folder is empty.'}</div>{/each}
      </div>
    </div>
  {/if}
</div>
{#if picked.length && !busy}
  <div class="foot">
    <div class="grow"><b>{picked.length} selected · {bytes(picked.reduce((n, e) => n + e.size, 0))}</b><div class="sub">You can put things back from History.</div></div>
    <button class="btn" onclick={() => (marked = [])}>Clear selection</button>
    <button class="btn primary" onclick={() => (several = picked.map((e) => ({ ...e, group: data.path, checked: true })))}>Review</button>
  </div>
{/if}
{#if several}
  <Review title="Review before you move to the Trash" items={several} warn="Check that you do not need these. They go to the Trash, and you can put them back from History until you empty it." yes="Move to Trash"
    ok={() => trash(several.filter((e) => e.checked))} cancel={() => (several = null)} />
{/if}
{#if asking}
  <Confirm title={`Move ${asking.name} to the Trash?`}
    body={`${asking.path} (${bytes(asking.size)}). Check that you do not need it. You can put it back from History.`}
    yes="Move to Trash" ok={() => trash([asking])} cancel={() => (asking = null)} />
{/if}
{#if explaining}<Explain subject={explaining} close={() => (explaining = null)} />{/if}
