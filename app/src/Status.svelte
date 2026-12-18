<script>
  import Tiles from './Tiles.svelte';
  import Detail from './Detail.svelte';
  import { panels } from './panels.js';
  let { data, apps } = $props();
  let picked = $state('mem');
  let all = $derived(panels(data, apps));
  let v = $derived(all.find((p) => p.k === picked) ?? all[0]);
</script>

<div class="head">
  <h1>Status</h1>
  <div class="sub">{data.hardware.model} · {data.hardware.cpu_model} · Health {data.health_score}</div>
</div>
<Tiles {all} picked={v.k} pick={(k) => (picked = k)} />
<Detail {v} />
