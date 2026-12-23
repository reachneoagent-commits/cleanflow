<script>
  import { untrack } from 'svelte';
  import { ART } from './art.js';
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import { begin, progress } from './progress.svelte.js';
  import Busy from './Busy.svelte';
  import Toggle from './Toggle.svelte';
  import Check from './Check.svelte';
  import ListHead from './ListHead.svelte';
  import { finished } from './results.svelte.js';
  import Segmented from './Segmented.svelte';
  import AppIcon from './AppIcon.svelte';
  import { findGone } from './smart.svelte.js';
  import { bytes } from './format.js';
  import { scanOf, runScan, cancelScan, looks, look, stopLook, place, since } from './store.svelte.js';

  let { first = '' } = $props();
  const view = place.apps;
  let error = $state('');
  let find = $state('');
  let order = $state('size');

  const GET = {
    uninstall: async () => JSON.parse(await invoke('apps')).filter((a) => !a.bundle_id.startsWith('com.apple.') && a.path.endsWith('.app')),
    updates: async () => JSON.parse(await invoke('updates')).casks,
    startup: () => invoke('startup'),
  };
  const load = (what) => { error = ''; return what === 'removed' ? findGone() : look(what, GET[what]); };
  function open(what) {
    if (what !== view.tab) Object.assign(view, { tab: what, chosen: null });
    find = '';
    if (!looks[what].data && !looks[what].stopped) load(what);
  }
  let now = $derived(looks[view.tab]);

  const targets = (list) => list.map((a) => ({ bundle: a.bundle_id, name: a.name, path: a.path }));
  // `quick` goes from the list to the review in one step; nothing moves until that is confirmed.
  const argsOf = () => ({ kind: 'leftovers', targets: targets(view.chosen), tick: view.quick });
  function pick(list, quick = false) {
    if (scanOf('leftovers').busy) cancelScan('leftovers');
    Object.assign(view, { chosen: list, quick, ask: quick });
    Object.assign(scanOf('leftovers'), { items: null, note: '', error: '', failed: [] });
    runScan('leftovers', 'scan', argsOf());
  }
  // An app that is gone has no path; it is traced by its name and ID.
  const old = (g) => ({ name: g.name, bundle_id: g.bundle ?? '', path: '' });
  const key = (g) => g.bundle + g.name;
  const ago = (s) => (s ? `Last changed ${new Date(s * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' })}` : '');

  // After a removal the list is right at once where that is certain, and looked at again where it is not.
  function removed(gone, left) {
    const was = view.chosen;
    view.chosen = null;
    if (was[0].path) {
      view.marked = [];
      if (looks.uninstall.data) looks.uninstall.data = looks.uninstall.data.filter((a) => !gone.has(a.path));
    } else {
      view.gone = [];
      if (left) return load('removed');
      const names = new Set(was.map((a) => a.bundle_id + a.name));
      if (looks.removed.data) looks.removed.data = looks.removed.data.filter((g) => !names.has(key(g)));
    }
  }

  async function update(list) {
    if (place.updating) return;
    error = '';
    const failed = [];
    for (const cask of list) {
      place.updating = cask;
      begin('update');
      try { await invoke('update_app', { cask }); } catch (e) { failed.push({ path: cask, reason: String(e) }); }
    }
    place.updating = '';
    waiting = [];
    const done = list.length - failed.length;
    finished({ title: done ? 'Updated' : 'Nothing was updated', detail: list.length === 1 ? (done ? `${list[0]} is up to date.` : failed[0].reason) : `${done} of ${list.length} apps are up to date.`, failed, summary: failed.length > 0, stay: true });
    load('updates');
  }
  async function toggle(h) {
    try {
      await invoke('set_startup', { label: h.label, on: !h.on });
    } catch (e) {
      error = String(e);
    }
    await load('startup');
  }

  const has = (q, ...text) => text.join(' ').toLowerCase().includes(q.trim().toLowerCase());
  const big = (size) => parseFloat(size) * ({ K: 1e3, M: 1e6, G: 1e9, T: 1e12 }[/[KMGT]/.exec(size)?.[0]] ?? 1) || 0;
  const sorted = (list, size) => [...list].sort((a, b) => (order === 'size' ? size(b) - size(a) : 0) || a.name.localeCompare(b.name));
  let apps = $derived(looks.uninstall.data);
  let gone = $derived(looks.removed.data);
  let updates = $derived(looks.updates.data);
  let helpers = $derived(looks.startup.data);
  let listed = $derived(sorted((apps ?? []).filter((a) => has(find, a.name, a.path)), (a) => big(a.size)));
  let traces = $derived(sorted((gone ?? []).filter((g) => has(find, g.name, g.bundle)), (g) => g.size));
  let newer = $derived((updates ?? []).filter((u) => has(find, u.name)));
  let starts = $derived((helpers ?? []).filter((h) => has(find, h.label)));
  let waiting = $state([]);
  let picked = $derived((apps ?? []).filter((a) => view.marked.includes(a.path)));
  let old2go = $derived((gone ?? []).filter((g) => view.gone.includes(key(g))));
  const swap = (list, id, on) => (on ? [...new Set([...list, id])] : list.filter((x) => x !== id));
  const all = (list, ids, on) => (on ? [...new Set([...list, ...ids])] : list.filter((x) => !ids.includes(x)));
  const HINT = { uninstall: 'Search apps', removed: 'Search deleted apps', updates: 'Search updates', startup: 'Search startup items' };
  const WAIT = { uninstall: 'Listing your apps…', removed: 'Looking for apps that are gone…', updates: 'Checking Homebrew…', startup: 'Reading login helpers…' };
  untrack(() => open(first || view.tab));
