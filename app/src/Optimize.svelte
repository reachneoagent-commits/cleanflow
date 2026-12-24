<script>
  import { ART } from './art.js';
  import { invoke } from '@tauri-apps/api/core';
  import Confirm from './Confirm.svelte';
  import Segmented from './Segmented.svelte';
  import Snapshots from './Snapshots.svelte';
  import Check from './Check.svelte';
  import { finished } from './results.svelte.js';

  import { place } from './store.svelte.js';
  let tasks = $derived(place.tasks ?? []);
  let error = $state('');
  let asking = $state(false);
  let step = $derived(place.step);
  let running = $derived(step > 0);
  let selected = $state('');
  if (!place.tasks) invoke('optimize_list')
    .then((list) => (place.tasks = list.map(([id, name, what]) => ({ id, name, what, on: false, result: '', state: '' }))))
    .catch((e) => (error = String(e)));

  let picked = $derived(tasks.filter((t) => t.on));
  let current = $derived(tasks.find((t) => t.id === selected) ?? tasks[0]);

  async function go() {
    asking = false;
    place.step = 0;
    const failed = [];
    const list = picked;
    const count = list.length;
    for (const t of list) {
      place.step += 1;
      selected = t.id;
      t.state = 'Running…';
      try {
        t.result = (await invoke('optimize_run', { action: t.id })).replace(/\u001b\[[0-9;]*[A-Za-z]/g, '').trim() || 'Nothing needed doing.';
        t.state = '✓ Done';
      } catch (e) {
        t.result = String(e);
        t.state = 'Failed';
        failed.push({ path: t.name, reason: String(e) });
      }
    }
    place.step = 0;
    finished({ title: 'Maintenance finished', detail: `${count - failed.length} of ${count} tasks done. Each task shows what it reported.`, failed, stay: true });
  }
</script>

<div class="head"><img class="mini" src={ART.optimize} alt="" /><div class="grow"><h1>Maintenance</h1><div class="lead">{place.care === 'tasks' ? 'A few safe checks. Pick what to run.' : 'Older versions of your files that Time Machine keeps on this Mac.'}</div></div>
  <Segmented label="Maintenance view" value={place.care} options={[['tasks', 'Tasks'], ['snaps', 'Snapshots']]} onchange={(v) => (place.care = v)} /></div>
{#if place.care === 'snaps'}<Snapshots />{:else}
<div class="content">
  {#if error}<div class="advice" role="alert">{error}</div>{/if}
  <div class="split">
    <div class="card">
      {#each tasks as t (t.id)}
        <div class="cat" class:sel={current?.id === t.id}>
          <Check label={t.name} checked={t.on} disabled={running} onchange={(on) => (t.on = on)} />
          <button class="plain" aria-pressed={current?.id === t.id} onclick={() => (selected = t.id)}><b>{t.name}</b><em>{t.state}</em></button>
        </div>
      {/each}
    </div>
    <div class="card doc">
      {#if current}
        <h2>{current.name}</h2>
        <p>{current.what}</p>
        {#if current.result}<pre>{current.result}</pre>{/if}
      {/if}
    </div>
  </div>
</div>
<div class="foot">
  <div class="grow">
    <b>{running ? `Running ${step} of ${picked.length}: ${current?.name}` : `${picked.length} selected`}</b>
    {#if running}<div class="meter" role="progressbar" aria-label="Running tasks" aria-valuemin="0" aria-valuemax={picked.length} aria-valuenow={step - 1}><i style="width:{((step - 1) / picked.length) * 100}%"></i></div>{/if}
    <div class="sub">None of these touch your files, settings or apps.</div>
  </div>
  <button class="btn primary" disabled={!picked.length || running} onclick={() => (asking = true)}>{running ? 'Running…' : 'Run selected'}</button>
</div>
{/if}
{#if asking}
  <Confirm title={`Run ${picked.length} ${picked.length === 1 ? 'task' : 'tasks'}?`}
    body={`${picked.map((t) => t.name).join(', ')}. None of these touch your files, settings or apps.`}
    yes="Run" ok={go} cancel={() => (asking = false)} />
{/if}
