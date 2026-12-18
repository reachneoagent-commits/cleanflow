<script>
  // A tick box. A dash means only some of a group is ticked.
  import { Checkbox } from 'bits-ui';
  let { checked, label, some = false, disabled = false, onchange } = $props();
</script>

<Checkbox.Root class="tick" aria-label={label} {disabled}
  bind:checked={() => checked, (v) => onchange(v)} bind:indeterminate={() => some && !checked, () => {}}>
  {#snippet children({ checked: on, indeterminate })}
    <svg viewBox="0 0 16 16" aria-hidden="true">
      {#if indeterminate}<path d="M4 8h8" />{:else if on}<path d="M3.5 8.5l3 3 6-6.5" />{/if}
    </svg>
  {/snippet}
</Checkbox.Root>
