<script>
  import { ICONS } from './icons.js';
  let { all, picked, pick } = $props();
</script>

<div class="tls">
  {#each all as p}
    <button class="card tl" class:on={p.k === picked} aria-pressed={p.k === picked} onclick={() => pick(p.k)}>
      <span class="ico" aria-hidden="true"><svg class="i" viewBox="0 0 24 24">{@html ICONS[p.icon]}</svg></span>
      <span><b>{p.name}</b><small>{p.summary}</small></span>
    </button>
  {/each}
</div>
