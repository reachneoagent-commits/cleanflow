<script>
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import Busy from './Busy.svelte';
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
    <h1>Apps</h1>
    <div class="tabs">
      {#each [['uninstall', 'Uninstall'], ['updates', 'Updates'], ['startup', 'Startup']] as [k, name]}
        <button class="plain tab" class:on={tab === k} onclick={() => open(k)}>{name}</button>
      {/each}
    </div>
  </div>
  {#if error}<div class="advice c" role="alert">{error}</div>{/if}
  {#if tab === 'uninstall'}
    {#if !apps}<Busy text="Listing your apps…" />
    {:else}
      <input class="search" placeholder={`Search ${apps.length} apps`} aria-label="Search apps" bind:value={find} />
      <div class="list">
        {#each listed as a (a.path)}
          <div class="row"><span class="grow"><b>{a.name}</b><div class="sub">{a.path}</div></span><em>{a.size}</em>
            <button class="btn soft sm" onclick={() => pick(a)}>Uninstall…</button></div>
        {/each}
      </div>
    {/if}
  {:else if tab === 'updates'}
    {#if !updates}{#if !error}<Busy text="Checking Homebrew…" />{/if}
    {:else if !updates.length}<div class="center"><h2>Up to date</h2><div class="sub">Apps installed with Homebrew have no updates waiting.</div></div>
    {:else}
      <div class="list">
        {#each updates as u}
          <div class="row"><span class="grow"><b>{u.name}</b><div class="sub">{u.installed_versions.join(', ')} → {u.current_version}</div></span>
            <button class="btn soft sm" disabled={!!busy} onclick={() => update(u.name)}>{busy === u.name ? 'Updating…' : 'Update'}</button></div>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="sub">Turning one off stops it starting the next time you log in. You can turn it back on.</div>
    {#if !helpers}{#if !error}<Busy text="Reading login helpers…" />{/if}
    {:else}
      <div class="list">
        {#each helpers as h (h.label)}
          <div class="row"><span class="grow"><b>{h.label}</b></span>
            <button class="btn sm" class:soft={!h.on} aria-pressed={h.on} onclick={() => toggle(h)}>{h.on ? 'On' : 'Off'}</button></div>
        {:else}<div class="sub">No login helpers of your own.</div>{/each}
      </div>
    {/if}
  {/if}
{/if}
