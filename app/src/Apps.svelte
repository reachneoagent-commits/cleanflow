<script>
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import { begin, progress } from './progress.svelte.js';
  import Busy from './Busy.svelte';
  import Toggle from './Toggle.svelte';
  import Segmented from './Segmented.svelte';
  import { scanOf, runScan } from './store.svelte.js';

  let tab = $state('uninstall');
  let chosen = $state(null);
  let find = $state('');
  let apps = $state(null);
  let updates = $state(null);
  let helpers = $state(null);
  let error = $state('');
  let busy = $state('');

  async function load(what) {
    error = '';
    try {
      if (what === 'uninstall') apps = JSON.parse(await invoke('apps')).filter((a) => !a.bundle_id.startsWith('com.apple.') && a.path.endsWith('.app'));
      if (what === 'updates') updates = JSON.parse(await invoke('updates')).casks;
      if (what === 'startup') helpers = await invoke('startup');
    } catch (e) {
      error = String(e);
    }
  }
  function open(what) {
    tab = what;
    chosen = null;
    if ({ uninstall: apps, updates, startup: helpers }[what] === null) load(what);
  }
  load('uninstall');

  function pick(a) {
    chosen = a;
    const key = 'leftovers';
    Object.assign(scanOf(key), { items: null, note: '', error: '', failed: [] });
    runScan(key, 'scan', { kind: key, target: { bundle: a.bundle_id, name: a.name, path: a.path } });
  }
  async function update(cask) {
    busy = cask;
    begin('update');
    error = '';
    try {
      await invoke('update_app', { cask });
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
  let listed = $derived((apps ?? []).filter((a) => a.name.toLowerCase().includes(find.toLowerCase())));
</script>

{#if chosen}
  {#key chosen.path}
    <Picker id="leftovers" title={`Uninstall ${chosen.name}`} intro="The app and what it left on your Mac." verb="Uninstall"
      scanning="Looking for leftover files…" args={{ kind: 'leftovers', target: { bundle: chosen.bundle_id, name: chosen.name, path: chosen.path } }}
      back={() => { chosen = null; load('uninstall'); }} />
  {/key}
{:else}
  <div class="head">
    <div><h1>Apps</h1><div class="lead">Remove apps, install updates and choose what starts at login.</div></div>
    <Segmented label="Apps view" value={tab} options={[['uninstall', 'Uninstall'], ['updates', 'Updates'], ['startup', 'Startup']]} onchange={open} />
  </div>
  <div class="content">
    {#if error}<div class="advice" role="alert">{error}</div>{/if}
    {#if tab === 'uninstall'}
      {#if !apps}<Busy text="Listing your apps…" />
      {:else}
        <input class="search" placeholder={`Search ${apps.length} apps`} aria-label="Search apps" bind:value={find} />
        <div class="card list">
          {#each listed as a (a.path)}
            <div class="line"><span class="grow"><b>{a.name}</b><div class="sub">{a.path}</div></span><span class="num">{a.size}</span>
              <button class="btn sm" aria-label={`Uninstall ${a.name}`} onclick={() => pick(a)}>Uninstall</button></div>
          {:else}<div class="empty">Nothing matches.</div>{/each}
        </div>
      {/if}
    {:else if tab === 'updates'}
      {#if !updates}{#if !error}<Busy text="Checking Homebrew…" />{/if}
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
{/if}
