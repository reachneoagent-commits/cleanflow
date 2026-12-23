<script>
  import { ART } from './art.js';
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import { begin, progress } from './progress.svelte.js';
  import Busy from './Busy.svelte';
  import Toggle from './Toggle.svelte';
  import Check from './Check.svelte';
  import { finished } from './results.svelte.js';
  import Segmented from './Segmented.svelte';
  import AppIcon from './AppIcon.svelte';
  import { smart, findGone } from './smart.svelte.js';
  import { bytes } from './format.js';
  import { scanOf, runScan, cancelScan } from './store.svelte.js';

  let { first = 'uninstall' } = $props();
  let tab = $state('');
  let chosen = $state(null);
  let find = $state('');
  let apps = $state(null);
  let updates = $state(null);
  let helpers = $state(null);
  let gone = $derived(smart.gone);
  let wanted = $state('');
  let error = $state('');
  let busy = $state('');

  let stopped = $state({});
  function cancel(what, task) {
    stopped[what] = true;
    invoke('cancel', { task });
  }
  async function load(what) {
    error = '';
    stopped[what] = false;
    try {
      if (what === 'uninstall') apps = JSON.parse(await invoke('apps')).filter((a) => !a.bundle_id.startsWith('com.apple.') && a.path.endsWith('.app'));
      if (what === 'updates') updates = JSON.parse(await invoke('updates')).casks;
      if (what === 'removed') { smart.gone = null; await findGone(); }
      if (what === 'startup') helpers = await invoke('startup');
    } catch (e) {
      if (String(e) !== 'cancelled') error = String(e);
    }
  }
  function open(what) {
    tab = what;
    chosen = null;
    if ({ uninstall: apps, removed: gone, updates, startup: helpers }[what] === null) load(what);
  }

  let marked = $state([]);
  const mark = (path, on) => (marked = on ? [...marked, path] : marked.filter((p) => p !== path));
  function pick(list) {
    chosen = list;
    const key = 'leftovers';
    if (scanOf(key).busy) cancelScan(key);
    Object.assign(scanOf(key), { items: null, note: '', error: '', failed: [] });
    runScan(key, 'scan', { kind: key, targets: targets(list) });
  }
  const targets = (list) => list.map((a) => ({ bundle: a.bundle_id, name: a.name, path: a.path }));
  // An app that is gone has no path; it is traced by its name and ID.
  const trace = (name, bundle = '') => pick([{ name, bundle_id: bundle, path: '' }]);
  const ago = (s) => (s ? `Last changed ${new Date(s * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' })}` : '');
  async function update(cask) {
    busy = cask;
    begin('update');
    error = '';
    try {
      await invoke('update_app', { cask });
      finished({ title: 'Updated', detail: `${cask} is up to date.`, summary: false });
      await load('updates');
    } catch (e) {
      error = String(e);
    }
    busy = '';
  }
  async function toggle(h) {
    try {
      await invoke('set_startup', { label: h.label, on: !h.on });
    } catch (e) {
      error = String(e);
    }
    await load('startup');
  }
  let picked = $derived((apps ?? []).filter((a) => marked.includes(a.path)));
  const big = (size) => parseFloat(size) * ({ K: 1e3, M: 1e6, G: 1e9, T: 1e12 }[/[KMGT]/.exec(size)?.[0]] ?? 1) || 0;
  let order = $state('size');
  let listed = $derived((apps ?? []).filter((a) => a.name.toLowerCase().includes(find.toLowerCase()))
    .sort((a, b) => (order === 'size' ? big(b.size) - big(a.size) : 0) || a.name.localeCompare(b.name)));
  // svelte-ignore state_referenced_locally
  open(first);
</script>

