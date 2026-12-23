<script>
  // The Mac's own Trash: look, put back, delete some, or empty it.
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ART } from './art.js';
  import { bytes } from './format.js';
  import { looks, look, stopLook, place, since } from './store.svelte.js';
  import { begin } from './progress.svelte.js';
  import { finished } from './results.svelte.js';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import Confirm from './Confirm.svelte';
  import ListHead from './ListHead.svelte';

  const t = looks.trash;
  let find = $state('');
  let marked = $state([]);
  let asking = $state('');
  let error = $state('');

  // Without access macOS shows only what Cleanflow moved. Finder knows the rest but is slow, so it is asked on request.
  const load = (ask = false) => { error = ''; marked = []; return look('trash', () => invoke('trash_list', { ask })); };
  let all = $derived(t.data?.all);
  let items = $derived(t.data?.items ?? []);
  let shown = $derived(items.filter((i) => `${i.name} ${i.from ?? ''}`.toLowerCase().includes(find.trim().toLowerCase())));
  let picked = $derived(items.filter((i) => marked.includes(i.path)));
  let back = $derived(picked.filter((i) => i.from));
  const sum = (list) => list.reduce((n, i) => n + (i.size ?? 0), 0);
  // Finder does not know every size. Then the total is "at least".
  const total = (list) => { const n = sum(list); return n ? `${list.some((i) => i.size === null) ? 'at least ' : ''}${bytes(n)}` : ''; };
  const count = (n) => `${n} ${n === 1 ? 'item' : 'items'}`;

  async function run(what, work) {
    asking = '';
    error = '';
    place.binning = what;
    begin(what === 'Putting items back…' ? 'history' : 'trash');
    try { await work(); } catch (e) { error = String(e); }
    place.binning = '';
    const said = error;
    await load();
    error = said;
  }
  const empty = () => run('Emptying the Trash…', async () => {
    const [n, size, known] = [items.length, total(items), all];
    await invoke('trash_empty');
    finished({ title: 'Trash emptied', detail: known ? `${count(n)}${size ? ` (${size})` : ''} deleted for good.` : 'Everything in it was deleted for good.', stay: true });
  });
  const erase = () => run('Deleting…', async () => {
    const r = await invoke('trash_erase', { paths: picked.map((i) => i.path) });
    finished({ title: r.count ? 'Deleted' : 'Nothing was deleted', detail: `${count(r.count)} (${bytes(r.bytes)}) deleted for good.`, failed: r.failed, stay: true });
  });
  const putBack = () => run('Putting items back…', async () => {
    finished({ title: 'Put back', detail: await invoke('trash_back', { paths: back.map((i) => i.path) }), summary: false });
  });
  // The Trash changes outside Cleanflow too, so it is read again on every visit.
  untrack(() => { if (!t.busy && !place.binning) load(); });
</script>

