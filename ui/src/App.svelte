<script lang="ts">
  import { listen } from '@tauri-apps/api/event'
  import { onMount, type Component } from 'svelte'
  import { backend, inTauri, sample, type AppState } from './api'

  let { label }: { label: string } = $props()
  let app = $state.raw<AppState | null>(null)
  let page: HTMLElement

  /** Chaque fenêtre ne charge que son module. */
  const modules: Record<string, () => Promise<{ default: Component<{ state: AppState }> }>> = {
    launcher: () => import('./lib/Launcher.svelte'),
    windows: () => import('./lib/WindowsModule.svelte'),
    craft: () => import('./lib/CraftModule.svelte'),
    jobs: () => import('./lib/JobsModule.svelte'),
    ganymede: () => import('./lib/GanymedeModule.svelte'),
    travel: () => import('./lib/TravelModule.svelte'),
    almanax: () => import('./lib/AlmanaxModule.svelte'),
    archi: () => import('./lib/ArchiModule.svelte'),
    loot: () => import('./lib/LootModule.svelte'),
    session: () => import('./lib/SessionModule.svelte'),
    notes: () => import('./lib/NotesModule.svelte'),
    trades: () => import('./lib/TradesModule.svelte'),
    search: () => import('./lib/SearchModule.svelte'),
    screen: () => import('./lib/ScreenModule.svelte'),
    network: () => import('./lib/NetworkModule.svelte'),
    crush: () => import('./lib/CrushModule.svelte'),
    ideas: () => import('./lib/IdeasModule.svelte'),
    dungeons: () => import('./lib/DungeonsModule.svelte'),
    quests: () => import('./lib/QuestsModule.svelte'),
    harvest: () => import('./lib/HarvestModule.svelte'),
    deals: () => import('./lib/DealsModule.svelte'),
    turn: () => import('./lib/TurnModule.svelte'),
    share: () => import('./lib/ShareModule.svelte'),
    sell: () => import('./lib/SellModule.svelte'),
    overlay: () => import('./lib/OverlayWindow.svelte'),
    timers: () => import('./lib/TimersModule.svelte'),
  }
  let View = $state.raw<Component<{ state: AppState }> | null>(null)

  $effect(() => { document.documentElement.dataset.theme = app?.settings.theme ?? '' })
  onMount(() => {
    void (modules[label] ?? modules.launcher)().then((m) => (View = m.default))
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
  {#if app && View}<View state={app} />{/if}
</div>
