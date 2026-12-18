<script>
  import { invoke } from '@tauri-apps/api/core';
  import { bytes } from './format.js';
  let { back } = $props();
  let entries = $state(null);
  let note = $state('');
  const load = () => invoke('history').then((h) => (entries = h)).catch((e) => (note = String(e)));
  load();
  async function putBack(id) {
    try {
      note = await invoke('put_back', { id });
    } catch (e) {
      note = String(e);
    }
  }
  const size = (e) => e.items.reduce((n, i) => n + i.size, 0);
</script>

<div class="head"><h1>History</h1><div class="seg">
  <button class="btn soft sm" onclick={back}>Back</button>
  <button class="btn soft sm" onclick={() => invoke('open_trash')}>Open Trash</button>
</div></div>
{#if note}<div class="guard" role="status">{note}</div>{/if}
<div class="list">
  {#each entries ?? [] as e (e.id)}
    <div class="row"><span class="grow"><b>{e.label} · {e.items.length} items · {bytes(size(e))}</b>
      <div class="sub">{new Date(e.id).toLocaleString()} · {e.items[0].from}</div></span>
      <button class="btn soft sm" onclick={() => putBack(e.id)}>Put back</button></div>
  {:else}<div class="sub">Nothing has been moved to the Trash yet.</div>{/each}
</div>
