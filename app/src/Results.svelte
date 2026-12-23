<script>
  import { Dialog } from 'bits-ui';
  import { invoke } from '@tauri-apps/api/core';
  import { results, dismiss } from './results.svelte.js';
  import { ART } from './art.js';
  let { home } = $props();

  let left = $state(60);
  let last = $derived(results.last);
  let trouble = $state('');
  const openTrash = () => invoke('open_trash').catch((e) => (trouble = String(e)));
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

{#snippet icon(bad)}
  <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
    {#if bad}<path d="M12 4 2.5 20h19L12 4z" /><path d="M12 10v4M12 17.5v.01" />{:else}<circle cx="12" cy="12" r="9" /><path d="m8 12.5 2.8 2.8L16.5 9.5" />{/if}
  </svg>
{/snippet}

{#if last}
  <Dialog.Root bind:open={() => true, (open) => open || close()}>
    <div class="modal">
      <Dialog.Content class="card result">
        {#if last.bad}<div class="mark bad">{@render icon(true)}</div>{:else}<img class="won" src={ART.done} alt="" />{/if}
        <Dialog.Title level={2} class="ask">{last.title}</Dialog.Title>
        <Dialog.Description class="sub">{last.detail}</Dialog.Description>
        {#if last.failed.length}
          <div class="advice bad scroll">{#each last.failed as f}<div>{f.path}: {f.reason}</div>{/each}</div>
        {/if}
        {#if trouble}<div class="advice bad" role="alert">{trouble}</div>{/if}
        <div class="sub">{last.stay ? 'This closes' : 'Returns to Smart scan'} in {left} seconds.</div>
        <div class="actions">
          {#if last.trash}<button class="btn" onclick={openTrash}>Open Trash</button>{/if}
          <Dialog.Close class="btn primary">Done</Dialog.Close>
        </div>
      </Dialog.Content>
    </div>
  </Dialog.Root>
{/if}

<div class="toasts" class:on={results.notes.length} role="status" aria-live="polite">
  {#each results.notes as n (n.id)}
    <div class="card toast" class:bad={n.bad}>
      <span class="dot">{@render icon(n.bad)}</span>
      <div class="grow"><b>{n.title}</b><div class="sub">{n.detail}{n.failed.length ? ` ${n.failed.length} could not be removed.` : ''}</div></div>
      <button class="btn sm" aria-label={`Dismiss: ${n.title}`} onclick={() => dismiss(n.id)}>Dismiss</button>
    </div>
  {/each}
</div>
