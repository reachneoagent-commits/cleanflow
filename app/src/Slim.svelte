<script>
  import { invoke } from '@tauri-apps/api/core';
  import Picker from './Picker.svelte';
</script>

<Picker id="slim" title="Slim apps" intro="Removes Intel-only code from apps on Apple chip Macs. Each app is checked before it replaces the original."
  command="slim_scan" args={{}} verb="Slim selected" scanning="Checking your apps. This takes about half a minute…"
  undo="Originals stay in the Trash, not in History."
  warn="Each original app goes to the Trash. To undo, delete the slimmed app and drag the original back."
  run={(paths) => invoke('slim_run', { paths })} />
