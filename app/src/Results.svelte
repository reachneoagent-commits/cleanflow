<script>
  import { Dialog } from 'bits-ui';
  import { invoke } from '@tauri-apps/api/core';
  import { results, dismiss } from './results.svelte.js';
  let { home } = $props();

  let left = $state(60);
  let last = $derived(results.last);
  function close() {
    const stay = results.last?.stay;
    results.last = null;
    if (!stay) home();
  }
  $effect(() => {
    if (!last) return;
    left = 60;
    const t = setInterval(() => { left -= 1; if (left <= 0) close(); }, 1000);
    return () => clearInterval(t);
  });
</script>

{#if last}
  <Dialog.Root bind:open={() => true, (open) => open || close()}>
    <div class="modal">
      <Dialog.Content class="card result">
        <div class="mark" class:bad={last.failed.length} aria-hidden="true">{last.failed.length ? '!' : '✓'}</div>
        <Dialog.Title level={2} class="ask">{last.title}</Dialog.Title>
        <Dialog.Description class="sub">{last.detail}</Dialog.Description>
        {#if last.failed.length}
          <div class="advice scroll">{#each last.failed as f}<div>{f.path}: {f.reason}</div>{/each}</div>
        {/if}
        <div class="sub">{last.stay ? 'This closes' : 'Returns to Overview'} in {left} seconds.</div>
        <div class="actions">
          {#if last.trash}<button class="btn" onclick={() => invoke('open_trash')}>Open Trash</button>{/if}
          <Dialog.Close class="btn primary">Done</Dialog.Close>
        </div>
      </Dialog.Content>
    </div>
  </Dialog.Root>
{/if}

<div class="toasts" class:on={results.notes.length} role="status" aria-live="polite">
  {#each results.notes as n (n.id)}
    <div class="card toast">
      <div class="grow"><b>{n.title}</b><div class="sub">{n.detail}{n.failed.length ? ` ${n.failed.length} could not be removed.` : ''}</div></div>
      <button class="btn sm" aria-label={`Dismiss: ${n.title}`} onclick={() => dismiss(n.id)}>Dismiss</button>
    </div>
  {/each}
</div>
