<script lang="ts">
  import { listen } from '@tauri-apps/api/event'
  import { onMount } from 'svelte'
  import { backend, inTauri, sample, type AppState } from './api'
  import Launcher from './lib/Launcher.svelte'
  import WindowsModule from './lib/WindowsModule.svelte'

  let { label }: { label: string } = $props()
  let app = $state.raw<AppState | null>(null)
  let page: HTMLElement

  onMount(() => {
    if (!inTauri) app = sample()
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
    {#if label === 'windows'}<WindowsModule state={app} />{:else}<Launcher state={app} />{/if}
  {/if}
</div>
