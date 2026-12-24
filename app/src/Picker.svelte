<script>
  // Scan, tick, confirm, move to the Trash. Used by Clean, Old project files, Developer & AI and Uninstall.
  import { invoke } from '@tauri-apps/api/core';
  import { scanOf, runScan, cancelScan, since, clock, STALE, keep } from './store.svelte.js';
  import { finished } from './results.svelte.js';
  import { bytes, found as removable } from './format.js';
  import { begin } from './progress.svelte.js';
  import Review from './Review.svelte';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import Explain from './Explain.svelte';
  import Segmented from './Segmented.svelte';
  import Stage from './Stage.svelte';
  import { ART } from './art.js';
  import Where from './Where.svelte';

  let {
    id, title, intro, scanning = 'Scanning…', start = 'Scan', verb = 'Move to Trash',
    command = 'scan', args = { kind: id }, onDone = null, back = null, tabs = null, ask = false, onAsk = null, stay = false,
    undo = 'You can put things back from History.',
    warn = 'They go to the Trash. You can put them back until you empty it.',
  } = $props();

  let s = $derived(scanOf(id));
  let asking = $state(null);
  let explaining = $state(null);
  let working = $derived(s.working);
  let stale = $derived(!!s.at && clock.now - s.at > STALE);
  // What Cleanflow will not remove is left out of the list. An uninstall says how many files that is.
  let items = $derived((s.items ?? []).filter((i) => i.advice !== 'keep'));
  let stays = $derived((s.items?.length ?? 0) - items.length);
  let filter = $state('all');
  let find = $state('');
  let where = $state('');
  let limit = $state(200);
  let shown = $derived.by(() => {
    const q = find.trim().toLowerCase();
    return items
      .filter((i) => (filter === 'all' || i.advice === filter) && (!where || i.group === where) && (!q || `${i.name} ${i.group} ${i.path}`.toLowerCase().includes(q)))
      .sort((a, b) => (args.targets?.length > 1 ? a.group.localeCompare(b.group) : 0) || b.size - a.size);
  });
  let picked = $derived(items.filter((i) => i.checked));
  let total = $derived(picked.reduce((n, i) => n + i.size, 0));
  let found = $derived(removable(items));
  // Large things that start unticked would otherwise be easy to miss.
  let waiting = $derived(id === 'leftovers' ? items.filter((i) => i.advice === 'check' && !i.checked) : []);
  let many = $derived(new Set(items.map((i) => i.group)).size > 1);
  const WORD = { safe: ['s', 'Safe'], check: ['c', 'Check'] };

  const scan = () => runScan(id, command, args);
  // Cancelling a first scan leaves nothing to show, so go back where it started.
  const cancel = () => { cancelScan(id); if (!s.items) back?.(); };
  // Asked to remove straight from a list: the review opens by itself, once, when the look is over.
  $effect(() => {
    if (!ask || s.busy || !s.items) return;
    onAsk?.();
    if (items.length) asking = [...items];
  });
  const leave = () => { if (s.busy) cancelScan(id); back(); };
  const tick = (list, on) => { for (const i of list) i.checked = on; };

  async function always(item) {
    try {
      await keep(item.path);
      s.items = s.items.filter((i) => i !== item && !i.path.startsWith(`${item.path}/`));
      finished({ title: 'Always kept', detail: `${item.name} won’t be suggested again. The list is in Settings.`, summary: false });
    } catch (e) {
      s.error = String(e);
    }
  }

  async function go() {
    const paths = asking.filter((i) => i.checked).map((i) => i.path);
    asking = null;
    s.working = true;
    s.error = '';
    s.note = '';
    begin(id);
    try {
      const r = await invoke('remove', { kind: id, paths, label: title });
      const failed = r.failed;
      const kept = new Set(failed.map((f) => f.path));
      const gone = new Set(paths.filter((p) => !kept.has(p)));
      finished({
        title: !r.count ? 'Nothing was removed' : verb === 'Uninstall' ? 'Uninstalled' : 'Moved to the Trash',
        detail: `${r.count} ${r.count === 1 ? 'item' : 'items'} (${bytes(r.bytes)}) moved to the Trash. Space is freed once you empty it.`,
        failed, trash: true, stay,
      });
      s.items = s.items.filter((i) => !gone.has(i.path));
      s.failed = failed;
      where = '';
      onDone?.(gone, items.length);
    } catch (e) {
      s.error = String(e);
    }
    s.working = false;
  }
</script>

