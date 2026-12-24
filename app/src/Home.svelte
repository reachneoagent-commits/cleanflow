<script>
  // One scan, one tile for each area, one button for what is safe.
  import { invoke } from '@tauri-apps/api/core';
  import { ART } from './art.js';
  import Orb from './Orb.svelte';
  import Stage from './Stage.svelte';
  import { scanOf, looks, since } from './store.svelte.js';
  import { progress, begin } from './progress.svelte.js';
  import { finished } from './results.svelte.js';
  import { AREAS, smart, smartScan, smartCancel, removable, safeNow, sum } from './smart.svelte.js';
  import { bytes, found } from './format.js';
  import Review from './Review.svelte';
  import Busy from './Busy.svelte';
  let { data, go } = $props();

  let disk = $derived(data?.disks?.find((d) => d.mount === '/') ?? data?.disks?.[0]);
  let free = $derived(disk ? disk.total - disk.used : NaN);
  let trash = $derived(data?.trash_size ?? 0);
  let holders = $state([]);
  const look = () => invoke('snapshots').then((s) => (holders = [...new Set(s.map((x) => x.owner))])).catch(() => {});
  look();

  let any = $derived(AREAS.some((a) => scanOf(a.id).items));
  let all = $derived(sum(removable()));
  let safe = $derived(safeNow());
  let left = $derived((looks.removed.data ?? []).reduce((n, g) => n + g.size, 0));
  let troubles = $derived(AREAS.filter((a) => scanOf(a.id).error));
  let asking = $state(null);
  let error = $state('');
  let telling = $state(false);
  // Finished areas, plus how far the long one is.
  let part = $derived.by(() => {
    const over = AREAS.filter((a) => scanOf(a.id).items && !scanOf(a.id).busy).length + (looks.removed.data ? 1 : 0);
    const p = progress.clean;
    return Math.min(0.98, (over + (scanOf('clean').busy && p?.total ? p.done / p.total : 0)) / 5);
  });

  const line = (id) => {
    const s = scanOf(id);
    if (s.busy) return progress[id]?.step || '';
    if (s.error) return 'Could not scan';
    if (!s.items) return smart.busy ? 'Waiting' : '';
    const n = s.items.filter((i) => i.advice !== 'keep').length;
    return n ? `${n.toLocaleString()} ${n === 1 ? 'item' : 'items'}` : 'Nothing to remove';
  };
  const LOOK = { clean: 'Looking for junk…', devai: 'Measuring developer tools…', purge: 'Looking for old builds…', installers: 'Looking for installers…', gone: 'Looking for deleted apps…' };
  // The long scan runs beside the short ones, so the short ones take the light in turn and it gets the rest.
  let lit = $derived(!smart.busy ? '' : AREAS.slice(1).find((a) => scanOf(a.id).busy)?.id ?? (looks.removed.busy ? 'gone' : scanOf('clean').busy ? 'clean' : ''));
  const at = (id) => { const p = progress[id === 'gone' ? 'removed' : id]; return (p?.detail || p?.step || '').split('/').filter(Boolean).at(-1) ?? ''; };
  let tiles = $derived([
    ...AREAS.map((a) => ({ ...a, busy: scanOf(a.id).busy, size: scanOf(a.id).items && !scanOf(a.id).busy ? found(scanOf(a.id).items) : null, line: line(a.id), open: () => go(a.id) })),
    { id: 'gone', name: 'App leftovers', what: 'Files left by apps you removed', busy: looks.removed.busy, size: looks.removed.data && !looks.removed.busy ? left : null, open: () => go('apps', 'removed'),
      line: looks.removed.busy ? '' : looks.removed.data ? `${looks.removed.data.length} ${looks.removed.data.length === 1 ? 'app' : 'apps'}` : smart.busy ? 'Waiting' : '' },
  ]);

  async function clean() {
    const list = asking.filter((i) => i.checked);
    asking = null;
    error = '';
    let [count, size, failed] = [0, 0, []];
    for (const { id, name } of AREAS) {
      const paths = list.filter((i) => i.area === id).map((i) => i.path);
      if (!paths.length) continue;
      smart.working = id;
      begin(id);
      try {
        const r = await invoke('remove', { kind: id, paths, label: name });
        count += r.count;
        size += r.bytes;
        failed = [...failed, ...r.failed];
        const kept = new Set(r.failed.map((f) => f.path));
        const gone = new Set(paths.filter((p) => !kept.has(p)));
        // The same folder may be listed by more than one area.
        for (const a of AREAS) {
          const s = scanOf(a.id);
          if (s.items) s.items = s.items.filter((i) => !gone.has(i.path));
        }
      } catch (e) {
        failed.push({ path: name, reason: String(e) });
      }
    }
    smart.working = '';
    look();
    finished({
      title: count ? 'Moved to the Trash' : 'Nothing was removed',
      detail: `${count} ${count === 1 ? 'item' : 'items'} (${bytes(size)}) moved to the Trash. Space is freed once you empty it.`,
      failed, trash: true, stay: true,
    });
  }
