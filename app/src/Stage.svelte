<script>
  // An empty screen before its scan: the glass object, one line, one round button.
  import { ART } from './art.js';
  import Orb from './Orb.svelte';
  let { art, title, text, button, onclick } = $props();
</script>

<div class="stage">
  <img class="float" src={ART[art]} alt="" />
  <h1>{title}</h1>
  <p class="lead">{text}</p>
  <Orb {onclick}>{button}</Orb>
</div>
