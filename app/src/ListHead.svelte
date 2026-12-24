<script>
  // The first row of a list: tick everything shown, and how much that is.
  import Check from './Check.svelte';
  // `what` is the plural.
  let { shown, total, ticked, onchange, size = '', what = 'items' } = $props();
  let word = $derived(total === 1 ? what.replace(/s$/, '') : what);
</script>

<div class="line head-line">
  <Check label={`Select all ${what} shown`} disabled={!shown} checked={shown > 0 && ticked === shown} some={ticked > 0} {onchange} />
  <span class="grow">{shown === total ? `${total} ${word}` : `${shown} of ${total} ${word}`}</span><span class="num">{shown ? size : ''}</span>
</div>
