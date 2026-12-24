<script>
  // Everything that starts by itself: background helpers, and the apps macOS opens at login.
  import { untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { looks, look, place, since } from './store.svelte.js';
  import { finished } from './results.svelte.js';
  import AppIcon from './AppIcon.svelte';
  import Busy from './Busy.svelte';
  import Check from './Check.svelte';
  import ListHead from './ListHead.svelte';
  import Review from './Review.svelte';
  import Segmented from './Segmented.svelte';
  import Toggle from './Toggle.svelte';

  const slot = looks.startup;
  const login = place.logins;
  let find = $state('');
  let show = $state('all');
  let marked = $state([]);
  let asking = $state(null);
  let error = $state('');
  let working = $state(false);

  const load = () => { error = ''; marked = []; return look('startup', () => invoke('startup')); };
  // macOS asks the person before Cleanflow may read this list, so the first time it waits for a click.
  async function logins() {
    if (login.busy) return;
    Object.assign(login, { busy: true, error: '' });
    try {
      login.list = await invoke('login_items');
      localStorage.setItem('logins', '1');
    } catch (e) {
      login.error = String(e);
      localStorage.removeItem('logins');
    }
    login.busy = false;
  }
  untrack(() => { if (!slot.data && !slot.busy) load(); if (!login.list && localStorage.getItem('logins')) logins(); });

  const settings = () => invoke('open_login_settings').catch((e) => (error = String(e)));
  const TEST = { all: () => true, on: (i) => i.on && !i.gone, off: (i) => !i.on && !i.gone, gone: (i) => i.gone };
  const has = (...text) => text.join(' ').toLowerCase().includes(find.trim().toLowerCase());
  // Files in the main Library belong to the whole Mac and need an administrator.
  const mine = (i) => !i.path.startsWith('/Library/');
  const can = (i) => (i.gone ? mine(i) : !i.mac);
  let items = $derived(slot.data ?? []);
  let shown = $derived(items.filter((i) => TEST[show](i) && has(i.name, i.label, i.what)));
  let ids = $derived(shown.filter(can).map((i) => i.path));
  let apps = $derived((login.list ?? []).filter(([name]) => (show === 'all' || show === 'on') && has(name, 'opens when you log in')));
  let picked = $derived(items.filter((i) => marked.includes(i.path)));
  let gone = $derived(picked.filter((i) => i.gone));
  let live = $derived(picked.filter((i) => !i.gone));
  let ticked = $derived(ids.filter((i) => marked.includes(i)).length);

  async function set(list, on) {
    working = true;
    error = '';
    const failed = [];
    for (const i of list) {
      try { await invoke('set_startup', { label: i.label, on }); i.on = on; } catch (e) { failed.push({ path: i.name, reason: String(e) }); }
    }
    const n = list.length - failed.length;
    if (failed.length) error = `${failed[0].path}: ${failed[0].reason}`;
    if (n && list.length > 1) finished({ title: on ? 'Turned on' : 'Turned off', detail: `${n} ${n === 1 ? 'item' : 'items'}. It counts from the next time you log in.`, summary: false });
    working = false;
  }
  async function many(on) {
    const list = live.filter((i) => i.on !== on);
    await set(list, on);
    marked = gone.map((i) => i.path);
  }
  const file = (i) => ({ name: i.name, path: i.path, size: 0, group: 'Startup files', checked: true });
  async function remove() {
    const paths = asking.filter((a) => a.checked).map((a) => a.path);
    asking = null;
    error = '';
    try {
      const r = await invoke('remove', { kind: 'startup', paths, label: 'Startup files' });
      finished({ title: r.count ? 'Moved to the Trash' : 'Nothing was removed', detail: `${r.count} leftover startup ${r.count === 1 ? 'file' : 'files'}. You can put ${r.count === 1 ? 'it' : 'them'} back from History.`, failed: r.failed, trash: r.count > 0, stay: true });
      await load();
    } catch (e) {
      error = String(e);
    }
  }
</script>

{#if slot.data && !slot.busy}
  <div class="bar-top">
    <input class="search" type="search" placeholder="Search startup items" aria-label="Search startup items" bind:value={find} /><span class="grow"></span>
    <Segmented label="Show" value={show} options={[['all', 'All'], ['on', 'On'], ['off', 'Off'], ['gone', 'App is gone']]} onchange={(v) => (show = v)} />
    <button class="btn" title={`Looked ${since(slot.at)}`} onclick={() => { load(); if (login.list) logins(); }}>Refresh</button>
  </div>
{/if}
<div class="content">
  {#if error || slot.error}<div class="advice" role="alert">{error || slot.error}</div>{/if}
  {#if slot.busy}<Busy task="startup" text="Reading what starts by itself…" />
  {:else if !slot.data}<div class="center"><h2>That did not work</h2><button class="btn primary" onclick={load}>Try again</button></div>
  {:else}
    <div class="sub">Changes count from the next time you log in. Some items can only be changed in System Settings, and one you turned off there may still say On here.</div>
    <div class="card list">
      {#if shown.length}<ListHead what="background items" shown={shown.length} total={items.length} ticked={ids.length && ticked === ids.length ? shown.length : ticked}
        onchange={(v) => (marked = v ? [...new Set([...marked, ...ids])] : marked.filter((m) => !ids.includes(m)))} />{/if}
      {#each shown as i (i.path)}
        <div class="line app"><Check label={`Select ${i.name}, ${i.label}`} disabled={!can(i) || working} checked={marked.includes(i.path)} onchange={(v) => (marked = v ? [...marked, i.path] : marked.filter((m) => m !== i.path))} />
          <AppIcon name={i.name} path={i.app} /><span class="grow"><b class="trunc">{i.name}</b><div class="sub trunc" title={i.path}>{i.gone ? 'Set to start, but its program is gone' : i.what}{i.mac || !mine(i) ? ', for everyone on this Mac' : ''}{i.label === i.name ? '' : ` · ${i.label}`}</div></span>
          {#if i.gone}<em class="tag c">App is gone</em>
            {#if mine(i)}<button class="btn sm" aria-label={`Move ${i.label} to Trash`} onclick={() => (asking = [file(i)])}>Move to Trash</button>
            {:else}<button class="btn sm" aria-label={`Show ${i.label} in Finder`} onclick={() => invoke('reveal', { path: i.path }).catch((e) => (error = String(e)))}>Show</button>{/if}
          {:else if i.mac}<button class="btn sm" onclick={settings}>System Settings</button>
          {:else}<Toggle label={`${i.name}, ${i.label}`} checked={i.on} disabled={working} onchange={(v) => set([i], v)} />{/if}</div>
      {:else}<div class="empty">{items.length ? 'Nothing matches.' : 'Nothing runs in the background besides macOS.'}</div>{/each}
    </div>
    {#if show === 'all' || show === 'on'}
      <div class="card list">
        <div class="line head-line"><span class="grow">{login.list ? `${apps.length} ${apps.length === 1 ? 'app opens' : 'apps open'} when you log in` : 'Apps that open when you log in'}</span><button class="btn sm" onclick={settings}>Open System Settings</button></div>
        {#if login.busy}<div class="line"><b class="spin small"></b><span class="grow sub">Asking macOS. It may ask you to allow this.</span></div>
        {:else if login.list}{#each apps as [name, path]}<div class="line app"><AppIcon {name} {path} /><span class="grow"><b class="trunc">{name}</b><div class="sub trunc">{path}</div></span></div>{:else}<div class="empty">{login.list.length ? 'Nothing matches.' : 'No apps open at login.'}</div>{/each}
        {:else}<div class="line"><span class="grow sub">{login.error || 'macOS keeps this list, and asks you before Cleanflow may read it.'}</span><button class="btn sm" onclick={logins}>{login.error ? 'Try again' : 'Show them here'}</button></div>{/if}
      </div>
    {/if}
  {/if}
</div>
{#if picked.length && !slot.busy}
  <div class="foot">
    <div class="grow"><b>{picked.length} selected</b><div class="sub">{gone.length ? `${gone.length} left behind by a deleted app can go to the Trash.` : 'Turning one off does not remove the app.'}</div></div>
    <button class="btn" onclick={() => (marked = [])}>Clear selection</button>
    {#if live.some((i) => !i.on)}<button class="btn" disabled={working} onclick={() => many(true)}>Turn on</button>{/if}
    {#if live.some((i) => i.on)}<button class="btn" class:primary={!gone.length} disabled={working} onclick={() => many(false)}>Turn off</button>{/if}
    {#if gone.length}<button class="btn primary" onclick={() => (asking = gone.map(file))}>Move to Trash</button>{/if}
  </div>
{/if}
{#if asking}<Review title="Move these to the Trash?" items={asking} warn="The programs these started are no longer on this Mac. You can put them back from History." yes="Move to Trash" ok={remove} cancel={() => (asking = null)} />{/if}
