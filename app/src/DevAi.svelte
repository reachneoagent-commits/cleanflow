<script>
  import { ART } from './art.js';
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import Busy from './Busy.svelte';
  import Segmented from './Segmented.svelte';

  import { looks, look, stopLook, place, since } from './store.svelte.js';
  let slot = looks.machine;
  let machine = $derived(slot.data);
  let tab = $derived(place.devai);
  let error = $state('');
  let find = $state('');
  const load = () => look('machine', () => invoke('machine'));
  function open(k) {
    place.devai = k;
    find = '';
    if (k !== 'storage' && !machine && !slot.stopped) load();
  }
  const has = (row) => row.join(' ').toLowerCase().includes(find.trim().toLowerCase());
  let rows = $derived(machine ? { running: machine.servers, tools: machine.tools, repos: machine.repos }[tab]?.filter(has) ?? [] : []);
  const show = (path) => invoke('reveal', { path }).catch((e) => (error = String(e)));
</script>

{#snippet tabs()}
  <Segmented label="Dev and AI view" value={tab} options={[['storage', 'Storage'], ['running', 'Running'], ['tools', 'Installed tools'], ['repos', 'Repos']]} onchange={open} />
{/snippet}

{#if tab === 'storage'}
  <Picker id="devai" title="Developer and AI" {tabs} intro="Caches and large stores kept by developer and AI tools. Nothing changes by itself." scanning="Measuring folders…" />
{:else}
  <div class="head">
    <img class="mini" src={ART.devai} alt="" /><div class="grow"><h1>Developer and AI</h1><div class="lead">What developer and AI tools are doing on this Mac. Looking only.</div></div>
    {@render tabs()}
  </div>
  {#if machine && !slot.busy}<div class="bar-top"><input class="search" type="search" placeholder="Search" aria-label="Search this list" bind:value={find} /><span class="grow"></span><button class="btn" title={`Looked ${since(slot.at)}`} onclick={load}>Refresh</button></div>{/if}
  <div class="content">
    {#if error || slot.error}<div class="advice" role="alert">{error || slot.error}</div>{/if}
    {#if slot.busy}
      <Busy task="machine" text="Looking around…" cancel={() => stopLook('machine')} />
    {:else if !machine}
      <div class="center"><h2>{slot.error ? 'That did not work' : 'Stopped'}</h2><button class="btn primary" onclick={load}>Try again</button></div>
    {:else}
      <div class="card list">
        {#if tab === 'running'}
          {#each rows as [name, port, pid]}
            <div class="line"><span class="grow"><b>{name}</b><div class="sub">Listening on port {port} · process {pid}</div></span></div>
          {:else}<div class="empty">{find ? `Nothing matches “${find}”.` : 'Nothing is listening for connections.'}</div>{/each}
        {:else if tab === 'tools'}
          {#each rows as [name, path]}
            <div class="line"><span class="grow"><b>{name}</b><div class="sub">{path}</div></span></div>
          {:else}<div class="empty">Nothing matches “{find}”.</div>{/each}
        {:else}
          {#each rows as [path, state]}
            <div class="line"><span class="grow"><b>{path}</b><div class="sub">{state}</div></span><button class="btn sm" aria-label={`Show ${path} in Finder`} onclick={() => show(path)}>Show</button></div>
          {:else}<div class="empty">{find ? `Nothing matches “${find}”.` : 'No repositories in Projects, GitHub, dev, code or Developer.'}</div>{/each}
        {/if}
      </div>
    {/if}
  </div>
{/if}
