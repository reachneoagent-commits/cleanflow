<script>
  import { ART } from './art.js';
  let { all, picked, pick } = $props();
</script>

<div class="tls">
  {#each all as p}
    <button class="card tl" class:on={p.k === picked} aria-pressed={p.k === picked} onclick={() => pick(p.k)}>
      <img src={ART[p.icon]} alt="" />
      <span><b>{p.name}</b><small>{p.summary}</small></span>
    </button>
  {/each}
</div>
