<script>
  import { ICONS } from './icons.js';
  let { all, picked, pick } = $props();
</script>

<div class="tls">
  {#each all as p}
    <button class="card tl" class:on={p.k === picked} aria-pressed={p.k === picked} onclick={() => pick(p.k)}>
      <svg class="i" viewBox="0 0 24 24" aria-hidden="true">{@html ICONS[p.icon]}</svg>
      <span><b>{p.name}</b><small>{p.summary}</small></span>
    </button>
  {/each}
</div>
