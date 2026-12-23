<script>
  // The kinds of things found, largest first. Pick one to see only its files.
  import Check from './Check.svelte';
  import { bytes, found } from './format.js';
  let { items, picked, pick, tick } = $props();

  const COLORS = ['#ED6082', '#7aa7f0', '#2fae9a', '#e0a040', '#a27ae0', '#8d9db0'];
  let groups = $derived([...Map.groupBy(items, (i) => i.group)].map(([name, list]) => {
    const open = list.filter((i) => i.advice !== 'keep');
    return { name, list, open, size: (open.length ? open : list).reduce((n, i) => n + i.size, 0), on: open.filter((i) => i.checked).length };
  }).sort((a, b) => !a.open.length - !b.open.length || b.size - a.size));
  let most = $derived(Math.max(1, ...groups.map((g) => g.size)));
</script>

<div class="kinds">
  <button class="kind all" class:on={!picked} aria-pressed={!picked} onclick={() => pick('')}><b class="grow">Everything</b><span class="num">{bytes(found(items))}</span></button>
  {#each groups as g, n (g.name)}
    <div class="kind" class:on={picked === g.name}>
      <Check label={`All of ${g.name}`} disabled={!g.open.length} checked={g.open.length > 0 && g.on === g.open.length} some={g.on > 0} onchange={(on) => tick(g.open, on)} />
      <button class="grow" aria-pressed={picked === g.name} onclick={() => pick(g.name)}>
        <span class="between"><b class="trunc">{g.name}</b><span class="num">{g.size ? bytes(g.size) : g.list.length}</span></span>
        <i class="share" style="width:{Math.max(2, (g.size / most) * 100)}%;background:{COLORS[Math.min(n, 5)]}"></i>
      </button>
    </div>
  {/each}
</div>
