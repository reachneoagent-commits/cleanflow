<script>
  // Scan, tick, confirm, move to the Trash. Used by Clean, Project junk, Installers, Dev & AI, Slim and Uninstall.
  import { invoke } from '@tauri-apps/api/core';
  import { scanOf, runScan, settings } from './store.svelte.js';
  import { bytes, found as removable } from './format.js';
  import { begin } from './progress.svelte.js';
  import Confirm from './Confirm.svelte';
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
  let asking = $state(false);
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
      .sort((a, b) => locked(a) - locked(b) || b.size - a.size);
  });
  let open = $derived(shown.filter((i) => !locked(i)));
  let picked = $derived(items.filter((i) => i.checked && !locked(i)));
  let total = $derived(picked.reduce((n, i) => n + i.size, 0));
  let found = $derived(removable(items));
  const WORD = { safe: ['s', 'Safe'], check: ['c', 'Check'], keep: ['k', 'Kept'] };

  const scan = () => runScan(id, command, args);
  const tick = (list, on) => { for (const i of list) if (!locked(i)) i.checked = on; };

  async function go() {
    asking = false;
    working = true;
    begin(id);
    const paths = picked.map((i) => i.path);
    try {
      let note;
      let failed = [];
      if (run) note = await run(paths);
      else {
        const r = await invoke('remove', { kind: id, paths, label: title });
        failed = r.failed;
        note = r.practice
          ? `Practice mode: ${r.count} items (${bytes(r.bytes)}) would move to the Trash. Nothing changed.`
          : `Moved ${r.count} items (${bytes(r.bytes)}) to the Trash. Space is freed once you empty it.`;
      }
      if (!settings.practice) {
        const kept = new Set(failed.map((f) => f.path));
        s.items = items.filter((i) => !paths.includes(i.path) || kept.has(i.path));
        onDone?.();
      }
      s.note = note;
      s.failed = failed;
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
    {#if back}<button class="btn" onclick={back}>Back</button>{/if}
    {#if s.items && !s.busy}<button class="btn" onclick={scan}>Rescan</button>{/if}
  </div>
</div>

<div class="content">
  {#if s.error}<div class="advice" role="alert">{s.error}</div>{/if}
  {#if s.note}<div class="guard" role="status">{s.note}</div>{/if}
  {#each s.failed.slice(0, 4) as f}<div class="advice">{f.path}: {f.reason}</div>{/each}

  {#if s.busy}
    <Busy task={id} text={scanning} />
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
    <div class="tools">
      <Segmented label="Show which items" value={filter} options={[['all', 'All'], ['safe', 'Safe'], ['check', 'Check first'], ['keep', 'Kept']]} onchange={(v) => (filter = v)} />
      <span class="grow"></span>
      <input class="search" placeholder="Search items" aria-label="Search items" bind:value={find} />
    </div>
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
      <div class="sub">{settings.practice ? 'Practice mode is on: nothing will change.' : undo}</div>
    </div>
    <button class="btn" disabled={!picked.length} onclick={() => tick(items, false)}>Clear selection</button>
    <button class="btn primary" disabled={!picked.length} onclick={() => (asking = true)}>{verb}</button>
  </div>
{/if}

{#if asking}
  <Confirm
    title={`${verb}: ${picked.length} ${picked.length === 1 ? 'item' : 'items'}, ${bytes(total)}?`}
    body={settings.practice
      ? 'Practice mode is on, so this only shows what would happen. You can turn it off in Settings.'
      : warn}
    yes={verb} ok={go} cancel={() => (asking = false)} />
{/if}
{#if explaining}<Explain subject={explaining} close={() => (explaining = null)} />{/if}
