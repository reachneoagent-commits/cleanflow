<script>
  // The person's own files they may not need. Nothing is ticked for them, and one copy of a duplicate always stays.
  import { invoke } from '@tauri-apps/api/core';
  import { ART } from './art.js';
  import { bytes } from './format.js';
  import { looks, stopLook, place, settings, keep, forget, scanOf, since, clock, STALE } from './store.svelte.js';
  import { begin } from './progress.svelte.js';
  import { finished } from './results.svelte.js';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import ListHead from './ListHead.svelte';
  import Review from './Review.svelte';
  import Segmented from './Segmented.svelte';
  import Stage from './Stage.svelte';

  const TABS = [['large', 'Large and old'], ['downloads', 'Downloads'], ['twins', 'Duplicates'], ['phones', 'Device backups']];
  const LEAD = {
    large: 'Files over 1 GB in your home folder. Projects, cloud folders and app libraries are left out.',
    downloads: 'What is in your Downloads folder, and installers from elsewhere.',
    twins: 'Files of 1 MB and up that are exactly the same inside. One copy always stays. Copies made in Finder can share space, so removing one may free less.',
    phones: 'Backups this Mac made of your iPhone and iPad. A deleted backup can’t be used to restore a device.',
  };
  const slot = looks.forgotten;
  const view = place.forgotten;
  let find = $state('');
  let said = $state(null);
  let asking = $state(null);
  let error = $state('');
  let limit = $state(200);

  const short = (i) => `${i.folder}/${i.name}`;
  const months = (i) => (Date.now() / 1000 - i.at) / (30.44 * 86400);
  const ago = (i) => { const m = Math.floor(months(i)); return m < 1 ? 'in the last month' : m < 12 ? `${m} ${m === 1 ? 'month' : 'months'} ago` : m < 24 ? 'over a year ago' : `over ${Math.floor(m / 12)} years ago`; };
  const day = (s) => (s ? new Date(s * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : 'on an unknown date');
  const here = (i) => !settings.never.includes(short(i));
  const fits = (i) => `${i.name} ${i.folder} ${i.kind}`.toLowerCase().includes(find.trim().toLowerCase()) && (view.tab === 'phones' || view.tab === 'twins' || !view.age || months(i) >= view.age);
  const sum = (list) => list.reduce((n, i) => n + i.size, 0);
  const on = (i) => view.marked.includes(i.path);
  const swap = (i, yes) => (view.marked = yes ? [...new Set([...view.marked, i.path])] : view.marked.filter((p) => p !== i.path));

  let data = $derived(slot.data);
  let groups = $derived((data?.twins ?? []).map((g) => g.filter(here)).filter((g) => g.length > 1));
  let listed = $derived(((view.tab === 'twins' ? [] : data?.[view.tab]) ?? []).filter(here));
  let rows = $derived(listed.filter(fits));
  let twins = $derived(groups.filter((g) => g.some(fits)));
  // A file can be large, a download and a copy at once. It is counted once.
  let picked = $derived([...new Map([...(data?.large ?? []), ...(data?.downloads ?? []), ...groups.flat(), ...(data?.phones ?? [])].filter((i) => here(i) && on(i)).map((i) => [i.path, i])).values()]);
  let stale = $derived(!!slot.at && clock.now - slot.at > STALE);
  // The one copy left unticked. Ticking it from another list is stopped too.
  let last = $derived(new Set(groups.map((g) => g.filter((c) => !on(c))).filter((left) => left.length === 1).map(([c]) => c.path)));
  let count = $derived({ large: data?.large.filter(here).length, downloads: data?.downloads.filter(here).length, twins: groups.length, phones: data?.phones.filter(here).length });

  function tickAll(yes) {
    if (!yes) { const paths = rows.map((i) => i.path); view.marked = view.marked.filter((p) => !paths.includes(p)); return; }
    // One by one, so the last copy of anything stays.
    for (const i of rows) if (!last.has(i.path)) swap(i, true);
  }
  const free = $derived(rows.filter((i) => !last.has(i.path) || on(i)));
  const keepOne = (g) => (view.marked = [...new Set([...view.marked.filter((p) => p !== g[0].path), ...g.slice(1).map((c) => c.path)])]);
  async function always(i) {
    error = '';
    try {
      const undo = await keep(short(i));
      swap(i, false);
      said = { name: i.name, undo };
    } catch (e) {
      error = String(e);
    }
  }
  async function rescan() {
    said = null;
    error = '';
    if (await forget()) view.marked = [];
  }
  const nameOf = (i) => (view.tab === 'phones' || i.kind === 'Device backup' ? `${i.name}, ${day(i.at)}` : i.name);
  const groupOf = (i) => (i.kind === 'Device backup' ? 'Device backups' : data.downloads.some((d) => d.path === i.path) ? 'Downloads' : groups.some((g) => g.some((c) => c.path === i.path)) ? 'Duplicates' : 'Large and old');
  const review = () => (asking = picked.map((i) => ({ name: nameOf(i), path: i.path, size: i.size, group: groupOf(i), checked: true })));

  async function move() {
    const paths = asking.filter((a) => a.checked).map((a) => a.path);
    asking = null;
    error = '';
    said = null;
    view.working = true;
    begin('forgotten');
    try {
      const r = await invoke('remove', { kind: 'forgotten', paths, label: 'Forgotten files' });
      const stayed = new Set(r.failed.map((f) => f.path));
      const gone = paths.filter((p) => !stayed.has(p));
      // Something inside a folder that went is gone too.
      const left = (i) => !gone.some((p) => i.path === p || i.path.startsWith(`${p}/`));
      Object.assign(slot.data, { large: data.large.filter(left), downloads: data.downloads.filter(left), twins: data.twins.map((g) => g.filter(left)).filter((g) => g.length > 1), phones: data.phones.filter(left) });
      const other = scanOf('installers');
      if (other.items) other.items = other.items.filter(left);
      view.marked = [];
      finished({ title: r.count ? 'Moved to the Trash' : 'Nothing was removed', detail: `${r.count} ${r.count === 1 ? 'item' : 'items'}, ${bytes(r.bytes)}. The space is free once you empty the Trash.`, failed: r.failed, trash: r.count > 0, stay: true });
    } catch (e) {
      error = String(e);
    }
    view.working = false;
  }
</script>

{#snippet row(i, twin = false)}
  {@const locked = last.has(i.path)}
  <div class="line app"><Check label={`Select ${i.name} in ${i.folder}`} checked={on(i)} disabled={locked} onchange={(v) => swap(i, v)} />
    <span class="grow"><b class="trunc" title={i.path}>{i.name}{#if i.newest}<em class="tag c" style="margin-left:8px">Newest for this device</em>{/if}</b>
      <div class="sub trunc" title={i.path}>{#if twin}{i.folder} · {locked ? 'Stays: the last copy' : `changed ${ago(i)}`}{:else if view.tab === 'phones'}{i.folder ? `${i.folder} · ` : ''}Backed up {day(i.at)}{:else}{i.kind} · {i.folder} · {locked ? 'Stays: the last copy' : `${i.word.toLowerCase()} ${ago(i)}`}{/if}</div></span>
    <span class="num">{bytes(i.size)}</span>
    {#if view.tab !== 'phones'}<button class="btn sm" title="Show in Finder" aria-label={`Show ${i.name} in Finder`} onclick={() => invoke('reveal', { path: i.path }).catch((e) => (error = String(e)))}>Show</button>
      {#if !twin}<button class="btn sm" aria-label={`Always keep ${i.name}`} onclick={() => always(i)}>Always keep</button>{/if}{/if}</div>
{/snippet}

{#if !data && !slot.busy && !slot.error}
  <div class="content"><Stage art="forgotten" title="Forgotten files" text="Finds large and old files, downloads, exact copies and device backups. Scanning only looks." button="Scan" onclick={rescan} /></div>
{:else}
  <div class="head">
    <img class="mini" src={ART.forgotten} alt="" />
    <div class="grow"><h1>Forgotten files</h1><div class="lead">{data && !slot.busy ? `Files you may not need. Scanned ${since(slot.at)}.` : 'Files you may not need.'}</div></div>
    {#if data && !slot.busy && !view.working}<Segmented label="Kind of file" value={view.tab} options={TABS} onchange={(v) => { view.tab = v; find = ''; said = null; limit = 200; }} />{/if}
  </div>
  {#if data && !slot.busy && !view.working}
    <div class="bar-top">
      <input class="search" type="search" placeholder="Search these files" aria-label="Search these files" bind:value={find} /><span class="grow"></span>
      {#if view.tab === 'large' || view.tab === 'downloads'}<Segmented label="Not used for" value={`${view.age}`} options={[['0', 'Any age'], ['6', '6 months+'], ['12', '1 year+']]} onchange={(v) => (view.age = +v)} />{/if}
      <button class="btn" onclick={rescan}>Rescan</button>
    </div>
  {/if}
  <div class="content">
    {#if error || slot.error}<div class="advice" role="alert">{error || slot.error}</div>{/if}
    {#if view.working}
      <Busy task="forgotten" text="Moving to the Trash…" sub="Please leave Cleanflow open." />
    {:else if slot.busy}
      <Busy task="forgotten" text="Looking for forgotten files…" cancel={() => stopLook('forgotten')} />
    {:else if !data}
      <div class="center"><h2>That did not work</h2><button class="btn primary" onclick={rescan}>Try again</button></div>
    {:else}
      <div class="sub">{LEAD[view.tab]} Nothing is ticked for you.</div>
      {#if said}<div class="card pad private" role="status"><div class="grow"><b>{said.name} will always be kept</b><div class="sub">Cleanflow won’t suggest it again. The full list is in Settings.</div></div><button class="btn sm" onclick={() => { said.undo(); said = null; }}>Undo</button></div>{/if}
      {#if data.closed.length && view.tab !== 'phones'}<div class="card pad private"><div class="grow"><b>macOS kept Cleanflow out of {data.closed.length === 1 ? data.closed[0] : `${data.closed.length} folders`}</b><div class="sub trunc" title={data.closed.join(', ')}>{data.closed.length > 1 ? `${data.closed.join(', ')}. ` : ''}Files there are not listed. You can allow it in System Settings, then rescan.</div></div>
        <button class="btn sm" onclick={() => invoke('open_disk_access').catch((e) => (error = String(e)))}>Open settings</button></div>{/if}
      {#if view.tab === 'phones' && data.phones_closed}
        <div class="card pad private"><div class="grow"><b>macOS keeps device backups private</b><div class="sub">With Full Disk Access, Cleanflow can list them and show how big they are. Turn it on in System Settings, then rescan.</div></div>
          <button class="btn sm" onclick={() => invoke('open_disk_access').catch((e) => (error = String(e)))}>Open settings</button></div>
      {:else if !count[view.tab]}
        <div class="center"><img class="float" src={ART.done} alt="" /><h2>Nothing here</h2><div class="sub">{{ large: 'You have no files over 1 GB here.', downloads: 'Your Downloads folder is empty.', twins: 'No two of your files are the same.', phones: 'This Mac has no iPhone or iPad backups.' }[view.tab]}</div></div>
      {:else if view.tab === 'twins'}
        {#each twins.slice(0, limit) as g (g[0].path)}
          <div class="card list">
            <div class="line head-line"><span class="grow"><b style="display:inline;color:var(--tx)">{g[0].name}</b> · {g.length} copies, {bytes(g[0].size)} each</span>
              <button class="btn sm" aria-label={`Keep one ${g[0].name}, tick the rest`} onclick={() => keepOne(g)}>Keep one, tick the rest</button></div>
            {#each g as c (c.path)}{@render row(c, true)}{/each}
          </div>
        {:else}<div class="card list"><div class="empty">No duplicate matches “{find}”.</div></div>{/each}
      {:else}
        <div class="card list">
          <ListHead what={view.tab === 'phones' ? 'backups' : view.tab === 'downloads' ? 'items' : 'files'} shown={rows.length} total={listed.length} ticked={free.length && free.every(on) ? rows.length : rows.filter(on).length} size={bytes(sum(rows))} onchange={tickAll} />
          {#each rows.slice(0, limit) as i (i.path)}{@render row(i)}{:else}<div class="empty">Nothing matches.</div>{/each}
        </div>
      {/if}
      {#if (view.tab === 'twins' ? twins : rows).length > limit}<button class="btn more" onclick={() => (limit += 200)}>Show more ({(view.tab === 'twins' ? twins : rows).length - limit} left)</button>{/if}
    {/if}
  </div>
  {#if picked.length && !slot.busy && !view.working}
    <div class="foot">
      <div class="grow"><b>{picked.length} selected · {bytes(sum(picked))}</b><div class="sub">{stale ? 'This scan is over half an hour old. Rescan before you remove anything.' : 'You see the list once more before anything moves to the Trash.'}</div></div>
      <button class="btn" onclick={() => (view.marked = [])}>Clear selection</button>
      {#if stale}<button class="btn primary" onclick={rescan}>Rescan</button>{:else}<button class="btn primary" onclick={review}>Move to Trash</button>{/if}
    </div>
  {/if}
{/if}
{#if asking}<Review title="Move these to the Trash?" items={asking} warn="These are your own files. Untick anything you want to keep. You can put them back from History until you empty the Trash." yes="Move to Trash" ok={move} cancel={() => (asking = null)} />{/if}
