<script>
  import { enable, disable, isEnabled } from '@tauri-apps/plugin-autostart';
  import { listen } from '@tauri-apps/api/event';
  import { watch, applyLook } from './read.js';
  import { NAV } from './nav.js';
  import Status from './Status.svelte';
  import Overview from './Overview.svelte';
  import Picker from './Picker.svelte';
  import Toggle from './Toggle.svelte';
  import AiSettings from './AiSettings.svelte';
  import Segmented from './Segmented.svelte';
  import Apps from './Apps.svelte';
  import Optimize from './Optimize.svelte';
  import Analyze from './Analyze.svelte';
  import Slim from './Slim.svelte';
  import DevAi from './DevAi.svelte';
  import History from './History.svelte';
  import { settings, scanOf, loadSettings, saveSettings } from './store.svelte.js';
  import { bytes, found } from './format.js';

  let screen = $state('home');
  let data = $state(null);
  let apps = $state({ memory: [], cpu: [] });
  let error = $state('');
  let look = $state(localStorage.getItem('look') ?? 'auto');

  const dark = matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(dark.matches);
  dark.addEventListener('change', (e) => (systemDark = e.matches));
  $effect(() => {
    applyLook(look, systemDark);
    localStorage.setItem('look', look);
  });

  let atLogin = $state(false);
  isEnabled().then((on) => (atLogin = on));
  async function toggleLogin() {
    try {
      await (atLogin ? disable() : enable());
    } catch (e) {
      error = String(e);
    }
    atLogin = await isEnabled();
  }

  watch((status, top) => { data = status; apps = top; error = ''; }, (e) => (error = e));

  loadSettings().catch((e) => (error = String(e)));

  // The menu bar panel asks for a screen.
  listen('goto', ({ payload }) => (screen = payload));

  let folder = $state('');
  function keepFolder() {
    const path = folder.trim().replace(/\/+$/, '');
    if (path.startsWith('/') || path.startsWith('~/')) saveSettings({ never: [...settings.never, path] });
    folder = '';
  }
</script>

