<script>
  // Which model "Explain" asks. A key goes straight to the macOS Keychain and is never shown again.
  import { invoke } from '@tauri-apps/api/core';
  import Segmented from './Segmented.svelte';

  let ai = $state({ provider: 'off', model: '', url: '', has_key: false });
  let typed = $state('');
  let models = $state([]);
  let error = $state('');

  async function run(work) {
    error = '';
    try {
      await work();
    } catch (e) {
      error = String(e);
    }
  }
  const load = () => run(async () => {
    ai = await invoke('ai_get');
    if (ai.provider === 'local' || ai.provider === 'nvidia') models = await invoke('ai_models', { provider: ai.provider, url: ai.url });
  });
  const save = (change) => run(async () => {
    const next = { ...ai, ...change };
    await invoke('ai_set', { config: { provider: next.provider, model: next.model.trim(), url: next.url.trim() } });
    models = [];
    await load();
  });
  const saveKey = (value) => run(async () => {
    await invoke('ai_key', { provider: ai.provider, value });
    typed = '';
    await load();
  });
  load();
</script>

<div class="set">
  <div><h2>AI helper</h2><div class="sub">Explains an item before you remove it. It cannot remove anything.</div></div>
  <div class="card">
    <div class="line"><span class="grow"><b>Who answers</b><div class="sub">Off until you choose.</div></span>
      <Segmented label="Who answers" value={ai.provider} options={[['off', 'Off'], ['claude', 'Claude'], ['openai', 'OpenAI'], ['nvidia', 'NVIDIA'], ['local', 'This Mac']]}
        onchange={(provider) => save({ provider, model: '' })} />
    </div>
    {#if error}<div class="line"><span class="grow advice" role="alert">{error}</span></div>{/if}
    {#if ai.provider === 'claude' || ai.provider === 'openai' || ai.provider === 'nvidia'}
      <form class="line" onsubmit={(e) => { e.preventDefault(); if (typed.trim()) saveKey(typed); }}>
        <span class="grow"><b>API key</b><div class="sub">{ai.has_key ? 'Saved in your Keychain.' : ai.provider === 'nvidia' ? 'Your NIM key from build.nvidia.com, kept in your Keychain.' : 'Kept in your Keychain. The provider bills you for use.'}</div></span>
        <input class="search" type="password" autocomplete="off" placeholder={ai.has_key ? 'Replace key' : 'Paste your key'} aria-label="API key" bind:value={typed} />
        <button class="btn sm" disabled={!typed.trim()}>Save</button>
        {#if ai.has_key}<button type="button" class="btn sm" onclick={() => saveKey('')}>Remove</button>{/if}
      </form>
      <div class="line"><span class="grow"><b>Model</b><div class="sub">{ai.provider === 'claude' ? 'Leave empty for claude-opus-5-5.' : ai.provider === 'nvidia' ? (models.length ? `Choose or type one of ${models.length}. Pick a chat model.` : 'Type its name.') : 'Type the model name from your OpenAI account.'}</div></span>
        <input class="search" placeholder={ai.provider === 'claude' ? 'claude-opus-5-5' : 'Model name'} aria-label="Model" list={ai.provider === 'nvidia' ? 'offered-models' : undefined} value={ai.model} onchange={(e) => save({ model: e.currentTarget.value })} />
      </div>
    {:else if ai.provider === 'local'}
      <div class="line"><span class="grow"><b>Address</b><div class="sub">Ollama or another app on this Mac that speaks OpenAI's format.</div></span>
        <input class="search" placeholder="http://localhost:11434" aria-label="Local model address" value={ai.url} onchange={(e) => save({ url: e.currentTarget.value })} />
      </div>
      <div class="line"><span class="grow"><b>Model</b><div class="sub">{models.length ? 'Choose one it offers.' : 'Type its name.'}</div></span>
        <input class="search" list="offered-models" placeholder="Model name" aria-label="Model" value={ai.model} onchange={(e) => save({ model: e.currentTarget.value })} />
        </div>
    {/if}
    <datalist id="offered-models">{#each models as m}<option value={m}></option>{/each}</datalist>
  </div>
</div>
