<script>
  // The one big round button. The ring fills as work goes on; without a number it circles.
  let { children, onclick, busy = false, part = null, disabled = false } = $props();
</script>

<button class="orb" class:busy class:circling={busy && part === null} style="--part:{part ?? 0.25}" {onclick} {disabled}>
  <span class="halo" aria-hidden="true"></span><span class="ringed" aria-hidden="true"></span>
  <span class="face">{@render children()}</span>
</button>