<div class="head">
  {#if s.items && !s.busy}<img class="mini" src={ART[id]} alt="" />{/if}
  <div class="grow">
    <h1 class:vh={!s.items && !s.busy}>{title}</h1>
    <div class="lead" class:vh={!s.items && !s.busy}>{s.items && !s.busy ? `${bytes(found)} can go, in ${items.length} ${items.length === 1 ? 'place' : 'places'}. Scanned ${since(s.at)}.` : intro}</div>
  </div>
  <div class="actions">
    {@render tabs?.()}
    {#if back}<button class="btn" onclick={leave}>Back</button>{/if}
    {#if s.items && !s.busy && !working}<button class="btn" onclick={scan}>Rescan</button>{/if}
  </div>
</div>

{#if s.items && items.length && !s.busy && !working}
  <div class="bar-top">
    <div class="tools">
    <Segmented label="Show which items" value={filter} options={[['all', 'All'], ['safe', 'Safe'], ['check', 'Check first']]} onchange={(v) => (filter = v)} />
    <span class="grow"></span>
    <input class="search" placeholder="Search items" aria-label="Search items" bind:value={find} />
  </div>
  </div>
{/if}

<div class="content">
  {#if s.error}<div class="advice" role="alert">{s.error}</div>{/if}
  {#if s.note}<div class="guard" role="status">{s.note}</div>{/if}
  {#each s.failed.slice(0, 4) as f}<div class="advice bad">{f.path}: {f.reason}</div>{/each}

  {#if s.busy}
    <Busy task={id} text={scanning} {cancel} />
  {:else if working}
    <Busy task={id} text="Working…" sub="Please leave Cleanflow open." />
  {:else if !s.items}
    <Stage art={id} {title} text={`${intro} Scanning only looks.`} button={start} onclick={scan} />
  {:else if !items.length}
    <div class="center"><img class="float" src={ART.done} alt="" /><h2>All clear</h2><div class="sub">There is nothing to remove here.</div><button class="btn" onclick={scan}>Rescan</button></div>
  {:else}
    {#if waiting.length}
      <div class="advice between middle"><span>{bytes(waiting.reduce((n, i) => n + i.size, 0))} in {waiting.length} {waiting.length === 1 ? 'place is' : 'places are'} not ticked yet. Check that you do not need anything there.</span>
        <button class="btn sm" onclick={() => tick(waiting, true)}>Tick these too</button></div>
    {/if}
    {#if stays}<div class="sub">{stays} other {stays === 1 ? 'file is' : 'files are'} protected or shared with other apps, so {stays === 1 ? 'it stays' : 'they stay'}.</div>{/if}
    <div class="sorter" class:one={!many}>
      {#if many}<Where {items} picked={where} pick={(g) => (where = g)} {tick} />{/if}
      <div class="rows">
        <div class="row top-row">
          <Check label="Select all shown" disabled={!shown.length} checked={shown.length > 0 && shown.every((i) => i.checked)}
            some={shown.some((i) => i.checked)} onchange={(on) => tick(shown, on)} />
          <span class="grow">{where || 'Everything'}</span><span class="num">{bytes(removable(shown))}</span>
        </div>
        {#each shown.slice(0, limit) as item (item.path)}
          <div class="row">
            <Check label={item.name} checked={item.checked} onchange={(on) => (item.checked = on)} />
            <div class="grow"><b>{item.name}</b>
              <div class="sub">{item.why}</div>
              <button class="path trunc" title={`Show in Finder: ${item.path}`} onclick={() => invoke('reveal', { path: item.path }).catch((e) => (s.error = String(e)))}>{item.path}</button>
            </div>
            {#if item.advice !== 'safe'}<i class="tag {WORD[item.advice][0]}">{WORD[item.advice][1]}</i>{/if}
            <span class="num size">{item.size ? bytes(item.size) : '—'}</span>
            {#if id !== 'leftovers'}<button class="iconbtn" title="Always keep" aria-label={`Always keep ${item.name}`} onclick={() => always(item)}>
              <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l7 3v5c0 4.6-2.9 8.2-7 10-4.1-1.8-7-5.4-7-10V6l7-3zM9 12l2.2 2.2L15.2 10" /></svg></button>{/if}
            <button class="iconbtn" title="What is this?" aria-label={`What is ${item.name}?`} onclick={() => (explaining = { name: item.name, path: item.path, group: item.group, size: bytes(item.size), advice: WORD[item.advice][1], why: item.why })}>
              <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M9.6 9.3a2.5 2.5 0 0 1 4.9.7c0 1.6-2.5 2.2-2.5 3.6M12 17v.01" /></svg></button>
          </div>
        {:else}
          <div class="empty">Nothing matches.</div>
        {/each}
        {#if shown.length > limit}<button class="btn more" onclick={() => (limit += 200)}>Show more ({shown.length - limit} left)</button>{/if}
      </div>
    </div>
  {/if}
</div>

{#if s.items && items.length && !s.busy && !working}
  <div class="foot">
    <div class="grow">
      <b>{picked.length} selected · {bytes(total)}</b>
      <div class="sub">{stale ? 'This scan is over half an hour old. Rescan before you remove anything.' : undo}</div>
    </div>
    {#if picked.length}<button class="btn" onclick={() => tick(items, false)}>Clear selection</button>{/if}
    {#if stale}<button class="btn primary" onclick={scan}>Rescan</button>
    {:else}<button class="btn primary" disabled={!picked.length} onclick={() => (asking = [...picked])}>{verb === 'Uninstall' ? 'Review uninstall' : 'Review'}</button>{/if}
  </div>
{/if}

{#if asking}
  <Review title={`Review before you ${verb === 'Uninstall' ? 'uninstall' : verb === 'Move to Trash' ? 'move to the Trash' : 'continue'}`}
    items={asking} {warn} yes={verb} ok={go} cancel={() => (asking = null)} />
{/if}
{#if explaining}<Explain subject={explaining} close={() => (explaining = null)} />{/if}
