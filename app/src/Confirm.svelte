<script>
  // Asks before anything happens. Focus starts on Cancel, and Escape cancels.
  import { AlertDialog } from 'bits-ui';
  let { title, body, yes, no = 'Cancel', ok, cancel } = $props();
</script>

<AlertDialog.Root bind:open={() => true, (open) => open || cancel()}>
  <div class="modal">
    <AlertDialog.Content class="card">
      <AlertDialog.Title level={2} class="ask">{title}</AlertDialog.Title>
      <AlertDialog.Description class="sub">{body}</AlertDialog.Description>
      <div class="actions">
        <AlertDialog.Cancel class="btn">{no}</AlertDialog.Cancel>
        <AlertDialog.Action class="btn primary" onclick={ok}>{yes}</AlertDialog.Action>
      </div>
    </AlertDialog.Content>
  </div>
</AlertDialog.Root>