<div class="head">
  <img class="mini" src={ART.trash} alt="" />
  <div class="grow"><h1>Trash</h1><div class="lead">{t.data && !t.busy ? (items.length ? `${count(items.length)}${all ? '' : ' moved by Cleanflow'}${total(items) ? `, ${total(items)}` : ''}. Read ${since(t.at)}.` : 'What is waiting to be deleted.') : 'What is waiting to be deleted.'}</div></div>
  <div class="actions">
    <button class="btn" onclick={() => invoke('open_trash').catch((e) => (error = String(e)))}>Open in Finder</button>
    {#if !t.busy && !place.binning}<button class="btn" onclick={() => load()}>Refresh</button>{/if}
    {#if t.data && (items.length || !all) && !t.busy && !place.binning}<button class="btn primary" onclick={() => (asking = 'empty')}>Empty Trash</button>{/if}
  </div>
</div>
{#if items.length && !t.busy && !place.binning}
  <div class="bar-top"><input class="search" type="search" placeholder="Search the Trash" aria-label="Search the Trash" bind:value={find} /></div>
{/if}
<div class="content">
  {#if error || t.error}<div class="advice" role="alert">{error || t.error}</div>{/if}
  {#if place.binning}
    <Busy task={place.binning === 'Putting items back…' ? 'history' : 'trash'} text={place.binning} sub={place.binning.startsWith('Emptying') ? 'Finder does this, and it may ask you once more.' : 'Please leave Cleanflow open.'} />
  {:else if t.busy}
    <Busy task="trash" text="Looking in the Trash…" sub="Finder can take a minute, and is busy until it answers." cancel={() => stopLook('trash')} />
  {:else if !t.data}
    <div class="center"><h2>{t.error ? 'The Trash could not be read' : 'Stopped'}</h2><button class="btn primary" onclick={() => load()}>Try again</button></div>
  {:else}
    {#if !t.data.open}
      <div class="card pad private">
        <div class="grow"><b>{all ? 'Some details are missing' : 'This shows only what Cleanflow moved'}</b>
          <div class="sub">macOS keeps the Trash private. With Full Disk Access, Cleanflow shows everything at once, with sizes, and can delete single items.</div></div>
        {#if !all}<button class="btn sm" onclick={() => load(true)}>Ask Finder for the rest</button>{/if}
        <button class="btn sm" onclick={() => invoke('open_disk_access').catch((e) => (error = String(e)))}>Open settings</button></div>
    {/if}
    {#if !items.length}
      <div class="center">{#if all}<img class="float" src={ART.done} alt="" /><h2>The Trash is empty</h2>{:else}<img class="float" src={ART.trash} alt="" /><h2>Nothing from Cleanflow in the Trash</h2><div class="sub">There may be other things in it.</div>{/if}</div>
    {:else}
    <div class="card list">
      <ListHead what="items" shown={shown.length} total={items.length} ticked={shown.filter((i) => marked.includes(i.path)).length} size={total(shown)}
        onchange={(on) => { const ids = shown.map((i) => i.path); marked = on ? [...new Set([...marked, ...ids])] : marked.filter((p) => !ids.includes(p)); }} />
      {#each shown as i (i.path)}
        <div class="line app"><Check label={`Select ${i.name}`} checked={marked.includes(i.path)} onchange={(on) => (marked = on ? [...marked, i.path] : marked.filter((p) => p !== i.path))} />
          <span class="grow"><b class="trunc">{i.name}</b>{#if i.from}<div class="sub trunc" title={i.from}>From {i.from}</div>{/if}</span>
          <span class="num">{i.size === null ? '—' : bytes(i.size)}</span></div>
      {:else}<div class="empty">Nothing in the Trash matches “{find}”.</div>{/each}
    </div>
    {/if}
  {/if}
</div>
{#if picked.length && !t.busy && !place.binning}
  <div class="foot">
    <div class="grow"><b>{picked.length} selected{total(picked) ? ` · ${total(picked)}` : ''}</b>
      <div class="sub">{back.length === picked.length ? 'All of these can go back where they were.' : back.length ? `${back.length} of these can go back where they were.` : 'Only things Cleanflow moved can be put back from here. Use Finder for the rest.'}</div></div>
    <button class="btn" onclick={() => (marked = [])}>Clear selection</button>
    <button class="btn" disabled={!back.length} onclick={putBack}>Put back</button>
    {#if t.data.open}<button class="btn primary" onclick={() => (asking = 'erase')}>Delete for good</button>{/if}
  </div>
{/if}
{#if asking === 'empty'}
  <Confirm title="Empty the Trash?" body={`${all ? `${count(items.length)}${total(items) ? ` (${total(items)})` : ''} will be deleted for good` : 'Everything in the Trash will be deleted for good, not only what is listed here'}, along with anything in the Trash of connected drives. You can’t undo this.`} yes="Empty Trash" ok={empty} cancel={() => (asking = '')} />
{:else if asking === 'erase'}
  <Confirm title={`Delete ${count(picked.length)} for good?`} body={`${picked.slice(0, 3).map((i) => i.name).join(', ')}${picked.length > 3 ? ` and ${picked.length - 3} more` : ''}. You can’t undo this.`} yes="Delete for good" ok={erase} cancel={() => (asking = '')} />
{/if}
