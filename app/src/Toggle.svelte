<script>
  // An on/off switch. The word beside it says the state, so colour is never the only sign.
  import { Switch } from 'bits-ui';
  let { checked, label, disabled = false, onchange } = $props();
</script>

<span class="toggle">
  <span class="state" aria-hidden="true">{checked ? 'On' : 'Off'}</span>
  <Switch.Root class="switch" aria-label={label} {disabled} bind:checked={() => checked, (v) => onchange(v)}>
    <Switch.Thumb class="thumb" />
  </Switch.Root>
</span>