<div class="drag" data-tauri-drag-region></div>
<div class="win">
  <nav>
    <div class="brand">
      <i><svg viewBox="0 0 28.89 31.35" aria-hidden="true"><path d="M28.89,22.17c-.35,2.69-1.68,5.04-3.71,6.74-1.85,1.55-4.14,2.4-6.56,2.44h-7.07s0-3.71,0-3.71c-2.71.03-5.28-.93-7.32-2.67-1.61-1.36-2.81-3.11-3.51-5.11-1.81-5.18-.1-11.13,4.5-14.23,1.87-1.27,4.05-1.95,6.34-1.93V0s6.87,0,6.87,0c2.08-.02,4.07.58,5.79,1.71,2.57,1.7,4.29,4.4,4.69,7.46h-8.31c-.86-1.53-2.02-2.81-3.46-3.79-1.67-1.12-3.62-1.72-5.57-1.68v23.95c1.72,0,3.32-.41,4.78-1.22,1.8-.98,3.24-2.46,4.26-4.26h8.31Z" /></svg></i>Cleanflow
    </div>
    {#each NAV as n}
      {#if n.group}<h4>{n.group}</h4>{/if}
      {#if n.id === 'settings'}
        <div class="gap"></div>
        {#if settings.loaded}
          <button class="mode" class:live={!settings.practice} onclick={() => (screen = 'settings')}>
            <i aria-hidden="true"></i><span>Practice mode</span><b>{settings.practice ? 'On' : 'Off'}</b>
          </button>
        {/if}
      {/if}
      <button class="item" class:on={screen === n.id} aria-current={screen === n.id ? 'page' : undefined} onclick={() => (screen = n.id)}>
        {@html n.svg}<span>{n.label}</span>
        {#if scanOf(n.id)?.busy}<b class="spin small" role="img" aria-label="working"></b>
        {:else if n.id === 'clean' && scanOf('clean').items}<em>{bytes(found(scanOf('clean').items))}</em>{/if}
      </button>
    {/each}
  </nav>
  <main>
    <section class="screen">
      {#if error}<div class="content" style="flex:none"><div class="advice" role="alert">Could not read this Mac: {error}</div></div>{/if}
      {#if screen === 'clean'}
        <Picker id="clean" title="Clean" intro="Caches and logs your Mac can rebuild." scanning="Scanning. This can take a few minutes…" />
      {:else if screen === 'purge'}
        <Picker id="purge" title="Project junk" intro="Build folders in your code projects. They come back when you rebuild." scanning="Searching your projects…" />
      {:else if screen === 'installers'}
        <Picker id="installers" title="Installers" intro="Downloaded installer files you may no longer need." />
      {:else if screen === 'apps'}
        <Apps />
      {:else if screen === 'optimize'}
        <Optimize />
      {:else if screen === 'analyze'}
        <Analyze />
      {:else if screen === 'slim'}
        <Slim />
      {:else if screen === 'devai'}
        <DevAi />
      {:else if screen === 'history'}
        <History back={() => (screen = 'settings')} />
      {:else if screen === 'settings'}
        <div class="head"><h1>Settings</h1></div>
        <div class="content">
          <div class="set">
            <div><h2>Safety</h2><div class="sub">What Cleanflow may change.</div></div>
            <div class="card">
              <div class="line"><span class="grow"><b>Practice mode</b><div class="sub">Shows what would happen and changes nothing. Turn it off to really clean.</div></span>
                <Toggle label="Practice mode" checked={settings.practice} disabled={!settings.loaded} onchange={(on) => saveSettings({ practice: on })} />
              </div>
              <div class="line"><span class="grow"><b>Never clean these</b><div class="sub">Always kept: Ai Projects, ReachNeoVault, AI chat history, models, keys, Mail, Messages and cloud folders.</div></span></div>
              {#each settings.never as path, i}
                <div class="line"><span class="grow sub">{path}</span>
                  <button class="btn sm" aria-label={`Remove ${path}`} onclick={() => saveSettings({ never: settings.never.filter((_, j) => j !== i) })}>Remove</button></div>
              {/each}
              <form class="line" onsubmit={(e) => { e.preventDefault(); keepFolder(); }}>
                <input class="search grow" placeholder="~/folder to keep" aria-label="Folder to keep" bind:value={folder} />
                <button class="btn sm">Add</button>
              </form>
              <div class="line"><span class="grow"><b>History</b><div class="sub">What Cleanflow moved to the Trash, and putting it back.</div></span>
                <button class="btn sm" onclick={() => (screen = 'history')}>Open</button>
              </div>
            </div>
          </div>
          <div class="set">
            <div><h2>Appearance</h2><div class="sub">How it looks on your Mac.</div></div>
            <div class="card"><div class="line"><span class="grow"><b>Theme</b><div class="sub">Auto follows your Mac.</div></span>
              <Segmented label="Theme" value={look} options={[['auto', 'Auto'], ['studio', 'Light'], ['night', 'Dark']]} onchange={(v) => (look = v)} />
            </div></div>
          </div>
          <AiSettings />
          <div class="set">
            <h2>General</h2>
            <div class="card">
              <div class="line"><span class="grow"><b>Open at login</b><div class="sub">Keeps the menu bar icon there after a restart.</div></span>
                <Toggle label="Open at login" checked={atLogin} onchange={toggleLogin} />
              </div>
              <div class="line"><span class="grow"><b>GPU and memory in the menu bar</b><div class="sub">Live use beside the Cleanflow icon.</div></span>
                <Toggle label="GPU and memory in the menu bar" checked={settings.meter} disabled={!settings.loaded} onchange={(on) => saveSettings({ meter: on })} />
              </div>
              <div class="line"><span class="grow"><b>About</b><div class="sub">Built on the open-source Mole command-line tool (GPL-3.0).</div></span></div>
            </div>
          </div>
        </div>
      {:else if screen === 'home'}
        <Overview {data} go={(id) => (screen = id)} />
      {:else if !data}
        <div class="center"><div class="sub">Reading your Mac…</div></div>
      {:else}
        <Status {data} {apps} />
      {/if}
    </section>
  </main>
</div>