</script>

<div class="home">
  {#if smart.working}
    <Busy task={smart.working} text="Moving to the Trash…" sub="Please leave Cleanflow open." />
  {:else if !smart.busy && !any}
    <Stage art="home" title="Ready for a clean Mac" text="One scan checks caches, developer tools, AI models, old projects, installers and deleted apps. It only looks." button="Scan" onclick={smartScan} />
    {@render below()}
  {:else}
    <header class="hello">
      <h1>{#if smart.busy}Looking through your Mac…{:else}<b>{bytes(all)}</b> can go{/if}</h1>
      <p class="lead">{smart.busy ? 'Only looking. You can use other screens while this runs.' : sum(safe) ? `${bytes(sum(safe))} of it is safe to clear now. Look through the rest first.` : 'Open an area to look through what it found.'}</p>
    </header>
    {#if error}<div class="advice" role="alert">{error}</div>{/if}
    {#each troubles as a}<div class="advice" role="alert">{a.name}: {scanOf(a.id).error}</div>{/each}
    <div class="areas">
      {#each [tiles.slice(0, 2), tiles.slice(2)] as line}
        <div class="lane" class:dim={lit && !line.some((t) => t.id === lit)}>
          {#each line as t (t.id)}
            <button class="area" class:lit={t.id === lit} class:quiet={t.id !== lit && t.size === null} data-tone={t.id} onclick={t.open}>
              <img src={ART[t.id]} alt="" />
              <b class="name">{t.id === lit ? LOOK[t.id] : t.name}</b>
              <span class="amount">{t.id === lit || t.size === null ? '' : t.size ? bytes(t.size) : 'All clear'}</span>
              <small class="trunc">{t.id === lit ? at(t.id) || '\u00a0' : t.busy ? 'Scanning…' : t.line || t.what}</small>
            </button>
          {/each}
        </div>
      {/each}
    </div>
    <div class="dock">
      {@render below()}
      {#if smart.busy}<Orb busy part={part} onclick={smartCancel}>Stop</Orb>
      {:else if safe.length}<Orb onclick={() => (asking = safe.map((i) => ({ ...i, checked: true })))}>Clean<small>{bytes(sum(safe))}</small></Orb>
      {:else}<Orb onclick={smartScan}>Rescan</Orb>{/if}
      <div class="dock-end">{#if !smart.busy && safe.length}<button class="btn" title={`Last scan: ${since(Math.max(...AREAS.map((a) => scanOf(a.id).at)))}`} onclick={smartScan}>Rescan</button>{/if}</div>
    </div>
  {/if}
</div>

{#snippet below()}
  {#if disk}
    <div class="disk">
      {#if telling}
        <div class="holds" role="note">
          <b>Space that has not come back yet</b>
          {#if trash > 1e8}<p>The Trash holds {bytes(trash)}. Empty it to get that back.</p><button class="btn sm" onclick={() => go('trash')}>See the Trash</button>{/if}
          {#each holders as who}<p>{who} has a snapshot of this disk. Files deleted since it was taken keep using space until {who} replaces or removes it.</p>{/each}
        </div>
      {/if}
      <button class="gauge" onclick={() => go('analyze')} aria-label={`${bytes(free)} free of ${bytes(disk.total)}. Open the disk space map.`}>
        <span><b>{bytes(free)}</b> free of {bytes(disk.total)}</span>
        <span class="bar"><i style="width:{disk.used_percent}%"></i></span>
      </button>
      {#if holders.length || trash > 1e8}<button class="held" aria-expanded={telling} onclick={() => (telling = !telling)}>{telling ? 'Close' : 'Deleted files still use space'}</button>{/if}
    </div>
  {/if}
{/snippet}

{#if asking}
  <Review title="Review before you clean" items={asking} warn="Everything here is marked safe: apps rebuild or download it again when needed. It goes to the Trash." yes="Move to Trash" ok={clean} cancel={() => (asking = null)} />
{/if}
