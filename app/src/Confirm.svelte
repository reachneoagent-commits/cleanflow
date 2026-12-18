<script>
  let { title, body, yes, no = 'Cancel', ok, cancel } = $props();
</script>

<div class="modal on" role="dialog" aria-modal="true" aria-label={title}>
  <div class="card">
    <h2>{title}</h2>
    <div class="sub">{body}</div>
    <div class="actions">
      <button class="btn ghost" onclick={cancel}>{no}</button>
      <button class="btn" onclick={ok}>{yes}</button>
    </div>
  </div>
</div>
