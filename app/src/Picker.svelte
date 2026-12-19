<script>
  // Scan, tick, confirm, move to the Trash. Used by Clean, Project junk, Installers, Dev & AI, Slim and Uninstall.
  import { invoke } from '@tauri-apps/api/core';
  import { scanOf, runScan, cancelScan } from './store.svelte.js';
  import { finished } from './results.svelte.js';
  import { bytes, found as removable } from './format.js';
  import { begin } from './progress.svelte.js';
  import Review from './Review.svelte';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import Explain from './Explain.svelte';
  import Segmented from './Segmented.svelte';

  let {
    id, title, intro, scanning = 'Scanning…', start = 'Start scan', verb = 'Move to Trash',
    command = 'scan', args = { kind: id }, run = null, onDone = null, back = null, tabs = null,
    undo = 'You can put things back from History.',
    warn = 'They go to the Trash. You can put them back until you empty it.',
  } = $props();

  let s = $derived(scanOf(id));
  let asking = $state(null);
  let explaining = $state(null);
  let working = $state(false);
  const locked = (i) => i.advice === 'keep';
  let items = $derived(s.items ?? []);
  let filter = $state('all');
  let find = $state('');
  let limit = $state(200);
  let shown = $derived.by(() => {
    const q = find.trim().toLowerCase();
    return items
      .filter((i) => (filter === 'all' || i.advice === filter) && (!q || `${i.name} ${i.group} ${i.path}`.toLowerCase().includes(q)))
      .sort((a, b) => locked(a) - locked(b) || (id === 'leftovers' ? a.group.localeCompare(b.group) : 0) || b.size - a.size);
  });
  let open = $derived(shown.filter((i) => !locked(i)));
  let picked = $derived(items.filter((i) => i.checked && !locked(i)));
  let total = $derived(picked.reduce((n, i) => n + i.size, 0));
  let found = $derived(removable(items));
  const WORD = { safe: ['s', 'Safe'], check: ['c', 'Check'], keep: ['k', 'Kept'] };

  const scan = () => runScan(id, command, args);
  // Cancelling a first scan leaves nothing to show, so go back where it started.
  const cancel = () => { cancelScan(id); if (!s.items) back?.(); };
  const leave = () => { if (s.busy) cancelScan(id); back(); };
  const tick = (list, on) => { for (const i of list) if (!locked(i)) i.checked = on; };

  async function go() {
    const paths = asking.filter((i) => i.checked).map((i) => i.path);
    asking = null;
    working = true;
    s.error = '';
    s.note = '';
    begin(id);
    try {
      let failed = [];
      let gone = new Set(paths);
      if (run) {
        const detail = await run(paths);
        // Anything after the count is a list of apps that could not be slimmed.
        finished({ title: 'Slimming finished', detail, trash: true, bad: !/^Slimmed \d+\. $/.test(detail) });
      }
      else {
        const r = await invoke('remove', { kind: id, paths, label: title });
        failed = r.failed;
        const kept = new Set(failed.map((f) => f.path));
        gone = new Set(paths.filter((p) => !kept.has(p)));
        finished({
          title: !r.count ? 'Nothing was removed' : verb === 'Uninstall' ? 'Uninstalled' : 'Moved to the Trash',
          detail: `${r.count} ${r.count === 1 ? 'item' : 'items'} (${bytes(r.bytes)}) moved to the Trash. Space is freed once you empty it.`,
          failed, trash: true,
        });
      }
      s.items = items.filter((i) => !gone.has(i.path));
      s.failed = failed;
      onDone?.();
    } catch (e) {
      s.error = String(e);
    }
    working = false;
  }
</script>

<div class="head">
  <div>
    <h1>{title}</h1>
    <div class="lead">{s.items && !s.busy ? `${bytes(found)} found in ${items.length} ${items.length === 1 ? 'item' : 'items'}.` : intro}</div>
  </div>
  <div class="actions">
    {@render tabs?.()}
    {#if back}<button class="btn" onclick={leave}>Back</button>{/if}
    {#if s.items && !s.busy}<button class="btn" onclick={scan}>Rescan</button>{/if}
  </div>
</div>

{#if s.items && items.length && !s.busy && !working}
  <div class="bar-top">
    <div class="tools">
    <Segmented label="Show which items" value={filter} options={[['all', 'All'], ['safe', 'Safe'], ['check', 'Check first'], ['keep', 'Kept']]} onchange={(v) => (filter = v)} />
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
    <div class="center">
      <h2>Ready when you are</h2>
      <div class="sub">Scanning only looks. Nothing is removed until you say so.</div>
      <button class="btn primary" onclick={scan}>{start}</button>
    </div>
  {:else if !items.length}
    <div class="center"><h2>Nothing found</h2><div class="sub">There is nothing to remove here.</div></div>
  {:else}
    <div class="card">
      <div class="trow th">
        <Check label="Select all shown" disabled={!open.length} checked={open.length > 0 && open.every((i) => i.checked)}
          some={open.some((i) => i.checked)} onchange={(on) => tick(open, on)} />
        <span>Item</span><span>Group</span><span>Advice</span><span class="num">Size</span><span></span><span></span>
      </div>
      {#each shown.slice(0, limit) as item (item.path)}
        <div class="trow">
          <Check label={item.name} disabled={locked(item)} checked={item.checked && !locked(item)} onchange={(on) => (item.checked = on)} />
          <div class="name"><b>{item.name}</b><div class="sub">{item.why}</div><div class="sub trunc" title={item.path}>{item.path}</div></div>
          <span class="sub">{item.group}</span>
          <span><i class="tag {WORD[item.advice][0]}">{WORD[item.advice][1]}</i></span>
          <span class="num">{item.size ? bytes(item.size) : '—'}</span>
          <button class="btn sm" aria-label={`Explain ${item.name}`} onclick={() => (explaining = { name: item.name, path: item.path, group: item.group, size: bytes(item.size), advice: WORD[item.advice][1], why: item.why })}>Explain</button>
          <button class="btn sm" aria-label={`Show ${item.name} in Finder`} onclick={() => invoke('reveal', { path: item.path }).catch((e) => (s.error = String(e)))}>Show</button>
        </div>
      {:else}
        <div class="empty">Nothing matches.</div>
      {/each}
    </div>
    {#if shown.length > limit}<button class="btn" onclick={() => (limit += 200)}>Show more ({shown.length - limit} left)</button>{/if}
  {/if}
</div>

{#if s.items && items.length && !s.busy && !working}
  <div class="foot">
    <div class="grow">
      <b>{picked.length} selected · {bytes(total)}</b>
      <div class="sub">{undo}</div>
    </div>
    <button class="btn" disabled={!picked.length} onclick={() => tick(items, false)}>Clear selection</button>
    <button class="btn primary" disabled={!picked.length} onclick={() => (asking = [...picked])}>{id === 'leftovers' ? 'Review uninstall' : 'Review'}</button>
  </div>
{/if}

{#if asking}
  <Review title={`Review before you ${verb === 'Uninstall' ? 'uninstall' : verb === 'Move to Trash' ? 'move to the Trash' : 'continue'}`}
    items={asking} {warn} yes={verb} ok={go} cancel={() => (asking = null)} />
{/if}
{#if explaining}<Explain subject={explaining} close={() => (explaining = null)} />{/if}
