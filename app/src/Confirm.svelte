<script>
  // Asks before anything happens. Focus starts on Cancel, and Escape cancels.
  import { AlertDialog } from 'bits-ui';
  let { title, body, yes, no = 'Cancel', ok, cancel } = $props();
</script>

<AlertDialog.Root bind:open={() => true, (open) => open || cancel()}>
  <div class="modal on">
    <AlertDialog.Content class="card">
      <AlertDialog.Title level={2} class="ask">{title}</AlertDialog.Title>
      <AlertDialog.Description class="sub">{body}</AlertDialog.Description>
      <div class="actions">
        <AlertDialog.Cancel class="btn ghost">{no}</AlertDialog.Cancel>
        <AlertDialog.Action class="btn" onclick={ok}>{yes}</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </div>
</AlertDialog.Root>
