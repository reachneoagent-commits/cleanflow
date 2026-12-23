<script>
  import { invoke } from '@tauri-apps/api/core';
  import { bytes } from './format.js';
  import { begin } from './progress.svelte.js';
  import Busy from './Busy.svelte';
  import { finished } from './results.svelte.js';
  let { back, trash } = $props();
  let entries = $state(null);
  let note = $state('');
  let find = $state('');
  let shown = $derived((entries ?? []).filter((e) => `${e.label} ${e.items.map((i) => i.from).join(' ')}`.toLowerCase().includes(find.trim().toLowerCase())));
  const load = () => invoke('history').then((h) => (entries = h)).catch((e) => (note = String(e)));
  load();
  let working = $state(false);
  async function putBack(id) {
    if (working) return;
    working = true;
    begin('history');
    try {
      finished({ title: 'Put back', detail: await invoke('put_back', { id }), summary: false });
      note = '';
      await load();
    } catch (e) {
      note = String(e);
    }
    working = false;
  }
  const size = (e) => e.items.reduce((n, i) => n + i.size, 0);
</script>

<div class="head">
  <div><h1>History</h1><div class="lead">What Cleanflow moved to the Trash.</div></div>
  <div class="actions">
    <button class="btn" onclick={back}>Back</button>
    <button class="btn" onclick={trash}>See the Trash</button>
  </div>
</div>
{#if entries?.length}<div class="bar-top"><input class="search" type="search" placeholder="Search history" aria-label="Search history" bind:value={find} /></div>{/if}
<div class="content">
  {#if working}<div style="display:flex;min-height:200px"><Busy task="history" text="Putting items back…" sub="Please leave Cleanflow open." /></div>{/if}
  {#if note}<div class="guard" role="status">{note}</div>{/if}
  <div class="card list">
    {#each shown as e (e.id)}
      <div class="line"><span class="grow"><b>{e.label} · {e.items.length} {e.items.length === 1 ? 'item' : 'items'} · {bytes(size(e))}</b>
        <div class="sub">{new Date(e.id).toLocaleString()} · {e.items[0].from}</div></span>
        {#if e.left}<button class="btn sm" onclick={() => putBack(e.id)}>Put back</button>{:else}<span class="sub">No longer in the Trash</span>{/if}</div>
    {:else}<div class="empty">{find ? `Nothing matches “${find}”.` : 'Nothing has been moved to the Trash yet.'}</div>{/each}
  </div>
</div>
