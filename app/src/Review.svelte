<script>
  // The last look before anything moves: every item, each can still be unticked.
  import { AlertDialog } from 'bits-ui';
  import Check from './Check.svelte';
  import { bytes } from './format.js';
  let { title, items, warn, yes, ok, cancel } = $props();

  let kept = $derived(items.filter((i) => i.checked));
  let groups = $derived([...new Set(items.map((i) => i.group))].map((g) => [g, items.filter((i) => i.group === g)]));
</script>

<AlertDialog.Root bind:open={() => true, (open) => open || cancel()}>
  <div class="modal">
    <AlertDialog.Content class="card review">
      <AlertDialog.Title level={2} class="ask">{title}</AlertDialog.Title>
      <AlertDialog.Description class="sub">{warn}</AlertDialog.Description>
      <div class="scroll list-in">
        {#each groups as [group, list] (group)}
          <h3>{group}</h3>
          {#each list as item (item.path)}
            <div class="pick">
              <Check label={item.name} checked={item.checked} onchange={(on) => (item.checked = on)} />
              <div class="grow"><b>{item.name}</b><div class="sub trunc" title={item.path}>{item.path}</div></div>
              <span class="num sub">{item.size ? bytes(item.size) : '—'}</span>
            </div>
          {/each}
        {/each}
      </div>
      <div class="between"><span>{kept.length} of {items.length} items</span><b class="num">{bytes(kept.reduce((n, i) => n + i.size, 0))}</b></div>
      <div class="actions">
        <AlertDialog.Cancel class="btn">Go back</AlertDialog.Cancel>
        <AlertDialog.Action class="btn primary" disabled={!kept.length} onclick={ok}>{yes}</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </div>
</AlertDialog.Root>
