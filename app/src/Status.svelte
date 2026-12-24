<script>
  import { ART } from './art.js';
  import Tiles from './Tiles.svelte';
  import Detail from './Detail.svelte';
  import Confirm from './Confirm.svelte';
  import Live from './Live.svelte';
  import Segmented from './Segmented.svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { panels } from './panels.js';
  let { data, apps } = $props();
  let picked = $state('mem');
  let tab = $state('all');
  let all = $derived(panels(data, apps));
  let v = $derived(all.find((p) => p.k === picked) ?? all[0]);
  let asking = $state('');
  let note = $state('');
  async function quit() {
    const name = asking;
    asking = '';
    try {
      await invoke('quit_app', { name });
      note = `Asked ${name} to quit.`;
    } catch (e) {
      note = String(e);
    }
  }
</script>

<div class="head">
  <img class="mini" src={ART.status} alt="" /><div class="grow"><h1>Mac health</h1><div class="lead">{data.hardware.model} · {data.hardware.cpu_model} · Health {data.health_score}</div></div>
</div>
<div class="bar-top">
  <Segmented label="What to show" value={tab} options={[['all', 'Overview'], ['gpu', 'GPU'], ['cpu', 'CPU'], ['mem', 'Memory']]} onchange={(v) => (tab = v)} />
</div>
<div class="content">
  {#if note}<div class="guard" role="status">{note}</div>{/if}
  {#if tab === 'all'}
    <Tiles {all} picked={v.k} pick={(k) => (picked = k)} />
    <Detail {v} quit={(name) => (asking = name)} />
  {:else}
    <Live kind={tab} {apps} quit={(name) => (asking = name)} />
  {/if}
</div>
{#if asking}
  <Confirm title={`Quit ${asking}?`} body="It closes the normal way, so it can ask you to save first." yes="Quit app" ok={quit} cancel={() => (asking = '')} />
{/if}
