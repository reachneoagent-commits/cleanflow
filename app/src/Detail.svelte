<script>
  import Ring from './Ring.svelte';
  let { v, quit = null } = $props();
</script>

<div class="dt" data-p={v.k}>
  <div class="card top">
    <Ring {...v.ring} />
    <ul class="lg">
      {#each v.legend as [color, name, value]}
        <li><i style="background:{color}"></i>{name}<b>{value}</b></li>
      {/each}
    </ul>
  </div>
  <div class="duo2">
    {#each v.notes as [name, value, text]}
      <div class="card nt"><div class="nh"><span>{name}</span><b>{value}</b></div><p class="sub">{text}</p></div>
    {/each}
  </div>
  {#if v.list}
    <div class="card tc">
      <h3>{v.list.title}</h3>
      <table>
        <thead><tr><th>Name</th><th>{v.list.col}</th>{#if quit}<th><span class="vh">Action</span></th>{/if}</tr></thead>
        <tbody>{#each v.list.rows as [name, value]}<tr><td>{name}</td><td>{value}</td>
          {#if quit}<td><button class="btn sm" aria-label={`Quit ${name}`} onclick={() => quit(name)}>Quit</button></td>{/if}</tr>{/each}</tbody>
      </table>
    </div>
  {/if}
</div>
