<script>
  import { invoke } from '@tauri-apps/api/core';
  import Confirm from './Confirm.svelte';
  import { settings } from './store.svelte.js';

  let tasks = $state([]);
  let error = $state('');
  let asking = $state(false);
  let running = $state(false);
  let selected = $state('');
  invoke('optimize_list')
    .then((list) => { tasks = list.map(([id, name, what]) => ({ id, name, what, on: false, result: '', state: '' })); selected = tasks[0]?.id; })
    .catch((e) => (error = String(e)));

  let picked = $derived(tasks.filter((t) => t.on));
  let current = $derived(tasks.find((t) => t.id === selected));

  async function go() {
    asking = false;
    running = true;
    for (const t of picked) {
      selected = t.id;
      t.state = 'Running…';
      try {
        t.result = (await invoke('optimize_run', { action: t.id })).replace(/\u001b\[[0-9;]*[A-Za-z]/g, '').trim() || 'Nothing needed doing.';
        t.state = settings.practice ? '✓ Previewed' : '✓ Done';
      } catch (e) {
        t.result = String(e);
        t.state = 'Failed';
      }
    }
    running = false;
  }
</script>

<div class="head"><div><h1>Optimize</h1><div class="sub">Maintenance from the engine. Pick what to run.</div></div></div>
{#if error}<div class="advice c" role="alert">{error}</div>{/if}
<div class="split">
  <div class="card glass cats">
    {#each tasks as t (t.id)}
      <div class="cat" class:sel={selected === t.id}>
        <input type="checkbox" aria-label={t.name} bind:checked={t.on} disabled={running} />
        <button class="plain" onclick={() => (selected = t.id)}><b>{t.name}</b><em>{t.state}</em></button>
      </div>
    {/each}
  </div>
  <div class="card glass detail">
    {#if current}
      <h2>{current.name}</h2>
      <p>{current.what}</p>
      <p class="sub">Tasks that need your Mac password are skipped.</p>
      {#if current.result}<pre>{current.result}</pre>{/if}
    {/if}
  </div>
</div>
<div class="dock">
  <div class="tot"><b>{picked.length}</b><span>selected</span></div>
  <span class="sub">{settings.practice ? 'Practice mode is on: tasks only report what they would do.' : ''}</span>
  <span class="gap"></span>
  <button class="btn" disabled={!picked.length || running} onclick={() => (asking = true)}>{running ? 'Running…' : 'Run selected'}</button>
</div>
{#if asking}
  <Confirm title={`Run ${picked.length} tasks?`}
    body={settings.practice ? 'Practice mode is on, so nothing will change.' : 'Some tasks delete old state or settings files for good. These do not go to the Trash.'}
    yes="Run" ok={go} cancel={() => (asking = false)} />
{/if}
