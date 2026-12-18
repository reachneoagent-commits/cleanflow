<script>
  let { parts = [], big, small } = $props();
  let arcs = $derived(parts.reduce((all, [size, color]) => {
    const offset = all.length ? all.at(-1).offset + all.at(-1).size : 0;
    return [...all, { size, color, offset }];
  }, []));
</script>

<div class="lr">
  <svg viewBox="0 0 120 120" aria-hidden="true">
    <circle class="trk" cx="60" cy="60" r="50" />
    {#each arcs as a}
      <circle cx="60" cy="60" r="50" pathLength="100" style="stroke:{a.color};stroke-dasharray:{Math.max(a.size - 1, 0.6)} 100;stroke-dashoffset:{-a.offset}" />
    {/each}
  </svg>
  <div><b>{big}</b><span>{small}</span></div>
</div>
