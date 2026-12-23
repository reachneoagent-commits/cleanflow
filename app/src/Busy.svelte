<script>
  // Every wait: what is happening, how far along when that is known, and for how long.
  import { progress } from './progress.svelte.js';
  // `cancel` is only given for looks, never while something is being changed.
  import { ART } from './art.js';
  let { text, sub = 'Looking only. You can use other screens while this runs.', task = '', cancel = null } = $props();

  const mounted = Date.now();
  let now = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  let p = $derived(progress[task]);
  let secs = $derived(Math.max(0, Math.floor((now - (p?.started ?? mounted)) / 1000)));
  let quiet = $derived(now - (p?.heard ?? mounted) > 20000);
  let pct = $derived(p?.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null);
</script>

<div class="center">
  <div class="wait">
    {#if ART[task]}<img class="float" src={ART[task]} alt="" />{/if}
    <h2 role="status">{text}</h2>
    <div class="meter" class:moving={pct === null} role="progressbar" aria-label={text} aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}>
      <i style={pct === null ? '' : `width:${pct}%`}></i>
    </div>
    <div class="sub between">
      <span>{p?.step ?? ''}{p?.total ? ` · ${Math.min(p.done + 1, p.total)} of ${p.total}` : ''}</span>
      <span class="num">{Math.floor(secs / 60)}:{String(secs % 60).padStart(2, '0')}</span>
    </div>
    <div class="sub trunc" title={p?.detail ?? ''}>{p?.detail || ' '}</div>
    {#if quiet}<div class="sub">Still working. Large folders can take a few minutes. If macOS is asking for permission, answer it to continue.</div>{/if}
    <div class="sub">{sub}</div>
    {#if cancel}<button class="btn" style="align-self:center" onclick={cancel}>Stop</button>{/if}
  </div>
</div>
