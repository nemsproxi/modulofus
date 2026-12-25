<script lang="ts">
  import { listen } from '@tauri-apps/api/event'
  import { onMount } from 'svelte'
  import { backend, inTauri, sample, type AppState } from './api'
  import CraftModule from './lib/CraftModule.svelte'
  import GanymedeModule from './lib/GanymedeModule.svelte'
  import JobsModule from './lib/JobsModule.svelte'
  import Launcher from './lib/Launcher.svelte'
  import NotesModule from './lib/NotesModule.svelte'
  import TimersModule from './lib/TimersModule.svelte'
  import WindowsModule from './lib/WindowsModule.svelte'

  let { label }: { label: string } = $props()
  let app = $state.raw<AppState | null>(null)
  let page: HTMLElement

  onMount(() => {
    // Aperçu dans un navigateur : de vraies vues enregistrées remplacent le moteur.
    if (!inTauri) {
      if (import.meta.env.DEV) {
        void import('./test/demo.json').then(({ default: demo }) => {
          backend.invoke = async (command) => (demo as Record<string, unknown>)[command] as never
          app = sample()
        })
      }
    }
    const unlisten = inTauri ? listen<AppState>('state', (e) => (app = e.payload)) : null
    // Après l'abonnement, pour ne manquer aucun changement.
    void unlisten?.then(() => backend.invoke<AppState>('get_state')).then((s) => (app = s))
    const size = new ResizeObserver(() => backend.invoke('fit', { height: Math.ceil(page.getBoundingClientRect().height) }))
    size.observe(page)
    return () => { size.disconnect(); void unlisten?.then((stop) => stop()) }
  })
</script>

<svelte:window oncontextmenu={(e) => e.preventDefault()} />
<div bind:this={page}>
  {#if app}
    {#if label === 'windows'}<WindowsModule state={app} />
    {:else if label === 'craft'}<CraftModule state={app} />
    {:else if label === 'jobs'}<JobsModule state={app} />
    {:else if label === 'ganymede'}<GanymedeModule state={app} />
    {:else if label === 'notes'}<NotesModule state={app} />
    {:else if label === 'timers'}<TimersModule state={app} />
    {:else}<Launcher state={app} />{/if}
  {/if}
</div>
