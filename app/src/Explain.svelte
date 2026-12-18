<script>
  // Asks the chosen model about one item. It only shows text; nothing here changes a file.
  import { Dialog } from 'bits-ui';
  import { invoke } from '@tauri-apps/api/core';
  let { subject, close } = $props();

  const NAMES = { claude: 'Claude (Anthropic)', openai: 'OpenAI', nvidia: 'NVIDIA', local: 'the model on this Mac' };
  let ai = $state(null);
  let answer = $state('');
  let asked = $state('');
  let error = $state('');
  let busy = $state(false);

  async function ask(question = '') {
    if (busy) return;
    busy = true;
    error = '';
    try {
      answer = await invoke('ai_explain', { subject, asked: question, before: question ? answer : '' });
      asked = '';
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
  invoke('ai_get').then((c) => { ai = c; if (c.provider !== 'off') ask(); }).catch((e) => (error = String(e)));
</script>

<Dialog.Root bind:open={() => true, (open) => open || close()}>
  <div class="modal">
    <Dialog.Content class="card explain">
      <Dialog.Title level={2} class="ask">{subject.name}</Dialog.Title>
      {#if ai?.provider === 'off'}
        <Dialog.Description class="sub">The AI helper is off. Turn it on in Settings, under AI helper.</Dialog.Description>
      {:else if ai}
        <Dialog.Description class="sub">Sends this item's name, location and size to {NAMES[ai.provider]}. Never what is inside it. Answers can be wrong.</Dialog.Description>
      {/if}
      {#if error}<div class="advice" role="alert">{error}</div>{/if}
      <div class="answer" role="status" aria-live="polite">{busy ? 'Asking…' : answer}</div>
      {#if answer}
        <form class="asking" onsubmit={(e) => { e.preventDefault(); if (asked.trim()) ask(asked); }}>
          <input class="search grow" placeholder="Ask a follow-up" aria-label="Ask a follow-up" bind:value={asked} />
          <button class="btn" disabled={busy || !asked.trim()}>Ask</button>
        </form>
      {/if}
      <div class="actions">
        {#if error && ai?.provider !== 'off'}<button class="btn" disabled={busy} onclick={() => ask()}>Try again</button>{/if}
        <Dialog.Close class="btn">Close</Dialog.Close>
      </div>
    </Dialog.Content>
  </div>
</Dialog.Root>
