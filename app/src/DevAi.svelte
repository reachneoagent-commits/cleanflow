<script>
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import Busy from './Busy.svelte';
  import Segmented from './Segmented.svelte';

  let tab = $state('storage');
  let machine = $state(null);
  let error = $state('');
  function open(k) {
    tab = k;
    if (k !== 'storage' && !machine) invoke('machine').then((m) => (machine = m)).catch((e) => (error = String(e)));
  }
  const show = (path) => invoke('reveal', { path }).catch((e) => (error = String(e)));
</script>

{#snippet tabs()}
  <Segmented label="Dev and AI view" value={tab} options={[['storage', 'Storage'], ['running', 'Running'], ['tools', 'Installed tools'], ['repos', 'Repos']]} onchange={open} />
{/snippet}

{#if tab === 'storage'}
  <Picker id="devai" title="Dev & AI" {tabs} intro="Caches and large stores kept by developer and AI tools. Nothing changes by itself." scanning="Measuring folders…" />
{:else}
  <div class="head">
    <div><h1>Dev & AI</h1><div class="lead">What developer and AI tools are doing on this Mac. Looking only.</div></div>
    {@render tabs()}
  </div>
  <div class="content">
    {#if error}<div class="advice" role="alert">{error}</div>{/if}
    {#if !machine}
      <Busy text="Looking around…" sub="Looking only." />
    {:else}
      <div class="card list">
        {#if tab === 'running'}
          {#each machine.servers as [name, port, pid]}
            <div class="line"><span class="grow"><b>{name}</b><div class="sub">Listening on port {port} · process {pid}</div></span></div>
          {:else}<div class="empty">Nothing is listening for connections.</div>{/each}
        {:else if tab === 'tools'}
          {#each machine.tools as [name, path]}
            <div class="line"><span class="grow"><b>{name}</b><div class="sub">{path}</div></span></div>
          {/each}
        {:else}
          {#each machine.repos as [path, state]}
            <div class="line"><span class="grow"><b>{path}</b><div class="sub">{state}</div></span><button class="btn sm" aria-label={`Show ${path} in Finder`} onclick={() => show(path)}>Show</button></div>
          {:else}<div class="empty">No repositories in Projects, GitHub, dev, code or Developer.</div>{/each}
        {/if}
      </div>
    {/if}
  </div>
{/if}