</script>

{#if view.chosen}
  {#key view.chosen}
    {@const here = !!view.chosen[0].path}
    {@const many = view.chosen.length > 1}
    <Picker id="leftovers" stay ask={view.ask} onAsk={() => (view.ask = false)}
      title={here ? `Uninstall ${many ? `${view.chosen.length} apps` : view.chosen[0].name}` : `What ${many ? `${view.chosen.length} deleted apps` : view.chosen[0].name} left`}
      intro="Everywhere it keeps files on your Mac." verb={here ? 'Uninstall' : 'Move to Trash'} scanning="Looking for leftover files…" args={argsOf()}
      warn={here ? 'Any of these apps that are open are quit first. Everything goes to the Trash, and you can put it back from History until you empty it.'
        : 'Ticked files carry the app’s own name or ID. Unticked ones are less certain, or may hold your own work: tick them if you want them gone too. Everything goes to the Trash first.'}
      onDone={removed} back={() => (view.chosen = null)} />
  {/key}
{:else}
  <div class="head">
    <img class="mini" src={view.tab === 'removed' ? ART.gone : ART.apps} alt="" /><div class="grow"><h1>Apps</h1><div class="lead">Remove apps, install updates and choose what starts at login.</div></div>
    <Segmented label="Apps view" value={view.tab} options={[['uninstall', 'Installed'], ['removed', 'Deleted apps'], ['updates', 'Updates'], ['startup', 'Startup']]} onchange={open} />
  </div>
  {#if now.data && !now.busy}
    <form class="bar-top" onsubmit={(e) => { e.preventDefault(); if (view.tab === 'removed' && find.trim() && !traces.length) pick([old({ name: find.trim() })]); }}>
      <input class="search" type="search" placeholder={HINT[view.tab]} aria-label={HINT[view.tab]} bind:value={find} /><span class="grow"></span>
      {#if view.tab === 'uninstall' || view.tab === 'removed'}<Segmented label="Sort by" value={order} options={[['size', 'Largest'], ['name', 'Name']]} onchange={(v) => (order = v)} />{/if}
      <button type="button" class="btn" title={`Looked ${since(now.at)}`} disabled={!!place.updating} onclick={() => load(view.tab)}>{view.tab === 'removed' ? 'Rescan' : 'Refresh'}</button>
    </form>
  {/if}
  <div class="content">
    {#if error || now.error}<div class="advice" role="alert">{error || now.error}</div>{/if}
    {#if now.busy}
      <Busy task={view.tab === 'uninstall' ? 'apps' : view.tab} text={WAIT[view.tab]} cancel={view.tab === 'startup' ? null : () => stopLook(view.tab)} />
    {:else if !now.data}
      <div class="center"><h2>{now.error ? 'That did not work' : 'Stopped'}</h2><button class="btn primary" onclick={() => load(view.tab)}>Try again</button></div>
    {:else if view.tab === 'uninstall'}
      <div class="card list">
        <ListHead what="apps" shown={listed.length} total={apps.length} ticked={listed.filter((a) => view.marked.includes(a.path)).length} onchange={(on) => (view.marked = all(view.marked, listed.map((a) => a.path), on))} />
        {#each listed as a (a.path)}
          <div class="line app"><Check label={`Select ${a.name}`} checked={view.marked.includes(a.path)} onchange={(on) => (view.marked = swap(view.marked, a.path, on))} />
            <AppIcon name={a.name} path={a.path} />
            <span class="grow"><b>{a.name}</b><div class="sub trunc" title={a.path}>{a.path}</div></span><span class="num">{a.size}</span>
            <button class="btn sm" aria-label={`Uninstall ${a.name}`} onclick={() => pick([a])}>Uninstall</button></div>
        {:else}<div class="empty">No app matches “{find}”.</div>{/each}
      </div>
    {:else if view.tab === 'removed'}
      <div class="sub">Files that apps left behind after you deleted them. It is a best guess, so you see every file before it goes.</div>
      <div class="card list">
        {#if gone.length}<ListHead what="deleted apps" shown={traces.length} total={gone.length} ticked={traces.filter((g) => view.gone.includes(key(g))).length}
          size={bytes(traces.reduce((n, g) => n + g.size, 0))} onchange={(on) => (view.gone = all(view.gone, traces.map(key), on))} />{/if}
        {#each traces as g (key(g))}
          <div class="line app"><Check label={`Select ${g.name}`} checked={view.gone.includes(key(g))} onchange={(on) => (view.gone = swap(view.gone, key(g), on))} />
            <AppIcon name={g.name} /><span class="grow"><b>{g.name}</b><div class="sub trunc">{g.places} {g.places === 1 ? 'place' : 'places'}{g.changed ? ` · ${ago(g.changed)}` : ''}{g.bundle ? ` · ${g.bundle}` : ''}</div></span><span class="num">{bytes(g.size)}</span>
            <button class="btn sm" aria-label={`See what ${g.name} left`} onclick={() => pick([old(g)])}>See files</button></div>
        {:else}{#if !find.trim()}<div class="empty">Nothing found from deleted apps. If you remember one, type its name above.</div>{/if}{/each}
        {#if find.trim()}
          <div class="line app"><span class="grow"><b>{traces.length ? 'Not the one?' : `Nothing in this list matches “${find.trim()}”`}</b><div class="sub">Look through the whole Mac for files with this name.</div></span>
            <button class="btn sm" onclick={() => pick([old({ name: find.trim() })])}>Search this Mac</button></div>
        {/if}
      </div>
    {:else if view.tab === 'updates'}
      {#if !updates.length}<div class="center"><h2>Up to date</h2><div class="sub">Apps installed with Homebrew have no updates waiting.</div></div>
      {:else}
        <div class="card list">
          <ListHead what="updates" shown={newer.length} total={updates.length} ticked={newer.filter((u) => waiting.includes(u.name)).length} onchange={(on) => (waiting = all(waiting, newer.map((u) => u.name), on))} />
          {#each newer as u (u.name)}
            <div class="line"><Check label={`Select ${u.name}`} disabled={!!place.updating} checked={waiting.includes(u.name)} onchange={(on) => (waiting = swap(waiting, u.name, on))} />
              <span class="grow"><b>{u.name}</b><div class="sub">{u.installed_versions.join(', ')} → {u.current_version}</div></span>
              <button class="btn sm" disabled={!!place.updating} onclick={() => update([u.name])}>{place.updating === u.name ? 'Updating…' : 'Update'}</button></div>
            {#if place.updating === u.name}<div class="line"><div class="grow"><div class="meter moving" role="progressbar" aria-label={`Updating ${u.name}`}><i></i></div><div class="sub trunc">{progress.update?.detail || 'Starting Homebrew…'}</div></div></div>{/if}
          {:else}<div class="empty">No update matches “{find}”.</div>{/each}
        </div>
      {/if}
    {:else}
      <div class="sub">Turning one off stops it starting the next time you log in. You can turn it back on.</div>
      <div class="card list">
        {#each starts as h (h.label)}
          <div class="line"><span class="grow"><b>{h.label}</b></span>
            <Toggle label={h.label} checked={h.on} onchange={() => toggle(h)} /></div>
        {:else}<div class="empty">{helpers.length ? `Nothing matches “${find}”.` : 'No login helpers of your own.'}</div>{/each}
      </div>
    {/if}
  </div>
  {#if view.tab === 'uninstall' && picked.length && !now.busy}
    <div class="foot">
      <div class="grow"><b>{picked.length} {picked.length === 1 ? 'app' : 'apps'} selected</b><div class="sub">Next: see everything that would be removed.</div></div>
      <button class="btn" onclick={() => (view.marked = [])}>Clear selection</button>
      <button class="btn primary" onclick={() => pick(picked, true)}>Uninstall</button>
    </div>
  {:else if view.tab === 'removed' && old2go.length && !now.busy}
    <div class="foot">
      <div class="grow"><b>{old2go.length} selected · {bytes(old2go.reduce((n, g) => n + g.size, 0))}</b><div class="sub">You see the files once more before they move.</div></div>
      <button class="btn" onclick={() => (view.gone = [])}>Clear selection</button>
      <button class="btn primary" onclick={() => pick(old2go.map(old), true)}>Move to Trash</button>
    </div>
  {:else if view.tab === 'updates' && waiting.length && !place.updating}
    <div class="foot">
      <div class="grow"><b>{waiting.length} selected</b><div class="sub">They are updated one after another.</div></div>
      <button class="btn primary" onclick={() => update([...waiting])}>Update selected</button>
    </div>
  {/if}
{/if}
