<script>
  // Scan, tick, confirm, move to the Trash. Used by Clean, Project junk, Installers, Dev & AI, Slim and Uninstall.
  import { invoke } from '@tauri-apps/api/core';
  import { scanOf, runScan, settings } from './store.svelte.js';
  import { bytes } from './format.js';
  import Confirm from './Confirm.svelte';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';

  let {
    id, title, intro, scanning = 'Scanning…', start = 'Start scan', verb = 'Move to Trash',
    command = 'scan', args = { kind: id }, run = null, onDone = null, back = null,
    undo = 'You can put things back from History.',
    warn = 'They go to the Trash. You can put them back until you empty it.',
  } = $props();

  let s = $derived(scanOf(id));
  let asking = $state(false);
  let working = $state(false);
  const locked = (i) => i.advice === 'keep';
  let items = $derived(s.items ?? []);
  let groups = $derived([...new Set(items.map((i) => i.group))]);
  let shown = $derived(items.filter((i) => i.group === s.cat));
  let picked = $derived(items.filter((i) => i.checked && !locked(i)));
  let total = $derived(picked.reduce((n, i) => n + i.size, 0));
  let found = $derived(items.filter((i) => !locked(i)).reduce((n, i) => n + i.size, 0));
  const WORD = { safe: ['s', 'Safe'], check: ['c', 'Check'], keep: ['k', 'Keep'] };

  const scan = () => runScan(id, command, args);
  function tickGroup(group, on) {
    for (const i of items) if (i.group === group && !locked(i)) i.checked = on;
  }

  async function go() {
    asking = false;
    working = true;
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
    <div class="sub">{s.items && !s.busy ? `${bytes(found)} found in ${items.length} items.` : intro}</div>
  </div>
  <div class="seg">
    {#if back}<button class="btn soft sm" onclick={back}>Back</button>{/if}
    {#if s.items && !s.busy}<button class="btn soft sm" onclick={scan}>Rescan</button>{/if}
  </div>
</div>

{#if s.error}<div class="advice c" role="alert">{s.error}</div>{/if}
{#if s.note}<div class="guard" role="status">{s.note}</div>{/if}
{#each s.failed.slice(0, 4) as f}<div class="advice c">{f.path}: {f.reason}</div>{/each}

{#if s.busy}
  <Busy text={scanning} />
{:else if working}
  <Busy text="Working…" sub="Please leave Cleanflow open." />
{:else if !s.items}
  <div class="center">
    <h2>Ready when you are</h2>
    <div class="sub">Scanning only looks. Nothing is removed until you say so.</div>
    <button class="btn" onclick={scan}>{start}</button>
  </div>
{:else if !items.length}
  <div class="center"><h2>Nothing found</h2><div class="sub">There is nothing to remove here.</div></div>
{:else}
  <div class="split">
    {#if groups.length > 1}
      <div class="card glass cats">
        {#each groups as g}
          {@const mine = items.filter((i) => i.group === g)}
          <div class="cat" class:sel={s.cat === g}>
            <Check label={`Select all in ${g}`} checked={mine.filter((i) => !locked(i)).length > 0 && mine.filter((i) => !locked(i)).every((i) => i.checked)}
              some={mine.some((i) => i.checked)} onchange={(on) => tickGroup(g, on)} />
            <button class="plain" onclick={() => (s.cat = g)}><b>{g}</b><em>{bytes(mine.reduce((n, i) => n + i.size, 0))}</em></button>
          </div>
        {/each}
      </div>
    {/if}
    <div class="card glass detail">
      {#each groups.length > 1 ? shown : items as item (item.path)}
        <div class="file">
          <Check label={item.name} disabled={locked(item)} checked={item.checked} onchange={(on) => (item.checked = on)} />
          <i class="tag {WORD[item.advice][0]}">{WORD[item.advice][1]}</i>
          <span>{item.name}<small>{item.why}</small><small class="where">{item.path}</small></span>
          <b>{item.size ? bytes(item.size) : '—'}</b>
          <button class="btn soft sm" onclick={() => invoke('reveal', { path: item.path }).catch((e) => (s.error = String(e)))}>Show</button>
        </div>
      {/each}
    </div>
  </div>
  <div class="dock">
    <div class="tot"><b>{bytes(total)}</b><span>selected</span></div>
    <span class="sub">{settings.practice ? 'Practice mode is on: nothing will change.' : undo}</span>
    <span class="gap"></span>
    <button class="btn" disabled={!picked.length} onclick={() => (asking = true)}>{verb}</button>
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
