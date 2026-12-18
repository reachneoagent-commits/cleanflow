<script>
  // Pick one of a few. Arrow keys move between choices, and one is always chosen.
  import { ToggleGroup } from 'bits-ui';
  let { value, options, label, onchange } = $props();
</script>

<ToggleGroup.Root type="single" class="choices" aria-label={label} bind:value={() => value, (v) => v && onchange(v)}>
  {#each options as [id, name]}
    <ToggleGroup.Item class="choice" value={id}>{name}</ToggleGroup.Item>
  {/each}
</ToggleGroup.Root>
