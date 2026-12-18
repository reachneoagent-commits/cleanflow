<script>
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
  import Busy from './Busy.svelte';

  let tab = $state('storage');
  let machine = $state(null);
  let error = $state('');
  function open(k) {
    tab = k;
    if (k !== 'storage' && !machine) invoke('machine').then((m) => (machine = m)).catch((e) => (error = String(e)));
  }
  const show = (path) => invoke('reveal', { path }).catch((e) => (error = String(e)));
</script>

<div class="tabs">
  {#each [['storage', 'Storage'], ['running', 'Running'], ['tools', 'Installed tools'], ['repos', 'Repos']] as [k, name]}
    <button class="plain tab" class:on={tab === k} onclick={() => open(k)}>{name}</button>
  {/each}
</div>
{#if error}<div class="advice c" role="alert">{error}</div>{/if}
{#if tab === 'storage'}
  <Picker id="devai" title="Dev & AI tools" intro="Caches and large stores kept by developer and AI tools. Nothing changes by itself." scanning="Measuring folders…" />
{:else if !machine}
  <Busy text="Looking around…" sub="Looking only." />
{:else}
  <div class="list">
    {#if tab === 'running'}
      {#each machine.servers as [name, port, pid]}
        <div class="row"><span class="grow"><b>{name}</b><div class="sub">Listening on port {port} · process {pid}</div></span></div>
      {:else}<div class="sub">Nothing is listening for connections.</div>{/each}
    {:else if tab === 'tools'}
      {#each machine.tools as [name, path]}
        <div class="row"><span class="grow"><b>{name}</b><div class="sub">{path}</div></span></div>
      {/each}
    {:else}
      {#each machine.repos as [path, state]}
        <div class="row"><span class="grow"><b>{path}</b><div class="sub">{state}</div></span><button class="btn soft sm" onclick={() => show(path)}>Show</button></div>
      {:else}<div class="sub">No repositories in Projects, GitHub, dev, code or Developer.</div>{/each}
    {/if}
  </div>
{/if}
