<script>
  import { invoke } from '@tauri-apps/api/core';
  import Confirm from './Confirm.svelte';
  import Check from './Check.svelte';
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

<div class="head"><div><h1>Optimize</h1><div class="lead">Maintenance from the engine. Pick what to run.</div></div></div>
<div class="content">
  {#if error}<div class="advice" role="alert">{error}</div>{/if}
  <div class="split">
    <div class="card">
      {#each tasks as t (t.id)}
        <div class="cat" class:sel={selected === t.id}>
          <Check label={t.name} checked={t.on} disabled={running} onchange={(on) => (t.on = on)} />
          <button class="plain" aria-pressed={selected === t.id} onclick={() => (selected = t.id)}><b>{t.name}</b><em>{t.state}</em></button>
        </div>
      {/each}
    </div>
    <div class="card doc">
      {#if current}
        <h2>{current.name}</h2>
        <p>{current.what}</p>
        <p class="sub">Tasks that need your Mac password are skipped.</p>
        {#if current.result}<pre>{current.result}</pre>{/if}
      {/if}
    </div>
  </div>
</div>
<div class="foot">
  <div class="grow">
    <b>{picked.length} selected</b>
    <div class="sub">{settings.practice ? 'Practice mode is on: tasks only report what they would do.' : 'Some tasks cannot be undone.'}</div>
  </div>
  <button class="btn primary" disabled={!picked.length || running} onclick={() => (asking = true)}>{running ? 'Running…' : 'Run selected'}</button>
</div>
{#if asking}
  <Confirm title={`Run ${picked.length} ${picked.length === 1 ? 'task' : 'tasks'}?`}
    body={settings.practice ? 'Practice mode is on, so nothing will change.' : 'Some tasks delete old state or settings files for good. These do not go to the Trash.'}
    yes="Run" ok={go} cancel={() => (asking = false)} />
{/if}