{#snippet again(what)}
  <div class="center"><h2>Cancelled</h2><button class="btn primary" onclick={() => load(what)}>Try again</button></div>
{/snippet}

{#if chosen}
  {#key chosen}
    <Picker id="leftovers" title={chosen.length > 1 ? `Uninstall ${chosen.length} apps` : chosen[0].path ? `Uninstall ${chosen[0].name}` : `What ${chosen[0].name} left`} intro="Everywhere it keeps files on your Mac." verb={chosen[0].path ? 'Uninstall' : 'Move to Trash'}
      scanning="Looking for leftover files…" args={{ kind: 'leftovers', targets: targets(chosen) }}
      warn={chosen[0].path ? 'Any of these apps that are open are quit first. Everything goes to the Trash, and you can put it back from History until you empty it.' : 'Check that none of this belongs to something you still use. Everything goes to the Trash, and you can put it back from History until you empty it.'}
      onDone={() => (marked = [])} back={() => { const was = chosen[0].path ? 'uninstall' : 'removed'; chosen = null; load(was); }} />
  {/key}
{:else}
  <div class="head">
    <img class="mini" src={ART.apps} alt="" /><div class="grow"><h1>Apps</h1><div class="lead">Remove apps, install updates and choose what starts at login.</div></div>
    <Segmented label="Apps view" value={tab} options={[['uninstall', 'Installed'], ['removed', 'Deleted apps'], ['updates', 'Updates'], ['startup', 'Startup']]} onchange={open} />
  </div>
  {#if tab === 'uninstall' && apps}
    <div class="bar-top"><input class="search" placeholder={`Search ${apps.length} apps`} aria-label="Search apps" bind:value={find} /><span class="grow"></span>
      <Segmented label="Sort by" value={order} options={[['size', 'Largest'], ['name', 'Name']]} onchange={(v) => (order = v)} /></div>
  {:else if tab === 'removed'}
    <form class="bar-top" onsubmit={(e) => { e.preventDefault(); if (wanted.trim()) trace(wanted.trim()); }}>
      <input class="search" placeholder="Name of an app you deleted" aria-label="Name of an app you deleted" bind:value={wanted} />
      <button class="btn sm" disabled={!wanted.trim()}>Find its files</button>
    </form>
  {/if}
  <div class="content">
    {#if error}<div class="advice" role="alert">{error}</div>{/if}
    {#if tab === 'uninstall'}
      {#if !apps && stopped.uninstall}{@render again('uninstall')}
      {:else if !apps}<Busy text="Listing your apps…" cancel={() => cancel('uninstall', 'apps')} />
      {:else}
        <div class="card list">
          {#each listed as a (a.path)}
            <div class="line app"><Check label={`Select ${a.name}`} checked={marked.includes(a.path)} onchange={(on) => mark(a.path, on)} />
              <AppIcon name={a.name} path={a.path} />
              <span class="grow"><b>{a.name}</b><div class="sub trunc" title={a.path}>{a.path}</div></span><span class="num">{a.size}</span>
              <button class="btn sm" aria-label={`Uninstall ${a.name}`} onclick={() => pick([a])}>Uninstall</button></div>
          {:else}<div class="empty">Nothing matches.</div>{/each}
        </div>
      {/if}
    {:else if tab === 'removed'}
      {#if !gone && stopped.removed}{@render again('removed')}
      {:else if !gone}{#if !error}<Busy task="removed" text="Looking for apps that are gone…" cancel={() => cancel('removed', 'removed')} />{/if}
      {:else}
        <div class="sub">These look like leftovers from apps you deleted. It is a best guess, so open one and check before you remove anything.</div>
        <div class="card list">
          {#each gone as g (g.bundle + g.name)}
            <div class="line app"><AppIcon name={g.name} /><span class="grow"><b>{g.name}</b><div class="sub trunc">{g.places} {g.places === 1 ? 'place' : 'places'}{g.changed ? ` · ${ago(g.changed)}` : ''}{g.bundle ? ` · ${g.bundle}` : ''}</div></span><span class="num">{bytes(g.size)}</span>
              <button class="btn sm" aria-label={`See what ${g.name} left`} onclick={() => trace(g.name, g.bundle)}>See files</button></div>
          {:else}<div class="empty">Nothing found from deleted apps. If you remember one, search for its name above.</div>{/each}
        </div>
      {/if}
    {:else if tab === 'updates'}
      {#if !updates && stopped.updates}{@render again('updates')}
      {:else if !updates}{#if !error}<Busy text="Checking Homebrew…" cancel={() => cancel('updates', 'updates')} />{/if}
      {:else if !updates.length}<div class="center"><h2>Up to date</h2><div class="sub">Apps installed with Homebrew have no updates waiting.</div></div>
      {:else}
        <div class="card list">
          {#each updates as u}
            <div class="line"><span class="grow"><b>{u.name}</b><div class="sub">{u.installed_versions.join(', ')} → {u.current_version}</div></span>
              <button class="btn sm" disabled={!!busy} onclick={() => update(u.name)}>{busy === u.name ? 'Updating…' : 'Update'}</button></div>
            {#if busy === u.name}<div class="line"><div class="grow"><div class="meter moving" role="progressbar" aria-label={`Updating ${u.name}`}><i></i></div><div class="sub trunc">{progress.update?.detail || 'Starting Homebrew…'}</div></div></div>{/if}
          {/each}
        </div>
      {/if}
    {:else}
      <div class="sub">Turning one off stops it starting the next time you log in. You can turn it back on.</div>
      {#if !helpers}{#if !error}<Busy text="Reading login helpers…" />{/if}
      {:else}
        <div class="card list">
          {#each helpers as h (h.label)}
            <div class="line"><span class="grow"><b>{h.label}</b></span>
              <Toggle label={h.label} checked={h.on} onchange={() => toggle(h)} /></div>
          {:else}<div class="empty">No login helpers of your own.</div>{/each}
        </div>
      {/if}
    {/if}
  </div>
  {#if tab === 'uninstall' && picked.length}
    <div class="foot">
      <div class="grow"><b>{picked.length} {picked.length === 1 ? 'app' : 'apps'} selected</b><div class="sub">Next: see everything that would be removed.</div></div>
      <button class="btn" onclick={() => (marked = [])}>Clear selection</button>
      <button class="btn primary" onclick={() => pick(picked)}>Continue</button>
    </div>
  {/if}
{/if}
