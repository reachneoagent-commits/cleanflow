<script>
  // The last look before anything moves: every item, each can still be unticked.
  import { AlertDialog } from 'bits-ui';
  import Check from './Check.svelte';
  import { bytes } from './format.js';
  let { title, items, warn, yes, ok, cancel } = $props();

  let kept = $derived(items.filter((i) => i.checked));
  // Largest first. A long tail of small files is counted until it is asked for.
  const size = (list) => list.reduce((n, i) => n + i.size, 0);
  let all = $state({});
  let groups = $derived([...Map.groupBy(items, (i) => i.group)].map(([g, list]) => [g, [...list].sort((a, b) => b.size - a.size)]).sort((a, b) => size(b[1]) - size(a[1])));
</script>

<AlertDialog.Root bind:open={() => true, (open) => open || cancel()}>
  <div class="modal">
    <AlertDialog.Content class="card review">
      <AlertDialog.Title level={2} class="ask">{title}</AlertDialog.Title>
      <AlertDialog.Description class="sub">{warn}</AlertDialog.Description>
      <div class="scroll list-in">
        {#each groups as [group, list] (group)}
          <h3>{group} · {bytes(size(list))}</h3>
          {#each all[group] ? list : list.slice(0, 20) as item (item.path)}
            <div class="pick">
              <Check label={item.name} checked={item.checked} onchange={(on) => (item.checked = on)} />
              <div class="grow"><b>{item.name}</b><div class="sub trunc" title={item.path}>{item.path}</div></div>
              <span class="num sub">{item.size ? bytes(item.size) : '—'}</span>
            </div>
          {/each}
          {#if list.length > 20 && !all[group]}<div class="pick"><button class="link" onclick={() => (all[group] = true)}>Show {list.length - 20} smaller items ({bytes(size(list.slice(20)))})</button></div>{/if}
        {/each}
      </div>
      <div class="between"><span>{kept.length} of {items.length} items{size(items) - size(kept) >= 1e6 ? ` · ${bytes(size(items) - size(kept))} not ticked` : ''}</span><b class="num">{bytes(size(kept))}</b></div>
      <div class="actions">
        <AlertDialog.Cancel class="btn">Go back</AlertDialog.Cancel>
        <AlertDialog.Action class="btn primary" disabled={!kept.length} onclick={ok}>{yes}</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </div>
</AlertDialog.Root>
