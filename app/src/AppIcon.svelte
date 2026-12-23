<script module>
  // Icons are asked for a few at a time, as rows come into view.
  import { invoke } from '@tauri-apps/api/core';
  const known = new Map();
  const queue = [];
  let running = 0;
  function next() {
    while (running < 4 && queue.length) {
      const [path, done] = queue.shift();
      running += 1;
      invoke('app_icon', { path }).then(done, () => done('')).finally(() => { running -= 1; next(); });
    }
  }
  function iconOf(path) {
    if (!known.has(path)) known.set(path, new Promise((done) => { queue.push([path, done]); next(); }));
    return known.get(path);
  }
</script>

<script>
  let { name, path = '' } = $props();
  let src = $state('');
  let box;
  $effect(() => {
    if (!path) return;
    const seen = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return;
      seen.disconnect();
      iconOf(path).then((s) => (src = s));
    });
    seen.observe(box);
    return () => seen.disconnect();
  });
</script>

<span class="appicon" class:letter={!src} bind:this={box} aria-hidden="true">
  {#if src}<img {src} alt="" />{:else}{name.trim().charAt(0).toUpperCase()}{/if}
</span>
