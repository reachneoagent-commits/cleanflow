<script>
  // Time Machine's local snapshots. They can't go to the Trash, so deleting always asks first.
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ART } from './art.js';
  import { bytes } from './format.js';
  import { looks, look, place, since } from './store.svelte.js';
  import { begin } from './progress.svelte.js';
  import { finished } from './results.svelte.js';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import Confirm from './Confirm.svelte';
  import ListHead from './ListHead.svelte';

  const slot = looks.snapshots;
  let find = $state('');
  let marked = $state([]);
  let asking = $state(false);
  let error = $state('');
  const load = () => { error = ''; marked = []; return look('snapshots', () => invoke('snapshots')); };
  // They come and go by themselves, so they are read again on every visit.
  untrack(() => { if (!slot.busy && !place.thinning) load(); });

  // 2026-12-23-130412
  const when = (d) => new Date(+d.slice(0, 4), d.slice(5, 7) - 1, +d.slice(8, 10), +d.slice(11, 13), +d.slice(13, 15), +d.slice(15, 17));
  const day = (t) => {
    const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(t).setHours(0, 0, 0, 0)) / 864e5);
    return `${days === 0 ? 'Today' : days === 1 ? 'Yesterday' : t.toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}, ${t.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}`;
  };
  const ago = (t) => { const h = Math.floor((Date.now() - t) / 36e5); return h < 1 ? 'Less than an hour ago' : h < 24 ? `${h} ${h === 1 ? 'hour' : 'hours'} ago` : `${Math.floor(h / 24)} ${h < 48 ? 'day' : 'days'} ago`; };
  let all = $derived((slot.data ?? []).map((s) => {
    if (!s.date) return { id: s.name, name: s.owner, sub: `Made by ${s.owner}. Only that app can remove it.`, other: true };
    const t = when(s.date);
    return { id: s.date, name: day(t), sub: ago(t), t, find: `${day(t)} ${t.toLocaleDateString()} ${s.date}` };
  }).sort((a, b) => !!a.other - !!b.other || b.t - a.t));
  let shown = $derived(all.filter((s) => (s.find ?? s.name).toLowerCase().includes(find.trim().toLowerCase())));
  let ids = $derived(shown.filter((s) => !s.other).map((s) => s.id));
  let ticked = $derived(ids.filter((i) => marked.includes(i)).length);
  const many = (n) => `${n} ${n === 1 ? 'snapshot' : 'snapshots'}`;

  async function erase() {
    asking = false;
    place.thinning = true;
    begin('snapshots');
    let bad = '';
    try {
      const r = await invoke('snapshots_delete', { dates: [...marked] });
      finished({ title: r.count ? `${many(r.count)} deleted` : 'Nothing was deleted', failed: r.failed, stay: true,
        detail: r.count ? `${r.bytes > 1e8 ? `Your Mac has ${bytes(r.bytes)} more free space than before.` : 'macOS can take a few minutes to give the space back.'} Backups on your Time Machine drive were not touched.` : 'macOS did not delete them.' });
    } catch (e) {
      bad = String(e);
    }
    place.thinning = false;
    await load();
    error = bad;
  }
</script>

{#if all.length && !slot.busy && !place.thinning}
  <div class="bar-top"><input class="search" type="search" placeholder="Search by date" aria-label="Search snapshots by date" bind:value={find} /><span class="grow"></span><button class="btn" title={`Looked ${since(slot.at)}`} onclick={load}>Refresh</button></div>
{/if}
<div class="content">
  {#if error || slot.error}<div class="advice" role="alert">{error || slot.error}</div>{/if}
  {#if place.thinning}<Busy task="snapshots" text="Deleting snapshots…" sub="Please leave Cleanflow open." />
  {:else if slot.busy && !slot.data}<Busy task="snapshots" text="Looking for snapshots…" />
  {:else if !slot.data}<div class="center"><h2>That did not work</h2><button class="btn primary" onclick={load}>Try again</button></div>
  {:else if !all.length}
    <div class="center"><img class="float" src={ART.done} alt="" /><h2>No snapshots</h2><div class="sub">None are using space on this Mac right now.</div><button class="btn" onclick={load}>Refresh</button></div>
  {:else}
    <div class="card pad private"><div class="grow"><b>You rarely need to do this</b><div class="sub">macOS removes Time Machine’s snapshots by itself after about a day, or sooner when space runs low. Delete them only if you need the space now. macOS doesn’t say how big each one is.</div></div></div>
    <div class="card list">
      <ListHead what="snapshots" shown={shown.length} total={all.length} ticked={ids.length && ticked === ids.length ? shown.length : ticked} onchange={(v) => (marked = v ? [...new Set([...marked, ...ids])] : marked.filter((m) => !ids.includes(m)))} />
      {#each shown as s (s.id)}
        <div class="line app"><Check label={`Select ${s.name}`} disabled={s.other} checked={marked.includes(s.id)} onchange={(v) => (marked = v ? [...marked, s.id] : marked.filter((m) => m !== s.id))} />
          <span class="grow"><b class="trunc">{s.name}</b><div class="sub trunc">{s.sub}</div></span>{#if s.other}<em class="tag k">Not ours to remove</em>{/if}</div>
      {:else}<div class="empty">No snapshot matches “{find}”.</div>{/each}
    </div>
  {/if}
</div>
{#if marked.length && !slot.busy && !place.thinning}
  <div class="foot"><div class="grow"><b>{many(marked.length)} selected</b><div class="sub">These can’t go to the Trash. Deleting is permanent.</div></div>
    <button class="btn" onclick={() => (marked = [])}>Clear selection</button><button class="btn primary" onclick={() => (asking = true)}>Delete for good</button></div>
{/if}
{#if asking}<Confirm title={`Delete ${many(marked.length)} for good?`} body="You won’t be able to go back to how your files were at those times. Backups on your Time Machine drive stay. You can’t undo this." yes="Delete for good" ok={erase} cancel={() => (asking = false)} />{/if}
