<script>
  let { text, sub = 'Looking only. Nothing is removed.' } = $props();
</script>

<div class="center" role="status">
  <div class="spin"></div>
  <div>{text}</div>
  <div class="sub">{sub}</div>
</div>
